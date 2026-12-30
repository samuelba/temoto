use temoto_deck::{Shell, Step, Touchpad};

use super::*;
use crate::starter;

fn draft() -> Draft {
    Draft::new(starter::deck().unwrap()).unwrap()
}

fn empty() -> Draft {
    let grid = Grid::new(2, 2).unwrap();
    let (deck, _) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
    Draft::new(deck).unwrap()
}

fn with_label(component: &Component, label: &str) -> Edit {
    let style = Style {
        label: Some(label.to_owned()),
        ..component.style.clone()
    };
    let field = Field::Label(component.id);
    Edit::Change(
        Component {
            style,
            ..component.clone()
        },
        Some(field),
    )
}

#[test]
fn undo_goes_back_to_the_deck_and_to_the_place() {
    let mut draft = draft();
    let before = draft.deck().clone();
    let first = draft.page().id;
    let id = draft.page().placements[0].component;
    draft.edit(Edit::TakeOff(vec![id])).unwrap();
    let after = draft.deck().clone();
    let second = draft.profile().pages[1].id;
    draft.open_page(second);
    draft.undo();
    assert_eq!(*draft.deck(), before);
    assert_eq!(draft.page().id, first);
    assert!(!draft.can_undo());
    draft.redo();
    assert_eq!(*draft.deck(), after);
    draft.undo();
    draft.edit(Edit::AddPage).unwrap();
    assert!(!draft.can_redo(), "a new change replaces what was undone");
}

#[test]
fn typing_is_undone_in_one_step() {
    let mut draft = empty();
    draft.edit(Edit::Create(Kind::Microphone, None)).unwrap();
    let mic = draft.selected().unwrap().clone();
    for label in ["T", "Ta", "Talk"] {
        draft.edit(with_label(&mic, label)).unwrap();
    }
    draft.undo();
    assert_eq!(draft.selected().unwrap().style.label, None);
    draft.redo();
    assert_eq!(
        draft.selected().unwrap().style.label.as_deref(),
        Some("Talk")
    );

    draft.select(Some(mic.id));
    draft.edit(with_label(&mic, "Talk!")).unwrap();
    draft.undo();
    let label = draft.selected().unwrap().style.label.as_deref();
    assert_eq!(label, Some("Talk"), "coming back starts a new step");
}

#[test]
fn a_typed_window_title_is_undone_in_one_step() {
    let mut draft = empty();
    let browser = FollowedApp::from("chrome".to_owned());
    let follow = |title: &str, field| {
        let app = browser.clone().with_title(title.to_owned());
        Edit::FollowApps(vec![app], field)
    };
    draft.edit(follow("", None)).unwrap();
    let field = Some(Field::AppTitle(draft.page().id, 0));
    for title in ["Y", "Yo", "You"] {
        draft.edit(follow(title, field)).unwrap();
    }
    assert_eq!(draft.page().apps[0].title.as_deref(), Some("You"));
    draft.undo();
    assert_eq!(draft.page().apps, [browser]);
}

#[test]
fn an_edit_without_effect_is_no_step() {
    let mut draft = draft();
    let id = draft.page().placements[0].component;
    let area = draft.page().placements[0].area;
    draft.edit(Edit::Arrange(id, area)).unwrap();
    assert!(!draft.can_undo());
}

#[test]
fn new_components_take_the_first_spot_and_stay_in_the_library_when_there_is_none() {
    let mut draft = empty();
    for _ in 0..4 {
        assert_eq!(
            draft.edit(Edit::Create(Kind::Stopwatch, None)).unwrap(),
            None
        );
    }
    let note = draft.edit(Edit::Create(Kind::Microphone, None)).unwrap();
    assert_eq!(note, Some(Note::PageFull(1)));
    assert_eq!(draft.page().placements.len(), 4);
    let mic = draft.selected().unwrap().id;
    let before = draft.deck().clone();
    assert!(draft.edit(Edit::Place(mic, None)).is_err());
    assert_eq!(*draft.deck(), before);
}

#[test]
fn deleting_a_page_or_profile_opens_a_neighbour() {
    let mut draft = draft();
    let first = draft.page().id;
    let second = draft.profile().pages[1].id;
    draft.edit(Edit::DeletePage).unwrap();
    assert_eq!(draft.page().id, second);
    assert!(draft.edit(Edit::DeletePage).is_err());
    draft.undo();
    assert_eq!(draft.page().id, first);

    let phone = draft.profile().id;
    let fahrenheit = TemperatureUnit::Fahrenheit;
    draft.edit(Edit::SetTemperature(fahrenheit)).unwrap();
    draft.edit(Edit::AddProfile).unwrap();
    assert_ne!(draft.profile().id, phone);
    assert_eq!(draft.profile().temperature, fahrenheit, "as the one before");
    draft.edit(Edit::DeleteProfile).unwrap();
    assert_eq!(draft.profile().id, phone);
}

#[test]
fn a_smaller_grid_tells_what_left() {
    let mut draft = draft();
    let note = draft.edit(Edit::SetGrid(Grid::new(4, 6).unwrap())).unwrap();
    let lost = "4 components no longer fit and left their pages.";
    assert_eq!(note, Some(Note::Lost(lost.to_owned())));
}

#[test]
fn a_page_gets_its_own_grid_and_follows_the_profile_again() {
    let mut draft = draft();
    let usual = draft.grid();
    let small = Grid::new(4, 6).unwrap();
    let first = draft.page().id;
    let second = draft.profile().pages[1].clone();
    let note = draft.edit(Edit::SetPageGrid(Some(small))).unwrap();
    assert!(matches!(note, Some(Note::Lost(_))));
    assert_eq!((draft.grid(), draft.profile().grid), (small, usual));
    assert_eq!(draft.profile().pages[1], second);

    draft.open_page(second.id);
    assert_eq!(draft.grid(), usual);
    draft.open_page(first);
    assert_eq!(draft.edit(Edit::SetPageGrid(None)).unwrap(), None);
    assert_eq!(draft.grid(), usual);
}

#[test]
fn new_and_pasted_components_use_the_grid_of_the_page() {
    let mut draft = empty();
    let grid = Grid::new(1, 3).unwrap();
    draft.edit(Edit::SetPageGrid(Some(grid))).unwrap();
    draft.edit(Edit::Create(Kind::Microphone, None)).unwrap();
    let copied = draft.selected_ids().iter().copied().collect::<Vec<_>>();
    draft.edit(Edit::Duplicate(copied.clone())).unwrap();
    draft.edit(Edit::Duplicate(copied)).unwrap();
    let placements = &draft.page().placements;
    let areas: Vec<_> = placements.iter().map(|on| on.area).collect();
    assert_eq!(areas, [0, 1, 2].map(|row| Area::new(0, row, 1, 1)));
}

#[test]
fn a_reloaded_deck_shows_the_same_page() {
    let mut draft = draft();
    let second = draft.profile().pages[1].id;
    draft.open_page(second);
    let same = draft.reloaded(draft.deck().clone()).unwrap();
    assert_eq!(same.page().id, second);
    let without = draft
        .deck()
        .delete_page(draft.profile().id, second)
        .unwrap();
    assert_ne!(draft.reloaded(without).unwrap().page().id, second);
}

#[test]
fn a_duplicate_keeps_what_a_long_press_does() {
    let mut draft = empty();
    draft
        .edit(Edit::Create(Kind::App { id: "a".into() }, None))
        .unwrap();
    let app = draft.selected().unwrap().clone();
    let holding = Component {
        hold: vec![Step::Mute],
        ..app.clone()
    };
    draft.edit(Edit::Change(holding, None)).unwrap();
    draft.edit(Edit::Duplicate(vec![app.id])).unwrap();
    let copy = draft.selected().unwrap();
    assert_ne!(copy.id, app.id);
    assert_eq!(copy.hold, [Step::Mute]);
}

#[test]
fn an_import_also_tells_of_what_is_in_steps() {
    let mut draft = empty();
    let run = Step::Command {
        script: "true".into(),
        shell: Shell::Plain,
    };
    let steps = vec![run.clone(), run];
    draft
        .edit(Edit::Create(Kind::Sequence { steps }, None))
        .unwrap();
    let told = draft.edit(Edit::Import(Box::new(draft.deck().clone())));
    let text = "Profile imported. Check its 2 commands before you use them.";
    assert_eq!(told, Ok(Some(Note::Imported(text.to_owned()))));
}

#[test]
fn an_import_tells_of_a_touchpad() {
    let mut draft = empty();
    let touchpad = Kind::Touchpad(Touchpad::default());
    draft.edit(Edit::Create(touchpad, None)).unwrap();
    let told = draft.edit(Edit::Import(Box::new(draft.deck().clone())));
    let text = "Profile imported. With its touchpad, a phone can click anything on this computer.";
    assert_eq!(told, Ok(Some(Note::Imported(text.to_owned()))));
}

#[test]
fn an_imported_profile_opens_and_can_be_undone() {
    let mut draft = draft();
    let before = draft.deck().clone();
    let file = before.only(draft.profile().id).unwrap();
    let note = draft.edit(Edit::Import(Box::new(file.clone()))).unwrap();
    assert_eq!(note, Some(Note::Imported("Profile imported.".to_owned())));
    assert_eq!(draft.deck().profiles.len(), 2);
    assert_eq!(draft.profile().id, draft.deck().profiles[1].id);
    assert_eq!(draft.deck().profiles[0], before.profiles[0]);
    draft.undo();
    assert_eq!(*draft.deck(), before);

    let command = Kind::Command {
        script: "true".to_owned(),
        confirm: false,
        shell: temoto_deck::Shell::Plain,
        status: None,
    };
    let (file, _) = file.add_component(command, Style::default()).unwrap();
    let Some(Note::Imported(text)) = draft.edit(Edit::Import(Box::new(file))).unwrap() else {
        panic!("nothing is told");
    };
    assert!(text.contains("Check its command before"));

    let typed = Kind::Text {
        text: "rm -rf".to_owned(),
        enter: true,
    };
    let (file, _) = before.add_component(typed, Style::default()).unwrap();
    let Some(Note::Imported(text)) = draft.edit(Edit::Import(Box::new(file))).unwrap() else {
        panic!("nothing is told");
    };
    assert!(text.contains("Check its shortcuts and texts"));

    let watched = Kind::Command {
        script: "true".to_owned(),
        confirm: false,
        shell: temoto_deck::Shell::Plain,
        status: Some(temoto_deck::StatusCommand {
            script: "true".to_owned(),
            shows: temoto_deck::StatusShown::OnOff,
            every: 5,
        }),
    };
    let (file, _) = before.add_component(watched, Style::default()).unwrap();
    let Some(Note::Imported(text)) = draft.edit(Edit::Import(Box::new(file))).unwrap() else {
        panic!("nothing is told");
    };
    assert!(text.contains("run as soon as a phone shows it"));
}

#[test]
fn an_earlier_version_can_be_undone_again() {
    let mut draft = draft();
    let earlier = draft.deck().clone();
    let first = draft.page().id;
    draft.edit(Edit::AddPage).unwrap();
    let later = draft.deck().clone();
    let note = draft
        .edit(Edit::Restore(Box::new(earlier.clone())))
        .unwrap();
    assert!(matches!(note, Some(Note::Lost(_))));
    assert_eq!((draft.deck(), draft.page().id), (&earlier, first));
    draft.undo();
    assert_eq!(*draft.deck(), later);
}

#[test]
fn several_selected_components_are_deleted_and_come_back_together() {
    let mut draft = draft();
    draft.select_page();
    let ids = draft.selected_ids().clone();
    let count = ids.len();
    let before = draft.deck().clone();
    let note = draft
        .edit(Edit::Delete(ids.iter().copied().collect()))
        .unwrap();
    let told = format!("{count} components deleted.");
    assert_eq!(note, Some(Note::Lost(told)));
    assert!(draft.page().placements.is_empty());
    draft.undo();
    assert_eq!((draft.deck(), draft.selected_ids()), (&before, &ids));
}

#[test]
fn only_components_of_the_page_join_a_selection() {
    let draft = draft();
    let shown = draft.page().placements[0].component;
    let (deck, kept) = draft
        .deck()
        .add_component(Kind::Stopwatch, Style::default())
        .unwrap();
    let mut draft = Draft::new(deck).unwrap();
    draft.select(Some(kept));
    draft.toggle(shown);
    assert_eq!(draft.selected().unwrap().id, shown);
    draft.select_page();
    let same = draft.reloaded(draft.deck().clone()).unwrap();
    assert_eq!(same.selected_ids(), draft.selected_ids());
    draft.open_page(draft.profile().pages[1].id);
    assert!(draft.selected_ids().is_empty());
}

/// Two columns and two rows, with one at the top left and one at the bottom right.
fn diagonal() -> Draft {
    let mut draft = empty();
    for (cell, kind) in [(0, Kind::Stopwatch), (1, Kind::Microphone)] {
        let area = Area::new(cell, cell, 1, 1);
        draft.edit(Edit::Create(kind, Some(area))).unwrap();
    }
    draft.select_page();
    draft
}

fn areas(draft: &Draft) -> Vec<Area> {
    let placements = draft.page().placements.iter();
    placements.map(|placement| placement.area).collect()
}

#[test]
fn copies_keep_their_arrangement_on_another_page() {
    let mut draft = diagonal();
    let (there, originals) = (areas(&draft), draft.selected_ids().clone());
    let clip = draft.copied().unwrap();
    draft.edit(Edit::AddPage).unwrap();
    assert_eq!(draft.edit(Edit::Paste(clip.clone())).unwrap(), None);
    assert_eq!(areas(&draft), there);
    assert_eq!(draft.selected_ids().len(), 2);
    assert!(draft.selected_ids().is_disjoint(&originals));
    assert_eq!(draft.deck().library.len(), 4);

    let note = draft.edit(Edit::Paste(clip.clone())).unwrap();
    assert_eq!((note, areas(&draft).len()), (None, 4), "each finds room");
    let note = draft.edit(Edit::Paste(clip)).unwrap();
    assert_eq!(note, Some(Note::PageFull(2)));
    assert!(draft.selected_ids().is_empty(), "several are on the page");
    draft.deck().validate().unwrap();
}

#[test]
fn what_is_cut_only_stays_where_another_page_shows_it() {
    let mut draft = diagonal();
    let ids: Vec<_> = draft.selected_ids().iter().copied().collect();
    let first = draft.page().id;
    draft.edit(Edit::AddPage).unwrap();
    draft.edit(Edit::Place(ids[0], None)).unwrap();
    draft.open_page(first);
    draft.select_page();
    let clip = draft.copied().unwrap();
    let note = draft.edit(Edit::Cut(ids.clone())).unwrap();
    assert!(matches!(note, Some(Note::Lost(text)) if text.starts_with("2 components cut")));
    assert!(draft.deck().component(ids[0]).is_some());
    assert!(draft.deck().component(ids[1]).is_none());
    draft.edit(Edit::Paste(clip)).unwrap();
    assert_eq!(draft.page().placements.len(), 2);
}

#[test]
fn a_copied_page_or_profile_opens() {
    let mut draft = draft();
    let (profile, page) = (draft.profile().clone(), draft.page().clone());
    draft.edit(Edit::DuplicatePage).unwrap();
    assert_eq!(draft.page_index(), 1);
    assert_ne!(draft.page().id, page.id);
    assert_eq!(draft.page().placements.len(), page.placements.len());
    draft.undo();
    draft.edit(Edit::DuplicateProfile).unwrap();
    assert_ne!(draft.profile().id, profile.id);
    assert_eq!(draft.profile().name, format!("{} (1)", profile.name));
    assert_eq!(draft.profile().pages.len(), profile.pages.len());
    draft.deck().validate().unwrap();
}
