//! The whole deck, and every change the editor can make to it.

mod copies;
mod followed;
mod pages;

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::component::{Component, ComponentId, Kind, Rgb, Style};
use crate::grid::{Area, Grid, GridError};
use crate::keys::{MAX_TYPED, Shortcut};
use crate::steps::{MAX_STEPS, MAX_WAIT, Step};
use crate::temperature::TemperatureUnit;
pub use followed::FollowedApp;
use followed::check_apps;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProfileId(pub u32);

/// Names a page, so it is still found after pages were reordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PageId(pub u32);

/// Together with [`MAX_SHOWN`] and [`MAX_TEXT`], keeps every layout small enough to send.
pub const MAX_PAGES: usize = 20;
/// The most components a page shows, however fine its grid is.
pub const MAX_SHOWN: usize = 256;
/// The most apps that a page follows.
pub const MAX_APPS: usize = 20;
/// The longest name or label, in characters.
pub const MAX_TEXT: usize = 64;

/// Every component, whether shown or not, and the profiles that show them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deck {
    /// Components, profiles and pages share one counter, so an ID is never given out twice.
    next_id: u32,
    pub library: Vec<Component>,
    pub profiles: Vec<Profile>,
}

/// One device's layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: ProfileId,
    pub name: String,
    pub grid: Grid,
    #[serde(default)]
    pub orientation: Orientation,
    #[serde(default)]
    pub theme: Theme,
    #[serde(default)]
    pub temperature: TemperatureUnit,
    pub pages: Vec<Page>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    pub light: bool,
    /// Temoto's vermilion unless set.
    pub accent: Option<Rgb>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Page {
    pub id: PageId,
    pub name: String,
    /// That of the profile unless set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<Grid>,
    pub placements: Vec<Placement>,
    /// The apps that phones turn to this page for, while one of them is in front.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub apps: Vec<FollowedApp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub component: ComponentId,
    pub area: Area,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DeckError {
    #[error(transparent)]
    Grid(#[from] GridError),
    #[error("that component no longer exists")]
    NoComponent,
    #[error("that profile no longer exists")]
    NoProfile,
    #[error("that page no longer exists")]
    NoPage,
    #[error("this page already shows that component")]
    AlreadyShown,
    #[error("a profile needs at least one page")]
    LastPage,
    #[error("the deck needs at least one profile")]
    LastProfile,
    #[error("a profile has at most {MAX_PAGES} pages")]
    TooManyPages,
    #[error("a page follows at most {MAX_APPS} apps, each of them once or with different titles")]
    BadApps,
    #[error("a page shows at most {MAX_SHOWN} components")]
    PageFull,
    #[error("names and labels have at most {MAX_TEXT} characters, on one line")]
    BadText,
    #[error("a component types at most {MAX_TYPED} characters")]
    LongText,
    #[error("a press does at most {MAX_STEPS} things")]
    TooManySteps,
    #[error("a step waits for at most {} seconds", MAX_WAIT / 10)]
    LongWait,
    #[error("the parts of the deck are numbered wrongly")]
    BadId,
}

fn check_text(text: &str) -> Result<(), DeckError> {
    if text.chars().count() > MAX_TEXT || text.chars().any(char::is_control) {
        return Err(DeckError::BadText);
    }
    Ok(())
}

/// `Phone` for `Phone (1)`.
fn without_number(name: &str) -> &str {
    name.strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" ("))
        .filter(|(base, number)| {
            !base.is_empty() && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit())
        })
        .map_or(name, |(base, _)| base)
}

/// The name, with a number such as in `Phone (1)` if it is taken already.
fn free_name(name: &str, taken: &[&str]) -> String {
    if name.is_empty() || !taken.contains(&name) {
        return name.to_owned();
    }
    let base = without_number(name);
    (1..=taken.len())
        .map(|number| {
            let ending = format!(" ({number})");
            let room = MAX_TEXT - ending.len();
            base.chars().take(room).collect::<String>() + &ending
        })
        .find(|name| !taken.contains(&name.as_str()))
        .unwrap_or_else(|| name.to_owned())
}

fn check(component: &Component) -> Result<(), DeckError> {
    let label = component.style.label.as_deref();
    label.map_or(Ok(()), check_text)?;
    [component.kind.steps(), &component.hold]
        .into_iter()
        .try_for_each(check_steps)?;
    component.deeds().try_for_each(|kind| match kind {
        Kind::Shortcut(Shortcut { key: Some(key), .. }) => check_text(&key.name),
        Kind::Text { text, .. } if text.chars().count() > MAX_TYPED => Err(DeckError::LongText),
        _ => Ok(()),
    })
}

fn check_steps(steps: &[Step]) -> Result<(), DeckError> {
    if steps.len() > MAX_STEPS {
        return Err(DeckError::TooManySteps);
    }
    let is_long = |step: &Step| matches!(step, Step::Wait { tenths } if *tenths > MAX_WAIT);
    if steps.iter().any(is_long) {
        return Err(DeckError::LongWait);
    }
    Ok(())
}

impl Profile {
    pub fn page(&self, id: PageId) -> Option<&Page> {
        self.pages.iter().find(|page| page.id == id)
    }

    pub fn grid_of(&self, page: &Page) -> Grid {
        page.grid.unwrap_or(self.grid)
    }

    /// What to call a page: its name, or its number.
    pub fn page_name(&self, id: PageId) -> Option<String> {
        let index = self.pages.iter().position(|page| page.id == id)?;
        let name = &self.pages[index].name;
        Some(if name.is_empty() {
            format!("Page {}", index + 1)
        } else {
            name.clone()
        })
    }
}

impl Deck {
    /// A deck with an empty library and one profile.
    pub fn new(
        profile: impl Into<String>,
        grid: Grid,
        orientation: Orientation,
    ) -> Result<(Self, ProfileId), DeckError> {
        let empty = Self {
            next_id: 1,
            library: Vec::new(),
            profiles: Vec::new(),
        };
        empty.add_profile(profile, grid, orientation)
    }

    pub fn component(&self, id: ComponentId) -> Option<&Component> {
        self.library.iter().find(|component| component.id == id)
    }

    pub fn profile(&self, id: ProfileId) -> Option<&Profile> {
        self.profiles.iter().find(|profile| profile.id == id)
    }

    pub fn add_component(
        &self,
        kind: Kind,
        style: Style,
    ) -> Result<(Self, ComponentId), DeckError> {
        let mut deck = self.clone();
        let id = ComponentId(deck.take_id()?);
        let component = Component {
            id,
            kind,
            style,
            hold: Vec::new(),
        };
        check(&component)?;
        deck.library.push(component);
        Ok((deck, id))
    }

    pub fn update_component(&self, component: Component) -> Result<Self, DeckError> {
        check(&component)?;
        let mut deck = self.clone();
        let slot = deck
            .library
            .iter_mut()
            .find(|existing| existing.id == component.id)
            .ok_or(DeckError::NoComponent)?;
        *slot = component;
        Ok(deck)
    }

    /// Deletes a component from the library and from every page.
    pub fn delete_component(&self, id: ComponentId) -> Result<Self, DeckError> {
        self.component(id).ok_or(DeckError::NoComponent)?;
        let mut deck = self.clone();
        deck.library.retain(|component| component.id != id);
        for page in deck
            .profiles
            .iter_mut()
            .flat_map(|profile| &mut profile.pages)
        {
            page.placements
                .retain(|placement| placement.component != id);
        }
        Ok(deck)
    }

    /// Adds a profile with one empty page.
    pub fn add_profile(
        &self,
        name: impl Into<String>,
        grid: Grid,
        orientation: Orientation,
    ) -> Result<(Self, ProfileId), DeckError> {
        let name = name.into();
        check_text(&name)?;
        let mut deck = self.clone();
        let id = ProfileId(deck.take_id()?);
        let page = PageId(deck.take_id()?);
        deck.profiles.push(Profile {
            id,
            name,
            grid,
            orientation,
            theme: Theme::default(),
            temperature: TemperatureUnit::default(),
            pages: vec![Page::empty(page, "")],
        });
        Ok((deck, id))
    }

    pub fn delete_profile(&self, id: ProfileId) -> Result<Self, DeckError> {
        self.profile(id).ok_or(DeckError::NoProfile)?;
        if self.profiles.len() == 1 {
            return Err(DeckError::LastProfile);
        }
        let mut deck = self.clone();
        deck.profiles.retain(|profile| profile.id != id);
        Ok(deck)
    }

    /// A deck with nothing but this profile and the components it shows.
    pub fn only(&self, id: ProfileId) -> Result<Self, DeckError> {
        let profile = self.profile(id).ok_or(DeckError::NoProfile)?;
        let shown: HashSet<ComponentId> = profile
            .pages
            .iter()
            .flat_map(|page| &page.placements)
            .map(|placement| placement.component)
            .collect();
        Ok(Self {
            next_id: self.next_id,
            library: self
                .library
                .iter()
                .filter(|component| shown.contains(&component.id))
                .cloned()
                .collect(),
            profiles: vec![profile.clone()],
        })
    }

    /// Adds everything of another valid deck under new IDs, and tells the first profile that came
    /// with it. Buttons to pages that did not come along go nowhere, and a name that is taken gets a
    /// number.
    pub fn with_profiles_of(&self, other: &Self) -> Result<(Self, ProfileId), DeckError> {
        let mut deck = self.clone();
        let ids: HashMap<u32, u32> = other
            .ids()
            .map(|id| Ok((id, deck.take_id()?)))
            .collect::<Result<_, DeckError>>()?;
        let new = |id: u32| ids.get(&id).copied().ok_or(DeckError::BadId);
        let new_page = |page: PageId| new(page.0).ok().map(PageId);
        for component in &other.library {
            deck.library.push(Component {
                id: ComponentId(new(component.id.0)?),
                ..component.with_pages(new_page)
            });
        }
        for profile in &other.profiles {
            let mut profile = profile.clone();
            profile.id = ProfileId(new(profile.id.0)?);
            let taken = deck.profiles.iter().map(|profile| profile.name.as_str());
            profile.name = free_name(&profile.name, &taken.collect::<Vec<_>>());
            for page in &mut profile.pages {
                page.id = PageId(new(page.id.0)?);
                for placement in &mut page.placements {
                    placement.component = ComponentId(new(placement.component.0)?);
                }
            }
            deck.profiles.push(profile);
        }
        let first = other.profiles.first().ok_or(DeckError::LastProfile)?;
        let first = ProfileId(new(first.id.0)?);
        Ok((deck, first))
    }

    pub fn rename_profile(
        &self,
        id: ProfileId,
        name: impl Into<String>,
    ) -> Result<Self, DeckError> {
        let name = name.into();
        check_text(&name)?;
        self.edit_profile(id, |profile| {
            profile.name = name;
            Ok(())
        })
    }

    pub fn set_theme(&self, id: ProfileId, theme: Theme) -> Result<Self, DeckError> {
        self.edit_profile(id, |profile| {
            profile.theme = theme;
            Ok(())
        })
    }

    pub fn set_temperature(&self, id: ProfileId, unit: TemperatureUnit) -> Result<Self, DeckError> {
        self.edit_profile(id, |profile| {
            profile.temperature = unit;
            Ok(())
        })
    }

    /// Changes the grid of a profile and of its pages, except those with their own. Components that
    /// no longer fit leave their page and stay in the library; [`Deck::displaced_by`] tells which.
    pub fn set_grid(
        &self,
        id: ProfileId,
        grid: Grid,
        orientation: Orientation,
    ) -> Result<Self, DeckError> {
        self.edit_profile(id, |profile| {
            profile.grid = grid;
            profile.orientation = orientation;
            for page in profile.pages.iter_mut().filter(|page| page.grid.is_none()) {
                page.keep_within(grid);
            }
            Ok(())
        })
    }

    /// Turns a profile between portrait and landscape. Rows become columns, so that everything
    /// keeps its place among the others.
    pub fn turn(&self, id: ProfileId, orientation: Orientation) -> Result<Self, DeckError> {
        self.edit_profile(id, |profile| {
            if profile.orientation == orientation {
                return Ok(());
            }
            profile.orientation = orientation;
            profile.grid = profile.grid.turned();
            for page in &mut profile.pages {
                page.grid = page.grid.map(Grid::turned);
                for placement in &mut page.placements {
                    let area = placement.area;
                    placement.area = Area::new(area.row, area.column, area.height, area.width);
                }
            }
            Ok(())
        })
    }

    /// The components that would leave their pages if the profile got this grid, once for every
    /// page they would leave.
    pub fn displaced_by(&self, id: ProfileId, grid: Grid) -> Vec<(PageId, ComponentId)> {
        self.profile(id)
            .into_iter()
            .flat_map(|profile| &profile.pages)
            .filter(|page| page.grid.is_none())
            .flat_map(|page| {
                page.outside(grid)
                    .map(|placement| (page.id, placement.component))
            })
            .collect()
    }

    /// Puts a component of the library on a page.
    pub fn place(
        &self,
        id: ProfileId,
        page: PageId,
        component: ComponentId,
        area: Area,
    ) -> Result<Self, DeckError> {
        self.component(component).ok_or(DeckError::NoComponent)?;
        self.edit_page(id, page, |grid, page| {
            if page.shows(component) {
                return Err(DeckError::AlreadyShown);
            }
            if page.is_full() {
                return Err(DeckError::PageFull);
            }
            page.accepts(grid, component, area)?;
            page.placements.push(Placement { component, area });
            Ok(())
        })
    }

    /// Moves or resizes a component on its page. Moving it onto others changes their places if
    /// they fit where it was.
    pub fn arrange(
        &self,
        id: ProfileId,
        page: PageId,
        component: ComponentId,
        area: Area,
    ) -> Result<Self, DeckError> {
        self.edit_page(id, page, |grid, page| {
            *page = page.arranged(grid, component, area)?;
            Ok(())
        })
    }

    /// Takes a component off a page; it stays in the library.
    pub fn take_off(
        &self,
        id: ProfileId,
        page: PageId,
        component: ComponentId,
    ) -> Result<Self, DeckError> {
        self.edit_page(id, page, |_, page| {
            if !page.shows(component) {
                return Err(DeckError::NoComponent);
            }
            page.placements
                .retain(|placement| placement.component != component);
            Ok(())
        })
    }

    /// Whether a deck read from a file keeps every rule the changes above keep.
    pub fn validate(&self) -> Result<(), DeckError> {
        let mut ids = HashSet::new();
        for id in self.ids() {
            if id >= self.next_id || !ids.insert(id) {
                return Err(DeckError::BadId);
            }
        }
        if self.profiles.is_empty() {
            return Err(DeckError::LastProfile);
        }
        self.library.iter().try_for_each(check)?;
        self.profiles
            .iter()
            .try_for_each(|profile| self.validate_profile(profile))
    }

    fn validate_profile(&self, profile: &Profile) -> Result<(), DeckError> {
        check_text(&profile.name)?;
        if profile.pages.is_empty() {
            return Err(DeckError::LastPage);
        }
        if profile.pages.len() > MAX_PAGES {
            return Err(DeckError::TooManyPages);
        }
        for page in &profile.pages {
            check_text(&page.name)?;
            check_apps(&page.apps)?;
            if page.placements.len() > MAX_SHOWN {
                return Err(DeckError::PageFull);
            }
            let mut checked = Page::empty(page.id, "");
            for placement in &page.placements {
                self.component(placement.component)
                    .ok_or(DeckError::NoComponent)?;
                if checked.shows(placement.component) {
                    return Err(DeckError::AlreadyShown);
                }
                checked.accepts(profile.grid_of(page), placement.component, placement.area)?;
                checked.placements.push(*placement);
            }
        }
        Ok(())
    }

    fn ids(&self) -> impl Iterator<Item = u32> {
        let components = self.library.iter().map(|component| component.id.0);
        components.chain(self.profiles.iter().flat_map(|profile| {
            std::iter::once(profile.id.0).chain(profile.pages.iter().map(|page| page.id.0))
        }))
    }

    fn take_id(&mut self) -> Result<u32, DeckError> {
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(DeckError::BadId)?;
        Ok(id)
    }

    fn edit_profile(
        &self,
        id: ProfileId,
        edit: impl FnOnce(&mut Profile) -> Result<(), DeckError>,
    ) -> Result<Self, DeckError> {
        let mut deck = self.clone();
        let profile = deck
            .profiles
            .iter_mut()
            .find(|profile| profile.id == id)
            .ok_or(DeckError::NoProfile)?;
        edit(profile)?;
        Ok(deck)
    }

    fn edit_page(
        &self,
        id: ProfileId,
        page: PageId,
        edit: impl FnOnce(Grid, &mut Page) -> Result<(), DeckError>,
    ) -> Result<Self, DeckError> {
        self.edit_profile(id, |profile| {
            let usual = profile.grid;
            let page = profile
                .pages
                .iter_mut()
                .find(|existing| existing.id == page)
                .ok_or(DeckError::NoPage)?;
            edit(page.grid.unwrap_or(usual), page)
        })
    }
}

#[cfg(test)]
mod tests;
