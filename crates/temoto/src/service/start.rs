//! Starts the service with everything of the real desktop.

use anyhow::Context as _;
use temoto_link::hub::{Config, Hub};
use temoto_link::network::DEFAULT_PORT;
use temoto_system::audio::Audio;
use temoto_system::media::Media;
use temoto_system::{favicon, focused, screen_lock};
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{mpsc, watch};
use zbus::Connection;

use super::countdowns;
use super::keyboard::Keyboard;
use super::request::Status;
use super::running::{Parts, run};
use super::updates::Updates;
use super::websites::Websites;
use crate::desktop::{ipc, tray};
use crate::starter;
use crate::storage::{Storage, StoredDeck};

pub async fn serve() -> anyhow::Result<()> {
    let bus = Connection::session()
        .await
        .context("Temoto needs a desktop session")?;
    let (requests, asked) = mpsc::channel(32);
    if !ipc::serve(&bus, requests.clone()).await? {
        tracing::info!("Temoto runs already");
        return Ok(());
    }
    let storage = Storage::of_user()?;
    let (deck, deck_lost) = match storage.deck()? {
        StoredDeck::Read(deck) => (deck, None),
        StoredDeck::Missing => (starter::deck()?, None),
        StoredDeck::Unreadable(kept) => (starter::deck()?, Some(kept.display().to_string())),
    };
    let devices = storage.devices()?;
    let (hub, events) = Hub::start(Config {
        identity: storage.identity()?,
        name: computer(),
        app: env!("CARGO_PKG_VERSION").to_owned(),
        port: DEFAULT_PORT,
        announce: true,
        paired: devices.paired(),
        usb: devices.serials(),
    })
    .await?;
    tracing::info!(port = hub.port(), "ready for phones");
    let (changes, changed) = watch::channel(Status::default());
    let (alerting, keys) = (bus.clone(), bus.clone());
    tokio::spawn({
        let shown = tray::show(bus.clone(), changed.clone(), requests);
        async move {
            if let Err(error) = shown.await {
                tracing::warn!(%error, "no icon in the panel");
            }
        }
    });
    tokio::spawn(async move {
        if let Err(error) = ipc::announce(bus, changed).await {
            tracing::warn!(%error, "the editor will not notice changes");
        }
    });
    let (alerts, alerted) = mpsc::channel(countdowns::WAITING);
    tokio::spawn(countdowns::tell(alerting, alerted));
    let (mut terminated, mut interrupted) = (
        signal(SignalKind::terminate())?,
        signal(SignalKind::interrupt())?,
    );
    let updates = Updates::start(storage.clone(), alerts.clone(), temoto_update::look);
    let locked = screen_lock::follow();
    let keyboard = Keyboard::start(async move { Ok(keys) }, storage.clone(), locked.clone());
    let websites = Websites::start(storage.website_icons(), favicon::load);
    let parts = Parts {
        storage,
        deck,
        deck_lost,
        devices,
        hub,
        events,
        audio: Audio::start(),
        media: Media::start(),
        locked,
        focused: focused::follow(),
        requests: asked,
        changes,
        alerts,
        updates,
        websites,
        keyboard,
    };
    run(parts, async move {
        tokio::select! {
            _ = terminated.recv() => {}
            _ = interrupted.recv() => {}
        }
    })
    .await;
    Ok(())
}

/// What phones call this computer.
fn computer() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .ok()
        .and_then(|name| Some(name.trim().split('.').next()?.to_owned()))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "Linux".to_owned())
}
