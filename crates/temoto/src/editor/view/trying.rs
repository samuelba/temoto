//! Starting what a component starts from here, and why that failed.

use std::time::Duration;

use iced::widget::{column, container, text};
use iced::{Element, Font, Length, Task};
use temoto_deck::{Component, ComponentId, Kind};
use temoto_ui::icon::Icon;
use temoto_ui::{radius, space};

use crate::editor::app::{App, Link, Message};
use crate::editor::steps::tap_presses_keys;
use crate::editor::style;
use crate::service::request::KeyAccess;

/// Lets the user go to the window that the keys are for.
const GO_THERE: Duration = Duration::from_secs(3);

impl App {
    pub(super) fn trying_view<'a>(
        &'a self,
        component: &'a Component,
    ) -> Option<Element<'a, Message>> {
        let is_ready = match &component.kind {
            Kind::App { id: what }
            | Kind::Command { script: what, .. }
            | Kind::Website { url: what } => !what.trim().is_empty(),
            Kind::Shortcut(shortcut) => self.may_press() && !shortcut.is_empty(),
            Kind::Text { text, enter } => self.may_press() && (*enter || !text.is_empty()),
            Kind::Sequence { steps } => {
                !steps.is_empty() && (self.may_press() || !tap_presses_keys(component))
            }
            _ => return None,
        };
        let palette = self.palette;
        let is_running = self.trying == Some(component.id);
        let attempt = (is_ready && self.trying.is_none()).then_some(Message::Try(component.id));
        let label = match (is_running, tap_presses_keys(component)) {
            (true, true) => "Click where the keys should go…",
            (true, false) => "Running…",
            (false, true) => "Try it in 3 seconds",
            (false, false) => "Try it",
        };
        let attempt = style::action(Icon::Play, label, palette.text, palette, attempt);
        let failure = self.status.failures.get(&component.id).map(|error| {
            let error = text(error)
                .size(style::SMALL)
                .font(Font::MONOSPACE)
                .wrapping(text::Wrapping::WordOrGlyph);
            let look = style::boxed(palette.surface[1], palette.danger, radius::CONTROL);
            let error = container(error)
                .width(Length::Fill)
                .padding(space::S)
                .style(look);
            style::field("Why it failed last", error, palette)
        });
        Some(column![attempt].push(failure).spacing(space::S).into())
    }

    fn may_press(&self) -> bool {
        self.status.keys == KeyAccess::Allowed
    }

    /// Saves first, as the service starts what it knows.
    pub fn try_out(&mut self, id: ComponentId) -> Task<Message> {
        let Link::Running(client) = &self.link else {
            return self.warn("Temoto's service is not running.".to_owned());
        };
        let (client, unsaved) = (client.clone(), self.unsaved().cloned());
        let component = self
            .draft
            .as_ref()
            .and_then(|draft| draft.deck().component(id));
        let waits = component.is_some_and(tap_presses_keys);
        self.trying = Some(id);
        Task::future(async move {
            let tried = async {
                if let Some(deck) = unsaved {
                    client.set_deck(&deck).await?;
                }
                if waits {
                    tokio::time::sleep(GO_THERE).await;
                }
                client.press(id).await
            };
            Message::Tried(tried.await.map_err(|error| error.to_string()))
        })
    }

    pub fn tried(&mut self, result: Result<(), String>) -> Task<Message> {
        self.trying = None;
        match result {
            Ok(()) => self.toast("It runs without an error.".to_owned(), false, false),
            Err(error) => self.warn(sentence(&error)),
        }
    }
}

/// The first line, as the rest is shown at the component.
fn sentence(error: &str) -> String {
    let line = error.lines().next().unwrap_or_default();
    let mut letters = line.chars();
    let first = letters.next().map(char::to_uppercase);
    let line: String = first.into_iter().flatten().chain(letters).collect();
    format!("{line}.")
}
