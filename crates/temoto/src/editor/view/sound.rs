//! Which app's volume a component sets, and where it lets the sound go.

use iced::Element;
use iced::widget::column;
use temoto_deck::{Component, IconSource, Kind, OutputDevice, Style};
use temoto_ui::space;

use super::inspector::{change, with_kind};
use crate::editor::app::{App, Message};
use crate::editor::style;

const NEXT: &str = "The next one on every press";

/// An output in a list, or the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice(Option<OutputDevice>, String);

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

impl App {
    pub(super) fn app_volume_view<'a>(
        &'a self,
        component: &'a Component,
        app: &'a String,
    ) -> Element<'a, Message> {
        let mut names = self.status.playing.clone();
        if !app.is_empty() && !names.contains(app) {
            names.push(app.clone());
        }
        let chosen = names.contains(app).then(|| app.clone());
        let list = style::choice(names, chosen, "Choose an app", self.palette, |app| {
            change(self.with_volume_of(component, app), None)
        });
        let note = "Apps are listed while they play something.";
        column![
            style::field("App", list, self.palette),
            style::note(note, self.palette)
        ]
        .spacing(space::XS)
        .into()
    }

    /// Also shows the icon of the app, unless another one was chosen.
    fn with_volume_of(&self, component: &Component, app: String) -> Component {
        let icon = match &component.style.icon {
            None | Some(IconSource::App(_)) => self.pictures.app_called(&app).map(IconSource::App),
            chosen => chosen.clone(),
        };
        let style = Style {
            icon,
            ..component.style.clone()
        };
        Component {
            style,
            ..with_kind(component, Kind::AppVolume { app })
        }
    }

    pub(super) fn output_view<'a>(
        &'a self,
        component: &'a Component,
        device: Option<&OutputDevice>,
    ) -> Element<'a, Message> {
        let outputs = self.status.outputs.iter().map(|output| {
            let device = OutputDevice {
                id: output.id.clone(),
                name: output.name.clone(),
            };
            Choice(Some(device), output.description.clone())
        });
        let mut choices = vec![Choice(None, NEXT.to_owned())];
        choices.extend(outputs);
        let is_chosen = |choice: &&Choice| {
            choice.0.as_ref().map(|device| &device.id) == device.map(|device| &device.id)
        };
        let chosen = choices.iter().find(is_chosen).cloned();
        let away = device.filter(|_| chosen.is_none());
        let away = away.map(|device| Choice(Some(device.clone()), device.name.clone()));
        choices.extend(away.clone());
        let list = style::choice(choices, chosen.or(away), "", self.palette, |choice| {
            change(
                with_kind(component, Kind::Output { device: choice.0 }),
                None,
            )
        });
        let (shows, note) = match device {
            Some(_) => ("on", "It is lit while the sound goes there."),
            None => ("text", "It shows where the sound goes."),
        };
        column![
            style::field("Lets the sound go to", list, self.palette),
            style::note(note, self.palette)
        ]
        .push(self.too_old_view(shows))
        .spacing(space::XS)
        .into()
    }
}
