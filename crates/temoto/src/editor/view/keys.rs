//! What a component presses or types, and the user's permission for it.

use iced::widget::{Column, Row, column};
use iced::{Element, Task};
use temoto_deck::{Component, Kind, MAX_TYPED, Modifier, Shortcut};
use temoto_ui::icon::Icon;
use temoto_ui::space;
use temoto_ui::widget::{pill, primary_button, secondary_button};

use super::inspector::{change, with_kind};
use crate::editor::app::{App, Message};
use crate::editor::draft::Field;
use crate::editor::keys::{self, Recorded};
use crate::editor::style;
use crate::service::request::KeyAccess;

impl App {
    pub(super) fn shortcut_view<'a>(
        &'a self,
        component: &'a Component,
        shortcut: &'a Shortcut,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let set = move |shortcut| change(with_kind(component, Kind::Shortcut(shortcut)), None);
        let is_recording = self.is_recording();
        let label = match (is_recording, shortcut.is_empty()) {
            (true, _) => "Press the keys…".to_owned(),
            (false, true) => "Click, then press the keys".to_owned(),
            (false, false) => shortcut.to_string(),
        };
        let record = Message::Record((!is_recording).then_some(component.id));
        let modifiers = Modifier::ALL.map(|each| {
            let is_held = shortcut.modifiers.contains(&each);
            pill(each.name(), is_held, palette, set(shortcut.toggled(each)))
        });
        let listed = keys::listed();
        let chosen = shortcut.key.clone().filter(|key| listed.contains(key));
        let list = style::choice(listed, chosen, "Other keys", palette, move |key| {
            set(Shortcut {
                key: Some(key),
                ..shortcut.clone()
            })
        });
        let hint = "Your desktop keeps some shortcuts to itself, such as those with Super. Put \
                    them together here.";
        column![
            style::field("Presses", secondary_button(label, palette, record), palette),
            column![Row::from_iter(modifiers), list, style::note(hint, palette)].spacing(space::S),
        ]
        .push(self.key_access_view())
        .spacing(space::M)
        .into()
    }

    pub(super) fn text_view<'a>(
        &'a self,
        component: &'a Component,
        text: &'a str,
        enter: bool,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let input = style::input("Kind regards", text, false, palette, move |text| {
            let text = text.chars().take(MAX_TYPED).collect();
            let field = Some(Field::Text(component.id));
            change(with_kind(component, Kind::Text { text, enter }), field)
        });
        let press = style::switch("Press Enter after it", enter, palette, move |enter| {
            let text = text.to_owned();
            change(with_kind(component, Kind::Text { text, enter }), None)
        });
        let hint = "No place for passwords: it is saved as it is, and whoever holds the phone can \
                    type it.";
        column![
            style::field("Types", input, palette).push(style::note(hint, palette)),
            press
        ]
        .push(self.key_access_view())
        .spacing(space::M)
        .into()
    }

    /// Nothing once keys can be pressed.
    fn key_access_view(&self) -> Option<Element<'_, Message>> {
        let palette = self.palette;
        let note = |text: &'static str| style::note(text, palette);
        let content = match self.status.keys {
            KeyAccess::Allowed => return None,
            KeyAccess::Missing => Column::new().push(note(
                "This desktop does not let programs press keys. It takes the RemoteDesktop \
                 portal, which GNOME, KDE Plasma and COSMIC have.",
            )),
            KeyAccess::NotAllowed => column![
                note("Your desktop asks you once whether Temoto may press keys."),
                primary_button(Icon::Done, "Allow", palette, Message::AllowKeys),
            ],
            KeyAccess::Asking => Column::new().push(note("Answer the question of your desktop.")),
        };
        Some(content.spacing(space::S).into())
    }

    /// Whether the next keys are for the selected shortcut.
    pub fn is_recording(&self) -> bool {
        let selected = self.draft.as_ref().and_then(|draft| draft.selected());
        self.dialog.is_none()
            && self.recording.is_some()
            && self.recording == selected.map(|selected| selected.id)
    }

    pub fn recorded(&mut self, recorded: Recorded) -> Task<Message> {
        let is_recording = self.is_recording();
        self.recording = None;
        let selected = self.draft.as_ref().and_then(|draft| draft.selected());
        match (recorded, selected) {
            (Recorded::Shortcut(shortcut), Some(component)) if is_recording => {
                let component = with_kind(component, Kind::Shortcut(shortcut));
                self.update(change(component, None))
            }
            _ => Task::none(),
        }
    }
}
