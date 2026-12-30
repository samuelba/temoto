//! Pressing keys for components, once the user allowed it on the computer.

use temoto_deck::Shortcut;
use temoto_system::keys::{self, End, Session};
use temoto_system::portal;
use tokio::sync::{mpsc, oneshot, watch};
use zbus::Connection;

use super::request::{Answer, KeyAccess};
use crate::desktop::APP_ID;
use crate::storage::Storage;

const NOT_ALLOWED: &str = "Temoto may not press keys yet, allow it in its window";
const MISSING: &str = "this desktop does not let programs press keys";
const QUITTING: &str = "Temoto is quitting";

/// What to press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Strokes {
    Shortcut(Shortcut),
    Text { text: String, enter: bool },
}

#[derive(Debug)]
enum Ask {
    Allow(Answer<()>),
    Press(Strokes, Answer<()>),
}

/// The part of the service that presses keys, one after the other.
#[derive(Debug, Clone)]
pub struct Keyboard {
    asks: mpsc::UnboundedSender<Ask>,
    access: watch::Receiver<KeyAccess>,
}

struct Worker {
    bus: Connection,
    storage: Storage,
    access: watch::Sender<KeyAccess>,
    session: Option<Session>,
    /// Opens the next session without asking the user.
    token: Option<String>,
}

impl Keyboard {
    pub fn start<B>(bus: B, storage: Storage) -> Self
    where
        B: Future<Output = zbus::Result<Connection>> + Send + 'static,
    {
        let (asks, asked) = mpsc::unbounded_channel();
        let (access, told) = watch::channel(KeyAccess::Missing);
        tokio::spawn(async move {
            match bus.await {
                Ok(bus) => {
                    let token = storage.key_token();
                    let worker = Worker {
                        bus,
                        storage,
                        access,
                        session: None,
                        token,
                    };
                    worker.run(asked).await;
                }
                Err(error) => tracing::warn!(%error, "no keys without a session bus"),
            }
        });
        Self { asks, access: told }
    }

    pub fn access(&self) -> watch::Receiver<KeyAccess> {
        self.access.clone()
    }

    /// Asks the user, whose answer can take a while.
    pub fn allow(&self, answer: Answer<()>) {
        match *self.access.borrow() {
            KeyAccess::Asking => {
                let _ = answer.send(Err("the desktop asks you already".to_owned()));
            }
            // If the worker is gone, so is the answer, which whoever asked notices.
            _ => drop(self.asks.send(Ask::Allow(answer))),
        }
    }

    /// Never asks the user, as nobody may be at the computer.
    pub async fn press(&self, strokes: Strokes) -> Result<(), String> {
        match *self.access.borrow() {
            KeyAccess::Allowed => {}
            KeyAccess::Missing => return Err(MISSING.to_owned()),
            KeyAccess::NotAllowed | KeyAccess::Asking => return Err(NOT_ALLOWED.to_owned()),
        }
        let (answer, answered) = oneshot::channel();
        self.asks
            .send(Ask::Press(strokes, answer))
            .map_err(|_| QUITTING)?;
        answered.await.map_err(|_| QUITTING)?
    }
}

impl Worker {
    async fn run(mut self, mut asked: mpsc::UnboundedReceiver<Ask>) {
        self.look().await;
        if self.token.is_some()
            && let Err(error) = self.open().await
        {
            tracing::warn!(error, "no keys for now");
        }
        loop {
            tokio::select! {
                ask = asked.recv() => match ask {
                    // Whoever asked may have given up waiting.
                    Some(Ask::Allow(answer)) => drop(answer.send(self.allow().await)),
                    Some(Ask::Press(strokes, answer)) => {
                        drop(answer.send(self.press(&strokes).await));
                    }
                    None => return,
                },
                end = ended(&mut self.session) => {
                    tracing::info!(?end, "the desktop ended the session for keys");
                    self.session = None;
                    self.settle(end == End::Gone);
                }
            }
        }
    }

    /// The token is only good for the app that got it.
    async fn introduce(&self) {
        if let Err(error) = portal::register(&self.bus, APP_ID).await {
            tracing::debug!(%error, "the portal knows Temoto already, or has to guess");
        }
    }

    /// Finds out whether the desktop has what it takes.
    async fn look(&mut self) {
        self.introduce().await;
        match keys::is_available(&self.bus).await {
            Ok(true) => self.settle(true),
            Ok(false) => {}
            Err(error) => tracing::info!(%error, "no portal to press keys"),
        }
    }

    /// With a session, or with a token that opens one when it `may`, keys can be pressed.
    fn settle(&self, may: bool) {
        let is_allowed = self.session.is_some() || (may && self.token.is_some());
        self.access.send_replace(if is_allowed {
            KeyAccess::Allowed
        } else {
            KeyAccess::NotAllowed
        });
    }

    async fn allow(&mut self) -> Result<(), String> {
        if *self.access.borrow() == KeyAccess::Missing {
            self.look().await;
        }
        if *self.access.borrow() == KeyAccess::Missing {
            return Err(MISSING.to_owned());
        }
        self.open().await
    }

    /// Asks the user unless the token is good. That they say no is not an error.
    async fn open(&mut self) -> Result<(), String> {
        if self.session.is_some() {
            return Ok(());
        }
        self.access.send_replace(KeyAccess::Asking);
        // Again, as the portal may have been restarted since.
        self.introduce().await;
        let opened = Session::open(&self.bus, self.token.as_deref()).await;
        let result = match opened {
            Ok(Some((session, token))) => {
                self.session = Some(session);
                self.keep(token);
                Ok(())
            }
            Ok(None) => {
                self.keep(None);
                Ok(())
            }
            Err(error) => Err(format!(
                "the desktop does not let Temoto press keys: {error}"
            )),
        };
        self.settle(true);
        result
    }

    /// A token works once, so each session brings the one for the next.
    fn keep(&mut self, token: Option<String>) {
        if let Err(error) = self.storage.save_key_token(token.as_deref()) {
            tracing::warn!(%error, "the desktop will ask about keys again");
        }
        self.token = token;
    }

    async fn press(&mut self, strokes: &Strokes) -> Result<(), String> {
        if *self.access.borrow() != KeyAccess::Allowed {
            return Err(NOT_ALLOWED.to_owned());
        }
        // The portal may have been restarted since.
        self.open().await?;
        let Some(session) = &self.session else {
            return Err(NOT_ALLOWED.to_owned());
        };
        let pressed = match strokes {
            Strokes::Shortcut(shortcut) => session.press(&shortcut.codes()).await,
            Strokes::Text { text, enter: false } => session.type_text(text).await,
            Strokes::Text { text, enter: true } => session.type_text(&format!("{text}\n")).await,
        };
        let Err(error) = pressed else {
            return Ok(());
        };
        if let Some(session) = self.session.take() {
            session.close().await;
        }
        self.settle(true);
        Err(format!("the desktop did not take the keys: {error}"))
    }
}

async fn ended(session: &mut Option<Session>) -> End {
    match session {
        Some(session) => session.ended().await,
        None => std::future::pending().await,
    }
}
