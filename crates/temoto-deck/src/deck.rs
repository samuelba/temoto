//! The whole deck, and every change the editor can make to it.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::component::{Component, ComponentId, Kind, Rgb, Style};
use crate::grid::{Area, Grid, GridError, Size};
use crate::keys::{MAX_TYPED, Shortcut};
use crate::steps::{MAX_STEPS, MAX_WAIT, Step, with_pages};
use crate::temperature::TemperatureUnit;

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
    pub placements: Vec<Placement>,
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

impl Page {
    fn empty(id: PageId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            placements: Vec::new(),
        }
    }

    fn area_is_free(&self, area: Area, except: Option<ComponentId>) -> bool {
        self.placements
            .iter()
            .filter(|placement| Some(placement.component) != except)
            .all(|placement| !placement.area.overlaps(area))
    }

    fn shows(&self, id: ComponentId) -> bool {
        self.placements
            .iter()
            .any(|placement| placement.component == id)
    }

    /// Whether it shows as many components as a page can.
    pub fn is_full(&self) -> bool {
        self.placements.len() >= MAX_SHOWN
    }

    /// The first free spot of this size, row by row. A full page has none.
    pub fn free_spot(&self, grid: Grid, size: Size) -> Option<Area> {
        if self.is_full() {
            return None;
        }
        (0..grid.rows())
            .flat_map(|row| (0..grid.columns()).map(move |column| (column, row)))
            .map(|(column, row)| Area::new(column, row, size.width, size.height))
            .find(|&area| grid.holds(area) && self.area_is_free(area, None))
    }

    /// Whether a component could be put, moved or resized to `area`.
    pub fn accepts(&self, grid: Grid, id: ComponentId, area: Area) -> Result<(), GridError> {
        if !grid.holds(area) {
            return Err(GridError::Outside);
        }
        if !self.area_is_free(area, Some(id)) {
            return Err(GridError::Occupied);
        }
        Ok(())
    }

    /// The largest free area of at most this size that covers a cell, for a new component. A full
    /// page has none.
    pub fn spot_around(&self, grid: Grid, column: u8, row: u8, size: Size) -> Option<Area> {
        if self.is_full() {
            return None;
        }
        let starts = |cell: u8, length: u8| cell.saturating_sub(length - 1)..=cell;
        let sizes = (1..=size.height)
            .rev()
            .flat_map(|height| (1..=size.width).rev().map(move |width| (width, height)));
        let areas = sizes.flat_map(|(width, height)| {
            starts(row, height).rev().flat_map(move |top| {
                starts(column, width)
                    .rev()
                    .map(move |left| Area::new(left, top, width, height))
            })
        });
        areas
            .filter(|&area| grid.holds(area) && self.area_is_free(area, None))
            .min_by_key(|area| Reverse(u16::from(area.width) * u16::from(area.height)))
    }

    /// Moves or resizes a component. What is in the way changes places with it when it moves
    /// without a change in size and all of that fits where it was.
    fn arranged(&self, grid: Grid, id: ComponentId, area: Area) -> Result<Self, DeckError> {
        let from = self
            .placements
            .iter()
            .find(|placement| placement.component == id)
            .ok_or(DeckError::NoComponent)?
            .area;
        let accepted = self.accepts(grid, id, area);
        let can_swap = accepted == Err(GridError::Occupied)
            && (from.width, from.height) == (area.width, area.height)
            && !from.overlaps(area)
            && self
                .placements
                .iter()
                .filter(|placement| placement.area.overlaps(area))
                .all(|placement| area.contains(placement.area));
        if !can_swap {
            accepted?;
        }
        let place = |placement: &Placement| {
            let old = placement.area;
            let new = if placement.component == id {
                area
            } else if can_swap && old.overlaps(area) {
                Area {
                    column: old.column - area.column + from.column,
                    row: old.row - area.row + from.row,
                    ..old
                }
            } else {
                old
            };
            Placement {
                area: new,
                ..*placement
            }
        };
        Ok(Self {
            placements: self.placements.iter().map(place).collect(),
            ..self.clone()
        })
    }
}

impl Profile {
    pub fn page(&self, id: PageId) -> Option<&Page> {
        self.pages.iter().find(|page| page.id == id)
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
            let kind = match &component.kind {
                Kind::Page { page } => Kind::Page {
                    page: page.and_then(new_page),
                },
                Kind::Sequence { steps } => Kind::Sequence {
                    steps: with_pages(steps, new_page),
                },
                kind => kind.clone(),
            };
            deck.library.push(Component {
                id: ComponentId(new(component.id.0)?),
                kind,
                style: component.style.clone(),
                hold: with_pages(&component.hold, new_page),
            });
        }
        for profile in &other.profiles {
            let mut profile = profile.clone();
            profile.id = ProfileId(new(profile.id.0)?);
            profile.name = deck.free_name(&profile.name);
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

    /// Changes a profile's grid. Components that no longer fit leave their page and stay in the
    /// library; [`Deck::displaced_by`] tells which.
    pub fn set_grid(
        &self,
        id: ProfileId,
        grid: Grid,
        orientation: Orientation,
    ) -> Result<Self, DeckError> {
        self.edit_profile(id, |profile| {
            profile.grid = grid;
            profile.orientation = orientation;
            for page in &mut profile.pages {
                page.placements
                    .retain(|placement| grid.holds(placement.area));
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
            profile.grid = Grid::new(profile.grid.rows(), profile.grid.columns())?;
            for placement in profile
                .pages
                .iter_mut()
                .flat_map(|page| &mut page.placements)
            {
                let area = placement.area;
                placement.area = Area::new(area.row, area.column, area.height, area.width);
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
            .flat_map(|page| {
                page.placements
                    .iter()
                    .filter(|placement| !grid.holds(placement.area))
                    .map(|placement| (page.id, placement.component))
            })
            .collect()
    }

    pub fn add_page(
        &self,
        id: ProfileId,
        name: impl Into<String>,
    ) -> Result<(Self, PageId), DeckError> {
        let name = name.into();
        check_text(&name)?;
        let mut deck = self.clone();
        let page = PageId(deck.take_id()?);
        let deck = deck.edit_profile(id, |profile| {
            if profile.pages.len() == MAX_PAGES {
                return Err(DeckError::TooManyPages);
            }
            profile.pages.push(Page::empty(page, name));
            Ok(())
        })?;
        Ok((deck, page))
    }

    pub fn rename_page(
        &self,
        id: ProfileId,
        page: PageId,
        name: impl Into<String>,
    ) -> Result<Self, DeckError> {
        let name = name.into();
        check_text(&name)?;
        self.edit_page(id, page, |_, page| {
            page.name = name;
            Ok(())
        })
    }

    pub fn delete_page(&self, id: ProfileId, page: PageId) -> Result<Self, DeckError> {
        self.edit_profile(id, |profile| {
            profile.page(page).ok_or(DeckError::NoPage)?;
            if profile.pages.len() == 1 {
                return Err(DeckError::LastPage);
            }
            profile.pages.retain(|existing| existing.id != page);
            Ok(())
        })
    }

    /// Moves a page to position `to`, or to the end when there are fewer pages.
    pub fn move_page(&self, id: ProfileId, page: PageId, to: usize) -> Result<Self, DeckError> {
        self.edit_profile(id, |profile| {
            let from = profile
                .pages
                .iter()
                .position(|existing| existing.id == page)
                .ok_or(DeckError::NoPage)?;
            let page = profile.pages.remove(from);
            profile.pages.insert(to.min(profile.pages.len()), page);
            Ok(())
        })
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
                checked.accepts(profile.grid, placement.component, placement.area)?;
                checked.placements.push(*placement);
            }
        }
        Ok(())
    }

    /// The name, with a number such as in `Phone (1)` if a profile has it already.
    fn free_name(&self, name: &str) -> String {
        let is_taken = |name: &str| self.profiles.iter().any(|profile| profile.name == name);
        if name.is_empty() || !is_taken(name) {
            return name.to_owned();
        }
        let base = without_number(name);
        (1..=self.profiles.len())
            .map(|number| {
                let ending = format!(" ({number})");
                let room = MAX_TEXT - ending.len();
                base.chars().take(room).collect::<String>() + &ending
            })
            .find(|name| !is_taken(name))
            .unwrap_or_else(|| name.to_owned())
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
            let grid = profile.grid;
            edit(
                grid,
                profile
                    .pages
                    .iter_mut()
                    .find(|existing| existing.id == page)
                    .ok_or(DeckError::NoPage)?,
            )
        })
    }
}

#[cfg(test)]
mod tests;
