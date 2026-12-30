//! Phones turn to the page of the app in front, and back once it no longer is.

use std::collections::BTreeMap;
use std::time::Duration;

use temoto_deck::{Deck, PageId, ProfileId};
use temoto_system::focused::Focused;
use tokio::sync::watch;
use tokio::time::Instant;

use super::{Service, profile};

/// The page that each profile has for the window in front, if any. Nothing if the desktop does not
/// tell which one is.
pub type Front = Option<BTreeMap<ProfileId, PageId>>;

fn front_of(deck: &Deck, focused: &Focused) -> Front {
    match focused {
        Focused::Unknown => None,
        Focused::Nothing => Some(BTreeMap::new()),
        Focused::App { id, title } => {
            let profiles = deck.profiles.iter();
            let wanted = profiles.filter_map(|each| Some((each.id, each.page_for(id, title)?)));
            Some(wanted.collect())
        }
    }
}

/// Waits until other pages are wanted. Some windows change their title all the time.
pub(super) async fn changed(
    focused: &mut watch::Receiver<Focused>,
    deck: &Deck,
    seen: &Front,
) -> Result<(), watch::error::RecvError> {
    loop {
        focused.changed().await?;
        if front_of(deck, &focused.borrow_and_update()) != *seen {
            return Ok(());
        }
    }
}

/// Desktops may focus another app for a moment on the way to the chosen one.
const SETTLES_AFTER: Duration = Duration::from_millis(400);

/// What is in front, but not yet for long enough to count.
#[derive(Debug)]
pub(super) struct Settling<T>(Option<(T, Instant)>);

impl<T> Default for Settling<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Clone + PartialEq> Settling<T> {
    /// Changes `front` to `now` once that stayed the same for a while.
    pub(super) fn settle(&mut self, front: &mut T, now: &T, at: Instant) {
        if front == now {
            self.0 = None;
            return;
        }
        match &self.0 {
            Some((coming, due)) if coming == now => {
                if *due <= at {
                    *front = now.clone();
                    self.0 = None;
                }
            }
            _ => self.0 = Some((now.clone(), at + SETTLES_AFTER)),
        }
    }

    /// When to look again.
    pub(super) fn due(&self) -> Option<Instant> {
        self.0.as_ref().map(|(_, due)| *due)
    }
}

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
    /// Says which pages are wanted right now, even if not yet for long enough.
    pub(super) fn see(&mut self, focused: &Focused) -> Front {
        let front = front_of(&self.deck, focused);
        let now = Instant::now();
        self.settling.settle(&mut self.world.front, &front, now);
        front
    }

    /// Does nothing for phones that are where they should be.
    pub(super) fn follow(&mut self) {
        for connected in self.phones.values_mut() {
            let phone = connected.phone.fingerprint;
            let Some(shown) = connected.page.filter(|_| connected.can_turn()) else {
                continue;
            };
            let profile = profile(&self.deck, &self.devices, phone);
            let front = self.world.front.as_ref();
            let wanted = front.and_then(|pages| pages.get(&profile.id)).copied();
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

    /// What counts as in front after each app, which is seen after that many tenths of the time it
    /// takes to settle.
    fn settled(seen: &[(u32, &'static str)]) -> Vec<&'static str> {
        let start = Instant::now();
        let (mut settling, mut front) = (Settling::default(), "home");
        let mut settled = Vec::new();
        for (tenths, app) in seen {
            settling.settle(&mut front, app, start + SETTLES_AFTER * *tenths / 10);
            settled.push(front);
        }
        settled
    }

    #[test]
    fn an_app_counts_once_it_stayed_in_front() {
        let seen = [(0, "vlc"), (9, "vlc"), (10, "vlc")];
        assert_eq!(settled(&seen), ["home", "home", "vlc"]);
    }

    #[test]
    fn an_app_on_the_way_to_another_does_not_count() {
        let seen = [(0, "vlc"), (8, "zed"), (12, "zed"), (18, "zed")];
        assert_eq!(settled(&seen), ["home", "home", "home", "zed"]);
        let seen = [(0, "vlc"), (8, "home"), (9, "vlc"), (12, "vlc")];
        assert_eq!(settled(&seen), ["home", "home", "home", "home"]);
    }
}
