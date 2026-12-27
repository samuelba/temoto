//! The icons the editor shows, and the apps they belong to.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use iced::widget::{Space, image, svg};
use iced::{Color, Element, Task};
use temoto_deck::{Deck, IconSource, Kind};
use temoto_system::apps::{self, App};
use temoto_system::icons::{self, Icons};

use super::catalog;

/// Drawn together, so that a long list fills up bit by bit.
const AT_ONCE: usize = 12;

#[derive(Debug, Clone)]
pub struct Drawn(Vec<(IconSource, Option<image::Handle>)>);

#[derive(Debug, Clone, Default)]
pub struct Pictures {
    /// By desktop file ID.
    apps: BTreeMap<String, App>,
    /// Nothing for those that cannot be drawn.
    drawn: HashMap<IconSource, Option<image::Handle>>,
    asked: HashSet<IconSource>,
}

/// Looks for the installed apps.
pub fn find_apps() -> Task<Vec<App>> {
    blocking(apps::installed).map(Option::unwrap_or_default)
}

fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Task<Option<T>> {
    Task::future(async move {
        tokio::task::spawn_blocking(work)
            .await
            .inspect_err(|error| tracing::warn!(%error, "work was lost"))
            .ok()
    })
}

impl Pictures {
    pub fn with_apps(self, found: Vec<App>) -> Self {
        let apps = found.into_iter().map(|app| (app.id.clone(), app));
        Self {
            apps: apps.collect(),
            ..self
        }
    }

    pub fn with_drawn(mut self, drawn: Drawn) -> Self {
        self.drawn.extend(drawn.0);
        self
    }

    pub fn app_name(&self, id: &str) -> Option<String> {
        self.apps.get(id).map(|app| app.name.clone())
    }

    /// The apps whose name has these words, by name.
    pub fn apps(&self, search: &str) -> Vec<&App> {
        let mut found: Vec<&App> = self
            .apps
            .values()
            .filter(|app| catalog::matches(search, &app.name))
            .collect();
        found.sort_by_cached_key(|app| app.name.to_lowercase());
        found
    }

    /// Draws the icons of a deck that were not drawn yet.
    pub fn draw_deck(&mut self, deck: &Deck) -> Task<Drawn> {
        let sources = deck.library.iter().flat_map(|component| {
            let app = match &component.kind {
                Kind::App { id } if !id.is_empty() => Some(IconSource::App(id.clone())),
                _ => None,
            };
            app.into_iter().chain(component.style.icon.clone())
        });
        self.draw(sources.collect())
    }

    pub fn draw_apps(&mut self) -> Task<Drawn> {
        let sources = self.apps.keys().cloned().map(IconSource::App);
        self.draw(sources.collect())
    }

    /// Library icons need no drawing: they are drawn in the color they are shown in.
    fn draw(&mut self, sources: Vec<IconSource>) -> Task<Drawn> {
        let new: Vec<IconSource> = sources
            .into_iter()
            .filter(|source| !matches!(source, IconSource::Library(_)))
            .filter(|source| self.asked.insert(source.clone()))
            .collect();
        if new.is_empty() {
            return Task::none();
        }
        blocking(Icons::of_desktop).then(move |icons| {
            let Some(icons) = icons.map(Arc::new) else {
                return Task::none();
            };
            Task::batch(new.chunks(AT_ONCE).map(|some| {
                let (icons, some) = (icons.clone(), some.to_vec());
                blocking(move || draw_some(&icons, some)).and_then(Task::done)
            }))
        })
    }

    /// The icon at a size, in `color` if it is a shape.
    pub fn show<'a, Message: 'a>(
        &self,
        source: &IconSource,
        side: f32,
        color: Color,
    ) -> Element<'a, Message> {
        let blank = || Space::new().width(side).height(side).into();
        match source {
            IconSource::Library(name) => icons::library(name).map_or_else(blank, |icon| {
                svg(svg::Handle::from_memory(icon.svg().into_bytes()))
                    .width(side)
                    .height(side)
                    .style(move |_, _| svg::Style { color: Some(color) })
                    .into()
            }),
            source => match self.drawn.get(source) {
                Some(Some(handle)) => image(handle.clone()).width(side).height(side).into(),
                _ => blank(),
            },
        }
    }

    /// Whether it is known that an icon cannot be drawn.
    pub fn is_broken(&self, source: &IconSource) -> bool {
        match source {
            IconSource::Library(name) => icons::library(name).is_none(),
            source => matches!(self.drawn.get(source), Some(None)),
        }
    }
}

/// Few apps have a shape for an icon. It is drawn in one gray that shows on dark and light.
const SHAPE: [u8; 3] = [0x8a, 0x8e, 0x98];

fn draw_some(icons: &Icons, sources: Vec<IconSource>) -> Drawn {
    let drawn = sources.into_iter().map(|source| {
        let pixels = icons.draw(&source).and_then(|icon| {
            let mut pixels = icon.pixels()?;
            if icon.tint {
                for pixel in pixels.rgba.as_chunks_mut::<4>().0 {
                    pixel[..3].copy_from_slice(&SHAPE);
                }
            }
            Ok(pixels)
        });
        let handle = pixels
            .inspect_err(|error| tracing::debug!(?source, %error, "no icon"))
            .ok()
            .map(|pixels| image::Handle::from_rgba(pixels.width, pixels.height, pixels.rgba));
        (source, handle)
    });
    Drawn(drawn.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str) -> App {
        App {
            id: id.to_owned(),
            name: name.to_owned(),
            icon: None,
        }
    }

    #[test]
    fn apps_are_found_by_name() {
        let found = vec![app("z", "Files"), app("a", "firefox"), app("m", "Maps")];
        let pictures = Pictures::default().with_apps(found);
        let names = |search| -> Vec<&str> {
            let apps = pictures.apps(search);
            apps.iter().map(|app| app.name.as_str()).collect()
        };
        assert_eq!(names("fi"), ["Files", "firefox"]);
        assert_eq!(names(""), ["Files", "firefox", "Maps"]);
        assert_eq!(pictures.app_name("m").as_deref(), Some("Maps"));
    }

    #[test]
    fn what_cannot_be_drawn_is_known() {
        let file = IconSource::File("/nowhere.png".into());
        let mut pictures = Pictures::default();
        assert!(!pictures.is_broken(&file));
        let icons = Icons::of_desktop();
        pictures = pictures.with_drawn(draw_some(&icons, vec![file.clone()]));
        assert!(pictures.is_broken(&file));
        assert!(pictures.is_broken(&IconSource::Library("nosuchthing".to_owned())));
    }
}
