//! The icon in the panel, on desktops that show `StatusNotifierItem`s.

mod item;
mod menu;

use std::time::Duration;

use futures_util::StreamExt as _;
use tokio::sync::{mpsc, watch};
use zbus::{Connection, fdo, proxy};

use super::launch;
use crate::service::request::{Request, Status};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
/// The panel sends the token for a click on a call of its own.
const TOKEN_ARRIVES: Duration = Duration::from_millis(30);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Clicked {
    Token(String),
    Open,
    Pair,
    Quit,
}

#[proxy(
    interface = "org.kde.StatusNotifierWatcher",
    default_service = "org.kde.StatusNotifierWatcher",
    default_path = "/StatusNotifierWatcher"
)]
trait Watcher {
    fn register_status_notifier_item(&self, service: &str) -> zbus::Result<()>;
}

/// Shows the icon until the service ends.
pub async fn show(
    bus: Connection,
    mut changes: watch::Receiver<Status>,
    requests: mpsc::Sender<Request>,
) -> zbus::Result<()> {
    let (clicked, mut clicks) = mpsc::unbounded_channel();
    let server = bus.object_server();
    server
        .at(item::PATH, item::Item::new(clicked.clone()))
        .await?;
    server.at(menu::PATH, menu::Menu::new(clicked)).await?;
    let names = fdo::DBusProxy::new(&bus).await?;
    let mut panels = names
        .receive_name_owner_changed_with_args(&[(0, WATCHER)])
        .await?;
    register(&bus).await;
    let mut token = None;
    loop {
        let connected = connected(&changes.borrow_and_update());
        update(&bus, connected).await?;
        tokio::select! {
            changed = changes.changed() => if changed.is_err() {
                return Ok(());
            },
            Some(click) = clicks.recv() => match click {
                Clicked::Token(given) => token = Some(given),
                Clicked::Quit => {
                    let _ = requests.send(Request::Quit).await;
                }
                click => {
                    tokio::time::sleep(TOKEN_ARRIVES).await;
                    while let Ok(Clicked::Token(given)) = clicks.try_recv() {
                        token = Some(given);
                    }
                    let options: &[&str] = if click == Clicked::Pair { &["--pair"] } else { &[] };
                    if let Err(error) = launch::open(options, token.take()) {
                        tracing::warn!(%error, "cannot open the window");
                    }
                }
            },
            Some(panel) = panels.next() => {
                if panel.args().is_ok_and(|panel| panel.new_owner().is_some()) {
                    register(&bus).await;
                }
            }
        }
    }
}

fn connected(status: &Status) -> Vec<String> {
    let phones = status.phones.iter();
    phones
        .filter(|phone| phone.connected.is_some())
        .map(|phone| phone.name.clone())
        .collect()
}

async fn update(bus: &Connection, connected: Vec<String>) -> zbus::Result<()> {
    let menu = bus
        .object_server()
        .interface::<_, menu::Menu>(menu::PATH)
        .await?;
    let revision = menu.get_mut().await.show(connected);
    if let Some(revision) = revision {
        menu::Menu::layout_updated(menu.signal_emitter(), revision, 0).await?;
    }
    Ok(())
}

/// Hands the icon to the panel, if there is one; a panel that starts later is noticed.
async fn register(bus: &Connection) {
    let Some(name) = bus.unique_name() else {
        return;
    };
    let registered = async {
        WatcherProxy::new(bus)
            .await?
            .register_status_notifier_item(name.as_str())
            .await
    };
    if let Err(error) = registered.await {
        tracing::debug!(%error, "no panel to show the icon in yet");
    }
}
