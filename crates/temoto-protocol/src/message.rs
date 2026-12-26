//! The messages, as JSON objects told apart by their `type`.

use std::collections::BTreeSet;

use serde::de::{DeserializeOwned, Error as _};
use serde::{Deserialize, Deserializer, Serialize};

use crate::frame::{BlobId, Frame};

/// The most pictures a phone may ask for at once; it asks for the rest when these arrived.
pub const MAX_WANTED: usize = 256;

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
    Pong {
        id: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Gesture {
    Tap,
    /// A slider was dragged here.
    Set {
        value: Fraction,
    },
    /// The buttons of a media component.
    Previous,
    PlayPause,
    Next,
}

/// What the desktop says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FromDesktop {
    /// Answers the phone's hello.
    Welcome {
        version: u16,
        app: String,
        desktop: String,
    },
    /// Everything to draw. Replaces the layout before.
    Layout(Layout),
    /// What changed since the last one.
    States { states: Vec<ComponentState> },
    /// The phone must answer with a pong, or the connection counts as broken.
    Ping { id: u32 },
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
    pub components: Vec<Placed>,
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
    },
    Countdown {
        seconds: u32,
    },
    Stopwatch,
    /// Starts an app or a command.
    Button {
        confirm: bool,
    },
    Gauge {
        view: View,
    },
    /// The phone's own battery, which it reads itself.
    PhoneBattery {
        view: View,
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
    Audio {
        level: Fraction,
        muted: bool,
    },
    Media {
        playing: bool,
        title: String,
        artist: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cover: Option<BlobId>,
        can_previous: bool,
        can_next: bool,
    },
    Gauge {
        fill: Fraction,
        /// Such as "42 %" or "61 °C".
        text: String,
    },
    Action {
        status: ActionStatus,
    },
    /// There is nothing to show or control, such as no player or no such sensor.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionStatus {
    Idle,
    Running,
    Done,
    Failed,
}

macro_rules! message {
    ($type:ty) => {
        impl $type {
            pub fn to_frame(&self) -> Result<Frame, serde_json::Error> {
                serde_json::to_vec(self).map(|bytes| Frame::Message(bytes.into()))
            }

            pub fn from_json(bytes: &[u8]) -> Result<Self, serde_json::Error> {
                parse(bytes)
            }
        }
    };
}

message!(FromPhone);
message!(FromDesktop);

fn wanted<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BTreeSet<BlobId>, D::Error> {
    let ids = Vec::<BlobId>::deserialize(deserializer)?;
    if ids.len() > MAX_WANTED {
        return Err(D::Error::custom("too many pictures wanted at once"));
    }
    Ok(ids.into_iter().collect())
}

fn parse<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, serde_json::Error> {
    serde_json::from_slice(bytes)
}
