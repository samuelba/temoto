//! What the desktop and its phones tell each other, and how it is cut into frames.
//!
//! A phone only learns how to draw a component. What an app or command component runs stays on
//! the desktop, and a phone can do no more than say which component was touched, and how.
//!
//! `protocol/fixtures` holds one example of every message. The tests here and the ones of the
//! Android app both read and write them, so the two sides cannot drift apart.

mod frame;
mod hex;
mod message;

pub use frame::{BlobId, Codec, Frame, FrameError, MAX_BLOB, MAX_MESSAGE};
pub use hex::{BadHex, Hex};
pub use message::{
    ActionStatus, Area, ComponentState, Control, Countdown, Dial, Distance, Face, Fraction,
    FromDesktop, FromPhone, Gesture, Grid, Icon, Layout, MAX_COUNTDOWNS, MAX_WANTED, Message,
    Orientation, Page, Pair, Placed, PointerButton, Progress, Refusal, Secret, Side, State, View,
    VolumeControl,
};

/// Raised when an old phone app and a new desktop, or the reverse, would misunderstand each
/// other. Both ignore fields they do not know, so adding one is fine. Adding a kind of message,
/// gesture, control or state needs care, as either side up to 0.3.1 refuses the whole message: the
/// phone may only say it when the layout asked for it, and the desktop only to a phone whose hello
/// says that it knows it. A new value of a plain enum, such as [`View`], is still refused.
pub const VERSION: u16 = 2;
