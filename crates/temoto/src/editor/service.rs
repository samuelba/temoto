//! The editor's side of the running service.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt as _, Stream, StreamExt as _};
use iced::futures::channel::mpsc::Sender;
use temoto_deck::Deck;
use temoto_system::launch;
use tokio::time::sleep;
use zbus::Connection;

use crate::desktop::ipc::{Client, ClientError};
use crate::desktop::launch::program;
use crate::service::request::Status;

const LOOK_AGAIN: Duration = Duration::from_millis(500);

#[derive(Debug, Clone)]
pub enum Event {
    Connected(Arc<Connected>),
    Status(Status),
    /// It is not running, or does not talk to this editor, with the reason.
    Gone(String),
}

#[derive(Debug)]
pub struct Connected {
    pub client: Client,
    pub deck: Deck,
    pub status: Status,
}

/// Follows the service while it is polled, also through restarts. Starts it once if it does not
/// run yet; when the user quits it later, it stays stopped.
pub fn follow() -> impl Stream<Item = Event> {
    iced::stream::channel(16, async |mut events| {
        let bus = loop {
            match Connection::session().await {
                Ok(bus) => break bus,
                Err(error) => {
                    let reason = format!("Temoto needs a desktop session: {error}");
                    let _ = events.send(Event::Gone(reason)).await;
                    sleep(LOOK_AGAIN * 10).await;
                }
            }
        };
        let mut may_start = true;
        let mut told = None;
        loop {
            let talked = talk(&bus, &mut events, || {
                may_start = false;
                told = None;
            });
            let error = talked.await.err().unwrap_or(ClientError::NotRunning);
            if may_start && matches!(error, ClientError::NotRunning) {
                may_start = false;
                if let Err(error) = start().await {
                    tracing::warn!(error, "cannot start the service");
                }
                continue;
            }
            let reason = error.to_string();
            if told.as_ref() != Some(&reason) {
                let _ = events.send(Event::Gone(reason.clone())).await;
                told = Some(reason);
            }
            sleep(LOOK_AGAIN).await;
        }
    })
}

/// Returns when the service stopped.
async fn talk(
    bus: &Connection,
    events: &mut Sender<Event>,
    connected: impl FnOnce(),
) -> Result<(), ClientError> {
    let client = Client::new(bus).await?;
    let mut changes = client.changes().await?;
    let service = Connected {
        deck: client.deck().await?,
        status: client.status().await?,
        client: client.clone(),
    };
    connected();
    let _ = events.send(Event::Connected(Arc::new(service))).await;
    while changes.next().await.is_some() {
        let _ = events.send(Event::Status(client.status().await?)).await;
    }
    Ok(())
}

/// Starts the service so that it outlives the editor.
pub async fn start() -> Result<(), String> {
    let program = program().map_err(|error| error.to_string())?;
    launch::start("service", [program.into_os_string(), "serve".into()], None)
        .await
        .map_err(|error| error.to_string())
}
