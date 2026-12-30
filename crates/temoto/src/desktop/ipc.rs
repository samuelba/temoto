//! The service on the session bus, for the editor and the command line. Values travel as JSON.

use futures_util::{Stream, StreamExt as _, future, stream};
use serde::Serialize;
use serde::de::DeserializeOwned;
use temoto_deck::{ComponentId, Deck, ProfileId};
use temoto_link::identity::Fingerprint;
use temoto_update::Version;
use tokio::sync::{mpsc, oneshot, watch};
use zbus::fdo::{self, RequestNameFlags, RequestNameReply};
use zbus::object_server::SignalEmitter;
use zbus::{Connection, interface, proxy};

use crate::service::request::{Answer, Request, Status};
use crate::storage::UsbDevice;

pub const BUS_NAME: &str = "dev.samuelba.Temoto.Service";
const PATH: &str = "/dev/samuelba/Temoto/Service";

#[derive(Debug)]
struct Service {
    requests: mpsc::Sender<Request>,
}

impl Service {
    async fn send(&self, request: Request) -> fdo::Result<()> {
        self.requests.send(request).await.map_err(|_| ending())
    }

    async fn ask<T>(&self, request: impl FnOnce(Answer<T>) -> Request) -> fdo::Result<T> {
        let (answer, answered) = oneshot::channel();
        self.send(request(answer)).await?;
        answered
            .await
            .map_err(|_| ending())?
            .map_err(fdo::Error::Failed)
    }
}

fn ending() -> fdo::Error {
    fdo::Error::Failed("Temoto is quitting".into())
}

fn json(value: &impl Serialize) -> fdo::Result<String> {
    serde_json::to_string(value).map_err(|error| fdo::Error::Failed(error.to_string()))
}

#[expect(clippy::needless_pass_by_value, reason = "for map_err")]
fn invalid(error: impl ToString) -> fdo::Error {
    fdo::Error::InvalidArgs(error.to_string())
}

fn phone(fingerprint: &str) -> fdo::Result<Fingerprint> {
    fingerprint.parse().map_err(invalid)
}

#[interface(name = "dev.samuelba.Temoto.Service")]
impl Service {
    async fn deck(&self) -> fdo::Result<String> {
        json(&self.ask(Request::Deck).await?)
    }

    async fn set_deck(&self, deck: &str) -> fdo::Result<()> {
        let deck = serde_json::from_str(deck).map_err(invalid)?;
        self.ask(|answer| Request::SetDeck(Box::new(deck), answer))
            .await
    }

    /// Does what a tap on the phone would, and returns when it is done.
    async fn press(&self, component: u32) -> fdo::Result<()> {
        self.ask(|answer| Request::Press(ComponentId(component), answer))
            .await
    }

    /// Turns the phone with this name to a page, or every connected one if the name is empty.
    async fn turn(&self, page: String, phone: String) -> fdo::Result<()> {
        let phone = Some(phone).filter(|phone| !phone.is_empty());
        self.ask(|answer| Request::Turn {
            page,
            phone,
            answer,
        })
        .await
    }

    async fn status(&self) -> fdo::Result<String> {
        json(&self.ask(Request::Status).await?)
    }

    /// Returns the text of the QR code.
    async fn open_pairing(&self) -> fdo::Result<String> {
        self.ask(Request::OpenPairing).await
    }

    async fn close_pairing(&self) -> fdo::Result<()> {
        self.send(Request::ClosePairing).await
    }

    async fn answer_digits(&self, digits: String, same: bool) -> fdo::Result<()> {
        self.send(Request::AnswerDigits { digits, same }).await
    }

    async fn forget(&self, fingerprint: &str) -> fdo::Result<()> {
        let phone = phone(fingerprint)?;
        self.ask(|answer| Request::Forget(phone, answer)).await
    }

    async fn set_profile(&self, fingerprint: &str, profile: u32) -> fdo::Result<()> {
        let phone = phone(fingerprint)?;
        self.ask(|answer| Request::SetProfile(phone, ProfileId(profile), answer))
            .await
    }

    async fn use_usb(&self, serial: String, name: String, on: bool) -> fdo::Result<()> {
        self.ask(|answer| Request::UseUsb(UsbDevice { serial, name }, on, answer))
            .await
    }

    /// Returns the version of a newer release, or nothing.
    async fn look_for_update(&self) -> fdo::Result<String> {
        json(&self.ask(Request::LookForUpdate).await?)
    }

    /// Returns once the user answered the desktop.
    async fn allow_keys(&self) -> fdo::Result<()> {
        self.ask(Request::AllowKeys).await
    }

    /// Returns once the user answered the desktop.
    async fn allow_pointer(&self) -> fdo::Result<()> {
        self.ask(Request::AllowPointer).await
    }

    async fn skip_update(&self, version: &str) -> fdo::Result<()> {
        let version = version.parse().map_err(invalid)?;
        self.ask(|answer| Request::SkipUpdate(version, answer))
            .await
    }

    async fn look_daily(&self, on: bool) -> fdo::Result<()> {
        self.ask(|answer| Request::LookDaily(on, answer)).await
    }

    async fn quit(&self) -> fdo::Result<()> {
        self.send(Request::Quit).await
    }

    /// The status changed.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Puts the service on the bus. False when one is there already.
pub async fn serve(bus: &Connection, requests: mpsc::Sender<Request>) -> zbus::Result<bool> {
    bus.object_server().at(PATH, Service { requests }).await?;
    let owned = bus
        .request_name_with_flags(BUS_NAME, RequestNameFlags::DO_NOT_QUEUE)
        .await;
    match owned {
        Ok(reply) => Ok(reply == RequestNameReply::PrimaryOwner),
        Err(zbus::Error::NameTaken) => Ok(false),
        Err(error) => Err(error),
    }
}

/// Tells the bus about every change, until the service ends.
pub async fn announce(bus: Connection, mut changes: watch::Receiver<Status>) -> zbus::Result<()> {
    let service = bus.object_server().interface::<_, Service>(PATH).await?;
    while changes.changed().await.is_ok() {
        Service::changed(service.signal_emitter()).await?;
    }
    Ok(())
}

#[proxy(
    interface = "dev.samuelba.Temoto.Service",
    default_service = "dev.samuelba.Temoto.Service",
    default_path = "/dev/samuelba/Temoto/Service"
)]
trait Running {
    fn deck(&self) -> zbus::Result<String>;
    fn set_deck(&self, deck: &str) -> zbus::Result<()>;
    fn press(&self, component: u32) -> zbus::Result<()>;
    fn turn(&self, page: &str, phone: &str) -> zbus::Result<()>;
    fn status(&self) -> zbus::Result<String>;
    fn open_pairing(&self) -> zbus::Result<String>;
    fn close_pairing(&self) -> zbus::Result<()>;
    fn answer_digits(&self, digits: &str, same: bool) -> zbus::Result<()>;
    fn forget(&self, fingerprint: &str) -> zbus::Result<()>;
    fn set_profile(&self, fingerprint: &str, profile: u32) -> zbus::Result<()>;
    fn use_usb(&self, serial: &str, name: &str, on: bool) -> zbus::Result<()>;
    fn look_for_update(&self) -> zbus::Result<String>;
    fn allow_keys(&self) -> zbus::Result<()>;
    fn allow_pointer(&self) -> zbus::Result<()>;
    fn skip_update(&self, version: &str) -> zbus::Result<()>;
    fn look_daily(&self, on: bool) -> zbus::Result<()>;
    fn quit(&self) -> zbus::Result<()>;
    #[zbus(signal)]
    fn changed(&self) -> zbus::Result<()>;
}

/// The running service, as the editor and the command line see it.
#[derive(Debug, Clone)]
pub struct Client(RunningProxy<'static>);

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("Temoto's service is not running")]
    NotRunning,
    #[error("{0}")]
    Refused(String),
    #[error("cannot reach Temoto's service: {0}")]
    Bus(zbus::Error),
    #[error("Temoto's service is of another version: {0}")]
    Version(#[from] serde_json::Error),
}

impl From<zbus::Error> for ClientError {
    fn from(error: zbus::Error) -> Self {
        match error {
            zbus::Error::FDO(error) => match *error {
                fdo::Error::ServiceUnknown(_) | fdo::Error::NameHasNoOwner(_) => Self::NotRunning,
                fdo::Error::Failed(text) | fdo::Error::InvalidArgs(text) => Self::Refused(text),
                error => Self::Bus(error.into()),
            },
            error => Self::Bus(error),
        }
    }
}

fn value<T: DeserializeOwned>(json: &str) -> Result<T, ClientError> {
    Ok(serde_json::from_str(json)?)
}

impl Client {
    pub async fn new(bus: &Connection) -> Result<Self, ClientError> {
        Ok(Self(RunningProxy::new(bus).await?))
    }

    pub async fn deck(&self) -> Result<Deck, ClientError> {
        value(&self.0.deck().await?)
    }

    pub async fn set_deck(&self, deck: &Deck) -> Result<(), ClientError> {
        Ok(self.0.set_deck(&serde_json::to_string(deck)?).await?)
    }

    pub async fn press(&self, component: ComponentId) -> Result<(), ClientError> {
        Ok(self.0.press(component.0).await?)
    }

    pub async fn turn(&self, page: &str, phone: Option<&str>) -> Result<(), ClientError> {
        Ok(self.0.turn(page, phone.unwrap_or_default()).await?)
    }

    pub async fn status(&self) -> Result<Status, ClientError> {
        value(&self.0.status().await?)
    }

    pub async fn open_pairing(&self) -> Result<String, ClientError> {
        Ok(self.0.open_pairing().await?)
    }

    pub async fn close_pairing(&self) -> Result<(), ClientError> {
        Ok(self.0.close_pairing().await?)
    }

    pub async fn answer_digits(&self, digits: &str, same: bool) -> Result<(), ClientError> {
        Ok(self.0.answer_digits(digits, same).await?)
    }

    pub async fn forget(&self, fingerprint: &str) -> Result<(), ClientError> {
        Ok(self.0.forget(fingerprint).await?)
    }

    pub async fn set_profile(
        &self,
        fingerprint: &str,
        profile: ProfileId,
    ) -> Result<(), ClientError> {
        Ok(self.0.set_profile(fingerprint, profile.0).await?)
    }

    pub async fn use_usb(&self, phone: &UsbDevice, on: bool) -> Result<(), ClientError> {
        Ok(self.0.use_usb(&phone.serial, &phone.name, on).await?)
    }

    pub async fn look_for_update(&self) -> Result<Option<Version>, ClientError> {
        value(&self.0.look_for_update().await?)
    }

    pub async fn allow_keys(&self) -> Result<(), ClientError> {
        Ok(self.0.allow_keys().await?)
    }

    pub async fn allow_pointer(&self) -> Result<(), ClientError> {
        Ok(self.0.allow_pointer().await?)
    }

    pub async fn skip_update(&self, version: &Version) -> Result<(), ClientError> {
        Ok(self.0.skip_update(&version.to_string()).await?)
    }

    pub async fn look_daily(&self, on: bool) -> Result<(), ClientError> {
        Ok(self.0.look_daily(on).await?)
    }

    pub async fn quit(&self) -> Result<(), ClientError> {
        Ok(self.0.quit().await?)
    }

    /// Yields whenever the status changed, until the service stops.
    pub async fn changes(&self) -> Result<impl Stream<Item = ()> + Unpin + use<>, ClientError> {
        let changed = self.0.receive_changed().await?.map(|_| true);
        let owners = self.0.inner().receive_owner_changed().await?;
        let running = owners.map(|owner| owner.is_some());
        let both = stream::select(changed, running);
        Ok(both
            .take_while(|is_running| future::ready(*is_running))
            .map(|_| ()))
    }
}
