//! A profile as a file, to keep it or to take it to another computer.

use std::collections::{BTreeMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use serde::{Deserialize, Serialize};
use temoto_deck::{Deck, DeckError, IconSource};
use temoto_system::icons::Icons;
use temoto_system::{MAX_FILE, read_file};
use temoto_update::Version;

use crate::storage::{Storage, store};

pub const ENDING: &str = "temoto";

#[derive(Debug, Serialize, Deserialize)]
struct ProfileFile {
    /// The version that wrote it.
    temoto: Version,
    /// Holds only what the profile shows. Its own pictures are named as in `pictures`.
    deck: Deck,
    /// PNG files in Base64.
    #[serde(default)]
    pictures: BTreeMap<String, String>,
}

/// What every version can read.
#[derive(Debug, Deserialize)]
struct Header {
    temoto: Version,
}

#[derive(Debug, thiserror::Error)]
pub enum ProfileFileError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("it would be larger than {} MiB", MAX_FILE / 1024 / 1024)]
    TooLarge,
    #[error("it is not a profile of Temoto")]
    NotAProfile,
    #[error("it was made with Temoto {0}; update Temoto to open it")]
    TooNew(Version),
    #[error("it does not hold one profile")]
    NotOne,
    #[error("it is damaged: {0}")]
    Damaged(String),
    #[error("it is damaged: {0}")]
    Deck(#[from] DeckError),
}

/// Writes a deck that holds only one profile, and tells how many pictures could not be drawn and
/// are left out. Blocks while it draws them.
pub fn write(path: &Path, deck: &Deck) -> Result<usize, ProfileFileError> {
    let (deck, pictures, left_out) = with_pictures_named(deck);
    let file = ProfileFile {
        temoto: temoto_update::current(),
        deck,
        pictures,
    };
    let text = ron::ser::to_string_pretty(&file, ron::ser::PrettyConfig::default())
        .map_err(io::Error::other)?;
    if text.len() as u64 > MAX_FILE {
        return Err(ProfileFileError::TooLarge);
    }
    store::write(path, text)?;
    Ok(left_out)
}

/// Reads a deck with the one profile of the file, and keeps its pictures in the storage.
pub fn read(path: &Path, storage: &Storage) -> Result<Deck, ProfileFileError> {
    let text = String::from_utf8(read_file(path)?).map_err(|_| ProfileFileError::NotAProfile)?;
    let file = parse(&text)?;
    let [profile] = file.deck.profiles.as_slice() else {
        return Err(ProfileFileError::NotOne);
    };
    // First, as a stranger's file may hold any number of other components.
    let deck = file.deck.only(profile.id)?;
    deck.validate()?;
    let used: HashSet<&Path> = deck
        .library
        .iter()
        .filter_map(|component| match &component.style.icon {
            Some(IconSource::File(path)) => Some(path.as_path()),
            _ => None,
        })
        .collect();
    let mut kept = BTreeMap::new();
    for (name, picture) in &file.pictures {
        if !used.contains(Path::new(name)) {
            continue;
        }
        let png = BASE64_STANDARD
            .decode(picture)
            .map_err(|error| ProfileFileError::Damaged(error.to_string()))?;
        kept.insert(PathBuf::from(name), storage.keep_picture(&png)?);
    }
    // Any other path is dropped, as a stranger's file must not point to files of the user.
    Ok(with_files(&deck, |path| kept.get(path).cloned()))
}

fn parse(text: &str) -> Result<ProfileFile, ProfileFileError> {
    ron::from_str(text).map_err(|error| match ron::from_str::<Header>(text) {
        Err(_) => ProfileFileError::NotAProfile,
        Ok(header) if header.temoto > temoto_update::current() => {
            ProfileFileError::TooNew(header.temoto)
        }
        Ok(_) => ProfileFileError::Damaged(error.to_string()),
    })
}

/// Takes the pictures out of the user's files, and counts those that cannot be drawn.
fn with_pictures_named(deck: &Deck) -> (Deck, BTreeMap<String, String>, usize) {
    let icons = Icons::of_desktop();
    let mut names: BTreeMap<PathBuf, Option<String>> = BTreeMap::new();
    let mut pictures = BTreeMap::new();
    let deck = with_files(deck, |path| {
        let name = names.entry(path.to_owned()).or_insert_with(|| {
            let icon = icons
                .draw(&IconSource::File(path.to_owned()))
                .inspect_err(|error| tracing::warn!(?path, %error, "left out of the file"))
                .ok()?;
            let name = format!("{}.png", pictures.len() + 1);
            pictures.insert(name.clone(), BASE64_STANDARD.encode(icon.png));
            Some(name)
        });
        name.as_ref().map(PathBuf::from)
    });
    let left_out = names.values().filter(|name| name.is_none()).count();
    (deck, pictures, left_out)
}

/// The deck with other files for its icons. An icon without one becomes the usual icon.
fn with_files(deck: &Deck, mut change: impl FnMut(&Path) -> Option<PathBuf>) -> Deck {
    let mut deck = deck.clone();
    for component in &mut deck.library {
        if let Some(IconSource::File(path)) = &component.style.icon {
            component.style.icon = change(path).map(IconSource::File);
        }
    }
    deck
}

#[cfg(test)]
mod tests {
    use temoto_deck::{Kind, Style};

    use super::*;
    use crate::starter;

    const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><rect width="9" height="9" fill="#f00"/></svg>"##;

    fn with_icons(files: &[&Path]) -> Deck {
        let mut deck = starter::deck().unwrap();
        for (component, file) in deck.library.iter_mut().zip(files) {
            component.style = Style {
                icon: Some(IconSource::File((*file).to_owned())),
                ..Style::default()
            };
        }
        deck
    }

    fn file_of(deck: &Deck, index: usize) -> Option<&Path> {
        match &deck.library[index].style.icon {
            Some(IconSource::File(path)) => Some(path),
            _ => None,
        }
    }

    #[test]
    fn a_profile_comes_back_with_its_pictures() {
        let (here, there) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let svg = here.path().join("secret-name.svg");
        std::fs::write(&svg, SVG).unwrap();
        let gone = here.path().join("gone.png");
        let deck = with_icons(&[&svg, &svg, &gone]);
        let path = here.path().join("Phone.temoto");
        assert_eq!(write(&path, &deck).unwrap(), 1);
        std::fs::remove_file(&svg).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("secret-name"), "paths stay private");

        let read = read(&path, &Storage::at(there.path())).unwrap();
        assert_eq!(read.profiles, deck.profiles);
        let picture = file_of(&read, 0).unwrap();
        assert!(picture.starts_with(there.path()));
        assert_eq!(file_of(&read, 1), Some(picture), "it is kept once");
        assert_eq!(file_of(&read, 2), None);
        let drawn = Icons::of_desktop().draw(&IconSource::File(picture.to_owned()));
        assert!(drawn.is_ok());
    }

    #[test]
    fn a_file_cannot_point_to_files_of_the_user() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("odd.temoto");
        let file = ProfileFile {
            temoto: temoto_update::current(),
            deck: with_icons(&[Path::new("/etc/hostname")]),
            pictures: BTreeMap::new(),
        };
        std::fs::write(&path, ron::to_string(&file).unwrap()).unwrap();
        let read = read(&path, &Storage::at(folder.path())).unwrap();
        assert_eq!(file_of(&read, 0), None);
    }

    #[test]
    fn only_what_the_one_profile_shows_is_read() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("odd.temoto");
        let save = |deck: &Deck, names: &[&str]| {
            let picture = |name: &&str| ((*name).to_owned(), BASE64_STANDARD.encode(name));
            let file = ProfileFile {
                temoto: temoto_update::current(),
                deck: deck.clone(),
                pictures: names.iter().map(picture).collect(),
            };
            std::fs::write(&path, ron::to_string(&file).unwrap()).unwrap();
        };
        let storage = Storage::at(folder.path());
        let shown = with_icons(&[Path::new("1.png")]);
        let hidden = Kind::Command {
            script: "true".to_owned(),
            confirm: false,
            shell: temoto_deck::Shell::Plain,
            status: None,
        };
        let (deck, _) = shown.add_component(hidden, Style::default()).unwrap();
        save(&deck, &["1.png", "2.png", "3.png"]);
        let read_deck = read(&path, &storage).unwrap();
        assert_eq!(read_deck.library.len(), shown.library.len());
        let kept = std::fs::read_dir(folder.path().join("data/pictures")).unwrap();
        assert_eq!(kept.count(), 1);

        let grid = deck.profiles[0].grid;
        let (two, _) = deck
            .add_profile("Second", grid, temoto_deck::Orientation::Portrait)
            .unwrap();
        save(&two, &[]);
        let error = read(&path, &storage).unwrap_err();
        assert!(matches!(error, ProfileFileError::NotOne));
    }

    #[test]
    fn what_is_wrong_with_a_file_is_told() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("odd.temoto");
        let error = |text: &str| {
            std::fs::write(&path, text).unwrap();
            read(&path, &Storage::at(folder.path())).unwrap_err()
        };
        assert!(matches!(error("hello"), ProfileFileError::NotAProfile));
        let new = r#"(temoto: "99.0.0", deck: (library: [(id: 1, kind: Teleport(to: "Mars"))]))"#;
        assert!(matches!(error(new), ProfileFileError::TooNew(version) if version.major == 99));
        let damaged = new.replace("99.0.0", "0.1.0");
        assert!(matches!(error(&damaged), ProfileFileError::Damaged(_)));

        let mut deck = starter::deck().unwrap();
        deck.library
            .retain(|component| component.kind != Kind::Microphone);
        let file = ProfileFile {
            temoto: temoto_update::current(),
            deck,
            pictures: BTreeMap::new(),
        };
        let broken = error(&ron::to_string(&file).unwrap());
        assert!(matches!(broken, ProfileFileError::Deck(_)));
    }
}
