//! What all connections share.

use std::collections::{BTreeSet, HashMap};
use std::sync::{Mutex, MutexGuard, PoisonError};

use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::sync::mpsc::error::TrySendError;
use tokio_util::sync::CancellationToken;

use super::pairing::Pairing;
use super::{ConnectionId, Event};
use crate::identity::{Fingerprint, Identity};
use crate::tls::Acceptor;

pub(super) struct AtEnd {
    event: Option<Event>,
    events: mpsc::Sender<Event>,
}

impl Drop for AtEnd {
    fn drop(&mut self) {
        let Some(event) = self.event.take() else {
            return;
        };
        if let Err(TrySendError::Full(event)) = self.events.try_send(event)
            && let Ok(runtime) = Handle::try_current()
        {
            let events = self.events.clone();
            runtime.spawn(async move { events.send(event).await });
        }
    }
}

pub(super) struct Shared {
    pub(super) acceptor: Acceptor,
    pub(super) desktop: Fingerprint,
    pub(super) name: String,
    pub(super) app: String,
    events: mpsc::Sender<Event>,
    pairing: Mutex<Pairing>,
    phones: Mutex<Phones>,
}

#[derive(Default)]
struct Phones {
    paired: BTreeSet<Fingerprint>,
    live: HashMap<Fingerprint, (ConnectionId, CancellationToken)>,
    connections: u64,
    closed: bool,
}

impl Shared {
    pub(super) fn new(
        identity: &Identity,
        name: String,
        app: String,
        paired: BTreeSet<Fingerprint>,
        events: mpsc::Sender<Event>,
    ) -> Result<Self, rustls::Error> {
        Ok(Self {
            acceptor: Acceptor::new(identity)?,
            desktop: identity.fingerprint(),
            name,
            app,
            events,
            pairing: Mutex::default(),
            phones: Mutex::new(Phones {
                paired,
                ..Phones::default()
            }),
        })
    }

    pub(super) fn pairing(&self) -> MutexGuard<'_, Pairing> {
        self.pairing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn phones(&self) -> MutexGuard<'_, Phones> {
        self.phones.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits while the service is behind, which slows down whoever caused the events.
    pub(super) async fn tell(&self, event: Event) {
        if self.events.send(event).await.is_err() {
            tracing::debug!("nobody listens to the hub any more");
        }
    }

    /// Tells an event when the returned value is dropped, even if the task is aborted.
    pub(super) fn at_end(&self, event: Event) -> AtEnd {
        AtEnd {
            event: Some(event),
            events: self.events.clone(),
        }
    }

    pub(super) fn is_paired(&self, phone: Fingerprint) -> bool {
        self.phones().paired.contains(&phone)
    }

    pub(super) fn remember(&self, phone: Fingerprint) {
        self.phones().paired.insert(phone);
    }

    /// Registers a connection, ending the phone's earlier one. Refuses a phone that was removed
    /// in the meantime.
    pub(super) fn begin(&self, phone: Fingerprint) -> Option<Live<'_>> {
        let mut phones = self.phones();
        if phones.closed || !phones.paired.contains(&phone) {
            return None;
        }
        phones.connections += 1;
        let connection = ConnectionId(phones.connections);
        let ended = CancellationToken::new();
        if let Some((_, earlier)) = phones.live.insert(phone, (connection, ended.clone())) {
            earlier.cancel();
        }
        Some(Live {
            shared: self,
            phone,
            connection,
            ended,
        })
    }

    pub(super) fn forget(&self, phone: Fingerprint) {
        let mut phones = self.phones();
        phones.paired.remove(&phone);
        if let Some((_, ended)) = phones.live.remove(&phone) {
            ended.cancel();
        }
    }

    pub(super) fn end_all(&self) {
        self.pairing().close();
        let mut phones = self.phones();
        phones.closed = true;
        for (_, ended) in phones.live.values() {
            ended.cancel();
        }
    }
}

/// A phone's connection, for as long as this exists.
pub(super) struct Live<'a> {
    shared: &'a Shared,
    phone: Fingerprint,
    pub(super) connection: ConnectionId,
    pub(super) ended: CancellationToken,
}

impl Drop for Live<'_> {
    fn drop(&mut self) {
        let mut phones = self.shared.phones();
        if phones
            .live
            .get(&self.phone)
            .is_some_and(|(live, _)| *live == self.connection)
        {
            phones.live.remove(&self.phone);
        }
    }
}
