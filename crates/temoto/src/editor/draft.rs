//! The deck while it is edited: what it was before, and which part of it is shown.

mod colors;
mod copies;

use std::collections::BTreeSet;

use temoto_deck::{
    Area, Component, ComponentId, Deck, DeckError, FollowedApp, Grid, GridError, Kind, Orientation,
    Page, PageId, Profile, ProfileId, Size, Style, TemperatureUnit, Theme,
};

pub use copies::Clip;

use super::board::Dragged;
use super::steps::{StepAt, presses_keys};
use crate::templates::Template;

const STEPS: usize = 200;

/// Where the user is in the deck.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Place {
    profile: ProfileId,
    page: PageId,
    /// Several are all on the page.
    selected: BTreeSet<ComponentId>,
}

/// Something that changes many times in a row, such as a text while it is typed, and is undone
/// in one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Label(ComponentId),
    Script(ComponentId),
    StatusScript(ComponentId),
    Website(ComponentId),
    Text(ComponentId),
    Seconds(ComponentId),
    Background(ComponentId),
    Foreground(ComponentId),
    /// While it is on.
    OnBackground(ComponentId),
    OnForeground(ComponentId),
    /// The background of everything that is selected.
    Backgrounds,
    Foregrounds,
    /// The background from a temperature on, by its place among them.
    Heat(ComponentId, usize),
    /// The script, text or address of a step.
    Step(ComponentId, StepAt),
    /// The temperature that background begins at.
    HeatFrom(ComponentId, usize),
    Accent(ProfileId),
    PageName(PageId),
    /// The title wanted of an app that a page follows, by its place among them.
    AppTitle(PageId, usize),
    ProfileName(ProfileId),
}

#[derive(Debug, Clone)]
pub enum Edit {
    /// A new component, on the shown page if there is room.
    Create(Kind, Option<Area>),
    /// Puts a component of the library on the shown page.
    Place(ComponentId, Option<Area>),
    Arrange(ComponentId, Area),
    /// Moves what is selected by some columns and rows.
    Shift((i16, i16)),
    TakeOff(Vec<ComponentId>),
    /// Adds copies of components to the page.
    Duplicate(Vec<ComponentId>),
    Cut(Vec<ComponentId>),
    Paste(Clip),
    Delete(Vec<ComponentId>),
    Change(Component, Option<Field>),
    ChangeAll(Vec<Component>, Option<Field>),
    AddPage,
    AddPageFrom(Template),
    RenamePage(String),
    /// The apps that phones turn to the shown page for.
    FollowApps(Vec<FollowedApp>, Option<Field>),
    /// Without a grid, the page has that of the profile.
    SetPageGrid(Option<Grid>),
    MovePage(usize),
    /// A copy of the shown page, with components of its own.
    DuplicatePage,
    DeletePage,
    AddProfile,
    DuplicateProfile,
    /// Adds the profile of a file, which is the only one in this deck.
    Import(Box<Deck>),
    RenameProfile(String),
    DeleteProfile,
    /// Goes back to an earlier version of the whole deck.
    Restore(Box<Deck>),
    /// Pages with their own grid keep it.
    SetGrid(Grid),
    Turn(Orientation),
    SetTheme(Theme, Option<Field>),
    SetTemperature(TemperatureUnit),
}

/// What the user should know about a change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// This many new components are only in the library.
    PageFull(usize),
    /// Something is gone that the user may want back.
    Lost(String),
    /// Something came from a file.
    Imported(String),
}

/// Another version of the deck, and where to look at it.
type Change = (Deck, Place, Option<Note>);

#[derive(Debug, Clone)]
pub struct Draft {
    deck: Deck,
    place: Place,
    past: Vec<(Deck, Place)>,
    future: Vec<(Deck, Place)>,
    typing: Option<Field>,
}

impl Draft {
    /// Nothing for a deck without a profile or page, which no valid deck is.
    pub fn new(deck: Deck) -> Option<Self> {
        let profile = deck.profiles.first()?;
        let place = Place {
            profile: profile.id,
            page: profile.pages.first()?.id,
            selected: BTreeSet::new(),
        };
        Some(Self {
            deck,
            place,
            past: Vec::new(),
            future: Vec::new(),
            typing: None,
        })
    }

    /// The same part of another version of the deck, as far as it is still there.
    pub fn reloaded(&self, deck: Deck) -> Option<Self> {
        let mut draft = Self::new(deck)?;
        draft.open_profile(self.place.profile);
        draft.open_page(self.place.page);
        match self.selected() {
            Some(component) => draft.select(Some(component.id)),
            None => draft.select_shown(|id| self.place.selected.contains(&id)),
        }
        Some(draft)
    }

    pub fn deck(&self) -> &Deck {
        &self.deck
    }

    pub fn profile(&self) -> &Profile {
        self.deck
            .profile(self.place.profile)
            .unwrap_or(&self.deck.profiles[0])
    }

    pub fn page(&self) -> &Page {
        let profile = self.profile();
        profile.page(self.place.page).unwrap_or(&profile.pages[0])
    }

    /// The selected component, unless there are several.
    pub fn selected(&self) -> Option<&Component> {
        let mut selected = self.selection();
        selected.next().filter(|_| selected.next().is_none())
    }

    /// Everything that is selected.
    pub fn selection(&self) -> impl Iterator<Item = &Component> {
        let ids = self.place.selected.iter();
        ids.filter_map(|id| self.deck.component(*id))
    }

    pub fn selected_ids(&self) -> &BTreeSet<ComponentId> {
        &self.place.selected
    }

    pub fn open_profile(&mut self, id: ProfileId) {
        let Some(page) = self
            .deck
            .profile(id)
            .and_then(|profile| profile.pages.first())
        else {
            return;
        };
        self.go(Place {
            profile: id,
            page: page.id,
            selected: BTreeSet::new(),
        });
    }

    pub fn open_page(&mut self, page: PageId) {
        if self.profile().page(page).is_some() {
            self.go(Place {
                page,
                ..self.unselected()
            });
        }
    }

    pub fn select(&mut self, component: Option<ComponentId>) {
        let selected = component.filter(|id| self.deck.component(*id).is_some());
        self.go(Place {
            selected: selected.into_iter().collect(),
            ..self.place
        });
    }

    /// Adds a component of the page to those that are selected, or leaves it out.
    pub fn toggle(&mut self, component: ComponentId) {
        let was = self.place.selected.clone();
        self.select_shown(|id| was.contains(&id) != (id == component));
    }

    pub fn select_page(&mut self) {
        self.select_shown(|_| true);
    }

    /// Selects those on the page that are wanted.
    fn select_shown(&mut self, is_wanted: impl Fn(ComponentId) -> bool) {
        let shown = self.page().placements.iter();
        let selected = shown
            .map(|placement| placement.component)
            .filter(|id| is_wanted(*id))
            .collect();
        self.go(Place {
            selected,
            ..self.place
        });
    }

    fn go(&mut self, place: Place) {
        self.place = place;
        self.typing = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some((deck, place)) = self.past.pop() {
            let now = std::mem::replace(&mut self.deck, deck);
            self.future.push((now, self.place.clone()));
            self.go(place);
        }
    }

    pub fn redo(&mut self) {
        if let Some((deck, place)) = self.future.pop() {
            let now = std::mem::replace(&mut self.deck, deck);
            self.past.push((now, self.place.clone()));
            self.go(place);
        }
    }

    /// The deck as it would be if what is dragged were let go.
    pub fn arranged(&self, dragged: Dragged) -> Result<Deck, DeckError> {
        let Place {
            profile,
            page,
            selected,
        } = &self.place;
        match dragged {
            Dragged::One(id, area) => self.deck.arrange(*profile, *page, id, area),
            Dragged::All(by) => {
                let ids: Vec<_> = selected.iter().copied().collect();
                self.deck.shift(*profile, *page, &ids, by)
            }
        }
    }

    /// Makes a change, and says what the user should know about it.
    pub fn edit(&mut self, edit: Edit) -> Result<Option<Note>, DeckError> {
        let field = match &edit {
            Edit::Change(_, field)
            | Edit::ChangeAll(_, field)
            | Edit::FollowApps(_, field)
            | Edit::SetTheme(_, field) => *field,
            Edit::RenamePage(_) => Some(Field::PageName(self.place.page)),
            Edit::RenameProfile(_) => Some(Field::ProfileName(self.place.profile)),
            _ => None,
        };
        let (deck, place, note) = self.after(edit)?;
        if deck != self.deck {
            let goes_on = field.is_some() && field == self.typing;
            let before = std::mem::replace(&mut self.deck, deck);
            if !goes_on {
                self.past.push((before, self.place.clone()));
                let surplus = self.past.len().saturating_sub(STEPS);
                self.past.drain(..surplus);
            }
            self.future.clear();
        }
        self.place = place;
        self.typing = field;
        Ok(note)
    }

    fn after(&self, edit: Edit) -> Result<Change, DeckError> {
        let Place { profile, page, .. } = self.place;
        let deck = &self.deck;
        let stay = |deck: Deck| (deck, self.place.clone(), None);
        Ok(match edit {
            Edit::Create(kind, area) => {
                let kind = self.with_other_page(kind);
                let (deck, id) = deck.add_component(kind, Style::default())?;
                self.with_placed(&deck, id, area)?
            }
            Edit::Duplicate(ids) => self.pasted(&self.clip_of(ids))?,
            Edit::Cut(ids) => self.cut(ids)?,
            Edit::Paste(clip) => self.pasted(&clip)?,
            Edit::Place(id, area) => {
                let (deck, place, note) = self.with_placed(deck, id, area)?;
                if note.is_some() {
                    return Err(GridError::Occupied.into());
                }
                (deck, place, None)
            }
            Edit::Arrange(id, area) => stay(self.arranged(Dragged::One(id, area))?),
            Edit::Shift(by) => stay(self.arranged(Dragged::All(by))?),
            Edit::TakeOff(ids) => {
                let without = |deck: Deck, id| deck.take_off(profile, page, id);
                let deck = ids.into_iter().try_fold(deck.clone(), without)?;
                (deck, self.unselected(), None)
            }
            Edit::Delete(ids) => self.without(ids)?,
            Edit::Change(component, _) => stay(deck.update_component(component)?),
            Edit::ChangeAll(components, _) => {
                let with = |deck: Deck, component| deck.update_component(component);
                stay(components.into_iter().try_fold(deck.clone(), with)?)
            }
            Edit::AddPage => {
                let (deck, page) = deck.add_page(profile, "")?;
                (deck, self.on(page), None)
            }
            Edit::AddPageFrom(template) => {
                let (deck, page) = template.add_to(deck, profile)?;
                (deck, self.on(page), None)
            }
            Edit::RenamePage(name) => stay(deck.rename_page(profile, page, name)?),
            Edit::FollowApps(apps, _) => stay(deck.set_page_apps(profile, page, &apps)?),
            Edit::SetPageGrid(grid) => {
                let displaced = self.page().outside(grid.unwrap_or(self.profile().grid));
                let note = displaced_note(displaced.count());
                let deck = deck.set_page_grid(profile, page, grid)?;
                (deck, self.place.clone(), note)
            }
            Edit::MovePage(to) => stay(deck.move_page(profile, page, to)?),
            Edit::DuplicatePage => {
                let (deck, page) = deck.duplicate_page(profile, page)?;
                (deck, self.on(page), None)
            }
            Edit::DeletePage => self.without_page()?,
            Edit::AddProfile => {
                let like = self.profile();
                let (deck, id) = deck.add_profile("New profile", like.grid, like.orientation)?;
                let deck = deck.set_temperature(id, like.temperature)?;
                Self::opening(deck, id, None)?
            }
            Edit::DuplicateProfile => {
                let (deck, id) = deck.with_profiles_of(&deck.only(profile)?)?;
                Self::opening(deck, id, None)?
            }
            Edit::Import(from) => {
                let (deck, id) = deck.with_profiles_of(&from)?;
                let note = Note::Imported(imported(&from));
                Self::opening(deck, id, Some(note))?
            }
            Edit::RenameProfile(name) => stay(deck.rename_profile(profile, name)?),
            Edit::DeleteProfile => {
                let deck = deck.delete_profile(profile)?;
                let first = deck.profiles[0].id;
                Self::opening(deck, first, Some(lost("Profile deleted.")))?
            }
            Edit::Restore(earlier) => {
                let draft = self.reloaded(*earlier).ok_or(DeckError::NoProfile)?;
                let note = lost("This is the deck as it was then.");
                (draft.deck, draft.place, Some(note))
            }
            Edit::SetGrid(grid) => {
                let displaced = deck.displaced_by(profile, grid).len();
                let orientation = self.profile().orientation;
                let deck = deck.set_grid(profile, grid, orientation)?;
                (deck, self.place.clone(), displaced_note(displaced))
            }
            Edit::Turn(orientation) => stay(deck.turn(profile, orientation)?),
            Edit::SetTheme(theme, _) => stay(deck.set_theme(profile, theme)?),
            Edit::SetTemperature(unit) => stay(deck.set_temperature(profile, unit)?),
        })
    }

    fn without(&self, ids: Vec<ComponentId>) -> Result<Change, DeckError> {
        let note = match ids.len() {
            1 => lost("Component deleted."),
            count => lost(format!("{count} components deleted.")),
        };
        let without = |deck: Deck, id| deck.delete_component(id);
        let deck = ids.into_iter().try_fold(self.deck.clone(), without)?;
        Ok((deck, self.unselected(), Some(note)))
    }

    fn without_page(&self) -> Result<Change, DeckError> {
        let Place { profile, page, .. } = self.place;
        let index = self.page_index();
        let deck = self.deck.delete_page(profile, page)?;
        let pages = &deck.profile(profile).ok_or(DeckError::NoProfile)?.pages;
        let place = self.on(pages[index.min(pages.len() - 1)].id);
        Ok((deck, place, Some(lost("Page deleted."))))
    }

    /// Lets a new button go to a page right away, if there is another one than this.
    fn with_other_page(&self, kind: Kind) -> Kind {
        let Kind::Page { page: None } = kind else {
            return kind;
        };
        let mut pages = self.profile().pages.iter().map(|page| page.id);
        let page = pages.find(|page| *page != self.place.page);
        Kind::Page { page }
    }

    /// The grid of the shown page.
    pub fn grid(&self) -> Grid {
        self.profile().grid_of(self.page())
    }

    pub fn page_index(&self) -> usize {
        let pages = &self.profile().pages;
        pages
            .iter()
            .position(|page| page.id == self.place.page)
            .unwrap_or_default()
    }

    fn on(&self, page: PageId) -> Place {
        Place {
            page,
            ..self.unselected()
        }
    }

    fn unselected(&self) -> Place {
        Place {
            selected: BTreeSet::new(),
            ..self.place
        }
    }

    fn opening(deck: Deck, id: ProfileId, note: Option<Note>) -> Result<Change, DeckError> {
        let profile = deck.profile(id).ok_or(DeckError::NoProfile)?;
        let place = Place {
            profile: id,
            page: profile.pages.first().ok_or(DeckError::NoPage)?.id,
            selected: BTreeSet::new(),
        };
        Ok((deck, place, note))
    }

    /// Puts a component there, or on the first free spot. A full page leaves it in the library.
    fn with_placed(
        &self,
        deck: &Deck,
        id: ComponentId,
        area: Option<Area>,
    ) -> Result<Change, DeckError> {
        let place = Place {
            selected: BTreeSet::from([id]),
            ..self.place
        };
        let spot = match area {
            Some(area) => Some(area),
            None => self.spot_in(deck, id, None)?,
        };
        let Some(area) = spot else {
            return Ok((deck.clone(), place, Some(Note::PageFull(1))));
        };
        let deck = deck.place(self.place.profile, self.place.page, id, area)?;
        Ok((deck, place, None))
    }

    /// The first free spot for a component on the shown page of a deck: as large as it was, if
    /// it was anywhere, or else smaller.
    fn spot_in(
        &self,
        deck: &Deck,
        id: ComponentId,
        was: Option<Area>,
    ) -> Result<Option<Area>, DeckError> {
        let Place { profile, page, .. } = self.place;
        let component = deck.component(id).ok_or(DeckError::NoComponent)?;
        let profile = deck.profile(profile).ok_or(DeckError::NoProfile)?;
        let page = profile.page(page).ok_or(DeckError::NoPage)?;
        let grid = profile.grid_of(page);
        let one = Size {
            width: 1,
            height: 1,
        };
        let was = was.map(|area| Size {
            width: area.width,
            height: area.height,
        });
        let usual = grid.scaled(component.kind.default_size());
        let mut sizes = was.into_iter().chain([usual, grid.scaled(one), one]);
        Ok(sizes.find_map(|size| page.free_spot(grid, size)))
    }
}

fn lost(text: impl Into<String>) -> Note {
    Note::Lost(text.into())
}

fn imported(deck: &Deck) -> String {
    let mut kinds = deck.library.iter().map(|component| &component.kind);
    let has_touchpad = kinds.any(|kind| matches!(kind, Kind::Touchpad(_)));
    let mut told = imported_deeds(deck);
    if has_touchpad {
        told.push_str(" With its touchpad, a phone can click anything on this computer.");
    }
    told
}

/// Whoever made the file also chose what its commands do, and what it types.
fn imported_deeds(deck: &Deck) -> String {
    let count = |is: fn(&Kind) -> bool| {
        let kinds = deck.library.iter().flat_map(Component::deeds);
        kinds.filter(is).count()
    };
    let commands = count(|kind| matches!(kind, Kind::Command { .. }));
    let keys = count(presses_keys);
    let runs_itself =
        |kind: &Kind| matches!(kind, Kind::Command { status, .. } if status.is_some());
    if count(runs_itself) > 0 {
        return "Profile imported. It has commands that run as soon as a phone shows it, so check \
                them before you choose it for one."
            .to_owned();
    }
    let what = match (commands, keys) {
        (0, 0) => return "Profile imported.".to_owned(),
        (1, 0) => "command before you use it".to_owned(),
        (commands, 0) => format!("{commands} commands before you use them"),
        (0, _) => "shortcuts and texts before you use them".to_owned(),
        _ => "commands, shortcuts and texts before you use them".to_owned(),
    };
    format!("Profile imported. Check its {what}.")
}

fn displaced_note(count: usize) -> Option<Note> {
    match count {
        0 => None,
        1 => Some(lost("One component no longer fits and left its page.")),
        count => Some(lost(format!(
            "{count} components no longer fit and left their pages."
        ))),
    }
}

#[cfg(test)]
#[path = "draft_tests.rs"]
mod tests;
