//! The settings of a touchpad, and the user's permission for it.

use iced::widget::{Row, column};
use iced::{Element, Task};
use temoto_deck::{Component, Kind, PointerSpeed, Touchpad};
use temoto_ui::space;
use temoto_ui::widget::pill;

use super::inspector::{change, with_kind};
use crate::editor::app::{App, Message};
use crate::editor::style;

const SPEEDS: [(PointerSpeed, &str); 3] = [
    (PointerSpeed::Slow, "Slow"),
    (PointerSpeed::Normal, "Normal"),
    (PointerSpeed::Fast, "Fast"),
];
const GESTURES: &str = "Tap to click, with two fingers for the right button and three for the \
                        middle one. Tap and hold to drag. Two fingers scroll and zoom, three \
                        switch the workspace.";
const WHO_CAN: &str = "Whoever holds the phone can click anything on this computer while it is \
                       not locked.";

impl App {
    pub(super) fn touchpad_view<'a>(
        &'a self,
        component: &'a Component,
        touchpad: Touchpad,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let set = move |touchpad| change(with_kind(component, Kind::Touchpad(touchpad)), None);
        let speeds = SPEEDS.map(|(speed, name)| {
            let chosen = Touchpad { speed, ..touchpad };
            pill(name, speed == touchpad.speed, palette, set(chosen))
        });
        let switch = |label, is_on, with: fn(Touchpad, bool) -> Touchpad| {
            style::switch(label, is_on, palette, move |on| set(with(touchpad, on)))
        };
        column![
            style::field("Speed", Row::from_iter(speeds), palette),
            switch("Natural scrolling", touchpad.natural, |it, natural| {
                Touchpad { natural, ..it }
            }),
            switch("Left and right button", touchpad.buttons, |it, buttons| {
                Touchpad { buttons, ..it }
            }),
            switch("Arrows to turn the page", touchpad.pages, |it, pages| {
                Touchpad { pages, ..it }
            }),
            style::note(GESTURES, palette),
            style::note(WHO_CAN, palette),
        ]
        .push(self.pointer_access_view())
        .push(self.too_old_view("touchpad"))
        .spacing(space::S)
        .into()
    }

    pub fn allow_pointer(&mut self) -> Task<Message> {
        self.ask(|client| async move { client.allow_pointer().await })
    }
}
