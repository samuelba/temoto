//! The service itself: one loop that hears the phones, the desktop and the editor, and tells the
//! phones what is new.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Duration;

use temoto_deck::{ComponentId, Deck, PageId, Profile, ProfileId};
use temoto_link::hub::{ConnectionId, Event, Hub, Link, PAIRING_OPEN, Phone, Transport};
use temoto_link::identity::Fingerprint;
use temoto_link::pairing::Digits;
use temoto_protocol::{FromDesktop, FromPhone};
use temoto_system::art;
use temoto_system::audio::{Audio, Change};
use temoto_system::media::Media;
use tokio::sync::{mpsc, watch};
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{Instant, sleep};

use super::countdowns::{self, Alert, Countdowns, Over, since_boot};
use super::keyboard::Keyboard;
use super::layout::layout;
use super::measuring::{Measuring, Readings};
use super::pace::Pace;
use super::pictures::{Covers, Pictures};
use super::programs::Programs;
use super::request::{Answer, Comparing, PhoneStatus, Request, Status, Way};
use super::state::{self, Told, World};
use super::touch::{self, Action};
use super::updates::Updates;
use super::watching::Watching;
use super::websites::Websites;
use crate::storage::{Devices, PairedPhone, Storage, UsbDevice};

const LOCKED: &str = "the screen is locked";
/// A player may name a cover before its file is written.
const COVER_AGAIN: Duration = Duration::from_secs(3);

#[derive(Debug)]
pub struct Parts {
    pub storage: Storage,
    pub deck: Deck,
    /// Where a deck is that could not be read.
    pub deck_lost: Option<String>,
    pub devices: Devices,
    pub hub: Hub,
    pub events: mpsc::Receiver<Event>,
    pub audio: Audio,
    pub media: Media,
    /// Whether the screen is locked.
    pub locked: watch::Receiver<bool>,
    pub requests: mpsc::Receiver<Request>,
    pub changes: watch::Sender<Status>,
    /// Hears what to tell the user.
    pub alerts: mpsc::Sender<Alert>,
    pub updates: Updates,
    pub websites: Websites,
    pub keyboard: Keyboard,
}

struct Service {
    storage: Storage,
    deck: Deck,
    deck_lost: Option<String>,
    devices: Devices,
    hub: Hub,
    audio: Audio,
    media: Media,
    locked: watch::Receiver<bool>,
    changes: watch::Sender<Status>,
    phones: HashMap<ConnectionId, Connected>,
    world: World,
    pictures: Pictures,
    covers: Covers,
    loading: HashMap<String, AbortHandle>,
    drawing: Drawing,
    programs: Programs,
    watching: Watching,
    pairing_until: Option<Instant>,
    comparing: Option<(String, Digits)>,
    usb_blocked: BTreeSet<String>,
    countdowns: Countdowns,
    alerts: mpsc::Sender<Alert>,
    updates: Updates,
    websites: Websites,
    keyboard: Keyboard,
    work: JoinSet<Done>,
}

struct Connected {
    phone: Phone,
    link: Link,
    pace: Pace,
    page: Option<PageId>,
    /// Nothing until the phone got its layout.
    told: Option<Told>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drawing {
    /// The pictures are those of the deck.
    Finished,
    Running,
    /// The deck changed meanwhile.
    Outdated,
}

enum Done {
    Drawn(Pictures),
    Loaded { url: String, png: Option<Vec<u8>> },
}

/// Serves phones until asked to quit, or until `stop` ends.
pub async fn run(parts: Parts, stop: impl Future<Output = ()>) {
    let Parts {
        mut events,
        mut requests,
        ..
    } = parts;
    let mut service = Service {
        storage: parts.storage,
        deck: parts.deck,
        deck_lost: parts.deck_lost,
        devices: parts.devices,
        hub: parts.hub,
        audio: parts.audio,
        media: parts.media,
        locked: parts.locked.clone(),
        changes: parts.changes,
        phones: HashMap::new(),
        world: World::default(),
        pictures: Pictures::default(),
        covers: Covers::default(),
        loading: HashMap::new(),
        drawing: Drawing::Finished,
        programs: Programs::new(parts.keyboard.clone()),
        watching: Watching::default(),
        pairing_until: None,
        comparing: None,
        usb_blocked: BTreeSet::new(),
        countdowns: Countdowns::default(),
        alerts: parts.alerts,
        updates: parts.updates,
        websites: parts.websites,
        keyboard: parts.keyboard,
        work: JoinSet::new(),
    };
    let mut sound = service.audio.sound();
    let mut players = service.media.players();
    let mut locked = parts.locked;
    let mut measuring = Measuring::start();
    let mut updates = service.updates.status();
    let mut website_icons = service.websites.changes();
    let mut keys = service.keyboard.access();
    service.websites.follow(&service.deck);
    service.draw();
    tokio::pin!(stop);
    loop {
        service.world.sound = sound.borrow_and_update().clone();
        service.world.players = players.borrow_and_update().clone();
        service.world.locked = *locked.borrow_and_update();
        service.world.actions = service.programs.statuses().clone();
        service.load_covers();
        let measured = service.measured();
        service
            .world
            .readings
            .retain(|metric, _| measured.contains(metric));
        measuring.want(measured);
        service.watch();
        service.tell();
        service.publish();
        let pairing_ends = service.pairing_until;
        let countdown_ends = service.countdowns.next();
        tokio::select! {
            () = &mut stop => break,
            Some(event) = events.recv() => service.hear(event),
            Some(request) = requests.recv() => {
                if service.answer(request) {
                    break;
                }
            }
            Ok(()) = sound.changed() => {}
            Ok(()) = players.changed() => {}
            Ok(()) = locked.changed() => {}
            Ok(()) = updates.changed() => {}
            Ok(()) = keys.changed() => {}
            Ok(()) = website_icons.changed() => service.draw(),
            Some(readings) = measuring.next() => service.measure(readings),
            Some(ended) = service.programs.next() => {
                if let Some(component) = service.programs.finish(ended) {
                    service.watching.again(component);
                }
            }
            (component, found) = service.watching.next() => {
                service.world.found.insert(component, found);
            }
            Some(done) = service.work.join_next() => match done {
                Ok(done) => service.finish(done),
                Err(error) if error.is_cancelled() => {}
                Err(error) => tracing::error!(%error, "something failed in the background"),
            },
            () = until(pairing_ends) => service.pairing_until = None,
            () = countdowns::until(countdown_ends) => {
                for (phone, countdown) in service.countdowns.due(since_boot()) {
                    service.alert(phone, countdown);
                }
            }
        }
    }
    service.hub.shut_down().await;
}

async fn until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

impl Service {
    fn hear(&mut self, event: Event) {
        match event {
            Event::Compare { name, digits } => self.comparing = Some((name, digits)),
            Event::CompareEnded { digits } => {
                self.comparing.take_if(|(_, asked)| *asked == digits);
            }
            Event::Paired { phone } => {
                tracing::info!(name = ?phone.name, "paired");
                self.pairing_until = None;
                self.remember(&phone);
            }
            Event::Connected { phone, .. } if self.devices.phone(phone.fingerprint).is_none() => {
                tracing::info!(name = ?phone.name, "was forgotten while it connected");
            }
            Event::Connected { phone, link } => {
                tracing::info!(name = ?phone.name, transport = ?phone.transport, "connected");
                self.remember(&phone);
                let connection = link.connection();
                let connected = Connected {
                    phone,
                    link,
                    pace: Pace::new(),
                    page: None,
                    told: None,
                };
                self.phones.insert(connection, connected);
                if self.drawing == Drawing::Finished {
                    self.send_layout(connection);
                }
            }
            Event::Said {
                connection,
                message,
            } => self.said(connection, message),
            Event::Disconnected { connection, .. } => {
                if let Some(connected) = self.phones.remove(&connection) {
                    tracing::info!(name = ?connected.phone.name, "disconnected");
                }
            }
            Event::UsbNotAllowed { serial } => {
                self.usb_blocked.insert(serial);
            }
            Event::UsbReady { serial } => {
                self.usb_blocked.remove(&serial);
            }
        }
    }

    fn said(&mut self, connection: ConnectionId, message: FromPhone) {
        let Some(connected) = self.phones.get_mut(&connection) else {
            return;
        };
        if !connected.pace.allows(&message) {
            tracing::debug!(name = ?connected.phone.name, "asks for too much");
            return;
        }
        match message {
            FromPhone::PageShown { page } => connected.page = Some(PageId(page)),
            FromPhone::WantBlobs { ids } => {
                for id in ids {
                    let png = self.pictures.get(id).or_else(|| self.covers.get(id));
                    if let Some(png) = png
                        && connected.link.show(id, png).is_err()
                    {
                        return;
                    }
                }
            }
            FromPhone::Touched { component, gesture } => {
                let component = ComponentId(component);
                let profile = profile(&self.deck, &self.devices, connected.phone.fingerprint);
                if let Some(action) = touch::action(&self.deck, profile, component, gesture) {
                    self.act(component, action, None);
                } else {
                    tracing::debug!(?component, ?gesture, "nothing to do");
                }
            }
            FromPhone::Countdowns { running } => {
                let phone = connected.phone.fingerprint;
                for countdown in self.countdowns.heard(phone, &running, since_boot()) {
                    self.alert(phone, countdown);
                }
            }
            // The rest belongs to pairing, which the hub does.
            _ => {}
        }
    }

    fn alert(&mut self, phone: Fingerprint, countdown: Over) {
        let Some(name) = self.devices.phone(phone).map(|phone| &phone.name) else {
            return;
        };
        let profile = profile(&self.deck, &self.devices, phone);
        if let Some(alert) = countdowns::alert(&self.deck, profile, countdown, name)
            && self.countdowns.may_tell(phone, countdown.id, since_boot())
            && self.alerts.try_send(alert).is_err()
        {
            tracing::warn!("too many countdowns end at once");
        }
    }

    fn act(&mut self, component: ComponentId, action: Action, answer: Option<Answer<()>>) {
        let is_locked = *self.locked.borrow();
        let result = match action {
            Action::Start(_) if is_locked => {
                // Shows as failed, also on a phone whose app does not know about locked computers.
                tracing::info!(?component, "not while the screen is locked");
                self.programs.refuse(component);
                Err(LOCKED.to_owned())
            }
            Action::Sound(change) if is_locked && change.is_for_microphone() => {
                Err(LOCKED.to_owned())
            }
            Action::Sound(Change::UseOutput(Some(id))) if !self.world.sound.has_output(&id) => {
                self.programs.refuse(component);
                Err("that output is not connected".to_owned())
            }
            Action::Sound(change) => {
                self.audio.change(change);
                Ok(())
            }
            Action::Media { player, button } => {
                self.media.press(player, button);
                Ok(())
            }
            Action::Start(program) => return self.programs.start(component, program, answer),
        };
        if let Some(answer) = answer {
            reply(answer, result);
        }
    }

    fn press(&mut self, component: ComponentId, answer: Answer<()>) {
        match touch::press(&self.deck, component) {
            Some(action) => self.act(component, action, Some(answer)),
            None => reply(answer, Err("only the phone can do that".to_owned())),
        }
    }

    fn finish(&mut self, done: Done) {
        match done {
            Done::Drawn(pictures) => {
                self.pictures = pictures;
                if self.drawing == Drawing::Outdated {
                    self.drawing = Drawing::Finished;
                    self.draw();
                    return;
                }
                self.drawing = Drawing::Finished;
                let connections: Vec<_> = self.phones.keys().copied().collect();
                for connection in connections {
                    self.send_layout(connection);
                }
            }
            Done::Loaded { url, png } => {
                self.loading.remove(&url);
                let shown: HashSet<_> = self.world.covers.values().copied().flatten().collect();
                let cover = png.and_then(|png| self.covers.add(png, &shown));
                self.world.covers.insert(url, cover);
            }
        }
    }

    /// Whether to quit.
    fn answer(&mut self, request: Request) -> bool {
        match request {
            Request::Deck(answer) => reply(answer, Ok(self.deck.clone())),
            Request::SetDeck(deck, answer) => reply(answer, self.set_deck(*deck)),
            Request::Press(component, answer) => self.press(component, answer),
            Request::Status(answer) => reply(answer, Ok(self.status())),
            Request::OpenPairing(answer) => reply(answer, self.open_pairing()),
            Request::ClosePairing => {
                self.hub.close_pairing();
                self.pairing_until = None;
            }
            Request::AnswerDigits { digits, same } => {
                let asked = self.comparing.as_ref().map(|(_, asked)| *asked);
                if let Some(asked) = asked.filter(|asked| asked.to_string() == digits) {
                    self.hub.answer(asked, same);
                }
            }
            Request::Forget(phone, answer) => {
                self.hub.forget(phone);
                self.countdowns.forget(phone);
                // What it said before may still be waiting to be heard.
                self.phones
                    .retain(|_, connected| connected.phone.fingerprint != phone);
                let devices = self.devices.without_phone(&phone.to_string());
                reply(answer, self.set_devices(devices));
            }
            Request::SetProfile(phone, profile, answer) => {
                reply(answer, self.set_profile(phone, profile));
            }
            Request::UseUsb(phone, on, answer) => reply(answer, self.use_usb(phone, on)),
            Request::LookForUpdate(answer) => self.updates.look(answer),
            Request::AllowKeys(answer) => self.keyboard.allow(answer),
            Request::SkipUpdate(version, answer) => self.updates.skip(version, answer),
            Request::LookDaily(on, answer) => self.updates.look_daily(on, answer),
            Request::Quit => return true,
        }
        false
    }

    fn open_pairing(&mut self) -> Result<String, String> {
        let offer = self.hub.open_pairing().map_err(|error| error.to_string())?;
        self.pairing_until = Some(Instant::now() + PAIRING_OPEN);
        Ok(offer.to_uri())
    }

    fn set_deck(&mut self, deck: Deck) -> Result<(), String> {
        deck.validate().map_err(|error| error.to_string())?;
        self.storage
            .save_deck(&deck)
            .map_err(|error| error.to_string())?;
        let is_same = |id| {
            let kind = |deck: &Deck| deck.component(id).map(|component| component.kind.clone());
            kind(&self.deck) == kind(&deck)
        };
        self.programs.forget_changed(is_same);
        self.world.found.retain(|id, _| is_same(*id));
        self.deck = deck;
        self.deck_lost = None;
        self.websites.follow(&self.deck);
        self.draw();
        Ok(())
    }

    fn set_devices(&mut self, devices: Devices) -> Result<(), String> {
        self.devices = devices;
        self.storage
            .save_devices(&self.devices)
            .map_err(|error| error.to_string())
    }

    fn set_profile(&mut self, phone: Fingerprint, profile: ProfileId) -> Result<(), String> {
        self.deck
            .profile(profile)
            .ok_or("that profile no longer exists")?;
        let known = self
            .devices
            .phone(phone)
            .ok_or("that phone is not paired")?
            .clone();
        let devices = self.devices.with_phone(PairedPhone {
            profile: Some(profile),
            ..known
        });
        let saved = self.set_devices(devices);
        if self.drawing == Drawing::Finished {
            let connections: Vec<_> = self
                .phones
                .iter()
                .filter(|(_, connected)| connected.phone.fingerprint == phone)
                .map(|(connection, _)| *connection)
                .collect();
            for connection in connections {
                self.send_layout(connection);
            }
        }
        saved
    }

    fn use_usb(&mut self, phone: UsbDevice, on: bool) -> Result<(), String> {
        let mut devices = self.devices.clone();
        devices.usb.retain(|usb| usb.serial != phone.serial);
        self.usb_blocked.remove(&phone.serial);
        if on {
            devices.usb.push(phone);
        }
        self.hub.use_usb(devices.serials());
        self.set_devices(devices)
    }

    /// Keeps a phone's name and screen up to date.
    fn remember(&mut self, phone: &Phone) {
        let before = self.devices.phone(phone.fingerprint);
        let now = PairedPhone {
            fingerprint: phone.fingerprint.to_string(),
            name: phone.name.clone(),
            profile: before.and_then(|before| before.profile),
            width: phone.width,
            height: phone.height,
        };
        if before == Some(&now) {
            return;
        }
        if let Err(error) = self.set_devices(self.devices.with_phone(now)) {
            tracing::error!(error, "the phone must pair again after a restart");
        }
    }

    fn draw(&mut self) {
        if self.drawing != Drawing::Finished {
            self.drawing = Drawing::Outdated;
            return;
        }
        self.drawing = Drawing::Running;
        let (deck, earlier) = (self.deck.clone(), self.pictures.clone());
        let websites = self.storage.website_icons();
        self.work.spawn(async move {
            let kept = earlier.clone();
            let drawn =
                tokio::task::spawn_blocking(move || Pictures::of(&deck, &websites, &earlier));
            Done::Drawn(drawn.await.unwrap_or_else(|error| {
                tracing::error!(%error, "cannot draw the icons");
                kept
            }))
        });
    }

    fn send_layout(&mut self, connection: ConnectionId) {
        let Some(connected) = self.phones.get_mut(&connection) else {
            return;
        };
        let profile = profile(&self.deck, &self.devices, connected.phone.fingerprint);
        let layout = layout(&self.deck, profile, &self.pictures);
        // One that is gone is reported by the hub.
        if connected.link.say(&FromDesktop::Layout(layout)).is_ok() {
            connected.told = Some(Told::default());
        }
    }

    fn tell(&mut self) {
        for connected in self.phones.values_mut() {
            let Some(told) = &mut connected.told else {
                continue;
            };
            let profile = profile(&self.deck, &self.devices, connected.phone.fingerprint);
            let states = told.news(&self.deck, profile, &self.world);
            let locked = told.lock_news(&self.world);
            if !states.is_empty() || locked.is_some() {
                let _ = connected.link.say(&FromDesktop::States { states, locked });
            }
        }
    }

    fn measured(&self) -> HashSet<temoto_deck::Metric> {
        self.on_screen(state::measured)
    }

    /// Status commands stop while the screen is locked, as all commands do.
    fn watch(&mut self) {
        let wanted = if self.world.locked {
            HashMap::new()
        } else {
            self.on_screen(state::watched)
        };
        self.watching.want(wanted);
    }

    /// What is needed for the pages that the phones show.
    fn on_screen<T, I>(&self, needed: impl Fn(&Deck, &Profile, PageId) -> I) -> T
    where
        I: IntoIterator,
        T: FromIterator<I::Item>,
    {
        self.phones
            .values()
            .filter_map(|connected| {
                let profile = profile(&self.deck, &self.devices, connected.phone.fingerprint);
                Some(needed(&self.deck, profile, connected.page?))
            })
            .flatten()
            .collect()
    }

    fn measure(&mut self, readings: Readings) {
        self.world.readings.extend(readings);
    }

    fn load_covers(&mut self) {
        let wanted: HashSet<String> = self
            .phones
            .values()
            .flat_map(|connected| {
                let profile = profile(&self.deck, &self.devices, connected.phone.fingerprint);
                state::covers(&self.deck, profile, &self.world.players)
            })
            .collect();
        self.world.covers.retain(|url, _| wanted.contains(url));
        self.loading.retain(|url, load| {
            let is_wanted = wanted.contains(url);
            if !is_wanted {
                load.abort();
            }
            is_wanted
        });
        for url in wanted {
            if self.world.covers.contains_key(&url) || self.loading.contains_key(&url) {
                continue;
            }
            let load = self.work.spawn(load_cover(url.clone()));
            self.loading.insert(url, load);
        }
    }

    fn status(&self) -> Status {
        let connected = |phone: &PairedPhone| {
            self.phones
                .values()
                .map(|connected| &connected.phone)
                .find(|connected| connected.fingerprint.to_string() == phone.fingerprint)
        };
        let way = |phone: &Phone| match phone.transport {
            Transport::Network(_) => Way::Network,
            Transport::Usb => Way::Usb,
        };
        Status {
            phones: self
                .devices
                .phones
                .iter()
                .map(|phone| PhoneStatus {
                    fingerprint: phone.fingerprint.clone(),
                    name: phone.name.clone(),
                    profile: chosen(&self.deck, phone.profile).id,
                    width: phone.width,
                    height: phone.height,
                    connected: connected(phone).map(way),
                    knows: connected(phone)
                        .map(|phone| phone.knows.clone())
                        .unwrap_or_default(),
                })
                .collect(),
            usb: self.devices.usb.clone(),
            usb_blocked: self.usb_blocked.iter().cloned().collect(),
            pairing: self.pairing_until.is_some(),
            comparing: self.comparing.as_ref().map(|(name, digits)| Comparing {
                name: name.clone(),
                digits: digits.to_string(),
            }),
            version: Some(temoto_update::current()),
            updates: self.updates.status().borrow().clone(),
            deck_lost: self.deck_lost.clone(),
            failures: self.programs.failures().clone(),
            outputs: self.world.sound.outputs.clone(),
            playing: self.world.sound.apps.keys().cloned().collect(),
            keys: *self.keyboard.access().borrow(),
            website_icons: *self.websites.changes().borrow(),
        }
    }

    fn publish(&self) {
        let status = self.status();
        self.changes.send_if_modified(|published| {
            let changed = *published != status;
            *published = status;
            changed
        });
    }
}

async fn load_cover(url: String) -> Done {
    let mut loaded = art::load(url.clone()).await;
    if loaded.is_err() {
        sleep(COVER_AGAIN).await;
        loaded = art::load(url.clone()).await;
    }
    let png = loaded
        .inspect_err(|error| tracing::debug!(%error, "no cover"))
        .ok();
    Done::Loaded { url, png }
}

fn profile<'a>(deck: &'a Deck, devices: &Devices, phone: Fingerprint) -> &'a Profile {
    chosen(deck, devices.phone(phone).and_then(|phone| phone.profile))
}

/// The wanted profile, or the first one: every valid deck has one.
fn chosen(deck: &Deck, wanted: Option<ProfileId>) -> &Profile {
    wanted
        .and_then(|id| deck.profile(id))
        .unwrap_or(&deck.profiles[0])
}

fn reply<T>(answer: Answer<T>, result: Result<T, String>) {
    // Whoever asked may have given up waiting.
    let _ = answer.send(result);
}
