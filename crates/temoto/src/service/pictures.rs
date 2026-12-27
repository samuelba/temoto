//! The pictures phones can ask for, by the hash of their content.

use std::collections::{HashMap, HashSet, VecDeque};

use sha2::{Digest as _, Sha256};
use temoto_deck::{Deck, IconSource, Kind};
use temoto_link::hub::Bytes;
use temoto_protocol::{BlobId, Hex, Icon, MAX_BLOB};
use temoto_system::apps;
use temoto_system::icons::Icons;

use super::layout::{Looks, usual_icon};
use crate::website_icons::WebsiteIcons;

const COVERS: usize = 16;

/// The icons and app names of a deck.
#[derive(Debug, Clone, Default)]
pub struct Pictures {
    icons: HashMap<IconSource, (Icon, Bytes)>,
    apps: HashMap<String, String>,
}

impl Pictures {
    /// Draws what the deck needs, and takes from `earlier` what cannot have changed. Blocks.
    pub fn of(deck: &Deck, websites: &WebsiteIcons, earlier: &Self) -> Self {
        let theme = Icons::of_desktop();
        let mut pictures = Self::default();
        for component in &deck.library {
            if let Kind::App { id } = &component.kind
                && let Some(app) = apps::find(id)
            {
                pictures.apps.insert(id.clone(), app.name);
            }
            let usual = usual_icon(&component.kind);
            for source in component.style.icon.iter().chain(&usual) {
                if pictures.icons.contains_key(source) {
                    continue;
                }
                let kept = match source {
                    IconSource::Library(_) => earlier.icons.get(source).cloned(),
                    IconSource::App(_) | IconSource::File(_) | IconSource::Website(_) => None,
                };
                if let Some(drawn) = kept.or_else(|| draw(&theme, websites, source)) {
                    pictures.icons.insert(source.clone(), drawn);
                }
            }
        }
        pictures
    }

    pub fn get(&self, id: BlobId) -> Option<Bytes> {
        self.icons
            .values()
            .find(|(icon, _)| icon.blob == id)
            .map(|(_, png)| png.clone())
    }
}

impl Looks for Pictures {
    fn app_name(&self, id: &str) -> Option<String> {
        self.apps.get(id).cloned()
    }

    fn icon(&self, source: &IconSource) -> Option<Icon> {
        self.icons.get(source).map(|(icon, _)| *icon)
    }
}

fn draw(theme: &Icons, websites: &WebsiteIcons, source: &IconSource) -> Option<(Icon, Bytes)> {
    let drawn = websites
        .draw(theme, source)
        .inspect_err(|error| tracing::warn!(?source, %error, "no icon"))
        .ok()?;
    let png = Bytes::from(drawn.png);
    let blob = blob_id(&png)?;
    let tint = drawn.tint;
    Some((Icon { blob, tint }, png))
}

/// The covers shown lately.
#[derive(Debug, Default)]
pub struct Covers(VecDeque<(BlobId, Bytes)>);

impl Covers {
    /// Keeps the picture, and drops the oldest ones that are not `shown`.
    pub fn add(&mut self, png: Vec<u8>, shown: &HashSet<BlobId>) -> Option<BlobId> {
        let id = blob_id(&png)?;
        self.0.retain(|(kept, _)| *kept != id);
        self.0.push_front((id, png.into()));
        let mut spare = COVERS;
        self.0.retain(|(kept, _)| {
            let fits = spare > 0;
            spare = spare.saturating_sub(1);
            fits || shown.contains(kept)
        });
        Some(id)
    }

    pub fn get(&self, id: BlobId) -> Option<Bytes> {
        self.0
            .iter()
            .find(|(kept, _)| *kept == id)
            .map(|(_, png)| png.clone())
    }
}

/// Nothing for a picture that is too large to send.
fn blob_id(png: &[u8]) -> Option<BlobId> {
    if png.len() > MAX_BLOB {
        return None;
    }
    Sha256::digest(png).first_chunk().copied().map(Hex)
}

#[cfg(test)]
mod tests {
    use temoto_deck::{Grid, Orientation, Style};

    use super::*;

    #[test]
    fn a_changed_file_becomes_another_picture() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("icon.svg");
        let paint = |color: &str| {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="9" height="9"><rect width="9" height="9" fill="{color}"/></svg>"#
            );
            std::fs::write(&path, svg).unwrap();
        };
        paint("red");
        let grid = Grid::new(4, 6).unwrap();
        let (deck, _) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let file = IconSource::File(path.clone());
        let style = Style {
            icon: Some(file.clone()),
            ..Style::default()
        };
        let (deck, _) = deck.add_component(Kind::Microphone, style).unwrap();
        let websites = WebsiteIcons::at(folder.path().join("websites"));
        let red = Pictures::of(&deck, &websites, &Pictures::default());
        paint("blue");
        let blue = Pictures::of(&deck, &websites, &red);
        let (before, after) = (red.icon(&file).unwrap(), blue.icon(&file).unwrap());
        assert_ne!(before.blob, after.blob);
        assert!(blue.get(after.blob).is_some());
        assert!(blue.get(before.blob).is_none());
        let usual = IconSource::Library("mic".into());
        assert_eq!(red.icon(&usual), blue.icon(&usual));
    }

    #[test]
    fn old_covers_are_forgotten() {
        let mut covers = Covers::default();
        let shown = HashSet::from([covers.add(vec![200], &HashSet::new()).unwrap()]);
        let first = covers.add(vec![0], &shown).unwrap();
        for byte in 1..COVERS {
            covers.add(vec![u8::try_from(byte).unwrap()], &shown);
        }
        assert!(covers.get(first).is_some());
        covers.add(vec![255], &shown);
        assert!(covers.get(first).is_none());
        assert!(shown.iter().all(|id| covers.get(*id).is_some()));
        assert_eq!(covers.add(vec![0; MAX_BLOB + 1], &shown), None);
    }
}
