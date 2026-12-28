//! The desktop's end of every connection: finds phones over Wi-Fi and USB, lets the paired ones
//! in and keeps an eye on whether they are still there.

mod pairing;
mod reception;
mod session;
mod shared;
mod strangers;
#[cfg(test)]
mod tests;
mod usb;

use std::collections::BTreeSet;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;
use std::{fmt, io};

pub use bytes::Bytes;
use temoto_protocol::{BlobId, Frame, FromDesktop, FromPhone, Message as _};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use crate::identity::{Fingerprint, Identity};
use crate::network::{self, Announcement};
use crate::pairing::{Digits, NoRandomness, Offer};
use shared::Shared;
use strangers::Strangers;

pub use usb::{UsbPhone, phones as usb_phones};

/// How long a QR code can be scanned.
pub const PAIRING_OPEN: Duration = Duration::from_secs(120);

const EVENTS: usize = 256;
/// What can wait for a phone to receive it. A phone that falls further behind is cut off and
/// starts afresh when it reconnects.
const OUTGOING: usize = 1024;
const SHUT_DOWN: Duration = Duration::from_secs(3);
const ACCEPT_AGAIN: Duration = Duration::from_millis(200);

#[derive(Debug, thiserror::Error)]
pub enum HubError {
    #[error("cannot use the saved certificate: {0}")]
    Certificate(#[from] rustls::Error),
    #[error("cannot listen for phones: {0}")]
    Listen(#[from] io::Error),
}

#[derive(Debug)]
pub struct Config {
    pub identity: Identity,
    /// What phones call this desktop.
    pub name: String,
    pub app: String,
    pub port: u16,
    /// Whether to tell the network about this desktop.
    pub announce: bool,
    pub paired: BTreeSet<Fingerprint>,
    /// Serial numbers of the phones to use over USB. Others are left alone, because a phone
    /// cannot transfer files while it is an accessory.
    pub usb: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    Network(IpAddr),
    Usb,
}

/// A phone that was let in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phone {
    pub fingerprint: Fingerprint,
    pub name: String,
    pub app: String,
    /// The screen in density-independent pixels.
    pub width: u16,
    pub height: u16,
    /// What its app can do beyond the first version of the protocol.
    pub knows: BTreeSet<String>,
    pub transport: Transport,
}

/// Tells the connections of one phone apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConnectionId(u64);

#[derive(Debug)]
pub enum Event {
    /// Ask the user whether the phone shows the same digits, and pass on the answer with
    /// [`Hub::answer`].
    Compare { name: String, digits: Digits },
    /// The question with these digits is settled, or the phone went away. May come late, when
    /// another question was asked already.
    CompareEnded { digits: Digits },
    /// Remember this phone. Pairing is closed again.
    Paired { phone: Phone },
    /// Replaces an older connection of the same phone, whose end is reported too.
    Connected { phone: Phone, link: Link },
    Said {
        connection: ConnectionId,
        message: FromPhone,
    },
    Disconnected {
        connection: ConnectionId,
        phone: Fingerprint,
    },
    /// Linux does not let us use this phone over USB until a udev rule allows it.
    UsbNotAllowed { serial: String },
    /// We can use this phone over USB now. It may not be paired or not have the app open yet.
    UsbReady { serial: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the phone is not connected any more")]
pub struct Disconnected;

/// Speaks to one connected phone.
#[derive(Debug, Clone)]
pub struct Link {
    connection: ConnectionId,
    outgoing: mpsc::Sender<Frame>,
    ended: CancellationToken,
}

impl Link {
    pub const fn connection(&self) -> ConnectionId {
        self.connection
    }

    pub fn say(&self, message: &FromDesktop) -> Result<(), Disconnected> {
        match message.to_frame() {
            Ok(frame) => self.send(frame),
            Err(error) => {
                tracing::error!(%error, "a message cannot be written");
                Ok(())
            }
        }
    }

    pub fn show(&self, id: BlobId, png: Bytes) -> Result<(), Disconnected> {
        self.send(Frame::Blob(id, png))
    }

    fn send(&self, frame: Frame) -> Result<(), Disconnected> {
        self.outgoing.try_send(frame).map_err(|_| {
            self.ended.cancel();
            Disconnected
        })
    }
}

/// Runs until dropped, though [`Hub::shut_down`] is the better end.
pub struct Hub {
    shared: Arc<Shared>,
    port: u16,
    usb: watch::Sender<BTreeSet<String>>,
    usb_served: Option<JoinHandle<()>>,
    running: CancellationToken,
    _announcement: Option<Announcement>,
}

impl fmt::Debug for Hub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hub")
            .field("port", &self.port)
            .finish_non_exhaustive()
    }
}

impl Hub {
    pub async fn start(config: Config) -> Result<(Self, mpsc::Receiver<Event>), HubError> {
        let listener = network::listen(config.port).await?;
        let port = listener.local_addr()?.port();
        let announcement = config
            .announce
            .then(|| Announcement::start(config.identity.fingerprint(), &config.name, port))
            .transpose()
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "phones will not find this desktop by themselves");
                None
            });
        let (usb, wanted) = watch::channel(config.usb);
        let (events, received) = mpsc::channel(EVENTS);
        let shared = Arc::new(Shared::new(
            &config.identity,
            config.name,
            config.app,
            config.paired,
            events,
        )?);
        let running = CancellationToken::new();
        tokio::spawn(
            running
                .clone()
                .run_until_cancelled_owned(serve_network(Arc::clone(&shared), listener)),
        );
        let usb_served = tokio::spawn(usb::serve(Arc::clone(&shared), wanted, running.clone()));
        let hub = Self {
            shared,
            port,
            usb,
            usb_served: Some(usb_served),
            running,
            _announcement: announcement,
        };
        Ok((hub, received))
    }

    /// Ends everything, and waits until the phones on USB are back to file transfer.
    pub async fn shut_down(mut self) {
        let usb_served = self.usb_served.take();
        drop(self);
        if let Some(served) = usb_served
            && timeout(SHUT_DOWN, served).await.is_err()
        {
            tracing::warn!("a phone does not leave accessory mode");
        }
    }

    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Lets one new phone pair within [`PAIRING_OPEN`]. Replaces an earlier offer.
    pub fn open_pairing(&self) -> Result<Offer, NoRandomness> {
        let secret = self.shared.pairing().open()?;
        Ok(Offer {
            desktop: self.shared.desktop,
            secret,
            port: self.port,
            addresses: network::addresses(),
        })
    }

    pub fn close_pairing(&self) {
        self.shared.pairing().close();
    }

    /// Whether the user found the digits of [`Event::Compare`] on the phone too.
    pub fn answer(&self, digits: Digits, same: bool) {
        self.shared.pairing().answer(digits, same);
    }

    /// Ends a phone's connection and does not let it in again.
    pub fn forget(&self, phone: Fingerprint) {
        self.shared.forget(phone);
    }

    /// Replaces the serial numbers of the phones to use over USB.
    pub fn use_usb(&self, serials: BTreeSet<String>) {
        self.usb.send_replace(serials);
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        self.shared.end_all();
        self.running.cancel();
    }
}

async fn serve_network(shared: Arc<Shared>, listener: TcpListener) {
    let strangers = Arc::new(Strangers::default());
    loop {
        let (stream, address) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                tracing::warn!(%error, "cannot accept a connection");
                tokio::time::sleep(ACCEPT_AGAIN).await;
                continue;
            }
        };
        let stranger = strangers.admit(address.ip());
        if let Err(error) = stream.set_nodelay(true) {
            tracing::debug!(%error, "cannot turn off delays");
        }
        let shared = Arc::clone(&shared);
        let transport = Transport::Network(address.ip().to_canonical());
        tokio::spawn(async move {
            let ended = reception::receive(&shared, stream, transport, Some(stranger)).await;
            tracing::debug!(%address, ?ended, "a connection ended");
        });
    }
}
