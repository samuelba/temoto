//! What a component presses or types, and the user's permission for it.

use iced::widget::{Column, Row, column, row};
use iced::{Alignment, Element, Task};
use temoto_deck::{Component, Modifier, Shortcut, Step};
use temoto_ui::icon::Icon;
use temoto_ui::space;
use temoto_ui::widget::{pill, primary_button, secondary_button};

use super::inspector::change;
use super::script::EXAMPLE_TEXT;
use crate::editor::app::{App, Message};
use crate::editor::draft::Field;
use crate::editor::keys::{self, Recorded};
use crate::editor::steps::Slot;
use crate::editor::style;
use crate::service::request::KeyAccess;

pub(super) const PUT_TOGETHER: &str = "Your desktop keeps some shortcuts to itself, such as those \
                                       with Super. Put them together here.";
pub(super) const NO_PASSWORDS: &str = "No place for passwords: it is saved as it is, and whoever \
                                       holds the phone can type it.";

impl App {
    pub(super) fn shortcut_view<'a>(
        &'a self,
        component: &'a Component,
        slot: Slot,
        shortcut: &'a Shortcut,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let set = move |shortcut| change(slot.filled(component, Step::Shortcut(shortcut)), None);
        let is_recording = self.is_recording() && self.recording == Some(slot);
        let label = match (is_recording, shortcut.is_empty()) {
            (true, _) => "Press the keys…".to_owned(),
            (false, true) => "Click, then press the keys".to_owned(),
            (false, false) => shortcut.to_string(),
        };
        let record = Message::Record((!is_recording).then_some(slot));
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
        let record = secondary_button(label, palette, record);
        column![record, Row::from_iter(modifiers), list]
            .spacing(space::S)
            .into()
    }

    pub(super) fn text_view<'a>(
        &'a self,
        component: &'a Component,
        slot: Slot,
        text: &'a str,
        enter: bool,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let field = slot.field(Field::Text(component.id));
        let has_lines = text.contains('\n');
        let press = style::switch("Press Enter after it", enter, palette, move |enter| {
            let text = text.to_owned();
            change(slot.filled(component, Step::Text { text, enter }), None)
        });
        let content = if slot.step.is_none() {
            column![self.script_field("Types", field, EXAMPLE_TEXT), press]
        } else {
            let foot = row![press, self.enlarge_button(field)]
                .spacing(space::S)
                .align_y(Alignment::Center);
            Column::new()
                .push(self.script_input(field, EXAMPLE_TEXT))
                .push(foot)
        };
        content
            .push(has_lines.then(|| style::note("Every new line presses Enter.", palette)))
            .spacing(space::S)
            .into()
    }

    /// Nothing once keys can be pressed.
    pub(super) fn key_access_view(&self) -> Option<Element<'_, Message>> {
        let missing = "This desktop does not let programs press keys. It takes the RemoteDesktop \
                       portal, which GNOME, KDE Plasma and COSMIC have.";
        let ask = "Your desktop asks you once whether Temoto may press keys.";
        self.access_view(self.status.keys, missing, ask, Message::AllowKeys)
    }

    /// Nothing once the pointer can be moved.
    pub(super) fn pointer_access_view(&self) -> Option<Element<'_, Message>> {
        let missing = "This desktop does not let programs move the pointer. It takes the \
                       RemoteDesktop portal, which GNOME, KDE Plasma and COSMIC have.";
        let ask = "Your desktop asks you once whether Temoto may move the pointer, also if it may \
                   press keys already. Both are allowed after that.";
        self.access_view(self.status.pointer, missing, ask, Message::AllowPointer)
    }

    fn access_view(
        &self,
        access: KeyAccess,
        missing: &'static str,
        ask: &'static str,
        allow: Message,
    ) -> Option<Element<'_, Message>> {
        let palette = self.palette;
        let note = |text: &'static str| style::note(text, palette);
        let content = match access {
            KeyAccess::Allowed => return None,
            KeyAccess::Missing => Column::new().push(note(missing)),
            KeyAccess::NotAllowed => column![
                note(ask),
                primary_button(Icon::Done, "Allow", palette, allow),
            ],
            KeyAccess::Asking => Column::new().push(note("Answer the question of your desktop.")),
        };
        Some(content.spacing(space::S).into())
    }

    /// Whether the next keys are for a shortcut of what is selected.
    pub fn is_recording(&self) -> bool {
        let selected = self.draft.as_ref().and_then(|draft| draft.selected());
        self.dialog.is_none()
            && self.recording.is_some_and(|slot| {
                let is_it = |selected: &Component| selected.id == slot.component;
                selected.is_some_and(|it| is_it(it) && slot.is_shortcut(it))
            })
    }

    pub fn recorded(&mut self, recorded: Recorded) -> Task<Message> {
        let is_recording = self.is_recording();
        let slot = self.recording.take();
        let selected = self.draft.as_ref().and_then(|draft| draft.selected());
        match (recorded, selected, slot) {
            (Recorded::Shortcut(shortcut), Some(component), Some(slot)) if is_recording => {
                let component = slot.filled(component, Step::Shortcut(shortcut));
                self.update(change(component, None))
            }
            _ => Task::none(),
        }
    }
}
