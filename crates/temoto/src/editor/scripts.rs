//! Writing commands, in the inspector or in a dialog with more room.

use iced::Task;
use iced::widget::operation;
use iced::widget::text_editor::{Action, Content, Motion};
use temoto_deck::{Component, Kind, Step};

use super::app::{App, Dialog, Message};
use super::draft::{Draft, Edit, Field};
use super::steps::{Press, Slot, StepAt, steps};

/// The editor of the dialog.
pub const DIALOG_SCRIPT: &str = "dialog-script";

/// A command with the cursor in it.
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

    /// Starts over with a text that was changed elsewhere, and else leaves the cursor alone.
    fn follow(&mut self, text: &str) {
        if self.text != text {
            *self = Self::new(text);
        }
    }
}

/// The commands of the selected component.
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
        let script = match &mut self.dialog {
            Some(Dialog::Script(of, script)) if *of == field => Some(script),
            _ => self.scripts.get_mut(field),
        };
        let Some(text) = script.and_then(|script| script.perform(action)) else {
            return Task::none();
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

/// The commands that a component has.
fn scripts_of(component: &Component) -> Vec<(Field, &str)> {
    let id = component.id;
    let mut scripts = Vec::new();
    if let Kind::Command { script, status, .. } = &component.kind {
        scripts.push((Field::Script(id), script.as_str()));
        let status = status.as_ref();
        scripts.extend(status.map(|status| (Field::StatusScript(id), status.script.as_str())));
    }
    for press in [Press::Tap, Press::Hold] {
        for (index, step) in steps(component, press).iter().enumerate() {
            if let Step::Command { script, .. } = step {
                scripts.push((Field::Step(id, StepAt { press, index }), script));
            }
        }
    }
    scripts
}

/// The component with another command there, if there is one.
fn with_script(component: &Component, field: Field, text: String) -> Option<Component> {
    if let Field::Step(id, at) = field {
        let Step::Command { shell, .. } = steps(component, at.press).get(at.index)? else {
            return None;
        };
        let slot = Slot {
            component: id,
            step: Some(at),
        };
        let step = Step::Command {
            script: text,
            shell: *shell,
        };
        return Some(slot.filled(component, step));
    }
    let mut changed = component.clone();
    let Kind::Command { script, status, .. } = &mut changed.kind else {
        return None;
    };
    match field {
        Field::Script(_) => *script = text,
        Field::StatusScript(_) => status.as_mut()?.script = text,
        _ => return None,
    }
    Some(changed)
}
