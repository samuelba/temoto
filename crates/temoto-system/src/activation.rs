//! Tokens that let the apps Temoto starts come to the front.
//!
//! An app that is open already needs one from whoever starts it again, and it only works for a few
//! seconds. Temoto may have inherited the one it was started with itself, which must not be passed
//! on: apps would use it instead of asking for their own, and stay behind other windows.

use std::io;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use freedesktop_desktop_entry::current_desktop;
use tokio::process::Command;
use tokio::time::timeout;
use wayland_client::globals::{BindError, GlobalError, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::{
    ConnectError, Connection, Dispatch, DispatchError, Proxy, QueueHandle, delegate_noop,
};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_token_v1::{
    self, XdgActivationTokenV1,
};
use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

/// The second is for X11, and for older apps on Wayland.
const VARIABLES: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];
/// Starting an app without a token is better than waiting longer.
const WITHIN: Duration = Duration::from_millis(500);

#[derive(Debug, thiserror::Error)]
pub enum ActivationError {
    #[error("no Wayland: {0}")]
    Connect(#[from] ConnectError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Globals(#[from] GlobalError),
    #[error("the desktop has no tokens")]
    Missing(#[from] BindError),
    #[error(transparent)]
    Dispatch(#[from] DispatchError),
    #[error("the desktop gave no token")]
    Refused,
    #[error("the desktop did not answer in time")]
    TooSlow,
    #[error("could not wait: {0}")]
    Wait(#[from] tokio::task::JoinError),
}

/// A token for the next app. Only COSMIC is asked, as others want to see a click for it.
pub(crate) async fn token() -> Option<String> {
    let is_cosmic = current_desktop()?.iter().any(|name| name == "cosmic");
    if !is_cosmic {
        return None;
    }
    ask(None)
        .await
        .inspect_err(|error| tracing::warn!(%error, "an open app may stay behind other windows"))
        .ok()
}

/// Asks another display than the one of the session.
pub async fn token_at(socket: PathBuf) -> Result<String, ActivationError> {
    ask(Some(socket)).await
}

async fn ask(socket: Option<PathBuf>) -> Result<String, ActivationError> {
    let asking = tokio::task::spawn_blocking(move || request(socket));
    timeout(WITHIN, asking)
        .await
        .map_err(|_| ActivationError::TooSlow)??
}

fn request(socket: Option<PathBuf>) -> Result<String, ActivationError> {
    let connection = match socket {
        Some(socket) => Connection::from_socket(UnixStream::connect(socket)?)?,
        None => Connection::connect_to_env()?,
    };
    let (globals, mut queue) = registry_queue_init::<Given>(&connection)?;
    let activation: XdgActivationV1 = globals.bind(&queue.handle(), 1..=1, ())?;
    activation
        .get_activation_token(&queue.handle(), ())
        .commit();
    let mut given = Given::default();
    queue.roundtrip(&mut given)?;
    given.token.ok_or(ActivationError::Refused)
}

/// Gives the program this token, or none at all.
pub(crate) fn pass_on(command: &mut Command, token: Option<&str>) {
    for variable in VARIABLES {
        match token {
            Some(token) => command.env(variable, token),
            None => command.env_remove(variable),
        };
    }
}

#[derive(Debug, Default)]
struct Given {
    token: Option<String>,
}

impl Dispatch<WlRegistry, GlobalListContents> for Given {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<XdgActivationTokenV1, ()> for Given {
    fn event(
        given: &mut Self,
        _: &XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token } = event {
            given.token = Some(token).filter(|token| !token.is_empty());
        }
    }
}

delegate_noop!(Given: ignore XdgActivationV1);

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;

    use super::*;

    #[test]
    fn an_inherited_token_is_never_passed_on() {
        for token in [None, Some("fresh")] {
            let mut command = Command::new("true");
            pass_on(&mut command, token);
            let set: Vec<_> = command.as_std().get_envs().collect();
            let wanted = token.map(OsStr::new);
            for variable in VARIABLES {
                assert!(set.contains(&(OsStr::new(variable), wanted)), "{set:?}");
            }
        }
    }
}
