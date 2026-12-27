//! Leads through pairing a phone, by code or over the USB cable.

use iced::widget::{Column, column, row, text};
use iced::{Alignment, Element, Font, Length};
use temoto_link::hub::UsbPhone;
use temoto_ui::icon::Icon;
use temoto_ui::widget::{primary_button, secondary_button};
use temoto_ui::{Palette, space};

use super::super::style;
use super::{Devices, Message, card};
use crate::service::request::{Comparing, Status, Way};
use crate::storage::UsbDevice;

const CODE: f32 = 236.0;

impl Devices {
    pub(super) fn pairing<'a>(
        &'a self,
        status: &'a Status,
        palette: Palette,
    ) -> Element<'a, Message> {
        if let Some(comparing) = &status.comparing {
            return compare(comparing, palette);
        }
        if let Some(phone) = &self.cable {
            return self.over_usb(phone, status, palette);
        }
        column![self.by_code(palette), self.cable_offer(status, palette)]
            .spacing(space::M)
            .into()
    }

    fn by_code(&self, palette: Palette) -> Element<'_, Message> {
        let Some(code) = &self.code else {
            return row![
                column![
                    style::heading("Pair a phone or tablet"),
                    style::note("It needs the Temoto app.", palette)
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
            steps(
                [
                    "Open Temoto on the phone. It must be on the same network.",
                    "Tap “Scan the code” and point it at this one.",
                    "Done. The code works once, for two minutes.",
                ],
                palette
            ),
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

    /// The phones that could be paired over the cable.
    fn cable_offer(&self, status: &Status, palette: Palette) -> Element<'_, Message> {
        let mut phones = self.pairable(status).peekable();
        if phones.peek().is_none() {
            return style::note(
                "No Wi-Fi? Plug the phone in to use a USB cable instead.",
                palette,
            );
        }
        let cards = phones.map(|phone| {
            let device = UsbDevice {
                serial: phone.serial.clone(),
                name: phone.name.clone(),
            };
            let about = column![
                text(format!("{} is plugged in", phone.name))
                    .size(style::TEXT)
                    .font(style::BOLD),
                style::note("Over the cable it needs no Wi-Fi.", palette)
            ]
            .width(Length::Fill);
            let pair = secondary_button("Pair over USB", palette, Message::PairOverUsb(device));
            let icon = style::icon(Icon::Usb, 20.0, palette.accent);
            card(row![icon, about, pair].spacing(space::M), palette)
        });
        Column::from_iter(cards).spacing(space::S).into()
    }

    /// Which paired phone is on which cable is not known. If one is connected over USB, the phones
    /// that are switched on count as paired.
    pub fn pairable(&self, status: &Status) -> impl Iterator<Item = &UsbPhone> {
        let mut phones = status.phones.iter();
        let is_in_use = phones.any(|phone| phone.connected == Some(Way::Usb));
        self.plugged.iter().filter(move |phone| {
            let is_on = status.usb.iter().any(|usb| usb.serial == phone.serial);
            !(is_in_use && is_on)
        })
    }

    fn over_usb<'a>(
        &'a self,
        phone: &'a UsbDevice,
        status: &Status,
        palette: Palette,
    ) -> Element<'a, Message> {
        let heading = style::heading(format!("Pair {} over USB", phone.name));
        let next = if status.usb_blocked.contains(&phone.serial) {
            self.allow(palette)
        } else if self.has_ended {
            let note = text("Pairing has ended, and no phone was paired.")
                .size(style::TEXT)
                .width(Length::Fill);
            let again = primary_button(Icon::Reset, "Try again", palette, Message::OpenPairing);
            card(row![note, again].spacing(space::M), palette)
        } else {
            column![
                steps(
                    [
                        "Unlock the phone. If Android asks to open Temoto, allow it.",
                        "In the app, tap “Pair”, then “Computer on the USB cable”.",
                        "Compare the six digits on both screens.",
                    ],
                    palette
                ),
                style::note(
                    "Is the cable not listed there? Unplug the phone and plug it in again.",
                    palette
                ),
            ]
            .spacing(space::M)
            .into()
        };
        let by_code = self
            .code
            .is_some()
            .then(|| secondary_button("Show the code instead", palette, Message::PairByCode));
        let ways = row![secondary_button("Cancel", palette, Message::ClosePairing)]
            .push(by_code)
            .spacing(space::S);
        column![heading, next, ways].spacing(space::M).into()
    }

    /// Asks for the password that lets Temoto use the phone.
    pub(super) fn allow(&self, palette: Palette) -> Element<'_, Message> {
        let button: Element<'_, Message> = if self.is_installing {
            style::note("Waiting for your password…", palette)
        } else {
            primary_button(Icon::Secure, "Allow", palette, Message::InstallRule)
        };
        let ask = "Linux does not let Temoto use this phone yet. \
             That takes the password of this computer, once.";
        let note = text(ask).size(style::TEXT).width(Length::Fill);
        card(row![note, button].spacing(space::M), palette)
    }
}

fn steps<'a>(lines: [&'static str; 3], palette: Palette) -> Element<'a, Message> {
    let lines = lines.into_iter().enumerate().map(|(index, line)| {
        row![
            text(format!("{}", index + 1))
                .size(style::TEXT)
                .font(style::BOLD)
                .color(palette.accent),
            text(line).size(style::TEXT)
        ]
        .spacing(space::S)
        .into()
    });
    Column::from_iter(lines).spacing(space::S).into()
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
