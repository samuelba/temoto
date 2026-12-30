//! Pressing keys and moving the pointer for components, once the user allowed it on the computer.

use std::time::Duration;

use temoto_deck::Shortcut;
use temoto_system::keys::{self, Button, Devices, End, Session};
use temoto_system::portal;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, sleep_until, timeout};
use zbus::Connection;

use super::glide::Glide;
use super::pointing::{Pointing, workspace_keys};
use super::request::{Answer, KeyAccess};
use super::steps::LOCKED;
use crate::desktop::APP_ID;
use crate::storage::{KeyToken, Storage};

const NOT_ALLOWED: &str = "Temoto may not do that yet, allow it in its window";
const MISSING: &str = "this desktop does not let programs press keys";
const NO_POINTER: &str = "this desktop does not let programs move the pointer";
const QUITTING: &str = "Temoto is quitting";

/// How long it takes at most to hear that the session ended once it takes nothing any more.
const HEARD_WITHIN: Duration = Duration::from_millis(100);

/// What to press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Strokes {
    Shortcut(Shortcut),
    Text { text: String, enter: bool },
}

/// What the user allowed so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Access {
    pub keys: KeyAccess,
    pub pointer: KeyAccess,
}

#[derive(Debug)]
enum Ask {
    Allow(Devices, Answer<()>),
    Press(Strokes, Answer<()>),
    Point(Pointing),
}

/// The part of the service that presses keys and moves the pointer, one after the other.
#[derive(Debug, Clone)]
pub struct Keyboard {
    asks: mpsc::UnboundedSender<Ask>,
    access: watch::Receiver<Access>,
}

struct Worker {
    bus: Connection,
    storage: Storage,
    access: watch::Sender<Access>,
    /// The most that the desktop lets programs do.
    offered: Option<Devices>,
    session: Option<Session>,
    /// What the session is for.
    devices: Devices,
    /// Opens the next session without asking the user.
    token: Option<KeyToken>,
    held: Option<Button>,
    glide: Glide,
    /// Whether the screen is locked. What waits by then is not done.
    locked: watch::Receiver<bool>,
}

impl Keyboard {
    pub fn start<B>(bus: B, storage: Storage, locked: watch::Receiver<bool>) -> Self
    where
        B: Future<Output = zbus::Result<Connection>> + Send + 'static,
    {
        let (asks, asked) = mpsc::unbounded_channel();
        let (access, told) = watch::channel(Access::default());
        tokio::spawn(async move {
            match bus.await {
                Ok(bus) => {
                    let token = storage.key_token();
                    let worker = Worker {
                        bus,
                        storage,
                        access,
                        offered: None,
                        session: None,
                        devices: Devices::default(),
                        token,
                        held: None,
                        glide: Glide::new(),
                        locked,
                    };
                    worker.run(asked).await;
                }
                Err(error) => tracing::warn!(%error, "no keys without a session bus"),
            }
        });
        Self { asks, access: told }
    }

    pub fn access(&self) -> watch::Receiver<Access> {
        self.access.clone()
    }

    /// Asks the user, whose answer can take a while.
    pub fn allow(&self, devices: Devices, answer: Answer<()>) {
        match self.access.borrow().keys {
            KeyAccess::Asking => {
                let _ = answer.send(Err("the desktop asks you already".to_owned()));
            }
            // If the worker is gone, so is the answer, which whoever asked notices.
            _ => drop(self.asks.send(Ask::Allow(devices, answer))),
        }
    }

    /// Never asks the user, as nobody may be at the computer.
    pub async fn press(&self, strokes: Strokes) -> Result<(), String> {
        match self.access.borrow().keys {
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

    /// Does not wait, as the next one follows at once. Never asks the user either.
    pub fn point(&self, pointing: Pointing) -> Result<(), String> {
        match self.access.borrow().pointer {
            // The press before it may still wait for the session.
            _ if pointing == Pointing::Release => {}
            KeyAccess::Allowed => {}
            KeyAccess::Missing => return Err(NO_POINTER.to_owned()),
            KeyAccess::NotAllowed | KeyAccess::Asking => return Err(NOT_ALLOWED.to_owned()),
        }
        let sent = self.asks.send(Ask::Point(pointing));
        sent.map_err(|_| QUITTING.to_owned())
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
            let due = self.glide.due();
            let ask = tokio::select! {
                biased;
                end = ended(&mut self.session) => {
                    tracing::info!(?end, "the desktop ended the session for keys");
                    self.session = None;
                    self.held = None;
                    self.glide.clear();
                    self.settle(end == End::Gone);
                    continue;
                }
                ask = asked.recv() => match ask {
                    Some(ask) => ask,
                    None => return,
                },
                () = until(due) => {
                    if let Some(step) = self.glide.step() {
                        self.try_to_point(step).await;
                    }
                    continue;
                }
            };
            if let Ask::Point(step @ (Pointing::Move(..) | Pointing::Scroll(..))) = ask {
                self.glide.add(step);
                continue;
            }
            // A click has to land where the finger went.
            while let Some(step) = self.glide.rest() {
                self.try_to_point(step).await;
            }
            match ask {
                // Whoever asked may have given up waiting.
                Ask::Allow(devices, answer) => drop(answer.send(self.allow(devices).await)),
                Ask::Press(strokes, answer) => drop(answer.send(self.press(&strokes).await)),
                Ask::Point(pointing) => self.try_to_point(pointing).await,
            }
        }
    }

    async fn try_to_point(&mut self, pointing: Pointing) {
        if let Err(error) = self.point(pointing).await {
            tracing::debug!(error, "the pointer stays where it is");
            self.glide.clear();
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
        match keys::available(&self.bus).await {
            Ok(offered) => {
                self.offered = offered;
                self.settle(true);
            }
            Err(error) => tracing::info!(%error, "no portal to press keys"),
        }
    }

    /// With a session, or with a token that opens one when it `may`, keys can be pressed.
    fn settle(&self, may: bool) {
        let token = self.token.as_ref().filter(|_| may);
        let allowed = match &self.session {
            Some(_) => Some(self.devices),
            None => token.map(|token| token.devices),
        };
        let access = |devices| {
            if self.offered < Some(devices) {
                KeyAccess::Missing
            } else if allowed >= Some(devices) {
                KeyAccess::Allowed
            } else {
                KeyAccess::NotAllowed
            }
        };
        self.access.send_replace(Access {
            keys: access(Devices::Keyboard),
            pointer: access(Devices::KeyboardAndPointer),
        });
    }

    fn say_asking(&self) {
        self.access.send_modify(|access| {
            for each in [&mut access.keys, &mut access.pointer] {
                if *each != KeyAccess::Missing {
                    *each = KeyAccess::Asking;
                }
            }
        });
    }

    async fn allow(&mut self, wanted: Devices) -> Result<(), String> {
        if self.offered < Some(wanted) {
            self.look().await;
        }
        if self.offered < Some(wanted) {
            let missing = match wanted {
                Devices::Keyboard => MISSING,
                Devices::KeyboardAndPointer => NO_POINTER,
            };
            return Err(missing.to_owned());
        }
        let is_enough = match (&self.session, &self.token) {
            (Some(_), _) => self.devices >= wanted,
            (None, Some(token)) => token.devices >= wanted,
            (None, None) => false,
        };
        if is_enough {
            return self.open().await;
        }
        self.ask(wanted).await
    }

    /// Opens a session as the last one was, unless there is one. The desktop asks the user if the
    /// token is not good any more. That they say no is not an error.
    async fn open(&mut self) -> Result<(), String> {
        if self.session.is_some() {
            return Ok(());
        }
        let Some(KeyToken { token, devices }) = self.token.clone() else {
            return Ok(());
        };
        let opened = self.start(devices, Some(&token)).await;
        if matches!(opened, Ok(false)) {
            self.keep(None);
        }
        self.settle(true);
        opened.map(|_| ())
    }

    /// Asks the user for these devices. If they say no, what they allowed before stays.
    async fn ask(&mut self, wanted: Devices) -> Result<(), String> {
        let opened = self.start(wanted, None).await;
        self.settle(true);
        opened.map(|_| ())
    }

    /// Whether there is a new session, which takes the place of the one before.
    async fn start(&mut self, devices: Devices, token: Option<&str>) -> Result<bool, String> {
        self.say_asking();
        // Again, as the portal may have been restarted since.
        self.introduce().await;
        let opened = Session::open(&self.bus, devices, token)
            .await
            .map_err(|error| format!("the desktop does not let Temoto press keys: {error}"))?;
        let Some((session, token)) = opened else {
            return Ok(false);
        };
        self.end_session().await;
        self.session = Some(session);
        self.devices = devices;
        self.keep(token.map(|token| KeyToken { token, devices }));
        Ok(true)
    }

    async fn end_session(&mut self) {
        let held = self.held.take();
        if let Some(session) = self.session.take() {
            if let Some(button) = held
                && let Err(error) = session.button(button, false).await
            {
                tracing::debug!(%error, "the button goes up with the session");
            }
            session.close().await;
        }
    }

    /// A token works once, so each session brings the one for the next.
    fn keep(&mut self, token: Option<KeyToken>) {
        if let Err(error) = self.storage.save_key_token(token.as_ref()) {
            tracing::warn!(%error, "the desktop will ask about keys again");
        }
        self.token = token;
    }

    async fn press(&mut self, strokes: &Strokes) -> Result<(), String> {
        self.prepare(Devices::Keyboard).await?;
        let Some(session) = &self.session else {
            return Err(NOT_ALLOWED.to_owned());
        };
        let pressed = match strokes {
            Strokes::Shortcut(shortcut) => session.press(&shortcut.codes()).await,
            Strokes::Text { text, enter: false } => session.type_text(text).await,
            Strokes::Text { text, enter: true } => session.type_text(&format!("{text}\n")).await,
        };
        self.after(pressed).await
    }

    /// Opens a session if there is none, as the portal may have been restarted since.
    async fn prepare(&mut self, devices: Devices) -> Result<(), String> {
        self.refuse_while_locked()?;
        let access = *self.access.borrow();
        let access = match devices {
            Devices::Keyboard => access.keys,
            Devices::KeyboardAndPointer => access.pointer,
        };
        if access != KeyAccess::Allowed {
            return Err(NOT_ALLOWED.to_owned());
        }
        self.open().await?;
        self.refuse_while_locked()
    }

    fn refuse_while_locked(&self) -> Result<(), String> {
        if *self.locked.borrow() {
            return Err(LOCKED.to_owned());
        }
        Ok(())
    }

    /// Works in any case, as no button may stay down.
    async fn release(&mut self) -> Result<(), String> {
        let (Some(button), Some(session)) = (self.held.take(), &self.session) else {
            return Ok(());
        };
        let released = session.button(button, false).await;
        self.after(released).await
    }

    async fn point(&mut self, pointing: Pointing) -> Result<(), String> {
        if pointing == Pointing::Release {
            return self.release().await;
        }
        self.prepare(Devices::KeyboardAndPointer).await?;
        let Some(session) = &self.session else {
            return Err(NOT_ALLOWED.to_owned());
        };
        let done = match pointing {
            Pointing::Move(x, y) => session.move_by(x, y).await,
            Pointing::Scroll(x, y) => session.scroll(x, y).await,
            Pointing::Zoom(steps) => session.zoom(steps).await,
            Pointing::Click(button) => {
                let down = session.button(button, true).await;
                down.and(session.button(button, false).await)
            }
            Pointing::Press(button) => {
                let before = match self.held.replace(button) {
                    Some(held) => session.button(held, false).await,
                    None => Ok(()),
                };
                before.and(session.button(button, true).await)
            }
            Pointing::Release => Ok(()),
            Pointing::PushWorkspace(to) => {
                let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
                session.press(&workspace_keys(&desktop, to)).await
            }
        };
        self.after(done).await
    }

    /// A session that takes nothing any more makes room for another, unless the user ended it.
    async fn after(&mut self, done: zbus::Result<()>) -> Result<(), String> {
        let Err(error) = done else {
            return Ok(());
        };
        let end = match &mut self.session {
            Some(session) => timeout(HEARD_WITHIN, session.ended()).await.ok(),
            None => None,
        };
        self.end_session().await;
        self.settle(end != Some(End::Closed));
        Err(format!("the desktop did not take it: {error}"))
    }
}

async fn until(due: Option<Instant>) {
    match due {
        Some(due) => sleep_until(due).await,
        None => std::future::pending().await,
    }
}

async fn ended(session: &mut Option<Session>) -> End {
    match session {
        Some(session) => session.ended().await,
        None => std::future::pending().await,
    }
}
