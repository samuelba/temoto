//! Opening, using and closing the dialogs.

use iced::Task;
use iced::widget::operation;
use temoto_deck::{Component, ComponentId, IconSource, Kind, Style};

use super::app::{App, Dialog, Link, Message, choose_file};
use super::devices::{self, Devices};
use super::draft::{Draft, Edit};
use crate::service::request::Status;

/// The search field of a dialog.
pub const DIALOG_SEARCH: &str = "dialog-search";

impl App {
    pub fn update_dialog(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ChooseApp(of) => {
                let search = String::new();
                self.dialog = Some(Dialog::Apps { of, search });
                Task::batch([self.draw_dialog(), operation::focus(DIALOG_SEARCH)])
            }
            Message::ChooseIcon(of) => {
                let search = String::new();
                self.dialog = Some(Dialog::Icons { of, search });
                operation::focus(DIALOG_SEARCH)
            }
            Message::SearchDialog(text) => {
                if let Some(Dialog::Apps { search, .. } | Dialog::Icons { search, .. }) =
                    &mut self.dialog
                {
                    *search = text;
                }
                Task::none()
            }
            Message::AppChosen(app) => {
                let Some(Dialog::Apps { of, .. }) = self.dialog.take() else {
                    return Task::none();
                };
                self.change_component(of, |component| Component {
                    kind: Kind::App { id: app },
                    ..component
                })
            }
            Message::IconChosen(icon) => match self.dialog.take() {
                Some(Dialog::Icons { of, .. }) => self.set_icon(of, icon),
                _ => Task::none(),
            },
            Message::ChooseFile => match self.dialog.take() {
                Some(Dialog::Icons { of, .. }) => choose_file(of),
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
        if !self.status.pairing
            && let Some(Dialog::Devices(devices)) = &mut self.dialog
        {
            devices.close_pairing();
        }
        // The question must not wait behind a closed dialog.
        let asks =
            self.status.comparing.is_some() && !matches!(self.dialog, Some(Dialog::Devices(_)));
        if asks {
            self.dialog = Some(Dialog::Devices(Devices::new()));
        }
        match paired {
            Some(text) => self.toast(text, false, false),
            None => Task::none(),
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
            Of::PairingOpened(Err(error)) => self.warn(error),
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
                self.report(result)
            }
            Of::Autostart(on) => {
                let result = devices.set_autostart(on);
                self.report(result)
            }
        }
    }
}
