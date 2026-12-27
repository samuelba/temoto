//! How Temoto and the desktop meet: the session bus, the tray, windows, start at login and USB
//! rules.

pub mod activation;
pub mod appearance;
pub mod autostart;
pub mod ipc;
pub mod launch;
pub mod portal;
pub mod tray;
pub mod usb_rule;
pub mod window;

pub const APP_ID: &str = "dev.samuelba.Temoto";
