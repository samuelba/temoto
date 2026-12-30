//! The apps that pages follow, and which page wins.

use std::cmp::Reverse;
use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{DeckError, MAX_APPS, PageId, Profile, check_text};

/// An app that phones turn to a page for, while it is in front.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "Saved", into = "Saved")]
pub struct FollowedApp {
    pub id: String,
    /// Only windows with this in their title count, in upper or lower case. All of them unless set.
    pub title: Option<String>,
}

/// Apps were only an ID at first, and still are without a title.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Saved {
    Any(String),
    Titled { id: String, title: String },
}

impl From<Saved> for FollowedApp {
    fn from(saved: Saved) -> Self {
        match saved {
            Saved::Any(id) => id.into(),
            Saved::Titled { id, title } => Self {
                id,
                title: Some(title),
            },
        }
    }
}

impl From<FollowedApp> for Saved {
    fn from(FollowedApp { id, title }: FollowedApp) -> Self {
        match title {
            Some(title) => Self::Titled { id, title },
            None => Self::Any(id),
        }
    }
}

impl From<String> for FollowedApp {
    fn from(id: String) -> Self {
        Self { id, title: None }
    }
}

impl FollowedApp {
    /// An empty title is none.
    #[must_use]
    pub fn with_title(self, title: String) -> Self {
        Self {
            title: Some(title).filter(|title| !title.trim().is_empty()),
            ..self
        }
    }

    fn wanted(&self) -> String {
        let title = self.title.as_deref().unwrap_or_default();
        title.trim().to_lowercase()
    }

    fn check(&self) -> Result<(), DeckError> {
        if self.id.is_empty() || (self.title.is_some() && self.wanted().is_empty()) {
            return Err(DeckError::BadApps);
        }
        self.title.as_deref().map_or(Ok(()), check_text)
    }
}

pub(super) fn check_apps(apps: &[FollowedApp]) -> Result<(), DeckError> {
    let mut known = HashSet::new();
    if apps.len() > MAX_APPS || !apps.iter().all(|app| known.insert(app)) {
        return Err(DeckError::BadApps);
    }
    apps.iter().try_for_each(FollowedApp::check)
}

impl Profile {
    /// The page that follows a window. The longest title wins, then the first page.
    pub fn page_for(&self, app: &str, title: &str) -> Option<PageId> {
        let title = title.to_lowercase();
        let pages = self.pages.iter();
        pages
            .flat_map(|page| page.apps.iter().map(move |followed| (page.id, followed)))
            .filter(|(_, followed)| followed.id == app)
            .map(|(page, followed)| (page, followed.wanted()))
            .filter(|(_, wanted)| title.contains(wanted))
            .min_by_key(|(_, wanted)| Reverse(wanted.chars().count()))
            .map(|(page, _)| page)
    }

    /// An earlier page that follows the same windows, so that `page` never gets its turn.
    pub fn followed_before(&self, page: PageId, app: &FollowedApp) -> Option<PageId> {
        let is_same = |other: &FollowedApp| other.id == app.id && other.wanted() == app.wanted();
        self.pages
            .iter()
            .take_while(|earlier| earlier.id != page)
            .find(|earlier| earlier.apps.iter().any(is_same))
            .map(|earlier| earlier.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Deck, Grid, Orientation};

    fn app(id: &str, title: &str) -> FollowedApp {
        FollowedApp::from(id.to_owned()).with_title(title.to_owned())
    }

    /// A profile with a page for each of these lists.
    fn following(pages: &[&[FollowedApp]]) -> (Deck, Vec<PageId>) {
        let grid = Grid::new(3, 3).unwrap();
        let (mut deck, profile) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let mut ids = vec![deck.profiles[0].pages[0].id];
        for _ in 1..pages.len() {
            let (with, id) = deck.add_page(profile, "").unwrap();
            deck = with;
            ids.push(id);
        }
        for (page, apps) in ids.iter().zip(pages) {
            deck = deck.set_page_apps(profile, *page, apps).unwrap();
        }
        deck.validate().unwrap();
        (deck, ids)
    }

    #[test]
    fn a_title_wins_over_the_app_alone() {
        let any = [app("chrome", "")];
        let video = [app("chrome", "YouTube")];
        let music = [app("chrome", "YouTube Music")];
        let (deck, ids) = following(&[&any, &video, &music]);
        let page = |app, title| deck.profiles[0].page_for(app, title);
        assert_eq!(page("chrome", "News - Google Chrome"), Some(ids[0]));
        assert_eq!(page("chrome", "A - YouTube - Google Chrome"), Some(ids[1]));
        assert_eq!(page("chrome", "a - youtube"), Some(ids[1]));
        assert_eq!(page("chrome", "YouTube Music"), Some(ids[2]));
        assert_eq!(page("firefox", "A - YouTube"), None);
    }

    #[test]
    fn other_titles_of_an_app_have_no_page() {
        let (deck, ids) = following(&[&[], &[app("chrome", " YouTube ")]]);
        let page = |title| deck.profiles[0].page_for("chrome", title);
        assert_eq!(page("YouTube"), Some(ids[1]));
        assert_eq!(page("News"), None);
        assert_eq!(page(""), None);
    }

    #[test]
    fn the_first_of_two_pages_for_the_same_windows_wins() {
        let (both, other) = ([app("chrome", "YouTube")], [app("chrome", "youtube ")]);
        let (deck, ids) = following(&[&both, &other]);
        let profile = &deck.profiles[0];
        assert_eq!(profile.page_for("chrome", "YouTube"), Some(ids[0]));
        assert_eq!(profile.followed_before(ids[1], &other[0]), Some(ids[0]));
        assert_eq!(profile.followed_before(ids[0], &both[0]), None);
        assert_eq!(profile.followed_before(ids[1], &app("chrome", "")), None);
    }

    #[test]
    fn an_app_may_be_followed_with_several_titles() {
        let apps = [app("chrome", "YouTube"), app("chrome", "Netflix")];
        assert_eq!(check_apps(&apps), Ok(()));
        let twice = [apps[0].clone(), apps[0].clone()];
        assert_eq!(check_apps(&twice), Err(DeckError::BadApps));
    }

    #[test]
    fn titles_are_checked() {
        let titled = |title: &str| FollowedApp {
            id: "chrome".to_owned(),
            title: Some(title.to_owned()),
        };
        assert_eq!(check_apps(&[titled(" ")]), Err(DeckError::BadApps));
        assert_eq!(check_apps(&[titled("a\nb")]), Err(DeckError::BadText));
        assert_eq!(app("chrome", " ").title, None);
    }
}
