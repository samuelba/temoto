//! Whether the user locked the screen.

use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt as _;
use tokio::sync::watch;
use tokio::time::{MissedTickBehavior, interval, sleep};
use zbus::{Connection, OwnedObjectPath, connection, proxy};

/// Nothing says when a [`marker`] comes or goes. Another session may also take over while the one
/// before still lingers.
const LOOKS_EVERY: Duration = Duration::from_secs(1);
const AGAIN: Duration = Duration::from_secs(5);

#[proxy(
    interface = "org.freedesktop.login1.User",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1/user/self"
)]
trait User {
    /// The graphical session, also for a program that runs outside of it.
    #[zbus(property(emits_changed_signal = "false"))]
    fn display(&self) -> zbus::Result<(String, OwnedObjectPath)>;
}

#[proxy(
    interface = "org.freedesktop.login1.Session",
    default_service = "org.freedesktop.login1"
)]
trait Session {
    #[zbus(property)]
    fn locked_hint(&self) -> zbus::Result<bool>;
}

/// Follows the screen lock until the receiver is dropped. Says that the screen is not locked as
/// long as nothing else is known.
pub fn follow() -> watch::Receiver<bool> {
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    start(None, folder.unwrap_or_default())
}

/// Follows it on another bus than the system's, and with another folder for running programs.
pub fn follow_at(address: String, folder: PathBuf) -> watch::Receiver<bool> {
    start(Some(address), folder)
}

fn start(address: Option<String>, folder: PathBuf) -> watch::Receiver<bool> {
    let (publish, locked) = watch::channel(false);
    tokio::spawn(async move {
        tokio::select! {
            () = publish.closed() => {}
            () = run(address.as_deref(), &folder, &publish) => {}
        }
    });
    locked
}

async fn run(address: Option<&str>, folder: &Path, publish: &watch::Sender<bool>) {
    let mut has_warned = false;
    loop {
        if let Err(error) = watch_session(address, folder, publish).await {
            if has_warned {
                tracing::debug!(%error, "still cannot tell whether the screen is locked");
            } else {
                tracing::warn!(%error, "cannot tell whether the screen is locked");
                has_warned = true;
            }
            sleep(AGAIN).await;
        }
    }
}

/// Until another session takes over.
async fn watch_session(
    address: Option<&str>,
    folder: &Path,
    publish: &watch::Sender<bool>,
) -> zbus::Result<()> {
    let bus = match address {
        Some(address) => connection::Builder::address(address).build().await?,
        None => Connection::system().await?,
    };
    let user = UserProxy::new(&bus).await?;
    let (id, path) = user.display().await?;
    let session = SessionProxy::builder(&bus).path(path).build().await?;
    let mut hints = session.receive_locked_hint_changed().await;
    let marker = marker(folder, &id);
    let mut looks = interval(LOOKS_EVERY);
    looks.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        let is_locked = session.locked_hint().await? || marker.exists();
        publish.send_if_modified(|before| std::mem::replace(before, is_locked) != is_locked);
        tokio::select! {
            _ = looks.tick() => {
                if user.display().await?.0 != id {
                    return Ok(());
                }
            }
            Some(_) = hints.next() => {}
        }
    }
}

/// COSMIC does not tell logind that it locked the screen, but its lock screen keeps this file
/// meanwhile, to lock again after a crash.
fn marker(folder: &Path, session: &str) -> PathBuf {
    folder.join(format!("cosmic-greeter-{session}.lock"))
}
