//! The phones: pairing, their profiles, and USB.

use std::time::Duration;

use iced::futures::SinkExt as _;
use iced::widget::{Column, column, container, row, text};
use iced::{Alignment, Element, Font, Length, Subscription, Task};
use temoto_deck::{Profile, ProfileId};
use temoto_link::hub::{UsbPhone, usb_phones};
use temoto_ui::icon::Icon;
use temoto_ui::widget::{icon_button, primary_button, secondary_button};
use temoto_ui::{Palette, space};

use super::pairing::Code;
use super::style;
use super::updates::{self, Updates};
use crate::desktop::{autostart, usb_rule};
use crate::service::request::{Comparing, PhoneStatus, Status, Way};
use crate::storage::UsbDevice;

const LOOK_EVERY: Duration = Duration::from_secs(2);
const CODE: f32 = 236.0;

#[derive(Debug, Clone)]
pub struct Devices {
    pub code: Option<Code>,
    pub plugged: Vec<UsbPhone>,
    /// The phone that is removed if the user says so once more.
    pub forgetting: Option<String>,
    pub is_installing: bool,
    starts_with_desktop: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    OpenPairing,
    PairingOpened(Result<String, String>),
    ClosePairing,
    Answer { digits: String, same: bool },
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
            plugged: Vec::new(),
            forgetting: None,
            is_installing: false,
            starts_with_desktop: autostart::is_on(),
        }
    }

    pub fn show_code(&mut self, offer: &str) {
        self.code = Code::new(offer);
    }

    pub fn close_pairing(&mut self) {
        self.code = None;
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
        let pairing = match &status.comparing {
            Some(comparing) => compare(comparing, palette),
            None => self.pairing(palette),
        };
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

    fn pairing(&self, palette: Palette) -> Element<'_, Message> {
        let steps = |lines: [&'static str; 3]| {
            Column::from_iter(lines.into_iter().enumerate().map(|(index, line)| {
                row![
                    text(format!("{}", index + 1))
                        .size(style::TEXT)
                        .font(style::BOLD)
                        .color(palette.accent),
                    text(line).size(style::TEXT)
                ]
                .spacing(space::S)
                .into()
            }))
            .spacing(space::S)
        };
        let Some(code) = &self.code else {
            return row![
                column![
                    style::heading("Pair a phone or tablet"),
                    style::note(
                        "It needs the Temoto app, and to be on the same network.",
                        palette
                    )
                ]
                .spacing(space::XS)
                .width(Length::Fill),
                primary_button(Icon::Pair, "Show the code", palette, Message::OpenPairing)
            ]
            .align_y(Alignment::Center)
            .into();
        };
        let guide = column![
            style::heading("Pair a phone or tablet"),
            steps([
                "Open Temoto on the phone.",
                "Tap “Scan the code” and point it at this one.",
                "Done. The code works once, for two minutes.",
            ]),
            style::note(
                "No camera? Choose this computer in the app instead, and compare six digits.",
                palette
            ),
            secondary_button("Cancel", palette, Message::ClosePairing)
        ]
        .spacing(space::M)
        .width(Length::Fill);
        row![code.show(CODE), guide].spacing(space::XL).into()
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
        if !status.usb_blocked.is_empty() {
            let ask =
                "Linux does not let Temoto use this phone yet. That takes your password once.";
            let button: Element<'_, Message> = if self.is_installing {
                style::note("Waiting for your password…", palette)
            } else {
                primary_button(Icon::Secure, "Allow", palette, Message::InstallRule)
            };
            let note = text(ask).size(style::TEXT).width(Length::Fill);
            content = content.push(card(row![note, button].spacing(space::M), palette));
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

fn compare(comparing: &Comparing, palette: Palette) -> Element<'_, Message> {
    let answer = |same| Message::Answer {
        digits: comparing.digits.clone(),
        same,
    };
    let (left, right) = comparing.digits.split_at_checked(3).unwrap_or(("", ""));
    let question = format!("Does “{}” show these digits?", comparing.name);
    let digits = text(format!("{left} {right}"))
        .size(40)
        .font(Font::MONOSPACE)
        .color(palette.accent);
    column![
        text(question).size(15).font(style::BOLD),
        digits,
        style::note("If not, someone else may be trying to connect.", palette),
        row![
            secondary_button("No", palette, answer(false)),
            primary_button(Icon::Done, "Yes, pair it", palette, answer(true)),
        ]
        .spacing(space::S)
    ]
    .spacing(space::M)
    .align_x(Alignment::Center)
    .width(Length::Fill)
    .into()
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
