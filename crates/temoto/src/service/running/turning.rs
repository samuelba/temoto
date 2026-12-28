//! Turning the pages of connected phones from the computer.

use temoto_deck::{PageId, Profile};
use temoto_protocol::FromDesktop;

use super::{Connected, Service, profile};

/// What the app of a phone must know for it.
const TURN: &str = "turn";

impl Service {
    /// Turns to the page with this name: on this phone, or on all that have it.
    pub(super) fn turn(&self, page: &str, phone: Option<&str>) -> Result<(), String> {
        let connected: Vec<&Connected> = self
            .phones
            .values()
            .filter(|connected| phone.is_none_or(|name| is_same(&connected.phone.name, name)))
            .collect();
        if connected.is_empty() {
            return Err(match phone {
                Some(phone) => format!("{phone} is not connected"),
                None => "no phone is connected".to_owned(),
            });
        }
        let pages: Vec<(&Connected, PageId)> = connected
            .into_iter()
            .filter_map(|connected| {
                let profile = profile(&self.deck, &self.devices, connected.phone.fingerprint);
                Some((connected, called(profile, page)?))
            })
            .collect();
        if pages.is_empty() {
            return Err(format!("no connected phone has a page called {page}"));
        }
        let turned = pages.iter().filter(|(phone, page)| phone.turn_to(*page));
        if turned.count() == 0 {
            return Err(format!(
                "the app on {} is too old for this",
                pages[0].0.phone.name
            ));
        }
        Ok(())
    }
}

impl Connected {
    /// Whether the phone will do so.
    fn turn_to(&self, page: PageId) -> bool {
        let turn = FromDesktop::States {
            states: Vec::new(),
            locked: None,
            page: Some(page.0),
        };
        self.phone.knows.contains(TURN) && self.told.is_some() && self.link.say(&turn).is_ok()
    }
}

fn is_same(one: &str, other: &str) -> bool {
    one.trim().to_lowercase() == other.trim().to_lowercase()
}

fn called(profile: &Profile, name: &str) -> Option<PageId> {
    let pages = profile.pages.iter().map(|page| page.id);
    let is_it = |id: &PageId| {
        let called = profile.page_name(*id);
        called.is_some_and(|called| is_same(&called, name))
    };
    pages.into_iter().find(is_it)
}

#[cfg(test)]
mod tests {
    use temoto_deck::{Deck, Grid, Orientation};

    use super::*;

    #[test]
    fn pages_are_found_by_name_or_number() {
        let grid = Grid::new(4, 6).unwrap();
        let (deck, id) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let (deck, media) = deck.add_page(id, "Müsic").unwrap();
        let (deck, third) = deck.add_page(id, "").unwrap();
        let profile = deck.profile(id).unwrap();
        assert_eq!(called(profile, "MÜSIC "), Some(media));
        assert_eq!(called(profile, "page 3"), Some(third));
        assert_eq!(called(profile, "Video"), None);
    }
}
