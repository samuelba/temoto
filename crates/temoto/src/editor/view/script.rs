//! The editors of commands.

use iced::keyboard::{Key, key::Named};
use iced::widget::text_editor::{Binding, KeyPress, Motion, Status};
use iced::widget::{Space, column, row};
use iced::{Alignment, Element, Font, Length};
use temoto_ui::icon::Icon;
use temoto_ui::space;
use temoto_ui::widget::{primary_button, small_icon_button};

use crate::editor::app::{App, Message};
use crate::editor::draft::Field;
use crate::editor::scripts::{DIALOG_SCRIPT, Script};
use crate::editor::style;

const EXAMPLE: &str = "notify-send Hello";
/// The height of the editor in the dialog.
const ROOM: f32 = 320.0;

impl App {
    /// Grows with the command, so that all of it is seen.
    pub(super) fn script_input<'a>(
        &'a self,
        field: Field,
        example: &'a str,
    ) -> Option<Element<'a, Message>> {
        let script = self.scripts.get(field)?;
        let editor = style::editor(example, &script.content, self.palette)
            .font(Font::MONOSPACE)
            .on_action(move |action| Message::Write(field, action))
            .key_binding(move |press| match press.key {
                // Leaves the field, but keeps the component selected.
                Key::Named(Named::Escape) if is_focused(&press) => {
                    Some(Binding::Sequence(vec![Binding::Unfocus]))
                }
                _ => binding(field, press),
            });
        Some(editor.into())
    }

    pub(super) fn enlarge_button(&self, field: Field) -> Element<'_, Message> {
        let open = Some(Message::OpenScript(field));
        small_icon_button(Icon::Enlarge, "More room to write", self.palette, open)
    }

    /// A command below its name and the button for more room.
    pub(super) fn script_field<'a>(
        &'a self,
        label: &'a str,
        field: Field,
        example: &'a str,
    ) -> iced::widget::Column<'a, Message> {
        let head = row![
            style::caption(label, self.palette),
            Space::new().width(Length::Fill),
            self.enlarge_button(field),
        ]
        .align_y(Alignment::Center);
        column![head]
            .push(self.script_input(field, example))
            .spacing(space::XS)
    }

    pub(super) fn script_dialog<'a>(
        &'a self,
        field: Field,
        script: &'a Script,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let editor = style::editor(EXAMPLE, &script.content, palette)
            .id(DIALOG_SCRIPT)
            .font(Font::MONOSPACE)
            .height(ROOM)
            .on_action(move |action| Message::Write(field, action))
            .key_binding(move |press| binding(field, press));
        let (label, hint) = match field {
            Field::StatusScript(_) if self.is_script_unused(field) => (
                "Use it",
                "Ctrl+Enter to use it. Until then the old one runs.",
            ),
            _ => ("Done", "Ctrl+Enter when you are done."),
        };
        let foot = row![
            style::note(hint, palette),
            Space::new().width(Length::Fill),
            primary_button(Icon::Done, label, palette, Message::UseScript(field)),
        ]
        .align_y(Alignment::Center);
        column![editor, foot].spacing(space::M).into()
    }
}

fn is_focused(press: &KeyPress) -> bool {
    matches!(press.status, Status::Focused { .. })
}

/// The usual keys, and those that iced only has for a single line.
fn binding(field: Field, press: KeyPress) -> Option<Binding<Message>> {
    if !is_focused(&press) {
        return None;
    }
    let word = |motion, delete| Some(Binding::Sequence(vec![Binding::Select(motion), delete]));
    match press.key {
        Key::Named(Named::Enter) if press.modifiers.command() => {
            Some(Binding::Custom(Message::UseScript(field)))
        }
        Key::Named(Named::Backspace) if press.modifiers.jump() => {
            word(Motion::WordLeft, Binding::Backspace)
        }
        Key::Named(Named::Delete) if press.modifiers.jump() => {
            word(Motion::WordRight, Binding::Delete)
        }
        _ => Binding::from_key_press(press),
    }
}
