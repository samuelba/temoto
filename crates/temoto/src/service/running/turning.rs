//! Turning the pages of connected phones from the computer.

use temoto_deck::{PageId, Profile};
use temoto_link::hub::ConnectionId;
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
        let pages = connected.into_iter().filter_map(|connected| {
            let profile = profile(&self.deck, &self.devices, connected.phone.fingerprint);
            Some((connected, called(profile, page)?))
        });
        turned(pages).unwrap_or_else(|| Err(format!("no connected phone has a page called {page}")))
    }

    /// Turns the phone that asks for it, or all that have the page.
    pub(super) fn turn_to(&self, page: PageId, phone: Option<ConnectionId>) -> Result<(), String> {
        let asking = self
            .phones
            .iter()
            .filter(|(connection, _)| phone.is_none_or(|phone| phone == **connection));
        let having: Vec<&Connected> = asking
            .map(|(_, connected)| connected)
            .filter(|connected| {
                let phone = connected.phone.fingerprint;
                let profile = profile(&self.deck, &self.devices, phone);
                profile.page(page).is_some()
            })
            .collect();
        turned(having.into_iter().map(|connected| (connected, page)))
            .unwrap_or_else(|| Err("no connected phone has that page".to_owned()))
    }
}

/// Nothing if there is nothing to turn.
fn turned<'a>(pages: impl Iterator<Item = (&'a Connected, PageId)>) -> Option<Result<(), String>> {
    let turned: Vec<(&Connected, bool)> = pages
        .map(|(connected, page)| (connected, connected.turn_to(page)))
        .collect();
    let (first, _) = turned.first()?;
    if turned.iter().any(|(_, is_turned)| *is_turned) {
        return Some(Ok(()));
    }
    let name = &first.phone.name;
    Some(Err(format!("the app on {name} is too old for this")))
}

impl Connected {
    /// Whether the phone has its pages, and an app that lets the computer turn them.
    pub(super) fn can_turn(&self) -> bool {
        self.phone.knows.contains(TURN) && self.told.is_some()
    }

    /// Whether the phone will do so.
    pub(super) fn turn_to(&self, page: PageId) -> bool {
        let turn = FromDesktop::States {
            states: Vec::new(),
            locked: None,
            page: Some(page.0),
        };
        self.can_turn() && self.link.say(&turn).is_ok()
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
