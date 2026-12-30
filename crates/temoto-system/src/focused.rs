//! Which app is in front, on desktops that tell: COSMIC, and those built with wlroots.

mod cosmic;
mod windows;

use std::io;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use tokio::io::Interest;
use tokio::sync::watch;
use tokio::time::sleep;
use wayland_client::backend::WaylandError;
use wayland_client::globals::{BindError, GlobalError, registry_queue_init};
use wayland_client::{ConnectError, Connection, DispatchError, EventQueue};

use crate::apps;
use windows::{Front, Windows};

const AGAIN: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Focused {
    /// The desktop does not tell.
    #[default]
    Unknown,
    /// None of the windows.
    Nothing,
    App {
        /// That of its desktop file, or what the window says when there is none.
        id: String,
        title: String,
    },
}

#[derive(Debug, thiserror::Error)]
enum FocusError {
    #[error("no Wayland: {0}")]
    Connect(#[from] ConnectError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Globals(#[from] GlobalError),
    #[error("the desktop does not tell which app is in front")]
    Missing(#[from] BindError),
    #[error(transparent)]
    Dispatch(#[from] DispatchError),
    #[error(transparent)]
    Lost(#[from] WaylandError),
    #[error("could not wait: {0}")]
    Wait(#[from] tokio::task::JoinError),
}

/// Follows it until the receiver is dropped.
pub fn follow() -> watch::Receiver<Focused> {
    start(None)
}

/// Follows it on another display than the one of the session.
pub fn follow_at(socket: PathBuf) -> watch::Receiver<Focused> {
    start(Some(socket))
}

fn start(socket: Option<PathBuf>) -> watch::Receiver<Focused> {
    let (publish, focused) = watch::channel(Focused::Unknown);
    tokio::spawn(async move {
        tokio::select! {
            () = publish.closed() => {}
            () = run(socket, &publish) => {}
        }
    });
    focused
}

async fn run(socket: Option<PathBuf>, publish: &watch::Sender<Focused>) {
    loop {
        let Err(error) = watch_windows(socket.clone(), publish).await;
        publish.send_replace(Focused::Unknown);
        match error {
            FocusError::Connect(_) | FocusError::Missing(_) => {
                tracing::info!(%error, "pages cannot follow the app in front");
                return;
            }
            error => tracing::warn!(%error, "looking for the app in front again"),
        }
        sleep(AGAIN).await;
    }
}

/// Only ends with an error.
async fn watch_windows(
    socket: Option<PathBuf>,
    publish: &watch::Sender<Focused>,
) -> Result<std::convert::Infallible, FocusError> {
    let connecting = tokio::task::spawn_blocking(move || connect(socket));
    let (connection, mut queue, mut windows) = connecting.await??;
    let socket = connection.backend().poll_fd().try_clone_to_owned()?;
    let socket = UnixStream::from(socket);
    socket.set_nonblocking(true)?;
    let socket = tokio::net::UnixStream::from_std(socket)?;
    let mut shown = None;
    let mut known: Option<(String, String)> = None;
    loop {
        queue.dispatch_pending(&mut windows)?;
        let front = windows.front();
        if shown.as_ref() != Some(&front) {
            publish.send_replace(match front.clone() {
                Some(Front { app, title }) => {
                    // Titles change far more often than apps.
                    let id = match known.take().filter(|(name, _)| *name == app) {
                        Some((_, id)) => id,
                        None => app_of(app.clone()).await?,
                    };
                    known = Some((app, id.clone()));
                    Focused::App { id, title }
                }
                None => Focused::Nothing,
            });
            shown = Some(front);
        }
        queue.flush()?;
        socket.readable().await?;
        let Some(reading) = queue.prepare_read() else {
            continue;
        };
        let read = socket.try_io(Interest::READABLE, || match reading.read() {
            // How the library of the system says that there was nothing to read.
            Ok(0) => Err(io::ErrorKind::WouldBlock.into()),
            Err(WaylandError::Io(error)) => Err(error),
            other => Ok(other),
        });
        match read {
            Ok(read) => drop(read?),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
            Err(error) => return Err(error.into()),
        }
    }
}

type Connected = (Connection, EventQueue<Windows>, Windows);

fn connect(socket: Option<PathBuf>) -> Result<Connected, FocusError> {
    let connection = match socket {
        Some(socket) => Connection::from_socket(UnixStream::connect(socket)?)?,
        None => Connection::connect_to_env()?,
    };
    let (globals, queue) = registry_queue_init::<Windows>(&connection)?;
    let windows = Windows::bind(&globals, &queue.handle())?;
    Ok((connection, queue, windows))
}

/// Windows do not always use the name of their desktop file.
async fn app_of(window: String) -> Result<String, FocusError> {
    let find = move || apps::of_window(&window).unwrap_or(window);
    Ok(tokio::task::spawn_blocking(find).await?)
}
