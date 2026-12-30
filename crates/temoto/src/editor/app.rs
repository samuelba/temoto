//! The editor's state, and how it changes.

use std::time::Duration;

use iced::advanced::widget::operate;
use iced::advanced::widget::operation::focusable::count;
use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::{operation, text_editor};
use iced::{Point, Size, Subscription, Task, Theme, window};
use temoto_deck::{ComponentId, Deck, IconSource, Kind, PageId, ProfileId};
use temoto_system::apps::App as DesktopApp;
use temoto_system::battery::Battery;
use temoto_system::metrics::{Choices, Meter};
use temoto_system::{battery, media};
use temoto_ui::hsv::Hsv;
use temoto_ui::{Palette, Scheme};
use zbus::Connection;

use super::devices::{self, Devices};
use super::dialogs::AppFor;
use super::draft::{Clip, Draft, Edit, Field};
use super::keys::{self, Recorded};
use super::pictures::{self, Drawn, Pictures};
use super::scripts::{Script, Scripts};
use super::steps::Slot;
use super::updates::{self, Updates};
use super::{backups, board, service, source, style, transfer};
use crate::desktop::ipc::{Client, ClientError};
use crate::desktop::window::Present;
use crate::desktop::{activation, appearance, launch, portal};
use crate::service::request::Status;
use crate::storage::{Backup, Geometry, Storage};
use crate::templates::Template;

pub const SEARCH: &str = "search";
const TOAST_STAYS: Duration = Duration::from_secs(6);
const LAST_SAVE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
pub enum Link {
    Starting,
    Running(Client),
    Gone(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    New,
    Yours,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Carried {
    New(Kind),
    Yours(ComponentId),
}

/// Something on its way from the library to the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Carry {
    pub what: Carried,
    pub at: Point,
    pub over: Option<(u8, u8)>,
}

#[derive(Debug, Clone)]
pub enum Dialog {
    Devices(Devices),
    Apps(AppFor, Chooser),
    Icons(ComponentId, Chooser),
    /// What a new page starts with.
    Pages(Chooser),
    /// A command or a text, with more room to write it.
    Script(Field, Script),
}

/// A list to choose from.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Chooser {
    pub search: String,
    /// The entry that the keys are at.
    pub at: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    number: u32,
    pub text: String,
    pub is_error: bool,
    /// Whether it tells of a change that can be undone.
    pub can_undo: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    Service(service::Event),
    StartService,
    Saved(Box<Deck>, Result<(), String>),
    Done(Result<(), String>),
    Edit(Box<Edit>),
    Undo,
    Redo,
    OpenProfile(ProfileId),
    OpenPage(PageId),
    Select(Option<ComponentId>),
    Board(board::Touch),
    Carry(Carried, source::Touch),
    OpenTab(Tab),
    Search(String),
    /// Text that only counts once it makes sense, such as a length of time or a color.
    Typed(Field, String),
    /// What is done in the editor of a command or a text.
    Write(Field, text_editor::Action),
    OpenScript(Field),
    UseScript(Field),
    OpenColor(Option<(Field, Hsv)>),
    PickColor(Field, Hsv),
    ClearColor(Field),
    ChooseApp(AppFor),
    ChooseIcon(ComponentId),
    NewPage,
    /// Nothing for an empty page.
    PageChosen(Option<Template>),
    SearchDialog(String),
    AppChosen(String),
    IconChosen(IconSource),
    ChooseFile,
    FileChosen(ComponentId, Result<Option<std::path::PathBuf>, String>),
    OpenDevices {
        pair: bool,
    },
    Update(updates::Message),
    Transfer(transfer::Message),
    Backups(backups::Message),
    Try(ComponentId),
    Tried(Result<(), String>),
    /// Whether the next keys are for the shortcut there.
    Record(Option<Slot>),
    Recorded(Recorded),
    AllowKeys,
    AllowPointer,
    Devices(devices::Message),
    CloseDialog,
    AppsFound(Vec<DesktopApp>),
    Drawn(Drawn),
    PlayersFound(Vec<String>),
    BatteriesFound(Vec<Battery>),
    SensorsFound(Choices),
    Scheme(Scheme),
    Key(Key, Modifiers),
    Nudge((i16, i16), bool),
    Present(Present),
    Resized(window::Id, Size),
    Shaped(Size, bool),
    CloseRequested(window::Id),
    /// The last change could not be saved, with the reason.
    KeptOpen(String),
    ToastExpired(u32),
    DismissToast,
}

#[derive(Debug)]
pub struct App {
    pub palette: Palette,
    pub theme: Theme,
    pub link: Link,
    pub status: Status,
    pub draft: Option<Draft>,
    /// What the service has, as far as the editor knows.
    pub saved: Option<Deck>,
    pub is_saving: bool,
    pub pictures: Pictures,
    pub players: Vec<String>,
    pub batteries: Vec<Battery>,
    /// The disks and fans to choose from.
    pub sensors: Choices,
    pub tab: Tab,
    pub search: String,
    pub typed: Option<(Field, String)>,
    pub scripts: Scripts,
    pub color: Option<(Field, Hsv)>,
    pub drag: Option<board::Dragged>,
    pub carry: Option<Carry>,
    /// What was copied. It stays in here, as commands and texts may be private.
    pub clip: Option<Clip>,
    pub dialog: Option<Dialog>,
    pub updates: Updates,
    /// Earlier versions of the deck, the latest first.
    pub backups: Vec<Backup>,
    /// What runs because the user wants to see whether it works.
    pub trying: Option<ComponentId>,
    /// The shortcut that waits for its keys.
    pub recording: Option<Slot>,
    pub toast: Option<Toast>,
    toasts: u32,
    /// Whether to get ready to pair as soon as the service answers.
    pub wants_pairing: bool,
    pub geometry: Geometry,
    pub storage: Option<Storage>,
    /// Whether the user was told that closing loses changes.
    pub may_discard: bool,
}

impl App {
    pub fn new(wants_pairing: bool, storage: Option<Storage>) -> (Self, Task<Message>) {
        let palette = Palette::DARK;
        let geometry = storage.as_ref().map(Storage::window).unwrap_or_default();
        let pictures = Pictures::new(storage.as_ref().map(Storage::website_icons));
        let app = Self {
            palette,
            theme: style::theme(palette),
            link: Link::Starting,
            status: Status::default(),
            draft: None,
            saved: None,
            is_saving: false,
            pictures,
            players: Vec::new(),
            batteries: Vec::new(),
            sensors: Choices::default(),
            tab: Tab::New,
            search: String::new(),
            typed: None,
            scripts: Scripts::default(),
            color: None,
            drag: None,
            carry: None,
            clip: None,
            dialog: None,
            updates: Updates::new(),
            backups: Vec::new(),
            trying: None,
            recording: None,
            toast: None,
            toasts: 0,
            wants_pairing,
            geometry,
            storage,
            may_discard: false,
        };
        let look = Task::batch([
            pictures::find_apps().map(Message::AppsFound),
            Task::perform(players(), Message::PlayersFound),
            Task::perform(batteries(), Message::BatteriesFound),
            Task::perform(sensors(), Message::SensorsFound),
        ]);
        (app, look)
    }

    pub fn theme(&self) -> Theme {
        self.theme.clone()
    }

    fn look_for_sensors(&self) -> Task<Message> {
        let selected = self.draft.as_ref().and_then(Draft::selected);
        match selected.map(|component| &component.kind) {
            Some(Kind::System { metric, .. }) if metric.has_devices() => {
                Task::perform(sensors(), Message::SensorsFound)
            }
            _ => Task::none(),
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut all = vec![
            Subscription::run(service::follow).map(Message::Service),
            Subscription::run(crate::desktop::window::presents).map(Message::Present),
            Subscription::run(appearance::changes).map(Message::Scheme),
            window::resize_events().map(|(id, size)| Message::Resized(id, size)),
            window::close_requests().map(Message::CloseRequested),
            if self.is_recording() {
                keyboard::listen().filter_map(|event| keys::record(event).map(Message::Recorded))
            } else {
                keyboard::listen().filter_map(|event| match event {
                    keyboard::Event::KeyPressed { key, modifiers, .. } => {
                        Some(Message::Key(key, modifiers))
                    }
                    _ => None,
                })
            },
        ];
        if matches!(self.dialog, Some(Dialog::Devices(_))) {
            all.push(devices::plugged().map(Message::Devices));
        }
        Subscription::batch(all)
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.handle(message);
        self.follow_scripts();
        task
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Service(event) => self.hear(event),
            Message::StartService => Task::perform(launch::serve(), |started| {
                Message::Done(started.map_err(|error| error.to_string()))
            }),
            Message::Saved(deck, result) => self.saved(*deck, result),
            Message::Done(result) => self.report(result),
            Message::Edit(edit) => {
                self.typed = None;
                self.recording = None;
                self.edit(*edit)
            }
            Message::Undo => self.change_draft(Draft::undo),
            Message::Redo => self.change_draft(Draft::redo),
            Message::OpenProfile(id) => self.change_draft(|draft| draft.open_profile(id)),
            Message::OpenPage(id) => self.change_draft(|draft| draft.open_page(id)),
            Message::Select(id) => {
                self.recording = None;
                let shown = self.change_draft(|draft| draft.select(id));
                Task::batch([shown, self.look_for_sensors()])
            }
            Message::Board(touch) => self.touch_board(touch),
            Message::Carry(what, touch) => self.carry(what, touch),
            Message::OpenTab(tab) => {
                self.tab = tab;
                Task::none()
            }
            Message::Search(search) => {
                self.search = search;
                Task::none()
            }
            Message::Typed(field, text) => self.typed(field, text),
            Message::Write(field, action) => self.write(field, action),
            Message::OpenScript(field) => self.open_script(field),
            Message::UseScript(field) => self.use_script(field),
            Message::OpenColor(color) => {
                self.color = color;
                self.typed = None;
                Task::none()
            }
            Message::PickColor(field, hsv) => self.pick_color(field, hsv),
            Message::ClearColor(field) => self.clear_color(field),
            Message::AppsFound(_)
            | Message::Drawn(_)
            | Message::PlayersFound(_)
            | Message::BatteriesFound(_)
            | Message::SensorsFound(_) => self.find(message),
            Message::ToastExpired(number) => {
                self.toast.take_if(|toast| toast.number == number);
                Task::none()
            }
            Message::DismissToast => {
                self.toast = None;
                Task::none()
            }
            Message::Update(message) => self.update_itself(message),
            Message::Transfer(message) => self.transfer(message),
            Message::Backups(message) => self.go_back(message),
            Message::Try(id) => self.try_out(id),
            Message::Tried(result) => self.tried(result),
            Message::Record(slot) => {
                self.recording = slot;
                Task::none()
            }
            Message::Recorded(recorded) => self.recorded(recorded),
            Message::AllowKeys => self.ask(|client| async move { client.allow_keys().await }),
            Message::AllowPointer => self.allow_pointer(),
            Message::ChooseApp(_)
            | Message::ChooseIcon(_)
            | Message::NewPage
            | Message::PageChosen(_)
            | Message::SearchDialog(_)
            | Message::AppChosen(_)
            | Message::IconChosen(_)
            | Message::ChooseFile
            | Message::FileChosen(..)
            | Message::OpenDevices { .. }
            | Message::Devices(_)
            | Message::CloseDialog => self.update_dialog(message),
            Message::Scheme(_)
            | Message::Key(..)
            | Message::Nudge(..)
            | Message::Present(_)
            | Message::Resized(..)
            | Message::Shaped(..)
            | Message::CloseRequested(_)
            | Message::KeptOpen(_) => self.update_window(message),
        }
    }

    /// Takes over what was looked for on this computer.
    fn find(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::AppsFound(apps) => {
                self.pictures = std::mem::take(&mut self.pictures).with_apps(apps);
                self.draw_dialog()
            }
            Message::Drawn(drawn) => {
                self.pictures = std::mem::take(&mut self.pictures).with_drawn(drawn);
                Task::none()
            }
            Message::PlayersFound(players) => {
                self.players = players;
                Task::none()
            }
            Message::BatteriesFound(batteries) => {
                self.batteries = batteries;
                Task::none()
            }
            Message::SensorsFound(sensors) => {
                self.sensors = sensors;
                Task::none()
            }
            _ => Task::none(),
        }
    }

    fn update_window(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Scheme(scheme) => {
                self.palette = Palette::of(scheme);
                self.theme = style::theme(self.palette);
                Task::none()
            }
            Message::Key(key, modifiers) => self.press_key(&key, modifiers),
            Message::Nudge(by, resizes) => self.nudge(by, resizes),
            Message::Present(present) => {
                let pair = if present.pair {
                    self.open_devices(true)
                } else {
                    Task::none()
                };
                Task::batch([raise(present.token), pair])
            }
            Message::Resized(id, size) => {
                window::is_maximized(id).map(move |maximized| Message::Shaped(size, maximized))
            }
            Message::Shaped(size, maximized) => {
                self.geometry = self.geometry.resized(size.width, size.height, maximized);
                Task::none()
            }
            Message::CloseRequested(id) => self.close(id),
            Message::KeptOpen(reason) => self.keep_open(&reason),
            _ => Task::none(),
        }
    }

    /// Closes once the last change is with the service. If it cannot be, only when asked again.
    fn close(&mut self, id: window::Id) -> Task<Message> {
        self.leave(move || window::close(id))
    }

    /// Like closing the window, but goes on as the installed version.
    pub fn reopen(&mut self) -> Task<Message> {
        self.leave(|| Task::done(Message::Update(updates::Message::Replace)))
    }

    fn leave(&mut self, go: impl Fn() -> Task<Message> + Send + 'static) -> Task<Message> {
        if let Some(storage) = &self.storage
            && let Err(error) = storage.save_window(&self.geometry)
        {
            tracing::warn!(%error, "the size of the window is not kept");
        }
        let deck = self.draft.as_ref().map(Draft::deck);
        let unsaved = deck.filter(|_| self.is_saving || self.unsaved().is_some());
        let Link::Running(client) = &self.link else {
            return if unsaved.is_none() || self.may_discard {
                go()
            } else {
                self.keep_open("Temoto's service is not running")
            };
        };
        let (client, unsaved) = (client.clone(), unsaved.cloned());
        let is_pairing =
            matches!(&self.dialog, Some(Dialog::Devices(devices)) if devices.code.is_some());
        let may_discard = self.may_discard;
        let last = async move {
            if is_pairing {
                client.close_pairing().await?;
            }
            match unsaved {
                Some(deck) => client.set_deck(&deck).await,
                None => Ok(()),
            }
        };
        Task::future(tokio::time::timeout(LAST_SAVE, last)).then(move |done| match done {
            Ok(Err(error)) if !may_discard => Task::done(Message::KeptOpen(error.to_string())),
            Err(_) if !may_discard => Task::done(Message::KeptOpen("no answer".to_owned())),
            _ => go(),
        })
    }

    fn keep_open(&mut self, reason: &str) -> Task<Message> {
        self.may_discard = true;
        self.warn(format!(
            "Your last changes are not saved: {reason}. Try again to lose them."
        ))
    }

    fn hear(&mut self, event: service::Event) -> Task<Message> {
        match event {
            service::Event::Connected(connected) => {
                self.link = Link::Running(connected.client.clone());
                self.is_saving = false;
                let new_status = self.with_status(connected.status.clone());
                let deck = &connected.deck;
                // Changes made while the service was away are kept.
                let keeps = self.draft.is_some()
                    && (self.unsaved().is_some() || self.saved.as_ref() == Some(deck));
                if !keeps {
                    self.draft = match &self.draft {
                        Some(draft) => draft.reloaded(deck.clone()),
                        None => Draft::new(deck.clone()),
                    };
                }
                self.saved = Some(deck.clone());
                let open = if std::mem::take(&mut self.wants_pairing) {
                    self.open_devices(true)
                } else {
                    Task::none()
                };
                Task::batch([
                    new_status,
                    self.draw_deck(),
                    self.save(),
                    self.find_backups(),
                    open,
                ])
            }
            service::Event::Status(status) => self.with_status(*status),
            service::Event::Gone(reason) => {
                self.link = Link::Gone(reason);
                self.status = Status::default();
                if let Some(Dialog::Devices(devices)) = &mut self.dialog {
                    devices.close_pairing();
                }
                Task::none()
            }
        }
    }

    /// The deck, if the service does not have it yet.
    pub fn unsaved(&self) -> Option<&Deck> {
        let deck = self.draft.as_ref()?.deck();
        (self.saved.as_ref() != Some(deck)).then_some(deck)
    }

    /// Sends the deck to the service, one version at a time.
    pub fn save(&mut self) -> Task<Message> {
        let Link::Running(client) = &self.link else {
            return Task::none();
        };
        if self.is_saving {
            return Task::none();
        }
        let Some(deck) = self.unsaved().cloned() else {
            return Task::none();
        };
        self.is_saving = true;
        let client = client.clone();
        Task::future(async move {
            let result = client.set_deck(&deck).await;
            Message::Saved(Box::new(deck), result.map_err(|error| error.to_string()))
        })
    }

    fn saved(&mut self, deck: Deck, result: Result<(), String>) -> Task<Message> {
        self.is_saving = false;
        match result {
            Ok(()) => {
                self.saved = Some(deck);
                if std::mem::take(&mut self.may_discard) {
                    self.toast = None;
                }
                Task::batch([self.save(), self.find_backups()])
            }
            Err(error) => self.warn(format!("Not saved: {error}")),
        }
    }

    pub fn draw_deck(&mut self) -> Task<Message> {
        match &self.draft {
            Some(draft) => self.pictures.draw_deck(draft.deck()).map(Message::Drawn),
            None => Task::none(),
        }
    }

    /// Asks the running service for something, and only tells when it fails.
    pub fn ask<F>(&mut self, question: impl FnOnce(Client) -> F) -> Task<Message>
    where
        F: Future<Output = Result<(), ClientError>> + Send + 'static,
    {
        let Link::Running(client) = &self.link else {
            return self.warn("Temoto's service is not running.".to_owned());
        };
        let answer = question(client.clone());
        Task::future(async move { Message::Done(answer.await.map_err(|error| error.to_string())) })
    }

    pub fn report(&mut self, result: Result<(), String>) -> Task<Message> {
        match result {
            Ok(()) => Task::none(),
            Err(error) => self.warn(error),
        }
    }

    pub fn warn(&mut self, text: String) -> Task<Message> {
        self.toast(text, true, false)
    }

    pub fn toast(&mut self, text: String, is_error: bool, can_undo: bool) -> Task<Message> {
        self.toasts = self.toasts.wrapping_add(1);
        let number = self.toasts;
        self.toast = Some(Toast {
            number,
            text,
            is_error,
            can_undo,
        });
        Task::future(async move {
            tokio::time::sleep(TOAST_STAYS).await;
            Message::ToastExpired(number)
        })
    }

    fn press_key(&mut self, key: &Key, modifiers: Modifiers) -> Task<Message> {
        if modifiers.command() && key.as_ref() == Key::Character("q") {
            return window::latest().and_then(|id| Task::done(Message::CloseRequested(id)));
        }
        if self.dialog.is_some() {
            return self.press_dialog_key(key, modifiers);
        }
        if self.drag.is_some() || self.carry.is_some() {
            return Task::none();
        }
        match key.as_ref() {
            Key::Character("z" | "Z") if modifiers.command() && modifiers.shift() => {
                self.update(Message::Redo)
            }
            Key::Character("z") if modifiers.command() => self.update(Message::Undo),
            Key::Character("y") if modifiers.command() => self.update(Message::Redo),
            Key::Character("f") if modifiers.command() => operation::focus(SEARCH),
            Key::Character("d") if modifiers.command() => self.with_selected(Edit::Duplicate),
            Key::Character("c") if modifiers.command() => {
                self.copy();
                Task::none()
            }
            Key::Character("x") if modifiers.command() && !self.placed().is_empty() => {
                self.copy();
                self.with_placed(Edit::Cut)
            }
            Key::Character("v") if modifiers.command() => self.paste(),
            Key::Character("a") if modifiers.command() => self.change_draft(Draft::select_page),
            Key::Named(Named::Delete | Named::Backspace) => self.with_placed(Edit::TakeOff),
            Key::Named(Named::Escape) => self.update(Message::Select(None)),
            Key::Named(Named::ArrowLeft) => nudge_unless_typing((-1, 0), modifiers.shift()),
            Key::Named(Named::ArrowRight) => nudge_unless_typing((1, 0), modifiers.shift()),
            Key::Named(Named::ArrowUp) => nudge_unless_typing((0, -1), modifiers.shift()),
            Key::Named(Named::ArrowDown) => nudge_unless_typing((0, 1), modifiers.shift()),
            _ => Task::none(),
        }
    }
}

/// Text fields leave some arrow keys to the window.
fn nudge_unless_typing(by: (i16, i16), resizes: bool) -> Task<Message> {
    operate(count()).then(move |fields| match fields.focused {
        Some(_) => Task::none(),
        None => Task::done(Message::Nudge(by, resizes)),
    })
}

/// Brings the window to the front. On Wayland that takes the activation token of whatever the
/// user clicked; without one the window asks for focus itself.
pub fn raise(token: Option<String>) -> Task<Message> {
    window::latest().and_then(move |id| {
        let Some(token) = token.clone() else {
            return window::gain_focus(id);
        };
        window::run(id, move |window| activation::activate(window, &token)).then(move |done| {
            if done {
                Task::none()
            } else {
                window::gain_focus(id)
            }
        })
    })
}

pub fn choose_file(of: ComponentId) -> Task<Message> {
    Task::perform(portal::open_picture(), move |chosen| {
        Message::FileChosen(of, chosen)
    })
}

async fn players() -> Vec<String> {
    let found = async { media::running(&Connection::session().await?).await };
    found
        .await
        .inspect_err(|error: &zbus::Error| tracing::debug!(%error, "no players"))
        .unwrap_or_default()
}

async fn batteries() -> Vec<Battery> {
    let found = async { battery::all(&Connection::system().await?).await };
    found
        .await
        .inspect_err(|error: &zbus::Error| tracing::debug!(%error, "no batteries"))
        .unwrap_or_default()
}

/// A disk may have been plugged in meanwhile.
async fn sensors() -> Choices {
    let found = tokio::task::spawn_blocking(|| Meter::default().choices()).await;
    found
        .inspect_err(|error| tracing::error!(%error, "cannot look for disks and fans"))
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
