//! The pages of a profile: where components fit on them, and the changes to the pages themselves.

use std::cmp::Reverse;
use std::collections::HashSet;

use super::{
    Deck, DeckError, MAX_APPS, MAX_PAGES, MAX_SHOWN, Page, PageId, Placement, Profile, ProfileId,
    check_text,
};
use crate::component::ComponentId;
use crate::grid::{Area, Grid, GridError, Size};

pub(super) fn check_apps(apps: &[String]) -> Result<(), DeckError> {
    let mut known = HashSet::new();
    let is_new = |app: &String| !app.is_empty() && known.insert(app.clone());
    if apps.len() > MAX_APPS || !apps.iter().all(is_new) {
        return Err(DeckError::BadApps);
    }
    Ok(())
}

impl Page {
    pub(super) fn empty(id: PageId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            placements: Vec::new(),
            apps: Vec::new(),
        }
    }

    fn area_is_free(&self, area: Area, except: Option<ComponentId>) -> bool {
        self.placements
            .iter()
            .filter(|placement| Some(placement.component) != except)
            .all(|placement| !placement.area.overlaps(area))
    }

    pub(super) fn shows(&self, id: ComponentId) -> bool {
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
    pub(super) fn arranged(
        &self,
        grid: Grid,
        id: ComponentId,
        area: Area,
    ) -> Result<Self, DeckError> {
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
    /// The page that follows an app.
    pub fn page_for(&self, app: &str) -> Option<PageId> {
        let follows = |page: &&Page| page.apps.iter().any(|followed| followed == app);
        self.pages.iter().find(follows).map(|page| page.id)
    }
}

impl Deck {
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

    /// Lets phones turn to a page while one of these apps is in front. Other pages of the profile
    /// no longer follow them.
    pub fn set_page_apps(
        &self,
        id: ProfileId,
        page: PageId,
        apps: &[String],
    ) -> Result<Self, DeckError> {
        check_apps(apps)?;
        self.edit_profile(id, |profile| {
            profile.page(page).ok_or(DeckError::NoPage)?;
            for other in &mut profile.pages {
                other.apps.retain(|app| !apps.contains(app));
                if other.id == page {
                    other.apps = apps.to_vec();
                }
            }
            Ok(())
        })
    }
}
