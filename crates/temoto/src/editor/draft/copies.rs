//! Copying, cutting and pasting components.

use std::collections::BTreeSet;

use temoto_deck::{Area, Component, ComponentId, DeckError};

use super::{Change, Draft, Note, Place, lost};

/// Components as they were when they were copied, and where they were on their page.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip(Vec<(Component, Option<Area>)>);

impl Draft {
    /// What is selected, if anything is.
    pub fn copied(&self) -> Option<Clip> {
        let ids = self.place.selected.iter().copied();
        Some(self.clip_of(ids)).filter(|clip| !clip.0.is_empty())
    }

    pub(super) fn clip_of(&self, ids: impl IntoIterator<Item = ComponentId>) -> Clip {
        let placements = &self.page().placements;
        let copied = ids.into_iter().filter_map(|id| {
            let component = self.deck.component(id)?.clone();
            let placement = placements.iter().find(|each| each.component == id);
            Some((component, placement.map(|placement| placement.area)))
        });
        Clip(copied.collect())
    }

    /// Takes components off the page, and out of the library if no other page shows them.
    pub(super) fn cut(&self, ids: Vec<ComponentId>) -> Result<Change, DeckError> {
        let Place { profile, page, .. } = self.place;
        let note = match ids.len() {
            1 => "Component cut. Ctrl+V pastes it.".to_owned(),
            count => format!("{count} components cut. Ctrl+V pastes them."),
        };
        let deck = ids.into_iter().try_fold(self.deck.clone(), |deck, id| {
            let deck = deck.take_off(profile, page, id)?;
            let mut pages = deck.profiles.iter().flat_map(|profile| &profile.pages);
            let is_shown = pages.any(|page| page.placements.iter().any(|on| on.component == id));
            if is_shown {
                Ok(deck)
            } else {
                deck.delete_component(id)
            }
        })?;
        Ok((deck, self.unselected(), Some(lost(note))))
    }

    /// Adds copies to the page as they were arranged, or else each where there is room. The others
    /// are only in the library.
    pub(super) fn pasted(&self, clip: &Clip) -> Result<Change, DeckError> {
        let Place { profile, page, .. } = self.place;
        let grid = self.profile().grid;
        let mut deck = self.deck.clone();
        let mut added = Vec::new();
        for (component, area) in &clip.0 {
            let (with, id) = deck.add_copy(component, profile)?;
            deck = with;
            added.push((id, *area));
        }
        let areas: Option<Vec<Area>> = added.iter().map(|(_, area)| *area).collect();
        let by = areas.and_then(|areas| self.page().room_for(grid, &areas));
        let mut selected = BTreeSet::new();
        for (id, area) in &added {
            let spot = match by {
                Some(by) => area.and_then(|area| area.shifted(by)),
                None => self.spot_in(&deck, *id, *area)?,
            };
            if let Some(spot) = spot {
                deck = deck.place(profile, page, *id, spot)?;
                selected.insert(*id);
            }
        }
        let left_out = added.len() - selected.len();
        if let ([(only, _)], true) = (added.as_slice(), selected.is_empty()) {
            selected.insert(*only);
        }
        let place = Place {
            selected,
            ..self.place
        };
        Ok((
            deck,
            place,
            (left_out > 0).then_some(Note::PageFull(left_out)),
        ))
    }
}
