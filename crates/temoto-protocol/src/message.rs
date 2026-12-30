//! The messages, as JSON objects told apart by their `type`.

use std::collections::BTreeSet;
use std::fmt;

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize};

use crate::frame::{BlobId, Frame};
use crate::hex::Hex;

/// The most pictures a phone may ask for at once; it asks for the rest when these arrived.
pub const MAX_WANTED: usize = 256;

/// The most countdowns a phone may name at once.
pub const MAX_COUNTDOWNS: usize = 1024;

/// A number from 0 to 1. Anything beyond is cut off, and what is not a number becomes 0: JSON
/// has no way to write it, and the other side would refuse the whole message.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
#[serde(from = "f32", into = "f32")]
pub struct Fraction(f32);

impl Fraction {
    pub const fn get(self) -> f32 {
        self.0
    }
}

impl From<f32> for Fraction {
    fn from(value: f32) -> Self {
        Self(if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.0
        })
    }
}

impl From<Fraction> for f32 {
    fn from(fraction: Fraction) -> Self {
        fraction.0
    }
}

/// How far something moved, in density-independent pixels. Cut to what fits on a screen, as with
/// [`Fraction`].
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default, Serialize, Deserialize)]
#[serde(from = "f32", into = "f32")]
pub struct Distance(f32);

impl Distance {
    const FARTHEST: f32 = 4096.0;

    pub const fn get(self) -> f32 {
        self.0
    }
}

impl From<f32> for Distance {
    fn from(value: f32) -> Self {
        Self(if value.is_nan() {
            0.0
        } else {
            value.clamp(-Self::FARTHEST, Self::FARTHEST)
        })
    }
}

impl From<Distance> for f32 {
    fn from(distance: Distance) -> Self {
        distance.0
    }
}

/// Proves that a phone read the QR code on the desktop's screen.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub Hex<16>);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// What a phone says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromPhone {
    /// The first message on every connection.
    Hello {
        version: u16,
        app: String,
        /// What to call the phone, such as "Pixel 6".
        device: String,
        /// The screen in density-independent pixels, for the editor's preview.
        width: u16,
        height: u16,
        /// What the app can do beyond the first version of the protocol, by name. Older apps say
        /// nothing.
        #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
        knows: BTreeSet<String>,
    },
    /// Pairs with what the QR code said. Answers [`FromDesktop::PairFirst`].
    PairWithSecret {
        secret: Secret,
    },
    /// Pairs by comparing digits. Answers [`FromDesktop::PairFirst`] with the hash of a nonce, so
    /// that neither side can pick its nonce after seeing the other's.
    PairWithCode {
        commitment: Hex<32>,
    },
    /// The nonce committed to. Both sides now know the digits.
    PairReveal {
        nonce: Hex<32>,
    },
    /// Which page is on screen; the desktop only measures what is visible.
    PageShown {
        page: u32,
    },
    Touched {
        component: u32,
        gesture: Gesture,
    },
    /// Pictures the phone does not have yet.
    WantBlobs {
        #[serde(deserialize_with = "wanted")]
        ids: BTreeSet<BlobId>,
    },
    /// Every countdown that runs on the phone, or has ended and was not touched since. Said when
    /// that changes and after every layout, so that the computer can tell when one ends even
    /// while the phone is away.
    Countdowns {
        #[serde(deserialize_with = "countdowns")]
        running: Vec<Countdown>,
    },
    /// Said every few seconds, unasked. A side that hears nothing for a while, not even part of a
    /// message, takes the connection for broken.
    Alive,
    /// Something only a newer app says.
    #[serde(other, skip_serializing)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Countdown {
    pub component: u32,
    /// In milliseconds; 0 once it has ended. The two clocks may differ, so no time is named.
    pub left: u64,
    /// How long it runs in all, as the phone may give it another time than the desktop did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Gesture {
    Tap,
    /// A slider was dragged here.
    Set {
        value: Fraction,
    },
    /// The buttons of a media component. It also takes [`Gesture::Set`], to go to a share of the
    /// track's length.
    Previous,
    PlayPause,
    Next,
    /// A long press. Only for buttons that take it.
    Hold,
    /// A finger moved on a touchpad. This and what follows is only for touchpads.
    Move {
        x: Distance,
        y: Distance,
    },
    /// Two fingers moved together.
    Scroll {
        x: Distance,
        y: Distance,
    },
    /// Two fingers moved apart, or together if this is below 0.
    Zoom {
        steps: i32,
    },
    Click {
        button: PointerButton,
    },
    /// Holds a button down until [`Gesture::Release`].
    Press {
        button: PointerButton,
    },
    Release,
    /// Three fingers moved to this side.
    Swipe {
        to: Side,
    },
    /// Something only a newer app does.
    #[serde(other, skip_serializing)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointerButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    Up,
    Down,
}

/// What the desktop says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromDesktop {
    /// Answers the hello of a paired phone, and ends pairing for a new one.
    Welcome {
        version: u16,
        app: String,
        desktop: String,
    },
    /// Answers the hello of a phone this desktop does not know, while it is open for pairing.
    PairFirst,
    PairNonce {
        nonce: Hex<32>,
    },
    /// The last message before the desktop closes the connection.
    Refused {
        reason: Refusal,
    },
    /// Everything to draw. Replaces the layout before.
    Layout(Layout),
    /// What changed since the last one.
    States {
        states: Vec<ComponentState>,
        /// Whether the computer's screen is locked, if that is new. Until then, nothing that needs
        /// an unlocked computer works: buttons and the microphone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        locked: Option<bool>,
        /// A page to turn to, once. The phone answers with [`FromPhone::PageShown`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<u32>,
    },
    /// As [`FromPhone::Alive`].
    Alive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// The app and the desktop speak different versions; one needs an update.
    Version,
    /// The desktop does not know this phone and is not open for pairing.
    NotPaired,
    /// The QR code is too old or was used already.
    Expired,
    /// The user said on the desktop that the digits differ.
    Declined,
    /// Another phone is pairing right now.
    Busy,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub columns: u8,
    pub rows: u8,
    pub orientation: Orientation,
    pub light: bool,
    /// `#rrggbb`.
    pub accent: String,
    pub pages: Vec<Page>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Page {
    /// Stays the same when pages are reordered.
    pub id: u32,
    pub name: String,
    /// That of the layout unless set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<Grid>,
    pub components: Vec<Placed>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grid {
    pub columns: u8,
    pub rows: u8,
}

/// A component where it goes on its page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Placed {
    pub id: u32,
    pub area: Area,
    pub control: Control,
    pub face: Face,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub column: u8,
    pub row: u8,
    pub width: u8,
    pub height: u8,
}

/// How a component looks.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Face {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foreground: Option<String>,
    /// In place of the accent, while the component is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_background: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_foreground: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Icon {
    pub blob: BlobId,
    /// Whether the picture is a shape to fill with the foreground color.
    pub tint: bool,
}

/// What kind of component to draw, and which gestures it takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Control {
    Volume {
        control: VolumeControl,
    },
    Microphone,
    Media,
    Clock {
        seconds: bool,
        date: bool,
        /// Shows hands in place of digits.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dial: Option<Dial>,
    },
    Countdown {
        seconds: u32,
    },
    Stopwatch {
        millis: bool,
    },
    /// Turns to another page, which the phone does itself. Nothing if there is no such page.
    Page {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<u32>,
    },
    /// Starts an app or a command.
    Button {
        confirm: bool,
        /// Whether a long press does something else.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hold: bool,
    },
    Gauge {
        view: View,
    },
    /// The phone's own battery, which it reads itself.
    PhoneBattery {
        view: View,
    },
    /// Moves the pointer of the computer.
    Touchpad {
        /// Whether to show a left and a right button.
        buttons: bool,
        /// Whether to show arrows that turn the page, as the touchpad takes the swipes.
        pages: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeControl {
    Slider,
    Up,
    Down,
    Mute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dial {
    Plain,
    /// As in the stations of the Swiss railways.
    Station,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum View {
    Value,
    Bar,
    Graph,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ComponentState {
    pub component: u32,
    pub state: State,
}

/// What a component shows right now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum State {
    /// Volume and microphone. A level amplified beyond 100 % shows as full.
    Audio { level: Fraction, muted: bool },
    Media {
        playing: bool,
        title: String,
        artist: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cover: Option<BlobId>,
        can_previous: bool,
        can_next: bool,
        /// Left out for streams, and for players that do not tell.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        progress: Option<Progress>,
    },
    Gauge {
        fill: Fraction,
        /// Such as "42 %" or "61 °C".
        text: String,
        /// For a gauge that shows two things at once.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        second: Option<Fraction>,
        /// What a full gauge is, if that changes with the recent peak. Always in the same unit, so
        /// that a graph can show earlier points on the same scale.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        full: Option<f32>,
        /// What `text` consists of if it tells two values, to show them in two colors.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pair: Option<Pair>,
        /// `#rrggbb`, in place of the face's while the gauge measures this much.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        background: Option<String>,
    },
    Action {
        status: ActionStatus,
        /// Whether what it switches is on, if the computer looks at that.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on: Option<bool>,
        /// What the computer has to say about it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<String>,
    },
    /// There is nothing to show or control, such as no player or no such sensor.
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub first: String,
    pub second: String,
    /// Of both.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
}

/// How far a track has got. The phone counts on by itself.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// In milliseconds, as the length.
    pub position: u32,
    pub length: u32,
    /// 1 is normal, and 0 while it does not play.
    pub speed: f32,
    pub can_seek: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionStatus {
    Idle,
    Running,
    Done,
    Failed,
}

/// Either side's messages.
pub trait Message: Serialize + DeserializeOwned {
    fn to_frame(&self) -> Result<Frame, serde_json::Error> {
        serde_json::to_vec(self).map(|bytes| Frame::Message(bytes.into()))
    }

    fn from_json(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes)
    }
}

impl Message for FromPhone {}
impl Message for FromDesktop {}

fn wanted<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BTreeSet<BlobId>, D::Error> {
    let ids = Vec::<BlobId>::deserialize(deserializer)?;
    if ids.len() > MAX_WANTED {
        return Err(D::Error::custom("too many pictures wanted at once"));
    }
    Ok(ids.into_iter().collect())
}

fn countdowns<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Countdown>, D::Error> {
    let running = Vec::<Countdown>::deserialize(deserializer)?;
    if running.len() > MAX_COUNTDOWNS {
        return Err(D::Error::custom("too many countdowns at once"));
    }
    Ok(running)
}
