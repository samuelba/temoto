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
    ActionStatus, Area, ComponentState, Control, Countdown, Face, Fraction, FromDesktop, FromPhone,
    Gesture, Icon, Layout, MAX_COUNTDOWNS, MAX_WANTED, Message, Orientation, Page, Placed, Refusal,
    Secret, State, View, VolumeControl,
};

/// Raised when an old phone app and a new desktop, or the reverse, would misunderstand each
/// other. Both ignore fields they do not know, so adding one is fine. Adding a kind of message,
/// gesture, control or state is not: a side that does not know it refuses the whole message.
pub const VERSION: u16 = 2;
