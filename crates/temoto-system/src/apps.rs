//! The installed apps, and starting them.

use std::collections::HashSet;
use std::path::PathBuf;

use freedesktop_desktop_entry::{
    DesktopEntry, Iter, current_desktop, default_paths, get_languages_from_env,
};

use crate::launch::{self, LaunchError, find_program};

/// Tried in this order for apps that run in a terminal, with what comes before the program.
const TERMINALS: [(&str, &[&str]); 9] = [
    ("xdg-terminal-exec", &[]),
    ("cosmic-term", &["--"]),
    ("ptyxis", &["--"]),
    ("gnome-terminal", &["--"]),
    ("konsole", &["-e"]),
    ("kitty", &[]),
    ("foot", &[]),
    ("alacritty", &["-e"]),
    ("xterm", &["-e"]),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// The name of its desktop file without the ending.
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
}

/// The apps a launcher would show, by name.
pub fn installed() -> Vec<App> {
    let languages = get_languages_from_env();
    let desktop = current_desktop().unwrap_or_default();
    let mut seen = HashSet::new();
    let mut apps: Vec<App> = Iter::new(default_paths())
        .entries(Some(&languages))
        // An entry in the user's folder replaces the system's, even to hide it.
        .filter(|entry| seen.insert(entry.id().to_owned()))
        .filter(|entry| is_shown(entry, &desktop))
        .map(|entry| app(&entry, &languages))
        .collect();
    apps.sort_by_cached_key(|app| (app.name.to_lowercase(), app.id.clone()));
    apps
}

pub fn find(id: &str) -> Option<App> {
    let languages = get_languages_from_env();
    entry(id).map(|entry| app(&entry, &languages))
}

/// The ID of the app that a window belongs to, by what the window calls it.
pub fn of_window(name: &str) -> Option<String> {
    let entries = Iter::new(default_paths()).entries(None::<&[&str]>);
    belonging(name, entries.filter(|entry| !entry.hidden()))
}

/// Most windows use the ID. Some have a name that the entry tells, or leave out who made the app.
fn belonging(name: &str, entries: impl Iterator<Item = DesktopEntry>) -> Option<String> {
    let is_same = |other: &str| other.eq_ignore_ascii_case(name);
    let fits = |entry: &DesktopEntry| {
        let id = entry.id();
        if id == name {
            Some(0)
        } else if is_same(id) {
            Some(1)
        } else if entry.startup_wm_class().is_some_and(is_same) {
            Some(2)
        } else {
            id.rsplit('.').next().is_some_and(is_same).then_some(3)
        }
    };
    entries
        .filter_map(|entry| Some((fits(&entry)?, entry.no_display(), entry.id().to_owned())))
        .min_by_key(|(rank, is_helper, _)| (*rank, *is_helper))
        .map(|(.., id)| id)
}

/// Starts an app and returns once it seems to run.
pub async fn start(id: &str) -> Result<(), LaunchError> {
    let entry = entry(id).ok_or_else(|| LaunchError::NoSuchApp(id.to_owned()))?;
    let program = entry
        .parse_exec()
        .map_err(|error| LaunchError::BadEntry(error.to_string()))?;
    let folder = entry
        .path()
        .filter(|path| !path.is_empty())
        .map(PathBuf::from);
    if entry.terminal() {
        return launch::start(id, in_a_terminal(program)?, folder).await;
    }
    launch::start(id, program, folder).await
}

fn entry(id: &str) -> Option<DesktopEntry> {
    let languages = get_languages_from_env();
    // Only the file's name is known before reading it; its folder can be part of the ID too.
    let could_be = |path: &PathBuf| {
        path.file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| id.ends_with(stem))
    };
    Iter::new(default_paths())
        .filter(could_be)
        .filter_map(|path| DesktopEntry::from_path(path, Some(&languages)).ok())
        .find(|entry| entry.id() == id)
        .filter(|entry| !entry.hidden())
}

fn app(entry: &DesktopEntry, languages: &[String]) -> App {
    App {
        id: entry.id().to_owned(),
        name: entry
            .full_name(languages)
            .map_or_else(|| entry.id().to_owned(), |name| name.trim().to_owned()),
        icon: entry
            .icon()
            .filter(|icon| !icon.is_empty())
            .map(str::to_owned),
    }
}

fn is_shown(entry: &DesktopEntry, desktop: &[String]) -> bool {
    let names_us = |list: Option<Vec<&str>>| {
        list.map(|list| {
            list.iter()
                .any(|name| desktop.iter().any(|ours| ours.eq_ignore_ascii_case(name)))
        })
    };
    entry.type_().is_none_or(|kind| kind == "Application")
        && entry.exec().is_some()
        && !entry.no_display()
        && !entry.hidden()
        && names_us(entry.only_show_in()).unwrap_or(true)
        && !names_us(entry.not_show_in()).unwrap_or(false)
        && entry
            .try_exec()
            .is_none_or(|program| find_program(program).is_some())
}

/// What to start to run a program in a terminal window.
pub(crate) fn in_a_terminal(program: Vec<String>) -> Result<Vec<String>, LaunchError> {
    in_terminal(program, |name| find_program(name).is_some()).ok_or(LaunchError::NoTerminal)
}

fn in_terminal(program: Vec<String>, is_installed: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    let (terminal, options) = TERMINALS.iter().find(|(name, _)| is_installed(name))?;
    let start = std::iter::once(*terminal).chain(options.iter().copied());
    Some(start.map(str::to_owned).chain(program).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(lines: &str) -> DesktopEntry {
        let text = format!("[Desktop Entry]\nName=App\nExec=true %U\n{lines}");
        DesktopEntry::from_str("/a/my.app.desktop", &text, None::<&[&str]>).unwrap()
    }

    #[test]
    fn launchers_show_what_belongs_there() {
        let desktop = ["COSMIC".to_owned()];
        let shown = |lines| is_shown(&parsed(lines), &desktop);
        assert!(shown("Type=Application"));
        assert!(shown("OnlyShowIn=GNOME;cosmic;"));
        assert!(shown("NotShowIn=KDE;"));
        for hidden in [
            "NoDisplay=true",
            "Hidden=true",
            "Type=Link",
            "OnlyShowIn=KDE;",
            "NotShowIn=COSMIC;",
            "TryExec=temoto-does-not-exist",
        ] {
            assert!(!shown(hidden), "{hidden}");
        }
    }

    #[test]
    fn a_window_finds_its_app() {
        let entry = |id: &str, lines: &str| {
            let text = format!("[Desktop Entry]\nName=App\nExec=true\n{lines}");
            let path = format!("/a/{id}.desktop");
            DesktopEntry::from_str(path, &text, None::<&[&str]>).unwrap()
        };
        let all = || {
            [
                entry("org.mozilla.firefox", ""),
                entry("code-links", "StartupWMClass=Code - OSS\nNoDisplay=true"),
                entry("code", "StartupWMClass=Code - OSS"),
                entry("com.example.code", ""),
            ]
        };
        let found = |name| belonging(name, all().into_iter());
        assert_eq!(found("firefox").as_deref(), Some("org.mozilla.firefox"));
        assert_eq!(found("code - oss").as_deref(), Some("code"));
        assert_eq!(found("Code").as_deref(), Some("code"));
        assert_eq!(found("gimp"), None);
    }

    #[test]
    fn placeholders_are_left_out() {
        assert_eq!(parsed("").parse_exec().unwrap(), ["true"]);
        assert_eq!(app(&parsed(""), &[]).id, "my.app");
    }

    #[test]
    fn the_first_installed_terminal_is_used() {
        let program = || vec!["htop".to_owned()];
        let found = in_terminal(program(), |name| ["konsole", "xterm"].contains(&name));
        assert_eq!(found.unwrap(), ["konsole", "-e", "htop"]);
        assert_eq!(in_terminal(program(), |_| false), None);
    }

    #[tokio::test]
    async fn a_missing_app_is_an_error() {
        let started = start("dev.samuelba.DoesNotExist").await;
        assert!(matches!(started, Err(LaunchError::NoSuchApp(_))));
    }
}
