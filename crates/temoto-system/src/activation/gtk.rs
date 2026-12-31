//! How GNOME is told that an app is launched, made from its protocol.

#![allow(
    clippy::all,
    clippy::pedantic,
    dead_code,
    non_camel_case_types,
    unsafe_code,
    unused,
    reason = "generated"
)]

pub mod client {
    use wayland_client;
    use wayland_client::protocol::*;

    pub mod __interfaces {
        use wayland_client::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocols/gtk-shell.xml");
    }
    use self::__interfaces::*;

    wayland_scanner::generate_client_code!("protocols/gtk-shell.xml");
}
