//! How the service and its user meet: the session bus, the tray, start at login and USB rules.

pub mod autostart;
pub mod ipc;
pub mod launch;
pub mod tray;
pub mod usb_rule;

pub const APP_ID: &str = "dev.samuelba.Temoto";
