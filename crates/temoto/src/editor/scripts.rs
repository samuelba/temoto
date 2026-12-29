//! Writing commands, and texts to type, in the inspector or in a dialog with more room.

use iced::Task;
use iced::widget::operation;
use iced::widget::text_editor::{Action, Content, Motion};
use temoto_deck::{Component, DeckError, Kind, MAX_TYPED, Step};

use super::app::{App, Dialog, Message};
use super::draft::{Draft, Edit, Field};
use super::steps::{Press, Slot, StepAt, steps};

/// The editor of the dialog.
pub const DIALOG_SCRIPT: &str = "dialog-script";

/// A command, or a text to type, with the cursor in it.
#[derive(Debug, Clone)]
pub struct Script {
    text: String,
    pub content: Content,
}

impl Script {
    fn new(text: &str) -> Self {
        let mut content = Content::with_text(text);
        content.perform(Action::Move(Motion::DocumentEnd));
        Self {
            text: text.to_owned(),
            content,
        }
    }

    /// The new text, if this changes it.
    fn perform(&mut self, action: Action) -> Option<String> {
        let is_edit = action.is_edit();
        self.content.perform(action);
        if !is_edit {
            return None;
        }
        // A shell takes the other line endings for a part of the command.
        self.text = self.content.text().replace("\r\n", "\n");
        Some(self.text.clone())
    }

    /// Does it only as far as the text does not get too long, which would cut off its end.
    fn perform_within(&mut self, most: usize, action: Action) -> Result<Option<String>, DeckError> {
        let (text, cursor) = (self.text.clone(), self.content.cursor());
        let changed = self.perform(action);
        if self.text.chars().count() <= most {
            return Ok(changed);
        }
        *self = Self::new(&text);
        self.content.move_to(cursor);
        Err(DeckError::LongText)
    }

    /// Starts over with a text that was changed elsewhere, and else leaves the cursor alone.
    fn follow(&mut self, text: &str) {
        if self.text != text {
            *self = Self::new(text);
        }
    }
}

/// The commands and texts of the selected component.
#[derive(Debug, Default)]
pub struct Scripts(Vec<(Field, Script)>);

impl Scripts {
    pub fn get(&self, field: Field) -> Option<&Script> {
        let mut all = self.0.iter();
        all.find(|(of, _)| *of == field).map(|(_, script)| script)
    }

    fn get_mut(&mut self, field: Field) -> Option<&mut Script> {
        let mut all = self.0.iter_mut();
        all.find(|(of, _)| *of == field).map(|(_, script)| script)
    }

    fn follow(&mut self, shown: &[(Field, String)]) {
        self.0
            .retain(|(field, _)| shown.iter().any(|(of, _)| of == field));
        for (field, text) in shown {
            match self.get_mut(*field) {
                Some(script) => script.follow(text),
                None => self.0.push((*field, Script::new(text))),
            }
        }
    }
}

impl App {
    /// Takes over what changed in the deck, such as by undoing.
    pub fn follow_scripts(&mut self) {
        let shown = self.shown_scripts();
        self.scripts.follow(&shown);
        if let Some(Dialog::Script(field, script)) = &mut self.dialog {
            match shown.iter().find(|(of, _)| of == field) {
                Some((_, text)) => script.follow(text),
                None => self.dialog = None,
            }
        }
    }

    fn shown_scripts(&self) -> Vec<(Field, String)> {
        let selected = self.draft.as_ref().and_then(Draft::selected);
        let scripts = selected.map(scripts_of).unwrap_or_default();
        let shown = scripts.into_iter().map(|(field, saved)| {
            let text = self.typed_in(field).unwrap_or(saved);
            (field, text.to_owned())
        });
        shown.collect()
    }

    pub fn open_script(&mut self, field: Field) -> Task<Message> {
        let mut shown = self.shown_scripts().into_iter();
        let Some((_, text)) = shown.find(|(of, _)| *of == field) else {
            return Task::none();
        };
        self.dialog = Some(Dialog::Script(field, Script::new(&text)));
        operation::focus(DIALOG_SCRIPT)
    }

    pub fn write(&mut self, field: Field, action: Action) -> Task<Message> {
        let is_text = self.is_text(field);
        let script = match &mut self.dialog {
            Some(Dialog::Script(of, script)) if *of == field => Some(script),
            _ => self.scripts.get_mut(field),
        };
        let written = script.map_or(Ok(None), |script| {
            if is_text {
                script.perform_within(MAX_TYPED, action)
            } else {
                Ok(script.perform(action))
            }
        });
        let text = match written {
            Ok(Some(text)) => text,
            Ok(None) => return Task::none(),
            Err(error) => return self.warn(format!("That does not work: {error}.")),
        };
        // It runs by itself, so half a command must not count while it is typed.
        if let Field::StatusScript(_) = field {
            return self.typed(field, text);
        }
        match self.with_script(field, text) {
            Some(component) => self.edit(Edit::Change(component, Some(field))),
            None => Task::none(),
        }
    }

    /// Whether it is typed on the computer, and no command.
    pub fn is_text(&self, field: Field) -> bool {
        let selected = self.draft.as_ref().and_then(Draft::selected);
        match field {
            Field::Text(_) => true,
            Field::Step(_, StepAt { press, index }) => selected
                .and_then(|component| steps(component, press).get(index))
                .is_some_and(|step| matches!(step, Step::Text { .. })),
            _ => false,
        }
    }

    /// Whether a command was typed that does not count yet.
    pub fn is_script_unused(&self, field: Field) -> bool {
        let selected = self.draft.as_ref().and_then(Draft::selected);
        let scripts = selected.map(scripts_of).unwrap_or_default();
        self.typed_in(field)
            .is_some_and(|typed| !scripts.contains(&(field, typed)))
    }

    /// Lets what was typed count, and closes the dialog.
    pub fn use_script(&mut self, field: Field) -> Task<Message> {
        if let Some(Dialog::Script(..)) = self.dialog {
            self.dialog = None;
        }
        if !self.is_script_unused(field) {
            return Task::none();
        }
        let typed = self.typed.take().map(|(_, text)| text);
        match typed.and_then(|text| self.with_script(field, text)) {
            Some(component) => self.edit(Edit::Change(component, None)),
            None => Task::none(),
        }
    }

    fn with_script(&self, field: Field, text: String) -> Option<Component> {
        let component = self.draft.as_ref()?.selected()?;
        with_script(component, field, text)
    }
}

/// The commands and texts that a component has.
fn scripts_of(component: &Component) -> Vec<(Field, &str)> {
    let id = component.id;
    let mut scripts = Vec::new();
    if let Kind::Command { script, status, .. } = &component.kind {
        scripts.push((Field::Script(id), script.as_str()));
        let status = status.as_ref();
        scripts.extend(status.map(|status| (Field::StatusScript(id), status.script.as_str())));
    }
    if let Kind::Text { text, .. } = &component.kind {
        scripts.push((Field::Text(id), text));
    }
    for press in [Press::Tap, Press::Hold] {
        for (index, step) in steps(component, press).iter().enumerate() {
            if let Step::Command { script, .. } | Step::Text { text: script, .. } = step {
                scripts.push((Field::Step(id, StepAt { press, index }), script));
            }
        }
    }
    scripts
}

/// The component with another command or text there, if there is one.
fn with_script(component: &Component, field: Field, text: String) -> Option<Component> {
    if let Field::Step(id, at) = field {
        let step = match steps(component, at.press).get(at.index)? {
            Step::Command { shell, .. } => Step::Command {
                script: text,
                shell: *shell,
            },
            Step::Text { enter, .. } => Step::Text {
                text,
                enter: *enter,
            },
            _ => return None,
        };
        let slot = Slot {
            component: id,
            step: Some(at),
        };
        return Some(slot.filled(component, step));
    }
    let mut changed = component.clone();
    match (field, &mut changed.kind) {
        (Field::Script(_), Kind::Command { script, .. }) => *script = text,
        (Field::StatusScript(_), Kind::Command { status, .. }) => status.as_mut()?.script = text,
        (Field::Text(_), Kind::Text { text: typed, .. }) => *typed = text,
        _ => return None,
    }
    Some(changed)
}
