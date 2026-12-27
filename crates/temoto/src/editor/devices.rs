//! The phones: pairing, their profiles, and USB.

mod pair;

use std::time::Duration;

use iced::futures::SinkExt as _;
use iced::widget::{Column, column, container, row, text};
use iced::{Alignment, Element, Length, Subscription, Task};
use temoto_deck::{Profile, ProfileId};
use temoto_link::hub::{UsbPhone, usb_phones};
use temoto_ui::icon::Icon;
use temoto_ui::widget::{icon_button, primary_button, secondary_button};
use temoto_ui::{Palette, space};

use super::pairing::Code;
use super::style;
use super::updates::{self, Updates};
use crate::desktop::{autostart, usb_rule};
use crate::service::request::{PhoneStatus, Status, Way};
use crate::storage::UsbDevice;

const LOOK_EVERY: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct Devices {
    pub code: Option<Code>,
    /// The phone that is being paired over USB.
    pub cable: Option<UsbDevice>,
    /// The time to pair ran out, or somebody declined.
    pub has_ended: bool,
    pub plugged: Vec<UsbPhone>,
    /// The phone that is removed if the user says so once more.
    pub forgetting: Option<String>,
    pub is_installing: bool,
    starts_with_desktop: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    OpenPairing,
    /// Turns USB on for this phone and leads through pairing it.
    PairOverUsb(UsbDevice),
    PairByCode,
    PairingOpened(Result<String, String>),
    ClosePairing,
    Answer {
        digits: String,
        same: bool,
    },
    AskToForget(Option<String>),
    Forget(String),
    SetProfile(String, ProfileId),
    UseUsb(UsbDevice, bool),
    Plugged(Vec<UsbPhone>),
    InstallRule,
    RuleInstalled(Result<(), String>),
    Autostart(bool),
    Update(updates::Message),
}

/// The phones on USB, looked at again and again.
pub fn plugged() -> Subscription<Message> {
    Subscription::run(|| {
        iced::stream::channel(1, async |mut found| {
            loop {
                match usb_phones().await {
                    Ok(phones) => {
                        let _ = found.send(Message::Plugged(phones)).await;
                    }
                    Err(error) => tracing::debug!(%error, "cannot look at USB"),
                }
                tokio::time::sleep(LOOK_EVERY).await;
            }
        })
    })
}

pub fn install_rule(status: &Status) -> Task<Message> {
    let rule = usb_rule::text(status.usb.iter().map(|usb| usb.serial.as_str()));
    Task::future(async move {
        let installed = tokio::task::spawn_blocking(move || {
            rule.and_then(|rule| usb_rule::install(&rule))
                .map_err(|error| format!("USB is not set up: {error}"))
        });
        let result = installed
            .await
            .unwrap_or_else(|error| Err(error.to_string()));
        Message::RuleInstalled(result)
    })
}

/// A profile in a list to choose from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice(ProfileId, String);

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

impl Devices {
    pub fn new() -> Self {
        Self {
            code: None,
            cable: None,
            has_ended: false,
            plugged: Vec::new(),
            forgetting: None,
            is_installing: false,
            starts_with_desktop: autostart::is_on(),
        }
    }

    pub fn show_code(&mut self, offer: &str) {
        self.code = Code::new(offer);
        self.has_ended = false;
    }

    pub fn close_pairing(&mut self) {
        self.code = None;
        self.cable = None;
        self.has_ended = false;
    }

    /// Pairing ended without a new phone. The way over USB stays open to try again.
    pub fn end_pairing(&mut self) {
        self.code = None;
        self.has_ended = true;
    }

    pub fn set_autostart(&mut self, on: bool) -> Result<(), String> {
        autostart::set(on).map_err(|error| format!("Not changed: {error}"))?;
        self.starts_with_desktop = on;
        Ok(())
    }

    pub fn view<'a>(
        &'a self,
        status: &'a Status,
        updates: &'a Updates,
        profiles: &'a [Profile],
        palette: Palette,
    ) -> Element<'a, Message> {
        let pairing = self.pairing(status, palette);
        let phones = status
            .phones
            .iter()
            .map(|phone| self.phone(phone, profiles, palette));
        let phones = Column::from_iter(phones).spacing(space::S);
        let autostart = style::switch(
            "Start with the desktop, so that phones connect by themselves",
            self.starts_with_desktop,
            palette,
            Message::Autostart,
        );
        let version = updates.section(&status.updates, palette);
        let computer = column![autostart, version.map(Message::Update)].spacing(space::M);
        let content = column![pairing]
            .push((!status.phones.is_empty()).then(|| section("Your phones", phones, palette)))
            .push(section("USB cable", self.usb(status, palette), palette))
            .push(section("This computer", computer, palette))
            .spacing(space::XL);
        style::scroll(content, palette).into()
    }

    fn phone<'a>(
        &'a self,
        phone: &'a PhoneStatus,
        profiles: &'a [Profile],
        palette: Palette,
    ) -> Element<'a, Message> {
        let (way, tone) = match phone.connected {
            Some(Way::Network) => ("Connected over the network", palette.success),
            Some(Way::Usb) => ("Connected over USB", palette.success),
            None => ("Not connected", palette.muted),
        };
        let name = column![
            text(&phone.name).size(style::TEXT).font(style::BOLD),
            text(way).size(style::SMALL).color(tone)
        ]
        .width(Length::Fill);
        let fingerprint = phone.fingerprint.clone();
        if self.forgetting.as_ref() == Some(&fingerprint) {
            let question = row![
                text("Remove it? It must pair again to connect.")
                    .size(style::TEXT)
                    .width(Length::Fill),
                secondary_button("Keep", palette, Message::AskToForget(None)),
                primary_button(
                    Icon::Delete,
                    "Remove",
                    palette,
                    Message::Forget(fingerprint)
                ),
            ];
            return card(question.spacing(space::S), palette);
        }
        let choices: Vec<Choice> = profiles
            .iter()
            .map(|profile| Choice(profile.id, profile_name(profile)))
            .collect();
        let chosen = choices
            .iter()
            .find(|choice| choice.0 == phone.profile)
            .cloned();
        let profile = style::choice(choices, chosen, "Profile", palette, {
            let fingerprint = fingerprint.clone();
            move |choice: Choice| Message::SetProfile(fingerprint.clone(), choice.0)
        });
        let forget = Message::AskToForget(Some(fingerprint));
        card(
            row![
                style::icon(Icon::Phone, 20.0, tone),
                name,
                container(profile).width(150),
                icon_button(Icon::Delete, "Remove", palette, false, Some(forget)),
            ]
            .spacing(space::M),
            palette,
        )
    }

    fn usb<'a>(&'a self, status: &'a Status, palette: Palette) -> Element<'a, Message> {
        let is_on = |serial: &str| status.usb.iter().any(|usb| usb.serial == serial);
        let plugged = self
            .plugged
            .iter()
            .map(|phone| (&phone.serial, &phone.name));
        let away = status.usb.iter().filter(|usb| {
            let mut plugged = self.plugged.iter();
            !plugged.any(|phone| phone.serial == usb.serial)
        });
        let all: Vec<_> = plugged
            .chain(away.map(|usb| (&usb.serial, &usb.name)))
            .collect();
        if all.is_empty() {
            return style::note(
                "Plug a phone in to use it without Wi-Fi. No USB debugging is needed.",
                palette,
            );
        }
        let switches = all.into_iter().map(|(serial, name)| {
            let device = UsbDevice {
                serial: serial.clone(),
                name: name.clone(),
            };
            style::switch(name, is_on(serial), palette, move |on| {
                Message::UseUsb(device.clone(), on)
            })
        });
        let mut content = Column::from_iter(switches).spacing(space::S);
        content = content.push(style::note(
            "While it is on, this phone's files cannot be reached over the cable.",
            palette,
        ));
        // While the phone is paired over USB, that is asked for there.
        let mut plugged = self.plugged.iter();
        let is_blocked = plugged.any(|phone| status.usb_blocked.contains(&phone.serial));
        if is_blocked && self.cable.is_none() {
            content = content.push(self.allow(palette));
        }
        content.into()
    }
}

pub fn profile_name(profile: &Profile) -> String {
    if profile.name.is_empty() {
        "Unnamed profile".to_owned()
    } else {
        profile.name.clone()
    }
}

fn section<'a>(
    title: &'a str,
    content: impl Into<Element<'a, Message>>,
    palette: Palette,
) -> Element<'a, Message> {
    column![style::caption(title, palette), content.into()]
        .spacing(space::S)
        .into()
}

fn card(content: iced::widget::Row<'_, Message>, palette: Palette) -> Element<'_, Message> {
    container(content.align_y(Alignment::Center))
        .padding(space::M)
        .width(Length::Fill)
        .style(style::group(palette))
        .into()
}
