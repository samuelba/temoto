//! Copies of components and pages. They never depend on what they were made from.

use super::{Deck, DeckError, MAX_PAGES, MAX_SHOWN, Page, PageId, Placement, ProfileId, free_name};
use crate::component::{Component, ComponentId, Kind};
use crate::grid::{Area, Grid};
use crate::steps::with_pages;

impl Component {
    /// The same component with the pages that it goes to renamed, or going nowhere.
    pub(super) fn with_pages(&self, new: impl Fn(PageId) -> Option<PageId>) -> Self {
        let kind = match &self.kind {
            Kind::Page { page } => Kind::Page {
                page: page.and_then(&new),
            },
            Kind::Sequence { steps } => Kind::Sequence {
                steps: with_pages(steps, &new),
            },
            kind => kind.clone(),
        };
        Self {
            kind,
            hold: with_pages(&self.hold, &new),
            ..self.clone()
        }
    }
}

impl Page {
    /// How far to move some areas so that all of them are free: not at all, or else to the first
    /// spot, row by row.
    pub fn room_for(&self, grid: Grid, areas: &[Area]) -> Option<(i16, i16)> {
        if self.placements.len() + areas.len() > MAX_SHOWN {
            return None;
        }
        let left = i16::from(areas.iter().map(|area| area.column).min()?);
        let top = i16::from(areas.iter().map(|area| area.row).min()?);
        let spots = (0..grid.rows()).flat_map(|row| {
            let columns = 0..grid.columns();
            columns.map(move |column| (i16::from(column) - left, i16::from(row) - top))
        });
        let is_free = |area: Area| grid.holds(area) && self.area_is_free(area, None);
        std::iter::once((0, 0)).chain(spots).find(|by| {
            let mut areas = areas.iter();
            areas.all(|area| area.shifted(*by).is_some_and(is_free))
        })
    }
}

impl Deck {
    /// Adds a copy of a component for a profile. A button to a page of another profile goes
    /// nowhere.
    pub fn add_copy(
        &self,
        original: &Component,
        profile: ProfileId,
    ) -> Result<(Self, ComponentId), DeckError> {
        let mut deck = self.clone();
        let id = deck.push_copy(original, profile)?;
        Ok((deck, id))
    }

    fn push_copy(
        &mut self,
        original: &Component,
        profile: ProfileId,
    ) -> Result<ComponentId, DeckError> {
        let profile = self.profile(profile).ok_or(DeckError::NoProfile)?;
        let copy = original.with_pages(|page| profile.page(page).map(|page| page.id));
        super::check(&copy)?;
        let id = ComponentId(self.take_id()?);
        self.library.push(Component { id, ..copy });
        Ok(id)
    }

    /// Adds a copy of a page behind it. The apps stay with the page that follows them already.
    pub fn duplicate_page(&self, id: ProfileId, page: PageId) -> Result<(Self, PageId), DeckError> {
        let profile = self.profile(id).ok_or(DeckError::NoProfile)?;
        let index = profile.pages.iter().position(|each| each.id == page);
        let index = index.ok_or(DeckError::NoPage)?;
        if profile.pages.len() == MAX_PAGES {
            return Err(DeckError::TooManyPages);
        }
        let original = &profile.pages[index];
        let taken: Vec<_> = profile
            .pages
            .iter()
            .map(|page| page.name.as_str())
            .collect();
        let mut deck = self.clone();
        let placements = original
            .placements
            .iter()
            .map(|placement| {
                let component = self.component(placement.component);
                let component = component.ok_or(DeckError::NoComponent)?;
                Ok(Placement {
                    component: deck.push_copy(component, id)?,
                    ..*placement
                })
            })
            .collect::<Result<_, DeckError>>()?;
        let copy = Page {
            grid: original.grid,
            placements,
            ..Page::empty(PageId(deck.take_id()?), free_name(&original.name, &taken))
        };
        let page = copy.id;
        let deck = deck.edit_profile(id, |profile| {
            profile.pages.insert(index + 1, copy);
            Ok(())
        })?;
        Ok((deck, page))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::component::Style;
    use crate::steps::Step;
    use crate::{Orientation, Rgb};

    fn deck() -> (Deck, ProfileId, PageId) {
        let grid = Grid::new(3, 3).unwrap();
        let (deck, profile) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let page = deck.profiles[0].pages[0].id;
        (deck, profile, page)
    }

    #[test]
    fn a_copied_page_has_components_of_its_own() {
        let (deck, profile, page) = deck();
        let deck = deck.rename_page(profile, page, "Work").unwrap();
        let (deck, last) = deck.add_page(profile, "").unwrap();
        let goes = Kind::Page { page: Some(last) };
        let style = Style {
            background: Some(Rgb([1, 2, 3])),
            ..Style::default()
        };
        let (deck, button) = deck.add_component(goes.clone(), style.clone()).unwrap();
        let held = Component {
            hold: vec![Step::Page { page: Some(last) }],
            ..deck.component(button).unwrap().clone()
        };
        let deck = deck.update_component(held.clone()).unwrap();
        let area = Area::new(1, 1, 2, 1);
        let deck = deck.place(profile, page, button, area).unwrap();
        let apps = ["editor".to_owned()];
        let deck = deck.set_page_apps(profile, page, &apps).unwrap();
        let grid = Some(Grid::new(5, 2).unwrap());
        let deck = deck.set_page_grid(profile, page, grid).unwrap();

        let (with, copy) = deck.duplicate_page(profile, page).unwrap();
        with.validate().unwrap();
        let pages = &with.profiles[0].pages;
        let ids: Vec<_> = pages.iter().map(|page| page.id).collect();
        assert_eq!(ids, [page, copy, last]);
        assert_eq!(
            (pages[0].name.as_str(), pages[1].name.as_str()),
            ("Work", "Work (1)")
        );
        assert_eq!(
            (&pages[0].apps[..], &pages[1].apps[..]),
            (&apps[..], &[][..])
        );
        assert_eq!((pages[1].grid, pages[2].grid), (grid, None));
        let placed = pages[1].placements[0];
        assert_eq!(placed.area, area);
        assert_ne!(placed.component, button);
        let copied = with.component(placed.component).unwrap();
        assert_eq!((&copied.kind, &copied.style), (&goes, &style));
        assert_eq!(copied.hold, held.hold);
    }

    #[test]
    fn a_profile_has_no_room_for_too_many_copies() {
        let (mut deck, profile, page) = deck();
        for _ in 1..MAX_PAGES {
            deck = deck.duplicate_page(profile, page).unwrap().0;
        }
        let one_more = deck.duplicate_page(profile, page);
        assert_eq!(one_more, Err(DeckError::TooManyPages));
    }

    #[test]
    fn a_copy_for_another_profile_goes_to_no_page_of_the_first() {
        let (deck, first, page) = deck();
        let grid = Grid::new(3, 3).unwrap();
        let (deck, second) = deck
            .add_profile("Tablet", grid, Orientation::Portrait)
            .unwrap();
        let goes = Kind::Page { page: Some(page) };
        let (deck, button) = deck.add_component(goes.clone(), Style::default()).unwrap();
        let original = deck.component(button).unwrap().clone();
        let (deck, same) = deck.add_copy(&original, first).unwrap();
        let (deck, other) = deck.add_copy(&original, second).unwrap();
        assert_eq!(deck.component(same).unwrap().kind, goes);
        assert_eq!(
            deck.component(other).unwrap().kind,
            Kind::Page { page: None }
        );
        deck.validate().unwrap();
    }

    #[test]
    fn areas_keep_their_places_or_go_to_the_first_that_fits_all() {
        let (deck, profile, page) = deck();
        let grid = Grid::new(3, 3).unwrap();
        let areas = [Area::new(0, 0, 1, 1), Area::new(1, 1, 1, 1)];
        let empty = deck.profiles[0].pages[0].clone();
        assert_eq!(empty.room_for(grid, &areas), Some((0, 0)));
        let (deck, id) = deck
            .add_component(Kind::Microphone, Style::default())
            .unwrap();
        let on = |area| {
            let deck = deck.place(profile, page, id, area).unwrap();
            deck.profiles[0].pages[0].room_for(grid, &areas)
        };
        assert_eq!(on(Area::new(0, 0, 1, 1)), Some((1, 0)));
        assert_eq!(on(Area::new(0, 0, 3, 1)), Some((0, 1)));
        assert_eq!(on(Area::new(0, 1, 3, 1)), None);
        assert_eq!(empty.room_for(grid, &[]), None);
    }
}
