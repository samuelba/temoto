//! Icons as pictures to send: of apps, from the bundled library, or from the user's files.

mod theme;

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{self, Tree};
use temoto_deck::IconSource;

use crate::{apps, picture};

/// Sharp on a large tile of a dense screen.
pub(crate) const SIDE: u32 = 192;
/// Stands for any website.
pub const GLOBE: &str = "globe";

/// Lucide, one icon per line: its name, its tags, and what it is drawn with.
static LUCIDE: LazyLock<Vec<LibraryIcon>> = LazyLock::new(|| {
    include_str!("../assets/lucide.tsv")
        .lines()
        .filter_map(|line| {
            let mut fields = line.splitn(3, '\t');
            Some(LibraryIcon {
                name: fields.next()?,
                tags: fields.next()?,
                shapes: fields.next()?,
            })
        })
        .collect()
});

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryIcon {
    pub name: &'static str,
    tags: &'static str,
    shapes: &'static str,
}

impl LibraryIcon {
    /// The icon as white lines on nothing.
    pub fn svg(&self) -> String {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{}</svg>"##,
            self.shapes
        )
    }
}

/// The library's icons that match every word, those whose name does first.
pub fn search(words: &str) -> Vec<LibraryIcon> {
    let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
    let (named, tagged): (Vec<_>, Vec<_>) = LUCIDE
        .iter()
        .copied()
        .filter(|icon| {
            words
                .iter()
                .all(|word| icon.name.contains(word) || icon.tags.contains(word))
        })
        .partition(|icon| words.iter().all(|word| icon.name.contains(word)));
    named.into_iter().chain(tagged).collect()
}

pub fn library(name: &str) -> Option<LibraryIcon> {
    LUCIDE.iter().copied().find(|icon| icon.name == name)
}

#[derive(Debug, thiserror::Error)]
pub enum IconError {
    #[error("there is no such icon")]
    Missing,
    #[error("cannot read the icon: {0}")]
    Read(#[from] std::io::Error),
    #[error("the icon is no drawing: {0}")]
    Svg(#[from] usvg::Error),
    #[error("the icon is no picture: {0}")]
    Picture(#[from] image::ImageError),
    #[error("the icon cannot be drawn")]
    Draw,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub png: Vec<u8>,
    /// Whether it is a shape to fill with a color, rather than a picture with its own.
    pub tint: bool,
}

/// A decoded picture, four bytes for every pixel: red, green, blue and alpha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Icon {
    pub fn pixels(&self) -> Result<Pixels, IconError> {
        let picture = image::load_from_memory_with_format(&self.png, image::ImageFormat::Png)?;
        Ok(Pixels {
            width: picture.width(),
            height: picture.height(),
            rgba: picture.into_rgba8().into_raw(),
        })
    }
}

/// Draws icons, those of apps in the theme that was set when this was made. Make a new one now
/// and then: the theme can change, and new apps can bring new folders.
#[derive(Debug)]
pub struct Icons(theme::Folders);

impl Icons {
    /// Blocks for a moment.
    pub fn of_desktop() -> Self {
        Self(theme::Folders::of_desktop(SIDE))
    }

    /// Blocks for a moment.
    pub fn draw(&self, source: &IconSource) -> Result<Icon, IconError> {
        match source {
            IconSource::Library(name) => {
                let icon = library(name).ok_or(IconError::Missing)?;
                Ok(Icon {
                    png: draw_svg(icon.svg().as_bytes())?,
                    tint: true,
                })
            }
            IconSource::App(id) => {
                let path = apps::find(id)
                    .and_then(|app| self.of_app(&app.icon?))
                    .ok_or(IconError::Missing)?;
                Ok(Icon {
                    png: draw_file(&path)?,
                    tint: is_symbolic(&path),
                })
            }
            IconSource::File(path) => Ok(Icon {
                png: draw_file(path)?,
                tint: false,
            }),
            // Whoever keeps the fetched ones shows this until there is one.
            IconSource::Website(_) => self.draw(&IconSource::Library(GLOBE.to_owned())),
        }
    }

    /// The file of an icon that a desktop file names, or points to.
    fn of_app(&self, icon: &str) -> Option<PathBuf> {
        if Path::new(icon).is_absolute() {
            return Some(PathBuf::from(icon)).filter(|path| path.exists());
        }
        self.0.find(icon)
    }
}

fn is_symbolic(path: &Path) -> bool {
    path.file_stem()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with("-symbolic"))
}

fn draw_file(path: &Path) -> Result<Vec<u8>, IconError> {
    let bytes = picture::read_file(path)?;
    let is_drawing = path
        .extension()
        .is_some_and(|ending| ending.eq_ignore_ascii_case("svg") || ending == "svgz");
    if is_drawing {
        draw_svg(&bytes)
    } else {
        Ok(picture::shrink(&bytes, SIDE)?)
    }
}

#[expect(clippy::cast_precision_loss, reason = "icons are small")]
fn draw_svg(svg: &[u8]) -> Result<Vec<u8>, IconError> {
    let tree = Tree::from_data(svg, &usvg::Options::default())?;
    let (width, height) = (tree.size().width(), tree.size().height());
    let side = SIDE as f32;
    let scale = (side / width).min(side / height);
    let placed = Transform::from_scale(scale, scale)
        .post_translate((side - width * scale) / 2.0, (side - height * scale) / 2.0);
    let mut canvas = Pixmap::new(SIDE, SIDE).ok_or(IconError::Draw)?;
    resvg::render(&tree, placed, &mut canvas.as_mut());
    canvas.encode_png().map_err(|_| IconError::Draw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icons() -> Icons {
        Icons(theme::Folders::default())
    }

    #[test]
    fn every_library_icon_is_a_drawing() {
        assert!(LUCIDE.len() > 1500);
        for icon in LUCIDE.iter() {
            let parsed = Tree::from_data(icon.svg().as_bytes(), &usvg::Options::default());
            let drawn = parsed.is_ok_and(|tree| tree.root().has_children());
            assert!(drawn, "{}", icon.name);
        }
    }

    #[test]
    fn searching_finds_names_before_tags() {
        let found = search("Volume");
        assert!(found[0].name.contains("volume"));
        let last = found.last().unwrap();
        assert!(last.name.contains("volume") || last.tags.contains("volume"));
        assert!(search("volume off").len() < found.len());
        assert!(search("nosuchthing").is_empty());
        assert_eq!(search("").len(), LUCIDE.len());
    }

    #[test]
    fn a_wide_drawing_is_centered() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("wide.svg");
        let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="10"><rect width="20" height="10" fill="#f00"/></svg>"##;
        std::fs::write(&path, svg).unwrap();
        let icon = icons().draw(&IconSource::File(path)).unwrap();
        let picture = image::load_from_memory(&icon.png).unwrap().to_rgba8();
        assert_eq!(picture.dimensions(), (SIDE, SIDE));
        assert_eq!(picture.get_pixel(SIDE / 2, SIDE / 2).0, [255, 0, 0, 255]);
        assert_eq!(picture.get_pixel(SIDE / 2, 4).0[3], 0);
        assert!(!icon.tint);
    }

    #[test]
    fn library_icons_take_a_color() {
        let icon = icons().draw(&IconSource::Library("play".into())).unwrap();
        assert!(icon.tint);
        let missing = icons().draw(&IconSource::Library("nosuchthing".into()));
        assert!(matches!(missing, Err(IconError::Missing)));
    }

    #[test]
    fn a_file_that_is_no_picture_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a.svg", "a.png"] {
            let path = folder.path().join(name);
            std::fs::write(&path, "nonsense").unwrap();
            assert!(icons().draw(&IconSource::File(path)).is_err(), "{name}");
        }
    }
}
