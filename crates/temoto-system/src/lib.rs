//! What Temoto controls and measures on a Linux desktop. Everything here works without a phone,
//! and nothing here knows about one.

pub mod activation;
pub mod apps;
pub mod art;
pub mod audio;
pub mod battery;
pub mod favicon;
pub mod focused;
pub mod icons;
pub mod keys;
pub mod launch;
pub mod media;
pub mod metrics;
pub mod notify;
mod picture;
pub mod portal;
pub mod screen_lock;

pub use picture::{MAX_FILE, read_file};
