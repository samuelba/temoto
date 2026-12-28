//! A phone that was let in, until it leaves.

use std::time::Duration;

use temoto_protocol::{Frame, FromDesktop, FromPhone, VERSION};
use tokio::sync::mpsc;
use tokio::time::{Instant, MissedTickBehavior, interval_at, timeout};

use super::reception::Ended;
use super::shared::Shared;
use super::{ConnectionId, Event, Link, OUTGOING, Phone};
use crate::ByteStream;
use crate::wire::{Ear, Heard, Mouth, Wire, WireError};

const ALIVE: Duration = Duration::from_secs(5);
/// Without a word for this long, the phone counts as gone.
pub(super) const SILENCE: Duration = Duration::from_secs(15);

pub(super) async fn run<S: ByteStream>(shared: &Shared, wire: &mut Wire<S>, phone: Phone) -> Ended {
    let Some(live) = shared.begin(phone.fingerprint) else {
        return Ended::Closed;
    };
    let (outgoing, queued) = mpsc::channel(OUTGOING);
    let link = Link {
        connection: live.connection,
        outgoing,
        ended: live.ended.clone(),
    };
    let disconnected = Event::Disconnected {
        connection: live.connection,
        phone: phone.fingerprint,
    };
    shared.tell(Event::Connected { phone, link }).await;
    let _told = shared.at_end(disconnected);
    live.ended
        .run_until_cancelled(converse(shared, wire, live.connection, queued))
        .await
        .unwrap_or(Ended::Closed)
}

/// Listening does not wait for speaking: a phone that is slow to take a picture is still alive.
async fn converse<S: ByteStream>(
    shared: &Shared,
    wire: &mut Wire<S>,
    connection: ConnectionId,
    queued: mpsc::Receiver<Frame>,
) -> Ended {
    let Wire { ear, mouth } = wire;
    tokio::select! {
        ended = listen(shared, ear, connection) => ended,
        ended = speak(shared, mouth, queued) => ended,
    }
}

async fn listen<S: ByteStream>(
    shared: &Shared,
    ear: &mut Ear<S>,
    connection: ConnectionId,
) -> Ended {
    loop {
        let message = match timeout(SILENCE, ear.hear()).await {
            Err(_) => return Ended::Silent,
            Ok(Err(error)) => return why(&error),
            Ok(Ok(None)) => return Ended::Closed,
            Ok(Ok(Some(Heard::Blob(..)))) => return why(&WireError::Unexpected),
            Ok(Ok(Some(Heard::Message(message)))) => message,
        };
        match message {
            FromPhone::Alive | FromPhone::Unknown => {}
            FromPhone::PageShown { .. }
            | FromPhone::Touched { .. }
            | FromPhone::WantBlobs { .. }
            | FromPhone::Countdowns { .. } => {
                shared
                    .tell(Event::Said {
                        connection,
                        message,
                    })
                    .await;
            }
            FromPhone::Hello { .. }
            | FromPhone::PairWithSecret { .. }
            | FromPhone::PairWithCode { .. }
            | FromPhone::PairReveal { .. } => return why(&WireError::Unexpected),
        }
    }
}

/// Needs no time limit of its own: a phone that takes nothing any more also says nothing.
async fn speak<S: ByteStream>(
    shared: &Shared,
    mouth: &mut Mouth<S>,
    mut queued: mpsc::Receiver<Frame>,
) -> Ended {
    let welcome = FromDesktop::Welcome {
        version: VERSION,
        app: shared.app.clone(),
        desktop: shared.name.clone(),
    };
    if let Err(error) = mouth.say(&welcome).await {
        return why(&error);
    }
    let mut alive = interval_at(Instant::now() + ALIVE, ALIVE);
    alive.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let sent = tokio::select! {
            Some(first) = queued.recv() => {
                let rest = std::iter::from_fn(|| queued.try_recv().ok());
                mouth.send(std::iter::once(first).chain(rest)).await
            }
            _ = alive.tick() => mouth.say(&FromDesktop::Alive).await,
        };
        if let Err(error) = sent {
            return why(&error);
        }
    }
}

fn why(error: &WireError) -> Ended {
    // Not `%error`, which would print line breaks the phone sent.
    tracing::debug!(?error, "a connection broke");
    Ended::Broken
}
