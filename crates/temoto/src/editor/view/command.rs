//! What a command runs, and what tells how things are.

use iced::Element;
use iced::widget::{Column, Row, column};
use temoto_deck::{Component, Kind, Shell, StatusCommand, StatusShown};
use temoto_ui::icon::Icon;
use temoto_ui::space;
use temoto_ui::widget::pill;

use super::inspector::{change, with_kind};
use super::script::EXAMPLE;
use crate::editor::app::{App, Message};
use crate::editor::draft::{Draft, Field};
use crate::editor::style;

pub(super) const SHELLS: [(Shell, &str, &str); 3] = [
    (
        Shell::Plain,
        "Plain",
        "Runs in sh, which does not read your .bashrc.",
    ),
    (
        Shell::Own,
        "Your shell",
        "Runs in your own shell with its settings, such as aliases from .bashrc.",
    ),
    (
        Shell::Terminal,
        "Terminal",
        "Opens a terminal with your own shell, which stays open until you press Enter.",
    ),
];
const SHOWN: [(Option<StatusShown>, &str); 3] = [
    (None, "Nothing"),
    (Some(StatusShown::OnOff), "On or off"),
    (Some(StatusShown::Text), "A text"),
];
const TIMES: [(u16, &str); 5] = [
    (2, "2 s"),
    (5, "5 s"),
    (30, "30 s"),
    (300, "5 min"),
    (1800, "30 min"),
];
const USUALLY_EVERY: u16 = 5;

/// A command taken apart, to change one part of it.
#[derive(Clone, Copy)]
struct Parts<'a> {
    component: &'a Component,
    script: &'a String,
    confirm: bool,
    shell: Shell,
    status: Option<&'a StatusCommand>,
}

impl<'a> Parts<'a> {
    fn of(component: &'a Component) -> Option<Self> {
        let Kind::Command {
            script,
            confirm,
            shell,
            status,
        } = &component.kind
        else {
            return None;
        };
        Some(Self {
            component,
            script,
            confirm: *confirm,
            shell: *shell,
            status: status.as_ref(),
        })
    }

    fn changed(self) -> Message {
        self.with_status(self.status.cloned())
    }

    fn with_status(self, status: Option<StatusCommand>) -> Message {
        let kind = Kind::Command {
            script: self.script.clone(),
            confirm: self.confirm,
            shell: self.shell,
            status,
        };
        change(with_kind(self.component, kind), None)
    }
}

impl App {
    pub(super) fn command_view<'a>(
        &'a self,
        component: &'a Component,
    ) -> Option<Element<'a, Message>> {
        let palette = self.palette;
        let parts = Parts::of(component)?;
        let shells = SHELLS.map(|(shell, name, _)| {
            let choose = Parts { shell, ..parts }.changed();
            pill(name, shell == parts.shell, palette, choose)
        });
        let hint = SHELLS.iter().find(|(shell, ..)| *shell == parts.shell);
        let ask = style::switch(
            "Ask before running it",
            parts.confirm,
            palette,
            move |confirm| Parts { confirm, ..parts }.changed(),
        );
        let content = column![
            self.script_field("Command", Field::Script(component.id), EXAMPLE),
            style::field("Runs in", Row::from_iter(shells), palette)
                .push(hint.map(|(.., hint)| style::note(*hint, palette))),
            ask,
            self.status_view(parts),
        ];
        Some(content.spacing(space::M).into())
    }

    fn status_view<'a>(&'a self, parts: Parts<'a>) -> Element<'a, Message> {
        let palette = self.palette;
        let shown = SHOWN.map(|(shows, name)| {
            let status = shows.map(|shows| StatusCommand {
                script: parts
                    .status
                    .map_or_else(String::new, |status| status.script.clone()),
                shows,
                every: parts.status.map_or(USUALLY_EVERY, |status| status.every),
            });
            let is_chosen = parts.status.map(|status| status.shows) == shows;
            pill(name, is_chosen, palette, parts.with_status(status))
        });
        let content = style::field("Shows", Row::from_iter(shown), palette);
        let Some(status) = parts.status else {
            return content.into();
        };
        let times = TIMES.map(|(every, name)| {
            let changed = StatusCommand {
                every,
                ..status.clone()
            };
            let is_chosen = every == status.every;
            pill(name, is_chosen, palette, parts.with_status(Some(changed)))
        });
        let hint = "Runs by itself while the page is on a phone, and after every press.";
        content
            .push(self.status_script_view(parts, status))
            .push(style::field("Every", Row::from_iter(times), palette))
            .push(style::note(hint, palette))
            .push(self.too_old_view(match status.shows {
                StatusShown::OnOff => "on",
                StatusShown::Text => "text",
            }))
            .spacing(space::S)
            .into()
    }

    /// It runs by itself, so half a command must not count while it is typed.
    fn status_script_view<'a>(
        &'a self,
        parts: Parts<'a>,
        status: &'a StatusCommand,
    ) -> Column<'a, Message> {
        let palette = self.palette;
        let field = Field::StatusScript(parts.component.id);
        let (example, hint) = match status.shows {
            StatusShown::OnOff => (
                "systemctl is-active -q bluetooth",
                "On if this command ends with 0.",
            ),
            StatusShown::Text => ("date +%V", "The first line that this command prints."),
        };
        let take = self.is_script_unused(field).then(|| {
            let label = "Use it (Ctrl+Enter)";
            let message = Some(Message::UseScript(field));
            style::action(Icon::Done, label, palette.accent, palette, message)
        });
        self.script_field("Status command", field, example)
            .push(take)
            .push(style::note(hint, palette))
    }

    /// Tells when a phone that shows this profile cannot show what is set here.
    pub(super) fn too_old_view(&self, feature: &str) -> Option<Element<'_, Message>> {
        let profile = self.draft.as_ref().map(Draft::profile)?.id;
        let phone = self.status.phones.iter().find(|phone| {
            phone.connected.is_some() && phone.profile == profile && !phone.knows.contains(feature)
        })?;
        let text = format!("The app on {} is too old for this.", phone.name);
        Some(style::note(text, self.palette))
    }
}
