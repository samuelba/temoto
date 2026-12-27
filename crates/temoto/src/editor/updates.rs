//! Updating Temoto from its window. The service looks for releases; the window installs them, as
//! the installer restarts the service.

use iced::widget::{column, row, text};
use iced::{Alignment, Element, Length, Task};
use temoto_ui::icon::Icon;
use temoto_ui::widget::{primary_button, secondary_button};
use temoto_ui::{Palette, space};
use temoto_update::Version;

use super::app::{App, Link, Message as AppMessage};
use super::style;
use crate::desktop::launch;
use crate::service::request::{Status, UpdateStatus};

#[derive(Debug, Clone)]
pub enum Message {
    Look,
    Looked(Result<Option<Version>, String>),
    LookDaily(bool),
    Skip(Version),
    ShowPage(Version),
    Install(Version),
    Installed(Version, Result<(), String>),
    /// Leave the window for one of the installed version.
    Reopen,
    Replace,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Step {
    #[default]
    Idle,
    Looking,
    UpToDate,
    Installing(Version),
    Installed(Version),
    Failed(Version, String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Updates {
    pub step: Step,
    /// Whether Temoto was installed in the way that it can update.
    pub is_by_script: bool,
}

/// What to tell above the deck.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum News {
    Out(Version),
    Installing(Version),
    /// This window is still of an older version.
    Installed(Version),
    Failed(Version, String),
}

impl Updates {
    pub fn new() -> Self {
        Self {
            step: Step::default(),
            is_by_script: launch::program()
                .is_ok_and(|program| temoto_update::is_by_script(&program)),
        }
    }

    pub fn news(&self, status: &Status) -> Option<News> {
        let current = temoto_update::current();
        let newer = |version: &Version| *version > current;
        let running = status.version.clone().filter(newer);
        match (&self.step, running) {
            (Step::Installing(version), _) => Some(News::Installing(version.clone())),
            (Step::Installed(version), _) => Some(News::Installed(version.clone())),
            (_, Some(running)) => Some(News::Installed(running)),
            (Step::Failed(version, reason), _) => {
                Some(News::Failed(version.clone(), reason.clone()))
            }
            // The service may be older than this window.
            _ => status.updates.found.clone().filter(newer).map(News::Out),
        }
    }

    /// For the dialog about this computer.
    pub fn section<'a>(
        &'a self,
        status: &'a UpdateStatus,
        palette: Palette,
    ) -> Element<'a, Message> {
        let current = temoto_update::current();
        let found = status.found.as_ref().filter(|found| **found > current);
        let state = match (&self.step, found) {
            (Step::Looking, _) => Some("Looking for a newer version…".to_owned()),
            (Step::Installing(version), _) => Some(format!("Installing Temoto {version}…")),
            (Step::Installed(version), _) => Some(format!("Temoto {version} is installed.")),
            (_, Some(version)) => Some(format!("Temoto {version} is out.")),
            (Step::UpToDate, None) => Some("This is the newest version.".to_owned()),
            _ => None,
        };
        let is_busy = matches!(
            self.step,
            Step::Looking | Step::Installing(_) | Step::Installed(_)
        );
        let look = (!is_busy).then(|| secondary_button("Look now", palette, Message::Look));
        let version = text(format!("Temoto {current}")).size(style::TEXT);
        let version = row![
            column![version]
                .push(state.map(|state| style::note(state, palette)))
                .width(Length::Fill)
        ]
        .push(look)
        .spacing(space::M)
        .align_y(Alignment::Center);
        let daily = style::switch(
            "Look for a new version once a day",
            status.looks_daily,
            palette,
            Message::LookDaily,
        );
        column![version, daily].spacing(space::M).into()
    }
}

impl News {
    pub fn view(self, is_by_script: bool, palette: Palette) -> Element<'static, Message> {
        let (icon, tone) = match self {
            Self::Failed(..) => (Icon::Warning, palette.warning),
            Self::Installed(_) => (Icon::Done, palette.success),
            _ => (Icon::Download, palette.accent),
        };
        let (title, note) = self.words(is_by_script);
        let told = column![
            text(title).size(style::TEXT).font(style::BOLD),
            style::note(note, palette)
        ]
        .width(Length::Fill);
        let skip = |version| secondary_button("Skip", palette, Message::Skip(version));
        let page = |version| secondary_button("What is new", palette, Message::ShowPage(version));
        let install = |label, version| {
            let install = Message::Install(version);
            primary_button(Icon::Download, label, palette, install)
        };
        let row = row![style::icon(icon, 18.0, tone), told];
        let row = match self {
            Self::Out(version) => row
                .push(skip(version.clone()))
                .push(page(version.clone()))
                .push(is_by_script.then(|| install("Update", version))),
            Self::Failed(version, _) => row
                .push(skip(version.clone()))
                .push(page(version.clone()))
                .push(install("Try again", version)),
            Self::Installed(_) => {
                let reopen = Message::Reopen;
                row.push(primary_button(Icon::Reset, "Reopen", palette, reopen))
            }
            Self::Installing(_) => row,
        };
        let row = row.spacing(space::M).align_y(Alignment::Center);
        style::banner(row, tone, palette)
    }

    fn words(&self, is_by_script: bool) -> (String, String) {
        match self {
            Self::Out(version) => {
                let note = if is_by_script {
                    "Phones lose the connection for a moment while it is installed."
                } else {
                    "Update it the way you installed it."
                };
                (format!("Temoto {version} is out"), note.to_owned())
            }
            Self::Installing(version) => (
                format!("Installing Temoto {version}…"),
                "You can go on meanwhile.".to_owned(),
            ),
            Self::Installed(version) => (
                format!("Temoto {version} is installed"),
                "Reopen this window to use it. Update the app on your phone too.".to_owned(),
            ),
            Self::Failed(version, reason) => (
                format!("Temoto {version} was not installed"),
                reason.clone(),
            ),
        }
    }
}

impl App {
    pub fn update_itself(&mut self, message: Message) -> Task<AppMessage> {
        match message {
            Message::Look => self.look(),
            Message::Looked(result) => {
                if self.updates.step == Step::Looking {
                    self.updates.step = match &result {
                        Ok(None) => Step::UpToDate,
                        _ => Step::Idle,
                    };
                }
                self.report(result.map(|_| ()))
            }
            Message::LookDaily(on) => {
                self.ask(move |client| async move { client.look_daily(on).await })
            }
            Message::Skip(version) => {
                self.updates.step = Step::Idle;
                self.ask(move |client| async move { client.skip_update(&version).await })
            }
            Message::ShowPage(version) => {
                let page = temoto_update::page(&version);
                Task::future(async move {
                    let shown = temoto_system::launch::browse(&page).await;
                    AppMessage::Done(shown.map_err(|_| format!("Open {page} in your browser.")))
                })
            }
            Message::Install(version) => {
                if matches!(self.updates.step, Step::Installing(_)) {
                    return Task::none();
                }
                self.updates.step = Step::Installing(version.clone());
                Task::future(async move {
                    let result = temoto_update::install(version.clone(), false).await;
                    let result = result.map_err(|error| error.to_string());
                    AppMessage::Update(Message::Installed(version, result))
                })
            }
            Message::Installed(version, result) => {
                self.updates.step = match result {
                    Ok(()) => Step::Installed(version),
                    Err(reason) => Step::Failed(version, reason),
                };
                Task::none()
            }
            Message::Reopen => self.reopen(),
            Message::Replace => {
                let error = launch::replace();
                self.warn(format!("Temoto does not start again: {error}"))
            }
        }
    }

    fn look(&mut self) -> Task<AppMessage> {
        let Link::Running(client) = self.link.clone() else {
            return self.warn("Temoto's service is not running.".to_owned());
        };
        self.updates.step = Step::Looking;
        Task::future(async move {
            let found = client.look_for_update().await;
            let found = found.map_err(|error| error.to_string());
            AppMessage::Update(Message::Looked(found))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEW: Version = Version::new(900, 0, 0);

    fn app() -> App {
        let (mut app, _) = App::new(false, None);
        app.status.updates.found = Some(NEW);
        app
    }

    fn news(app: &App) -> Option<News> {
        app.updates.news(&app.status)
    }

    fn update(app: &mut App, message: Message) {
        let _ = app.update(AppMessage::Update(message));
    }

    #[test]
    fn an_update_goes_from_out_to_installed() {
        let mut app = app();
        assert_eq!(news(&app), Some(News::Out(NEW)));
        update(&mut app, Message::Install(NEW));
        assert_eq!(news(&app), Some(News::Installing(NEW)));
        let failed = Message::Installed(NEW, Err("no space".to_owned()));
        update(&mut app, failed);
        let reason = "no space".to_owned();
        assert_eq!(news(&app), Some(News::Failed(NEW, reason)));
        update(&mut app, Message::Install(NEW));
        update(&mut app, Message::Installed(NEW, Ok(())));
        app.status = Status::default();
        assert_eq!(news(&app), Some(News::Installed(NEW)));
    }

    #[test]
    fn a_window_of_an_older_version_says_so() {
        let mut app = app();
        app.status = Status {
            version: Some(NEW),
            ..Status::default()
        };
        assert_eq!(news(&app), Some(News::Installed(NEW)));
        app.updates.step = Step::Failed(Version::new(800, 0, 0), "no network".to_owned());
        assert_eq!(
            news(&app),
            Some(News::Installed(NEW)),
            "there is no way back"
        );
        app.updates.step = Step::Idle;
        app.status.version = Some(temoto_update::current());
        assert_eq!(news(&app), None);
        app.status.updates.found = Some(temoto_update::current());
        assert_eq!(news(&app), None, "the service is older");
    }

    #[test]
    fn looking_tells_how_it_went() {
        let mut app = app();
        update(&mut app, Message::Look);
        assert!(app.toast.is_some(), "there is no service to ask");
        assert_eq!(app.updates.step, Step::Idle);
        for (result, step) in [
            (Ok(None), Step::UpToDate),
            (Ok(Some(NEW)), Step::Idle),
            (Err("no network".to_owned()), Step::Idle),
        ] {
            app.updates.step = Step::Looking;
            update(&mut app, Message::Looked(result));
            assert_eq!(app.updates.step, step);
        }
        assert_eq!(app.toast.as_ref().unwrap().text, "no network");
    }
}
