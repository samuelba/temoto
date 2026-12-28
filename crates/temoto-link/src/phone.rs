//! A phone without the phone, to test the desktop with. The Android app does the same in
//! `android/core/link`.

use std::collections::BTreeSet;
use std::io;

use temoto_protocol::{BlobId, Codec, FromDesktop, FromPhone, Hex, Refusal, Secret, VERSION};
use tokio_rustls::client::TlsStream;

use crate::ByteStream;
use crate::identity::{Fingerprint, Identity};
use crate::pairing::{Digits, NoRandomness, commitment, digits, random};
use crate::tls;
use crate::wire::{Heard, Wire, WireError};

#[derive(Debug, thiserror::Error)]
pub enum PhoneError {
    #[error("no encrypted connection: {0}")]
    Connect(#[from] io::Error),
    #[error(transparent)]
    Wire(#[from] WireError),
    #[error("the desktop refused: {0:?}")]
    Refused(Refusal),
    #[error("the desktop closed the connection")]
    Closed,
    #[error("the desktop said something unexpected: {0:?}")]
    Unexpected(Box<FromDesktop>),
    #[error(transparent)]
    Random(#[from] NoRandomness),
}

/// What the desktop answered to the hello.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Greeting {
    Welcome,
    PairFirst,
}

#[derive(Debug)]
pub struct TestPhone<S> {
    wire: Wire<TlsStream<S>>,
    phone: Fingerprint,
    desktop: Fingerprint,
    /// What it says that it can do.
    pub knows: BTreeSet<String>,
}

impl<S: ByteStream> TestPhone<S> {
    /// Without `desktop`, any desktop is accepted, whose digits must then be compared.
    pub async fn connect(
        stream: S,
        identity: &Identity,
        desktop: Option<Fingerprint>,
    ) -> Result<Self, PhoneError> {
        let (stream, desktop) = tls::connect(stream, identity, desktop).await?;
        Ok(Self {
            wire: Wire::new(stream, Codec::default()),
            phone: identity.fingerprint(),
            desktop,
            knows: BTreeSet::new(),
        })
    }

    pub const fn desktop(&self) -> Fingerprint {
        self.desktop
    }

    pub async fn greet(&mut self) -> Result<Greeting, PhoneError> {
        self.say(&FromPhone::Hello {
            version: VERSION,
            app: env!("CARGO_PKG_VERSION").to_owned(),
            device: "Test phone".to_owned(),
            width: 411,
            height: 914,
            knows: self.knows.clone(),
        })
        .await?;
        match self.hear().await? {
            FromDesktop::Welcome { .. } => Ok(Greeting::Welcome),
            FromDesktop::PairFirst => Ok(Greeting::PairFirst),
            other => Err(unexpected(other)),
        }
    }

    pub async fn pair_with_secret(&mut self, secret: Secret) -> Result<(), PhoneError> {
        self.say(&FromPhone::PairWithSecret { secret }).await?;
        self.welcomed().await
    }

    /// The digits to show. The desktop's user decides next; see [`Self::welcomed`].
    pub async fn pair_with_code(&mut self) -> Result<Digits, PhoneError> {
        let ours: Hex<32> = random()?;
        let commitment = commitment(self.phone, self.desktop, &ours);
        self.say(&FromPhone::PairWithCode { commitment }).await?;
        let theirs = match self.hear().await? {
            FromDesktop::PairNonce { nonce } => nonce,
            other => return Err(unexpected(other)),
        };
        self.say(&FromPhone::PairReveal { nonce: ours }).await?;
        Ok(digits(self.phone, self.desktop, &ours, &theirs))
    }

    pub async fn welcomed(&mut self) -> Result<(), PhoneError> {
        match self.hear().await? {
            FromDesktop::Welcome { .. } => Ok(()),
            other => Err(unexpected(other)),
        }
    }

    pub async fn say(&mut self, message: &FromPhone) -> Result<(), PhoneError> {
        Ok(self.wire.say(message).await?)
    }

    /// The next message. Skips pictures.
    pub async fn hear(&mut self) -> Result<FromDesktop, PhoneError> {
        loop {
            if let Heard::Message(message) = self.hear_any().await? {
                return Ok(message);
            }
        }
    }

    pub async fn hear_any(&mut self) -> Result<Heard<FromDesktop>, PhoneError> {
        self.wire.hear().await?.ok_or(PhoneError::Closed)
    }

    /// The next picture's ID and size, skipping messages.
    pub async fn picture(&mut self) -> Result<(BlobId, usize), PhoneError> {
        loop {
            if let Heard::Blob(id, bytes) = self.hear_any().await? {
                return Ok((id, bytes.len()));
            }
        }
    }

    pub async fn close(&mut self) -> Result<(), PhoneError> {
        Ok(self.wire.close().await?)
    }
}

fn unexpected(message: FromDesktop) -> PhoneError {
    match message {
        FromDesktop::Refused { reason } => PhoneError::Refused(reason),
        other => PhoneError::Unexpected(Box::new(other)),
    }
}
