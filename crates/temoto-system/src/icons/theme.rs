//! Finds the file of a named icon, as the freedesktop.org icon theme specification describes.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

const ENDINGS: [&str; 2] = ["svg", "png"];
const FALLBACK: &str = "hicolor";

/// The icon folders of the desktop's theme and of those it builds on, best first.
#[derive(Debug, Default)]
pub struct Folders {
    themes: Vec<Theme>,
    loose: Vec<PathBuf>,
}

#[derive(Debug, Default)]
struct Theme {
    folders: Vec<PathBuf>,
    parents: Vec<String>,
}

impl Folders {
    /// The icons of the theme the user chose, best at the given size in pixels.
    pub fn of_desktop(side: u32) -> Self {
        Self::of_theme(chosen().as_deref(), &places(), side)
    }

    fn of_theme(name: Option<&str>, places: &[PathBuf], side: u32) -> Self {
        let mut seen = HashSet::from([FALLBACK.to_owned()]);
        let mut waiting: Vec<String> = name.map(str::to_owned).into_iter().collect();
        let mut themes = Vec::new();
        while let Some(name) = waiting.pop() {
            if !seen.insert(name.clone()) {
                continue;
            }
            let theme = Theme::read(&name, places, side);
            waiting.extend(theme.parents.iter().rev().cloned());
            themes.push(theme);
        }
        themes.push(Theme::read(FALLBACK, places, side));
        // Better an icon in another style than none.
        let others = installed(places)
            .into_iter()
            .filter(|name| !seen.contains(name));
        themes.extend(others.map(|name| Theme::read(&name, places, side)));
        Self {
            themes,
            loose: places.to_vec(),
        }
    }

    pub fn find(&self, name: &str) -> Option<PathBuf> {
        let name = ENDINGS
            .iter()
            .find_map(|ending| name.strip_suffix(ending)?.strip_suffix('.'))
            .unwrap_or(name);
        let folders = self.themes.iter().flat_map(|theme| &theme.folders);
        folders.chain(&self.loose).find_map(|folder| {
            ENDINGS
                .iter()
                .map(|ending| folder.join(format!("{name}.{ending}")))
                .find(|path| path.is_file())
        })
    }
}

impl Theme {
    fn read(name: &str, places: &[PathBuf], side: u32) -> Self {
        let index = places
            .iter()
            .find_map(|place| std::fs::read_to_string(place.join(name).join("index.theme")).ok())
            .unwrap_or_default();
        let (parents, mut sizes) = parse(&index);
        // The smallest that is large enough, then the largest of the others.
        sizes.sort_by_key(|(_, size)| (*size < side, size.abs_diff(side)));
        let folders = sizes
            .iter()
            .flat_map(|(folder, _)| {
                places
                    .iter()
                    .map(move |place| place.join(name).join(folder))
            })
            .filter(|folder| folder.is_dir())
            .collect();
        Self { folders, parents }
    }
}

/// The parents of a theme, and its folders with the largest size in pixels each is made for.
fn parse(index: &str) -> (Vec<String>, Vec<(String, u32)>) {
    let mut parents = Vec::new();
    let mut folders: Vec<(String, u32)> = Vec::new();
    for section in index.split("\n[") {
        let mut lines = section.lines();
        let title = lines.next().unwrap_or_default();
        let title = title
            .trim_start_matches('[')
            .trim_end()
            .trim_end_matches(']');
        let value = |key: &str| {
            section.lines().find_map(|line| {
                let (name, value) = line.split_once('=')?;
                (name.trim() == key).then(|| value.trim())
            })
        };
        if title == "Icon Theme" {
            let listed = value("Inherits").unwrap_or_default().split(',');
            parents = listed
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect();
            continue;
        }
        let number = |key| value(key).and_then(|value| value.parse::<u32>().ok());
        if let Some(size) = number("Size") {
            let largest = match value("Type") {
                Some("Scalable") => number("MaxSize").unwrap_or(size),
                _ => size,
            };
            let scale = number("Scale").unwrap_or(1);
            folders.push((title.to_owned(), largest.saturating_mul(scale)));
        }
    }
    (parents, folders)
}

/// The folder name of the theme that is set for the desktop.
fn chosen() -> Option<String> {
    let asked = Command::new("timeout")
        .args([
            "2",
            "gsettings",
            "get",
            "org.gnome.desktop.interface",
            "icon-theme",
        ])
        .output()
        .ok()
        .filter(|asked| asked.status.success())?;
    let name = String::from_utf8(asked.stdout).ok()?;
    let name = name.trim().trim_matches('\'');
    (!name.is_empty() && !name.contains('/')).then(|| name.to_owned())
}

fn places() -> Vec<PathBuf> {
    let home = std::env::home_dir().unwrap_or_default();
    let own = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".local/share"));
    let shared = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|list| !list.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    let shared = std::env::split_paths(&shared).map(|path| path.join("icons"));
    [home.join(".icons"), own.join("icons")]
        .into_iter()
        .chain(shared)
        .chain([PathBuf::from("/usr/share/pixmaps")])
        .filter(|path| path.is_dir())
        .collect()
}

fn installed(places: &[PathBuf]) -> Vec<String> {
    let has_index = |folder: &Path| folder.join("index.theme").is_file();
    let mut names: Vec<String> = places
        .iter()
        .filter_map(|place| std::fs::read_dir(place).ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| has_index(path))
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add(place: &Path, file: &str, content: &str) {
        let path = place.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn theme(place: &Path, name: &str, parents: &str) {
        let index = format!(
            "[Icon Theme]\nName=Other {name}\nInherits={parents}\n\n[16/apps]\nSize=16\n\n\
             [256/apps]\nSize=256\n\n[any/apps]\nSize=16\nType=Scalable\nMinSize=8\nMaxSize=200\n"
        );
        add(place, &format!("{name}/index.theme"), &index);
    }

    fn found(places: &[PathBuf], chosen: &str, icon: &str) -> Option<String> {
        let path = Folders::of_theme(Some(chosen), places, 192).find(icon)?;
        let place = places.iter().find(|place| path.starts_with(place)).unwrap();
        Some(path.strip_prefix(place).unwrap().display().to_string())
    }

    #[test]
    fn parents_of_parents_are_searched_before_the_fallback() {
        let folder = tempfile::tempdir().unwrap();
        let place = folder.path();
        theme(place, "chosen", "parent,hicolor");
        theme(place, "parent", "missing,grandparent,chosen");
        theme(place, "grandparent", "");
        theme(place, "hicolor", "");
        theme(place, "another", "");
        for file in [
            "grandparent/16/apps/files.png",
            "hicolor/256/apps/files.png",
            "hicolor/16/apps/mail.svg",
            "another/256/apps/mail.png",
            "another/16/apps/rare.png",
            "loose.png",
        ] {
            add(place, file, "");
        }
        let places = [place.to_owned()];
        let found = |icon| found(&places, "chosen", icon);
        assert_eq!(found("files").unwrap(), "grandparent/16/apps/files.png");
        assert_eq!(found("mail").unwrap(), "hicolor/16/apps/mail.svg");
        assert_eq!(found("rare").unwrap(), "another/16/apps/rare.png");
        assert_eq!(found("loose.png").unwrap(), "loose.png");
        assert_eq!(found("nothing"), None);
    }

    #[test]
    fn the_size_that_fits_best_is_used() {
        let (own, shared) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        theme(shared.path(), "hicolor", "");
        for file in ["hicolor/16/apps/a.png", "hicolor/256/apps/a.png"] {
            add(shared.path(), file, "");
        }
        let places = [own.path().to_owned(), shared.path().to_owned()];
        let found = || found(&places, "gone", "a").unwrap();
        assert_eq!(found(), "hicolor/256/apps/a.png");
        add(own.path(), "hicolor/any/apps/a.svg", "");
        assert_eq!(found(), "hicolor/any/apps/a.svg");
    }
}
