//! Opening, using and closing the dialogs.

use iced::Task;
use iced::advanced::widget::operate;
use iced::advanced::widget::operation::focusable::unfocus;
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::widget::operation::{self, AbsoluteOffset};
use temoto_deck::{Component, ComponentId, FollowedApp, IconSource, Step, Style};

use super::app::{App, Chooser, Dialog, Link, Message, choose_file};
use super::devices::{self, Devices};
use super::draft::{Draft, Edit, Field};
use super::steps::Slot;
use super::view::pickers;
use crate::service::request::Status;

/// The search field of a dialog.
pub const DIALOG_SEARCH: &str = "dialog-search";
/// The list below it.
pub const DIALOG_LIST: &str = "dialog-list";
/// How many rows stay visible above the one that the keys are at.
const ROWS_ABOVE: usize = 4;

/// What an app is chosen for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppFor {
    Press(Slot),
    /// The shown page, which then follows the app.
    Page,
}

impl<T: Into<Slot>> From<T> for AppFor {
    fn from(slot: T) -> Self {
        Self::Press(slot.into())
    }
}

fn scroll_to_row(row: usize, height: f32) -> Task<Message> {
    #[expect(clippy::cast_precision_loss, reason = "a few hundred rows")]
    let y = row.saturating_sub(ROWS_ABOVE) as f32 * height;
    operation::scroll_to(
        DIALOG_LIST,
        AbsoluteOffset {
            x: None,
            y: Some(y),
        },
    )
}

impl App {
    pub fn update_dialog(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ChooseApp(of) => {
                self.dialog = Some(Dialog::Apps(of, Chooser::default()));
                Task::batch([self.draw_dialog(), operation::focus(DIALOG_SEARCH)])
            }
            Message::ChooseIcon(of) => {
                self.dialog = Some(Dialog::Icons(of, Chooser::default()));
                operation::focus(DIALOG_SEARCH)
            }
            Message::NewPage => {
                self.dialog = Some(Dialog::Pages(Chooser::default()));
                Task::none()
            }
            Message::PageChosen(template) => {
                self.dialog = None;
                self.edit(template.map_or(Edit::AddPage, Edit::AddPageFrom))
            }
            Message::SearchDialog(text) => {
                if let Some(Dialog::Apps(_, chooser) | Dialog::Icons(_, chooser)) = &mut self.dialog
                {
                    chooser.search = text;
                    chooser.at = 0;
                }
                scroll_to_row(0, 0.0)
            }
            Message::AppChosen(app) => match self.dialog.take() {
                Some(Dialog::Apps(AppFor::Press(slot), _)) => self
                    .change_component(slot.component, |component| {
                        slot.filled(&component, Step::App { id: app })
                    }),
                Some(Dialog::Apps(AppFor::Page, _)) => self.follow_app(app),
                _ => Task::none(),
            },
            Message::IconChosen(icon) => match self.dialog.take() {
                Some(Dialog::Icons(of, _)) => self.set_icon(of, icon),
                _ => Task::none(),
            },
            Message::ChooseFile => match self.dialog.take() {
                Some(Dialog::Icons(of, _)) => choose_file(of),
                _ => Task::none(),
            },
            Message::FileChosen(of, Ok(Some(path))) => self.set_icon(of, IconSource::File(path)),
            Message::FileChosen(_, Err(error)) => self.warn(error),
            Message::OpenDevices { pair } => self.open_devices(pair),
            Message::Devices(message) => self.update_devices(message),
            Message::CloseDialog => match self.dialog.take() {
                Some(Dialog::Devices(devices)) if devices.code.is_some() => self.close_pairing(),
                _ => Task::none(),
            },
            _ => Task::none(),
        }
    }

    /// The arrows move through a list while its search field may still be typed into.
    pub fn press_dialog_key(&mut self, key: &Key, modifiers: Modifiers) -> Task<Message> {
        match key.as_ref() {
            Key::Named(Named::Escape) => self.update(Message::CloseDialog),
            Key::Named(Named::Enter) => match self.highlighted() {
                Some(choose) => self.update(choose),
                None => Task::none(),
            },
            Key::Character("z" | "Z" | "y") if modifiers.command() => {
                // What is typed for the status is not in the deck yet.
                let is_in_deck = matches!(
                    self.dialog,
                    Some(Dialog::Script(
                        Field::Script(_) | Field::Text(_) | Field::Step(..),
                        _
                    ))
                );
                let is_undo = key.as_ref() == Key::Character("z") && !modifiers.shift();
                match (is_in_deck, is_undo) {
                    (false, _) => Task::none(),
                    (true, true) => self.update(Message::Undo),
                    (true, false) => self.update(Message::Redo),
                }
            }
            Key::Named(Named::ArrowDown) => self.step(0, 1),
            Key::Named(Named::ArrowUp) => self.step(0, -1),
            Key::Named(Named::ArrowRight) => self.step(1, 0),
            Key::Named(Named::ArrowLeft) => self.step(-1, 0),
            Key::Character(letter) if !modifiers.command() => {
                self.search_on(|search| search + letter)
            }
            Key::Named(Named::Space) => self.search_on(|search| search + " "),
            Key::Named(Named::Backspace) => self.search_on(|mut search| {
                search.pop();
                search
            }),
            _ => Task::none(),
        }
    }

    fn step(&mut self, across: isize, down: isize) -> Task<Message> {
        let count = self.choices();
        let (chooser, columns, height) = match &mut self.dialog {
            Some(Dialog::Apps(_, chooser)) => (chooser, 1, pickers::ROW),
            Some(Dialog::Icons(_, chooser)) => (chooser, pickers::COLUMNS, pickers::ICON),
            Some(Dialog::Pages(chooser)) => (chooser, 1, 0.0),
            _ => return Task::none(),
        };
        if count == 0 || (columns == 1 && across != 0) {
            return Task::none();
        }
        let is_grid = columns > 1;
        if is_grid && down < 0 && chooser.at < columns {
            return operation::focus(DIALOG_SEARCH);
        }
        let by = across + down * columns.cast_signed();
        chooser.at = chooser.at.saturating_add_signed(by).min(count - 1);
        let scroll = scroll_to_row(chooser.at / columns, height);
        if is_grid {
            // The search field would keep the keys that go left and right for itself.
            Task::batch([scroll, operate(unfocus())])
        } else {
            scroll
        }
    }

    /// Goes back to typing.
    fn search_on(&mut self, typed: impl FnOnce(String) -> String) -> Task<Message> {
        let Some(Dialog::Apps(_, chooser) | Dialog::Icons(_, chooser)) = &self.dialog else {
            return Task::none();
        };
        let search = typed(chooser.search.clone());
        Task::batch([
            self.update(Message::SearchDialog(search)),
            operation::focus(DIALOG_SEARCH),
            operation::move_cursor_to_end(DIALOG_SEARCH),
        ])
    }

    fn follow_app(&mut self, app: String) -> Task<Message> {
        let Some(draft) = &self.draft else {
            return Task::none();
        };
        let mut apps = draft.page().apps.clone();
        let app = FollowedApp::from(app);
        if !apps.contains(&app) {
            apps.push(app);
        }
        self.edit(Edit::FollowApps(apps, None))
    }

    fn set_icon(&mut self, of: ComponentId, icon: IconSource) -> Task<Message> {
        self.change_component(of, |component| Component {
            style: Style {
                icon: Some(icon),
                ..component.style
            },
            ..component
        })
    }

    fn change_component(
        &mut self,
        id: ComponentId,
        change: impl FnOnce(Component) -> Component,
    ) -> Task<Message> {
        let deck = self.draft.as_ref().map(Draft::deck);
        match deck.and_then(|deck| deck.component(id)).cloned() {
            Some(component) => self.edit(Edit::Change(change(component), None)),
            None => Task::none(),
        }
    }

    pub fn open_devices(&mut self, pair: bool) -> Task<Message> {
        if matches!(self.link, Link::Starting) {
            self.wants_pairing = self.wants_pairing || pair;
        }
        if !matches!(self.dialog, Some(Dialog::Devices(_))) {
            self.dialog = Some(Dialog::Devices(Devices::new()));
        }
        let has_code =
            matches!(&self.dialog, Some(Dialog::Devices(devices)) if devices.code.is_some());
        if pair && !has_code && matches!(self.link, Link::Running(_)) {
            self.update_devices(devices::Message::OpenPairing)
        } else {
            Task::none()
        }
    }

    fn close_pairing(&mut self) -> Task<Message> {
        self.ask(|client| async move { client.close_pairing().await })
    }

    pub fn with_status(&mut self, status: Status) -> Task<Message> {
        let before = std::mem::replace(&mut self.status, status);
        let is_known = |fingerprint: &str| {
            let mut phones = before.phones.iter();
            phones.any(|phone| phone.fingerprint == fingerprint)
        };
        let mut phones = self.status.phones.iter();
        let new = phones.find(|phone| before.pairing && !is_known(&phone.fingerprint));
        let paired = new.map(|phone| format!("{} is paired.", phone.name));
        if before.pairing
            && !self.status.pairing
            && let Some(Dialog::Devices(devices)) = &mut self.dialog
        {
            if paired.is_some() {
                devices.close_pairing();
            } else {
                devices.end_pairing();
            }
        }
        // The question must not wait behind a closed dialog.
        let asks =
            self.status.comparing.is_some() && !matches!(self.dialog, Some(Dialog::Devices(_)));
        if asks {
            self.dialog = Some(Dialog::Devices(Devices::new()));
        }
        let icons = if self.status.website_icons == before.website_icons {
            Task::none()
        } else {
            self.pictures.forget_websites();
            self.draw_deck()
        };
        match paired {
            Some(text) => Task::batch([icons, self.toast(text, false, false)]),
            None => icons,
        }
    }

    fn update_devices(&mut self, message: devices::Message) -> Task<Message> {
        use devices::Message as Of;
        let Some(Dialog::Devices(devices)) = &mut self.dialog else {
            return match message {
                Of::PairingOpened(Ok(_)) => self.close_pairing(),
                _ => Task::none(),
            };
        };
        match message {
            Of::OpenPairing => {
                let Link::Running(client) = self.link.clone() else {
                    return self.warn("Temoto's service is not running.".to_owned());
                };
                Task::future(async move {
                    let offer = client.open_pairing().await;
                    let offer = offer.map_err(|error| error.to_string());
                    Message::Devices(Of::PairingOpened(offer))
                })
            }
            Of::PairingOpened(Ok(offer)) => {
                devices.show_code(&offer);
                Task::none()
            }
            Of::PairingOpened(Err(error)) => {
                devices.close_pairing();
                self.warn(error)
            }
            Of::PairOverUsb(_) if !matches!(self.link, Link::Running(_)) => {
                self.warn("Temoto's service is not running.".to_owned())
            }
            Of::PairOverUsb(phone) => {
                devices.cable = Some(phone.clone());
                let is_on = self.status.usb.iter().any(|usb| usb.serial == phone.serial);
                let turn_on = if is_on {
                    Task::none()
                } else {
                    self.update_devices(Of::UseUsb(phone, true))
                };
                Task::batch([turn_on, self.update_devices(Of::OpenPairing)])
            }
            Of::PairByCode => {
                devices.cable = None;
                Task::none()
            }
            Of::ClosePairing => {
                devices.close_pairing();
                self.close_pairing()
            }
            Of::Answer { digits, same } => {
                self.ask(|client| async move { client.answer_digits(&digits, same).await })
            }
            Of::AskToForget(phone) => {
                devices.forgetting = phone;
                Task::none()
            }
            Of::Forget(phone) => {
                devices.forgetting = None;
                self.ask(|client| async move { client.forget(&phone).await })
            }
            Of::SetProfile(phone, profile) => {
                self.ask(move |client| async move { client.set_profile(&phone, profile).await })
            }
            Of::UseUsb(phone, on) => {
                self.ask(move |client| async move { client.use_usb(&phone, on).await })
            }
            Of::Plugged(phones) => {
                devices.plugged = phones;
                Task::none()
            }
            Of::InstallRule => {
                devices.is_installing = true;
                devices::install_rule(&self.status).map(Message::Devices)
            }
            Of::RuleInstalled(result) => {
                devices.is_installing = false;
                // The password may have taken most of the time there is to pair.
                let again = if result.is_ok() && devices.cable.is_some() {
                    self.update_devices(Of::OpenPairing)
                } else {
                    Task::none()
                };
                Task::batch([self.report(result), again])
            }
            Of::Update(message) => self.update_itself(message),
            Of::Autostart(on) => {
                let result = devices.set_autostart(on);
                self.report(result)
            }
        }
    }
}
