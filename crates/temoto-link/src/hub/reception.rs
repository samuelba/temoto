//! From the first byte to a phone that is let in or turned away.

use std::time::Duration;

use temoto_protocol::{Codec, FromDesktop, FromPhone, Hex, Refusal, VERSION};
use tokio::time::{Instant, timeout, timeout_at};
use tokio_util::sync::CancellationToken;

use super::shared::Shared;
use super::strangers::Stranger;
use super::{Event, Phone, Transport, session};
use crate::ByteStream;
use crate::identity::Fingerprint;
use crate::pairing::{commitment, digits, random};
use crate::wire::{Heard, Wire, WireError};

/// How long a phone may take for each step that needs no human.
const PROMPTLY: Duration = Duration::from_secs(10);
/// The longest a phone has to say is which pictures it wants.
const MAX_FROM_PHONE: usize = 16 * 1024;
const MAX_NAME: usize = 64;

/// How a connection ended.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Ended {
    /// In good order, by either side.
    Closed,
    /// The phone stopped answering.
    Silent,
    /// What came made no sense, or the connection broke.
    Broken,
}

pub(super) async fn receive<S: ByteStream>(
    shared: &Shared,
    stream: S,
    transport: Transport,
    stranger: Option<Stranger>,
) -> Ended {
    let evicted = stranger
        .as_ref()
        .map_or_else(CancellationToken::new, |stranger| stranger.evicted.clone());
    let accepted = timeout(PROMPTLY, shared.acceptor.accept(stream));
    let (stream, fingerprint) = match evicted.run_until_cancelled(accepted).await {
        Some(Ok(Ok(accepted))) => accepted,
        Some(Ok(Err(error))) => {
            tracing::debug!(?error, "no encrypted connection");
            return Ended::Broken;
        }
        Some(Err(_)) | None => return Ended::Broken,
    };
    let mut wire = Wire::new(stream, Codec::accepting(MAX_FROM_PHONE));
    let greeted = evicted
        .run_until_cancelled(greet(shared, &mut wire, fingerprint, transport))
        .await
        .unwrap_or(Err(Rejected::Late));
    let ended = match greeted {
        Ok(phone) => {
            drop(stranger);
            session::run(shared, &mut wire, phone).await
        }
        Err(Rejected::Refused(reason)) => {
            tracing::info!(%fingerprint, ?reason, "turned a phone away");
            match timeout(PROMPTLY, wire.say(&FromDesktop::Refused { reason })).await {
                Ok(Ok(())) => Ended::Closed,
                _ => Ended::Broken,
            }
        }
        Err(Rejected::Left) => Ended::Closed,
        Err(Rejected::Broken(error)) => {
            tracing::debug!(?error, "a phone made no sense");
            Ended::Broken
        }
        Err(Rejected::Late) => Ended::Silent,
    };
    if ended != Ended::Silent && timeout(PROMPTLY, wire.close()).await.is_err() {
        tracing::debug!("the phone did not take the goodbye");
    }
    ended
}

/// Why a phone is not let in.
enum Rejected {
    Refused(Refusal),
    Left,
    Late,
    Broken(WireError),
}

impl From<WireError> for Rejected {
    fn from(error: WireError) -> Self {
        Self::Broken(error)
    }
}

impl From<Refusal> for Rejected {
    fn from(reason: Refusal) -> Self {
        Self::Refused(reason)
    }
}

async fn greet<S: ByteStream>(
    shared: &Shared,
    wire: &mut Wire<S>,
    fingerprint: Fingerprint,
    transport: Transport,
) -> Result<Phone, Rejected> {
    let promptly = Instant::now() + PROMPTLY;
    let FromPhone::Hello {
        version,
        app,
        device,
        width,
        height,
        knows,
    } = hear(wire, promptly).await?
    else {
        return Err(WireError::Unexpected.into());
    };
    if version != VERSION {
        return Err(Refusal::Version.into());
    }
    let phone = Phone {
        fingerprint,
        name: clean(&device),
        app: clean(&app),
        width,
        height,
        knows,
        transport,
    };
    if !shared.is_paired(fingerprint) {
        pair(shared, wire, &phone).await?;
        shared.remember(fingerprint);
        shared
            .tell(Event::Paired {
                phone: phone.clone(),
            })
            .await;
    }
    Ok(phone)
}

async fn pair<S: ByteStream>(
    shared: &Shared,
    wire: &mut Wire<S>,
    phone: &Phone,
) -> Result<(), Rejected> {
    let until = shared.pairing().until().ok_or(Refusal::NotPaired)?;
    say(wire, &FromDesktop::PairFirst).await?;
    match hear(wire, until).await? {
        FromPhone::PairWithSecret { secret } => Ok(shared.pairing().redeem(secret)?),
        FromPhone::PairWithCode { commitment } => {
            compare(shared, wire, phone, commitment, until).await
        }
        _ => Err(WireError::Unexpected.into()),
    }
}

async fn compare<S: ByteStream>(
    shared: &Shared,
    wire: &mut Wire<S>,
    phone: &Phone,
    committed: Hex<32>,
    until: Instant,
) -> Result<(), Rejected> {
    let answer = shared.pairing().ask()?;
    let ours = random().map_err(|_| Refusal::Busy)?;
    say(wire, &FromDesktop::PairNonce { nonce: ours }).await?;
    let promptly = Instant::now() + PROMPTLY;
    let FromPhone::PairReveal { nonce: theirs } = hear(wire, promptly).await? else {
        return Err(WireError::Unexpected.into());
    };
    if commitment(phone.fingerprint, shared.desktop, &theirs) != committed {
        return Err(Refusal::Declined.into());
    }
    let digits = digits(phone.fingerprint, shared.desktop, &theirs, &ours);
    shared.pairing().show(digits);
    shared
        .tell(Event::Compare {
            name: phone.name.clone(),
            digits,
        })
        .await;
    let _told = shared.at_end(Event::CompareEnded { digits });
    tokio::select! {
        answer = timeout_at(until, answer) => match answer {
            Ok(Ok(true)) => Ok(()),
            Ok(Ok(false)) => Err(Refusal::Declined.into()),
            // Pairing was closed, or nobody answered in time.
            Ok(Err(_)) | Err(_) => Err(Refusal::Expired.into()),
        },
        // The phone has nothing to say now, so this is it leaving.
        heard = wire.hear::<FromPhone>() => Err(match heard {
            Ok(None) => Rejected::Left,
            Ok(Some(_)) => WireError::Unexpected.into(),
            Err(error) => error.into(),
        }),
    }
}

async fn say<S: ByteStream>(wire: &mut Wire<S>, message: &FromDesktop) -> Result<(), Rejected> {
    match timeout(PROMPTLY, wire.say(message)).await {
        Ok(said) => Ok(said?),
        Err(_) => Err(Rejected::Late),
    }
}

async fn hear<S: ByteStream>(wire: &mut Wire<S>, until: Instant) -> Result<FromPhone, Rejected> {
    match timeout_at(until, wire.hear()).await {
        Err(_) => Err(Rejected::Late),
        Ok(heard) => match heard? {
            None => Err(Rejected::Left),
            Some(Heard::Message(message)) => Ok(message),
            Some(Heard::Blob(..)) => Err(WireError::Unexpected.into()),
        },
    }
}

/// A name from a stranger, fit to be shown.
pub(super) fn clean(name: &str) -> String {
    let shown: String = name
        .chars()
        .filter(|letter| !letter.is_control() && !is_invisible(*letter))
        .take(MAX_NAME)
        .collect();
    let shown = shown.trim();
    if shown.is_empty() {
        "Phone".to_owned()
    } else {
        shown.to_owned()
    }
}

/// Characters that reorder or hide the text around them.
fn is_invisible(letter: char) -> bool {
    matches!(letter, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_from_strangers_are_cleaned() {
        assert_eq!(clean(" Pixel\n 6 "), "Pixel 6");
        assert_eq!(clean("\u{202e}6 lexiP"), "6 lexiP");
        assert_eq!(clean("\t"), "Phone");
        assert_eq!(clean(&"é".repeat(100)).chars().count(), MAX_NAME);
    }
}
