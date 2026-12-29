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
            grid: None,
            placements: Vec::new(),
            apps: Vec::new(),
        }
    }

    pub(super) fn area_is_free(&self, area: Area, except: Option<ComponentId>) -> bool {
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

    /// What has no place on a grid.
    pub fn outside(&self, grid: Grid) -> impl Iterator<Item = &Placement> {
        let is_outside = move |placement: &&Placement| !grid.holds(placement.area);
        self.placements.iter().filter(is_outside)
    }

    pub(super) fn keep_within(&mut self, grid: Grid) {
        self.placements
            .retain(|placement| grid.holds(placement.area));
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

    /// Moves several components by as much. What is in their way goes back by the same, if all of
    /// it fits there.
    fn shifted(&self, grid: Grid, ids: &[ComponentId], by: (i16, i16)) -> Result<Self, DeckError> {
        if !ids.iter().all(|id| self.shows(*id)) {
            return Err(DeckError::NoComponent);
        }
        let shift = |area: Area, by| area.shifted(by).filter(|area| grid.holds(*area));
        let is_moved = |placement: &&Placement| ids.contains(&placement.component);
        let taken = self
            .placements
            .iter()
            .filter(is_moved)
            .map(|placement| shift(placement.area, by))
            .collect::<Option<Vec<_>>>()
            .ok_or(GridError::Outside)?;
        let back = (by.0.saturating_neg(), by.1.saturating_neg());
        let mut page = Self {
            placements: Vec::new(),
            ..self.clone()
        };
        for placement in &self.placements {
            let old = placement.area;
            let area = if is_moved(&placement) {
                shift(old, by).ok_or(GridError::Outside)?
            } else if taken.iter().any(|area| area.overlaps(old)) {
                shift(old, back).ok_or(GridError::Occupied)?
            } else {
                old
            };
            page.accepts(grid, placement.component, area)?;
            page.placements.push(Placement { area, ..*placement });
        }
        Ok(page)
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

    /// Gives a page its own grid, or that of its profile again. No other page changes. Components
    /// that no longer fit leave the page and stay in the library; [`Page::outside`] tells which.
    pub fn set_page_grid(
        &self,
        id: ProfileId,
        page: PageId,
        grid: Option<Grid>,
    ) -> Result<Self, DeckError> {
        let usual = self.profile(id).ok_or(DeckError::NoProfile)?.grid;
        self.edit_page(id, page, |_, page| {
            page.grid = grid;
            page.keep_within(grid.unwrap_or(usual));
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

    /// Moves several components of a page together, which may change places with others.
    pub fn shift(
        &self,
        id: ProfileId,
        page: PageId,
        components: &[ComponentId],
        by: (i16, i16),
    ) -> Result<Self, DeckError> {
        self.edit_page(id, page, |grid, page| {
            *page = page.shifted(grid, components, by)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Orientation;
    use crate::component::{Kind, Style};

    /// A page of 4 by 4 with a component of one cell at each of these.
    fn page(cells: &[(u8, u8)]) -> (Deck, ProfileId, PageId, Vec<ComponentId>) {
        let grid = Grid::new(4, 4).unwrap();
        let (mut deck, profile) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let page = deck.profiles[0].pages[0].id;
        let mut ids = Vec::new();
        for &(column, row) in cells {
            let (with, id) = deck
                .add_component(Kind::Stopwatch, Style::default())
                .unwrap();
            let area = Area::new(column, row, 1, 1);
            deck = with.place(profile, page, id, area).unwrap();
            ids.push(id);
        }
        (deck, profile, page, ids)
    }

    fn cells(deck: &Deck) -> Vec<(u8, u8)> {
        let placements = &deck.profiles[0].pages[0].placements;
        let cell = |placement: &Placement| (placement.area.column, placement.area.row);
        placements.iter().map(cell).collect()
    }

    #[test]
    fn several_components_move_together_over_their_own_cells() {
        let (deck, profile, page, ids) = page(&[(0, 0), (1, 0), (3, 3)]);
        let moved = deck.shift(profile, page, &ids[..2], (1, 0)).unwrap();
        assert_eq!(cells(&moved), [(1, 0), (2, 0), (3, 3)]);
        moved.validate().unwrap();
        let outside = deck.shift(profile, page, &ids[..2], (3, 0));
        assert_eq!(outside, Err(GridError::Outside.into()));
        let outside = deck.shift(profile, page, &ids[..2], (-1, 0));
        assert_eq!(outside, Err(GridError::Outside.into()));
    }

    #[test]
    fn what_is_in_the_way_of_several_goes_where_they_were() {
        let (deck, profile, page, ids) = page(&[(0, 0), (1, 0), (0, 2)]);
        let moved = deck.shift(profile, page, &ids[..2], (0, 2)).unwrap();
        assert_eq!(cells(&moved), [(0, 2), (1, 2), (0, 0)]);
        moved.validate().unwrap();
        let (deck, profile, page, ids) = self::page(&[(0, 0), (1, 0), (2, 0)]);
        let blocked = deck.shift(profile, page, &ids[..2], (1, 0));
        assert_eq!(blocked, Err(GridError::Occupied.into()));
    }

    #[test]
    fn only_what_is_on_the_page_moves() {
        let (deck, profile, page, ids) = page(&[(0, 0), (1, 0)]);
        let without = deck.take_off(profile, page, ids[1]).unwrap();
        let moved = without.shift(profile, page, &ids, (0, 1));
        assert_eq!(moved, Err(DeckError::NoComponent));
    }
}
