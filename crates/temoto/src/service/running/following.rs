//! Phones turn to the page of the app in front, and back once it no longer is.

use temoto_deck::PageId;
use temoto_system::focused::Focused;

use super::{Service, profile};

/// Why a phone shows a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Followed {
    page: PageId,
    /// Where to go back to. Nothing if the phone was there already.
    before: Option<PageId>,
}

/// What to remember, and where to turn to.
fn next(
    followed: Option<Followed>,
    shown: PageId,
    wanted: Option<PageId>,
) -> (Option<Followed>, Option<PageId>) {
    // Someone who turned the page meanwhile wants to stay there.
    let stays = followed.filter(|followed| followed.page == shown);
    match wanted {
        Some(page) if followed.is_some_and(|followed| followed.page == page) => (followed, None),
        Some(page) if page == shown => {
            let before = None;
            (Some(Followed { page, before }), None)
        }
        Some(page) => {
            let before = stays.and_then(|followed| followed.before).or(Some(shown));
            (Some(Followed { page, before }), Some(page))
        }
        None => (None, stays.and_then(|followed| followed.before)),
    }
}

impl Service {
    /// Does nothing for phones that are where they should be.
    pub(super) fn follow(&mut self) {
        let front = match &self.world.front {
            Focused::App(app) => Some(app),
            Focused::Nothing | Focused::Unknown => None,
        };
        for connected in self.phones.values_mut() {
            let phone = connected.phone.fingerprint;
            let Some(shown) = connected.page.filter(|_| connected.can_turn()) else {
                continue;
            };
            let profile = profile(&self.deck, &self.devices, phone);
            let wanted = front.and_then(|app| profile.page_for(app));
            let (followed, turn) = next(self.followed.get(&phone).copied(), shown, wanted);
            match followed {
                Some(followed) => self.followed.insert(phone, followed),
                None => self.followed.remove(&phone),
            };
            if let Some(page) = turn.filter(|page| profile.page(*page).is_some())
                && connected.turn_to(page)
            {
                // The phone says so too, but the next app may come first.
                connected.page = Some(page);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: PageId = PageId(1);
    const MEDIA: PageId = PageId(2);
    const CODE: PageId = PageId(3);

    /// Which page the phone shows after each app, starting at home. Someone turns the page there
    /// where it says so.
    fn shown(steps: &[(Option<PageId>, Option<PageId>)]) -> Vec<PageId> {
        let (mut followed, mut page) = (None, HOME);
        let mut pages = Vec::new();
        for (wanted, turned) in steps {
            for _ in 0..2 {
                let (now, turn) = next(followed, page, *wanted);
                followed = now;
                page = turn.unwrap_or(page);
            }
            page = turned.unwrap_or(page);
            pages.push(page);
        }
        pages
    }

    #[test]
    fn a_phone_returns_to_the_page_before() {
        let apps = [(Some(MEDIA), None), (Some(CODE), None), (None, None)];
        assert_eq!(shown(&apps), [MEDIA, CODE, HOME]);
    }

    #[test]
    fn a_phone_stays_where_someone_turned_it() {
        let apps = [(Some(MEDIA), Some(CODE)), (Some(MEDIA), None), (None, None)];
        assert_eq!(shown(&apps), [CODE, CODE, CODE]);
        let apps = [(Some(MEDIA), Some(HOME)), (None, None), (Some(MEDIA), None)];
        assert_eq!(shown(&apps), [HOME, HOME, MEDIA]);
    }

    #[test]
    fn a_phone_that_was_there_already_stays() {
        assert_eq!(shown(&[(Some(HOME), None), (None, None)]), [HOME, HOME]);
        let apps = [(Some(HOME), None), (Some(MEDIA), None), (None, None)];
        assert_eq!(shown(&apps), [HOME, MEDIA, HOME]);
    }
}
