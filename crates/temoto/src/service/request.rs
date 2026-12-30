//! What the editor and the command line ask of the service.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use temoto_deck::{ComponentId, Deck, ProfileId};
use temoto_link::identity::Fingerprint;
use temoto_system::audio::Output;
use temoto_update::Version;
use tokio::sync::oneshot;

use crate::storage::UsbDevice;

pub type Answer<T> = oneshot::Sender<Result<T, String>>;

#[derive(Debug)]
pub enum Request {
    Deck(Answer<Deck>),
    SetDeck(Box<Deck>, Answer<()>),
    /// Does what a tap on the phone would, and answers how it went.
    Press(ComponentId, Answer<()>),
    /// Turns connected phones to the page with this name, or only the phone with this one.
    Turn {
        page: String,
        phone: Option<String>,
        answer: Answer<()>,
    },
    Status(Answer<Status>),
    /// Answers with what the QR code says.
    OpenPairing(Answer<String>),
    ClosePairing,
    /// Whether the phone shows these digits too.
    AnswerDigits {
        digits: String,
        same: bool,
    },
    Forget(Fingerprint, Answer<()>),
    SetProfile(Fingerprint, ProfileId, Answer<()>),
    UseUsb(UsbDevice, bool, Answer<()>),
    /// Looks for a newer release right now.
    LookForUpdate(Answer<Option<Version>>),
    /// Asks the user whether Temoto may press keys.
    AllowKeys(Answer<()>),
    /// Asks the user whether Temoto may move the pointer too.
    AllowPointer(Answer<()>),
    SkipUpdate(Version, Answer<()>),
    LookDaily(bool, Answer<()>),
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Status {
    pub phones: Vec<PhoneStatus>,
    /// The phones to use over USB.
    pub usb: Vec<UsbDevice>,
    /// Serial numbers of those that Linux does not let us use.
    pub usb_blocked: Vec<String>,
    /// Whether a new phone can pair right now.
    pub pairing: bool,
    pub comparing: Option<Comparing>,
    /// Of the service, which the editor may lag behind.
    #[serde(default)]
    pub version: Option<Version>,
    #[serde(default)]
    pub updates: UpdateStatus,
    /// The deck could not be read, so this is a new one. Says where the other is kept.
    #[serde(default)]
    pub deck_lost: Option<String>,
    /// Why programs failed when they were last started.
    #[serde(default)]
    pub failures: BTreeMap<ComponentId, String>,
    /// Where the sound can go.
    #[serde(default)]
    pub outputs: Vec<Output>,
    /// The apps that play something.
    #[serde(default)]
    pub playing: Vec<String>,
    /// Whether components can press keys.
    #[serde(default)]
    pub keys: KeyAccess,
    /// Whether touchpads can move the pointer.
    #[serde(default)]
    pub pointer: KeyAccess,
    /// Whether the desktop tells which app is in front.
    #[serde(default)]
    pub knows_front: bool,
    /// Goes up whenever the icon of a website is new.
    #[serde(default)]
    pub website_icons: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum KeyAccess {
    /// The desktop has nothing for it.
    #[default]
    Missing,
    NotAllowed,
    /// The desktop asks the user right now.
    Asking,
    Allowed,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct UpdateStatus {
    /// Whether to look for a new release once a day.
    pub looks_daily: bool,
    /// A newer release that the user did not skip.
    pub found: Option<Version>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhoneStatus {
    pub fingerprint: String,
    pub name: String,
    pub profile: ProfileId,
    pub width: u16,
    pub height: u16,
    pub connected: Option<Way>,
    /// What the app of a connected phone can do, as it says.
    #[serde(default)]
    pub knows: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    Network,
    Usb,
}

/// A new phone shows these digits, if nobody is in between.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comparing {
    pub name: String,
    pub digits: String,
}
