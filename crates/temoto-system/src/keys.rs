//! Pressing keys and moving the pointer, through the desktop's `RemoteDesktop` portal.

use std::collections::HashMap;
use std::fmt;
use std::time::Duration;

use futures_util::StreamExt as _;
use serde::{Deserialize, Serialize};
use tokio::time::sleep;
use zbus::proxy::{OwnerChangedStream, SignalStream};
use zbus::{Connection, OwnedObjectPath, Proxy, Variant};

use crate::portal::{self, DESTINATION, Options, PATH};

const PORTAL: &str = "RemoteDesktop";
const INTERFACE: &str = "org.freedesktop.portal.RemoteDesktop";
const SESSION: &str = "org.freedesktop.portal.Session";
const KEYBOARD: u32 = 1;
const POINTER: u32 = 2;
const UNTIL_REVOKED: u32 = 2;
const PRESSED: u32 = 1;
const RELEASED: u32 = 0;
/// The first keys can get lost while the desktop still sets up the keyboard.
const READY: Duration = Duration::from_millis(200);
/// Without a pause, some apps lose letters.
const PAUSE: Duration = Duration::from_millis(5);
const ENTER: u32 = 0xff0d;
const TAB: u32 = 0xff09;
const CTRL: u16 = 29;
const VERTICAL: u32 = 0;

/// What a session is for. The permission for one is none for the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Devices {
    #[default]
    Keyboard,
    KeyboardAndPointer,
}

impl Devices {
    const fn bits(self) -> u32 {
        match self {
            Self::Keyboard => KEYBOARD,
            Self::KeyboardAndPointer => KEYBOARD | POINTER,
        }
    }

    const fn are_in(self, bits: u32) -> bool {
        bits & self.bits() == self.bits()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

impl Button {
    /// As in `input-event-codes.h`.
    const fn code(self) -> i32 {
        match self {
            Self::Left => 0x110,
            Self::Right => 0x111,
            Self::Middle => 0x112,
        }
    }
}

/// The desktop's permission to press keys, and to move the pointer if it was asked for that, while
/// it lasts.
pub struct Session {
    desktop: Proxy<'static>,
    itself: Proxy<'static>,
    path: OwnedObjectPath,
    closed: SignalStream<'static>,
    owners: OwnerChangedStream<'static>,
}

/// Why a session can no longer be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The desktop, or the user there, closed it.
    Closed,
    /// The portal quit, and may be back already.
    Gone,
}

/// The most that the desktop can let programs do.
pub async fn available(bus: &Connection) -> zbus::Result<Option<Devices>> {
    let desktop = Proxy::new(bus, DESTINATION, PATH, INTERFACE).await?;
    let devices: u32 = desktop.get_property("AvailableDeviceTypes").await?;
    let all = [Devices::KeyboardAndPointer, Devices::Keyboard];
    Ok(all.into_iter().find(|each| each.are_in(devices)))
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Session")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

impl Session {
    /// Asks the user, unless `token` is from the last time that they allowed the same devices. Also
    /// gives the token for the next time. Nothing when the user says no.
    pub async fn open(
        bus: &Connection,
        devices: Devices,
        token: Option<&str>,
    ) -> zbus::Result<Option<(Self, Option<String>)>> {
        let desktop = Proxy::new(bus, DESTINATION, PATH, INTERFACE).await?;
        let options = HashMap::from([("session_handle_token", Variant::from(portal::token()))]);
        let created = portal::ask(bus, PORTAL, "CreateSession", options, |options| (options,));
        let Some(created) = created.await? else {
            return Ok(None);
        };
        let path = created
            .get("session_handle")
            .and_then(|path| String::try_from(path.clone()).ok())
            .and_then(|path| OwnedObjectPath::try_from(path).ok())
            .ok_or_else(|| zbus::Error::Failure("the desktop opened no session".to_owned()))?;
        let itself = Proxy::new(bus, DESTINATION, path.clone(), SESSION).await?;
        let session = Self {
            closed: itself.receive_signal("Closed").await?,
            owners: desktop.receive_owner_changed().await?,
            desktop,
            itself,
            path,
        };
        match session.start(bus, devices, token).await {
            Ok(Some(token)) => Ok(Some((session, token))),
            other => {
                session.close().await;
                other.map(|_| None)
            }
        }
    }

    /// Gives the token for the next time, if the user allows it and the desktop has tokens.
    async fn start(
        &self,
        bus: &Connection,
        devices: Devices,
        token: Option<&str>,
    ) -> zbus::Result<Option<Option<String>>> {
        let mut options: Options<'_> = HashMap::from([
            ("types", Variant::from(devices.bits())),
            ("persist_mode", Variant::from(UNTIL_REVOKED)),
        ]);
        if let Some(token) = token {
            options.insert("restore_token", Variant::from(token));
        }
        let selected = portal::ask(bus, PORTAL, "SelectDevices", options, |options| {
            (&self.path, options)
        });
        if selected.await?.is_none() {
            return Ok(None);
        }
        let started = portal::ask(bus, PORTAL, "Start", HashMap::new(), |options| {
            (&self.path, "", options)
        });
        let Some(started) = started.await? else {
            return Ok(None);
        };
        let given = started
            .get("devices")
            .and_then(|given| u32::try_from(given.clone()).ok());
        if given.is_some_and(|given| !devices.are_in(given)) {
            return Ok(None);
        }
        sleep(READY).await;
        let token = started
            .get("restore_token")
            .and_then(|token| String::try_from(token.clone()).ok());
        Ok(Some(token))
    }

    /// Presses the keys in this order and releases them in the other. They are numbered as in
    /// `input-event-codes.h`.
    pub async fn press(&self, codes: &[u16]) -> zbus::Result<()> {
        let mut result = Ok(());
        let mut pressed = Vec::with_capacity(codes.len());
        for code in codes {
            pressed.push(*code);
            result = self
                .notify("NotifyKeyboardKeycode", (*code).into(), PRESSED)
                .await;
            if result.is_err() {
                break;
            }
        }
        // Also after an error, as a key that stays down makes the keyboard useless.
        for code in pressed.into_iter().rev() {
            let released = self
                .notify("NotifyKeyboardKeycode", code.into(), RELEASED)
                .await;
            result = result.and(released);
        }
        result
    }

    /// Types letters that need not be on the keyboard.
    pub async fn type_text(&self, text: &str) -> zbus::Result<()> {
        for keysym in text.chars().filter_map(keysym) {
            let pressed = self.notify("NotifyKeyboardKeysym", keysym, PRESSED).await;
            let released = self.notify("NotifyKeyboardKeysym", keysym, RELEASED).await;
            pressed.and(released)?;
            sleep(PAUSE).await;
        }
        Ok(())
    }

    /// Moves the pointer, to the right and down.
    pub async fn move_by(&self, x: f64, y: f64) -> zbus::Result<()> {
        self.point("NotifyPointerMotion", (x, y)).await
    }

    /// Goes to what is further right and down, by about as many pixels.
    pub async fn scroll(&self, x: f64, y: f64) -> zbus::Result<()> {
        self.point("NotifyPointerAxis", (x, y)).await
    }

    pub async fn button(&self, button: Button, is_down: bool) -> zbus::Result<()> {
        let state = if is_down { PRESSED } else { RELEASED };
        let options: Options<'_> = HashMap::new();
        let body = (&self.path, options, button.code(), state);
        self.call("NotifyPointerButton", &body).await
    }

    /// Turns the wheel while Ctrl is held, as there is no gesture for it. Above 0 it zooms in.
    pub async fn zoom(&self, steps: i32) -> zbus::Result<()> {
        let ctrl = |state| self.notify("NotifyKeyboardKeycode", CTRL.into(), state);
        let mut result = ctrl(PRESSED).await;
        if result.is_ok() {
            let options: Options<'_> = HashMap::new();
            let body = (&self.path, options, VERTICAL, steps.saturating_neg());
            result = self.call("NotifyPointerAxisDiscrete", &body).await;
        }
        // Also after an error, as a key that stays down makes the keyboard useless.
        result.and(ctrl(RELEASED).await)
    }

    async fn point(&self, method: &str, (x, y): (f64, f64)) -> zbus::Result<()> {
        let options: Options<'_> = HashMap::new();
        self.call(method, &(&self.path, options, x, y)).await
    }

    async fn notify(&self, method: &str, key: u32, state: u32) -> zbus::Result<()> {
        let options: Options<'_> = HashMap::new();
        let body = (&self.path, options, key.cast_signed(), state);
        self.call(method, &body).await
    }

    async fn call<B>(&self, method: &str, body: &B) -> zbus::Result<()>
    where
        B: Serialize + zbus::zvariant::DynamicType,
    {
        self.desktop.call_method(method, body).await?;
        Ok(())
    }

    /// Waits for the end of the session.
    pub async fn ended(&mut self) -> End {
        tokio::select! {
            _ = self.closed.next() => End::Closed,
            _ = self.owners.next() => End::Gone,
        }
    }

    pub async fn close(self) {
        if let Err(error) = self.itself.call_method("Close", &()).await {
            tracing::debug!(%error, "the session is gone already");
        }
    }
}

/// The key that types a letter, as X11 numbers them.
fn keysym(letter: char) -> Option<u32> {
    match letter {
        '\n' => Some(ENTER),
        '\t' => Some(TAB),
        ' '..='~' | '\u{a0}'..='\u{ff}' => Some(letter.into()),
        letter if letter.is_control() => None,
        letter => Some(0x0100_0000 + u32::from(letter)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_have_the_keysyms_of_x11() {
        assert_eq!(keysym('a'), Some(0x61));
        assert_eq!(keysym('ä'), Some(0xe4));
        assert_eq!(keysym('€'), Some(0x0100_20ac));
        assert_eq!(keysym('\n'), Some(ENTER));
        assert_eq!(keysym('\u{7}'), None);
        assert_eq!(keysym('\u{85}'), None);
    }
}
