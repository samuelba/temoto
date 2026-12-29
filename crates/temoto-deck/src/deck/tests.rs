use super::*;
use crate::component::{Shell, VolumeControl};
use crate::grid::Size;
use crate::keys::Key;

struct Fixture {
    deck: Deck,
    profile: ProfileId,
    page: PageId,
    volume: ComponentId,
    mic: ComponentId,
}

fn fixture() -> Fixture {
    let grid = Grid::new(4, 6).unwrap();
    let (deck, profile) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
    let page = deck.profiles[0].pages[0].id;
    let (deck, volume) = deck
        .add_component(Kind::Volume(VolumeControl::Slider), Style::default())
        .unwrap();
    let (deck, mic) = deck
        .add_component(Kind::Microphone, Style::default())
        .unwrap();
    let deck = deck
        .place(profile, page, volume, Area::new(0, 0, 1, 2))
        .unwrap();
    Fixture {
        deck,
        profile,
        page,
        volume,
        mic,
    }
}

fn areas(deck: &Deck, page: usize) -> Vec<Area> {
    deck.profiles[0].pages[page]
        .placements
        .iter()
        .map(|placement| placement.area)
        .collect()
}

#[test]
fn components_never_overlap_or_leave_the_page() {
    let Fixture {
        page,
        deck,
        profile,
        mic,
        ..
    } = fixture();
    let place = |area| deck.place(profile, page, mic, area);
    assert_eq!(
        place(Area::new(0, 1, 1, 1)),
        Err(GridError::Occupied.into())
    );
    assert_eq!(place(Area::new(4, 0, 1, 1)), Err(GridError::Outside.into()));
    assert!(place(Area::new(1, 0, 1, 1)).is_ok());
}

#[test]
fn a_component_may_grow_over_its_own_cells_only() {
    let Fixture {
        page,
        deck,
        profile,
        volume,
        mic,
    } = fixture();
    let deck = deck
        .place(profile, page, mic, Area::new(2, 0, 1, 1))
        .unwrap();
    let grown = deck
        .arrange(profile, page, volume, Area::new(0, 1, 2, 3))
        .unwrap();
    assert_eq!(areas(&grown, 0)[0], Area::new(0, 1, 2, 3));
    assert_eq!(
        deck.arrange(profile, page, volume, Area::new(0, 0, 3, 1)),
        Err(GridError::Occupied.into())
    );
}

#[test]
fn a_change_leaves_the_old_deck_alone() {
    let Fixture {
        page,
        deck,
        profile,
        volume,
        ..
    } = fixture();
    let before = deck.clone();
    let after = deck.take_off(profile, page, volume).unwrap();
    assert_eq!(deck, before);
    assert!(areas(&after, 0).is_empty());
}

#[test]
fn taking_off_keeps_a_component_and_deleting_removes_it_everywhere() {
    let Fixture {
        page,
        deck,
        profile,
        volume,
        ..
    } = fixture();
    let (deck, more) = deck.add_page(profile, "More").unwrap();
    let deck = deck
        .place(profile, more, volume, Area::new(3, 3, 1, 1))
        .unwrap();

    let off = deck.take_off(profile, page, volume).unwrap();
    assert!(off.component(volume).is_some());
    assert_eq!(areas(&off, 1).len(), 1);

    let gone = deck.delete_component(volume).unwrap();
    assert!(gone.component(volume).is_none());
    assert!(areas(&gone, 0).is_empty() && areas(&gone, 1).is_empty());
}

#[test]
fn a_page_shows_a_component_once() {
    let Fixture {
        page,
        deck,
        profile,
        volume,
        ..
    } = fixture();
    assert_eq!(
        deck.place(profile, page, volume, Area::new(2, 2, 1, 1)),
        Err(DeckError::AlreadyShown)
    );
}

#[test]
fn a_smaller_grid_sends_what_does_not_fit_back_to_the_library() {
    let Fixture {
        page,
        deck,
        profile,
        volume,
        mic,
    } = fixture();
    let deck = deck
        .place(profile, page, mic, Area::new(3, 5, 1, 1))
        .unwrap();
    let grid = Grid::new(3, 3).unwrap();
    assert_eq!(deck.displaced_by(profile, grid), [(page, mic)]);
    let small = deck
        .set_grid(profile, grid, Orientation::Landscape)
        .unwrap();
    let shown: Vec<_> = small.profiles[0].pages[0]
        .placements
        .iter()
        .map(|placement| placement.component)
        .collect();
    assert_eq!(shown, [volume]);
    assert!(small.component(mic).is_some());
    assert_eq!(small.validate(), Ok(()));
}

#[test]
fn a_page_with_its_own_grid_changes_no_other_page() {
    let Fixture {
        page,
        deck,
        profile,
        volume,
        mic,
    } = fixture();
    let (deck, other) = deck.add_page(profile, "").unwrap();
    let corner = Area::new(3, 5, 1, 1);
    let deck = deck.place(profile, page, mic, corner).unwrap();
    let deck = deck.place(profile, other, mic, corner).unwrap();

    let small = Grid::new(3, 3).unwrap();
    let left: Vec<_> = deck.profiles[0].pages[0].outside(small).collect();
    assert_eq!(left.len(), 1);
    let own = deck.set_page_grid(profile, page, Some(small)).unwrap();
    own.validate().unwrap();
    let shown = &own.profiles[0];
    assert_eq!(shown.pages[0].placements.len(), 1);
    assert_eq!(shown.pages[0].placements[0].component, volume);
    assert_eq!(shown.pages[1], deck.profiles[0].pages[1]);
    assert_eq!(shown.grid_of(&shown.pages[0]), small);
    assert_eq!(shown.grid_of(&shown.pages[1]), deck.profiles[0].grid);
    assert_eq!(
        own.place(profile, page, mic, corner),
        Err(GridError::Outside.into())
    );

    let large = Grid::new(8, 8).unwrap();
    let wide = own.set_page_grid(profile, page, Some(large)).unwrap();
    let wide = wide
        .place(profile, page, mic, Area::new(7, 7, 1, 1))
        .unwrap();
    wide.validate().unwrap();
    assert_eq!(wide.displaced_by(profile, small), [(other, mic)]);
    let set = wide
        .set_grid(profile, small, Orientation::Portrait)
        .unwrap();
    assert_eq!(set.profiles[0].pages[0], wide.profiles[0].pages[0]);
    assert!(set.profiles[0].pages[1].placements.is_empty());

    let again = set.set_page_grid(profile, page, None).unwrap();
    again.validate().unwrap();
    assert_eq!(again.profiles[0].pages[0].placements.len(), 1);
}

#[test]
fn the_own_grid_of_a_page_turns_too() {
    let Fixture {
        page,
        deck,
        profile,
        mic,
        ..
    } = fixture();
    let own = Grid::new(2, 9).unwrap();
    let deck = deck.set_page_grid(profile, page, Some(own)).unwrap();
    let deck = deck
        .place(profile, page, mic, Area::new(1, 8, 1, 1))
        .unwrap();
    let turned = deck.turn(profile, Orientation::Landscape).unwrap();
    turned.validate().unwrap();
    let grid = turned.profiles[0].pages[0].grid;
    assert_eq!(grid, Some(Grid::new(9, 2).unwrap()));
    assert_eq!(turned.turn(profile, Orientation::Portrait).unwrap(), deck);
}

#[test]
fn free_spots_skip_what_is_taken() {
    let Fixture { deck, .. } = fixture();
    let (page, grid) = (&deck.profiles[0].pages[0], deck.profiles[0].grid);
    let spot = |width, height| page.free_spot(grid, Size { width, height });
    assert_eq!(spot(1, 1), Some(Area::new(1, 0, 1, 1)));
    assert_eq!(spot(4, 1), Some(Area::new(0, 2, 4, 1)));
    assert_eq!(spot(4, 5), None);
}

#[test]
fn the_last_page_and_profile_stay() {
    let Fixture {
        page,
        deck,
        profile,
        ..
    } = fixture();
    assert_eq!(deck.delete_page(profile, page), Err(DeckError::LastPage));
    assert_eq!(
        deck.delete_page(profile, PageId(99)),
        Err(DeckError::NoPage)
    );
    assert_eq!(deck.delete_profile(profile), Err(DeckError::LastProfile));
}

#[test]
fn pages_keep_their_id_when_reordered() {
    let Fixture {
        deck,
        profile,
        page,
        ..
    } = fixture();
    let (deck, second) = deck.add_page(profile, "Two").unwrap();
    let order =
        |deck: &Deck| -> Vec<_> { deck.profiles[0].pages.iter().map(|page| page.id).collect() };
    let moved = deck.move_page(profile, second, 0).unwrap();
    assert_eq!(order(&moved), [second, page]);
    let back = moved.move_page(profile, second, 99).unwrap();
    assert_eq!(order(&back), [page, second]);
    let renamed = moved.rename_page(profile, second, "Media").unwrap();
    assert_eq!(renamed.profiles[0].page(second).unwrap().name, "Media");
    assert_eq!(
        deck.move_page(profile, PageId(99), 0),
        Err(DeckError::NoPage)
    );
}

#[test]
fn pages_and_text_are_limited() {
    let Fixture { deck, profile, .. } = fixture();
    let full = (1..MAX_PAGES).fold(deck.clone(), |deck, _| {
        deck.add_page(profile, "").unwrap().0
    });
    assert_eq!(full.add_page(profile, ""), Err(DeckError::TooManyPages));
    assert_eq!(full.validate(), Ok(()));

    let label = |text: String| {
        let style = Style {
            label: Some(text),
            ..Style::default()
        };
        deck.add_component(Kind::Stopwatch, style).map(|_| ())
    };
    assert_eq!(label("ü".repeat(MAX_TEXT)), Ok(()));
    assert_eq!(label("ü".repeat(MAX_TEXT + 1)), Err(DeckError::BadText));
    assert_eq!(label("two\nlines".into()), Err(DeckError::BadText));
    assert_eq!(deck.rename_profile(profile, "a\0"), Err(DeckError::BadText));
}

#[test]
fn a_fine_grid_shows_no_more_components_than_a_page_can() {
    let grid = Grid::new(Grid::MAX_SIDE, Grid::MAX_SIDE).unwrap();
    let (mut deck, profile) = Deck::new("Tablet", grid, Orientation::Landscape).unwrap();
    let page = deck.profiles[0].pages[0].id;
    let one = Size {
        width: 1,
        height: 1,
    };
    for _ in 0..MAX_SHOWN {
        let (added, id) = deck
            .add_component(Kind::Stopwatch, Style::default())
            .unwrap();
        let spot = added.profiles[0].pages[0].free_spot(grid, one).unwrap();
        deck = added.place(profile, page, id, spot).unwrap();
    }
    assert_eq!(deck.validate(), Ok(()));
    let (deck, id) = deck
        .add_component(Kind::Stopwatch, Style::default())
        .unwrap();
    let shown = &deck.profiles[0].pages[0];
    assert_eq!(shown.free_spot(grid, one), None);
    assert_eq!(shown.spot_around(grid, 63, 63, one), None);
    let free = Area::new(63, 63, 1, 1);
    assert_eq!(
        deck.place(profile, page, id, free),
        Err(DeckError::PageFull)
    );

    let mut crowded = deck.clone();
    crowded.profiles[0].pages[0].placements.push(Placement {
        component: id,
        area: free,
    });
    assert_eq!(crowded.validate(), Err(DeckError::PageFull));
}

#[test]
fn ids_are_not_given_out_again() {
    let Fixture { deck, mic, .. } = fixture();
    let (deck, new) = deck
        .delete_component(mic)
        .unwrap()
        .add_component(Kind::Stopwatch, Style::default())
        .unwrap();
    assert_ne!(new, mic);
    assert_eq!(deck.validate(), Ok(()));

    let mut spent = deck;
    spent.next_id = u32::MAX;
    assert_eq!(
        spent.add_component(Kind::Stopwatch, Style::default()),
        Err(DeckError::BadId)
    );
}

#[test]
fn a_deck_saved_before_temperatures_had_units_and_colors_reads() {
    let deck = fixture().deck;
    let text = ron::to_string(&deck).unwrap();
    assert!(text.contains(",heat:[]") && text.contains("temperature:Celsius,"));
    let old = text
        .replace(",heat:[]", "")
        .replace("temperature:Celsius,", "");
    assert_eq!(ron::from_str::<Deck>(&old).unwrap(), deck);
}

#[test]
fn a_saved_deck_reads_back_and_a_broken_one_is_noticed() {
    let Fixture {
        deck,
        profile,
        volume,
        mic,
        ..
    } = fixture();
    let text = ron::to_string(&deck).unwrap();
    let read: Deck = ron::from_str(&text).unwrap();
    assert_eq!(read, deck);
    assert_eq!(read.validate(), Ok(()));

    let broken = |change: fn(&mut Deck, ComponentId, ComponentId)| {
        let mut deck = deck.clone();
        change(&mut deck, volume, mic);
        deck.validate()
    };
    assert_eq!(
        broken(|deck, _, _| deck.library.clear()),
        Err(DeckError::NoComponent)
    );
    assert_eq!(broken(|deck, _, _| deck.next_id = 1), Err(DeckError::BadId));
    assert_eq!(
        broken(|deck, _, _| deck.profiles.clear()),
        Err(DeckError::LastProfile)
    );
    assert_eq!(
        broken(|deck, _, _| deck.profiles[0].pages.clear()),
        Err(DeckError::LastPage)
    );
    assert_eq!(
        broken(
            |deck, _, mic| deck.profiles[0].pages[0].placements.push(Placement {
                component: mic,
                area: Area::new(0, 0, 1, 1),
            })
        ),
        Err(GridError::Occupied.into())
    );
    assert!(deck.profile(profile).is_some());
}

#[test]
fn what_is_in_the_way_changes_places() {
    let Fixture {
        page,
        deck,
        profile,
        volume,
        mic,
    } = fixture();
    let (deck, clock) = deck
        .add_component(Kind::Stopwatch, Style::default())
        .unwrap();
    let deck = deck
        .place(profile, page, mic, Area::new(2, 3, 1, 1))
        .and_then(|deck| deck.place(profile, page, clock, Area::new(2, 4, 1, 1)))
        .unwrap();
    let swapped = deck
        .arrange(profile, page, volume, Area::new(2, 3, 1, 2))
        .unwrap();
    swapped.validate().unwrap();
    assert_eq!(
        areas(&swapped, 0),
        [
            Area::new(2, 3, 1, 2),
            Area::new(0, 0, 1, 1),
            Area::new(0, 1, 1, 1)
        ]
    );
    let refused = Err(GridError::Occupied.into());
    let small_onto_large = deck.arrange(profile, page, mic, Area::new(0, 0, 1, 1));
    assert_eq!(small_onto_large, refused);
    let grown = deck.arrange(profile, page, volume, Area::new(0, 0, 3, 4));
    assert_eq!(grown, refused, "only a move changes places");
}

#[test]
fn a_new_component_shrinks_to_the_room_around_a_cell() {
    let Fixture { deck, .. } = fixture();
    let profile = &deck.profiles[0];
    let spot = |column, row, width, height| {
        profile.pages[0].spot_around(profile.grid, column, row, Size { width, height })
    };
    assert_eq!(spot(2, 2, 2, 1), Some(Area::new(2, 2, 2, 1)));
    assert_eq!(spot(3, 2, 2, 1), Some(Area::new(2, 2, 2, 1)));
    assert_eq!(spot(1, 0, 4, 1), Some(Area::new(1, 0, 3, 1)));
    assert_eq!(spot(0, 1, 1, 1), None);
}

#[test]
fn turning_a_profile_loses_nothing_and_can_be_turned_back() {
    let Fixture {
        page,
        deck,
        profile,
        mic,
        ..
    } = fixture();
    let deck = deck
        .place(profile, page, mic, Area::new(1, 5, 3, 1))
        .unwrap();
    let turned = deck.turn(profile, Orientation::Landscape).unwrap();
    turned.validate().unwrap();
    assert_eq!(turned.profiles[0].grid, Grid::new(6, 4).unwrap());
    assert_eq!(
        areas(&turned, 0),
        [Area::new(0, 0, 2, 1), Area::new(5, 1, 1, 3)]
    );
    assert_eq!(turned.turn(profile, Orientation::Portrait).unwrap(), deck);
}

#[test]
fn a_page_without_a_name_is_called_by_its_number() {
    let Fixture {
        deck,
        profile,
        page,
        ..
    } = fixture();
    let (deck, second) = deck.add_page(profile, "").unwrap();
    let deck = deck.rename_page(profile, page, "Home").unwrap();
    let name = |id| deck.profiles[0].page_name(id);
    assert_eq!(name(page).as_deref(), Some("Home"));
    assert_eq!(name(second).as_deref(), Some("Page 2"));
    assert_eq!(name(PageId(999)), None);
}

#[test]
fn components_saved_before_they_had_options_still_load() {
    let read = |text: &str| ron::from_str::<Kind>(text).unwrap();
    assert_eq!(read("Stopwatch"), Kind::Stopwatch);
    assert_eq!(read("Countdown(seconds: 300)"), Kind::countdown(300));
    let command = Kind::Command {
        script: "true".into(),
        confirm: true,
        shell: Shell::Plain,
        status: None,
    };
    assert_eq!(read(r#"Command(script: "true", confirm: true)"#), command);
}

#[test]
fn shortcuts_and_texts_come_back_within_limits() {
    let shortcut: Kind = ron::from_str("Shortcut((modifiers: [Shift, Ctrl]))").unwrap();
    let Kind::Shortcut(keys) = &shortcut else {
        panic!("{shortcut:?}");
    };
    assert_eq!(keys.to_string(), "Ctrl + Shift");
    let text = |length: usize| Kind::Text {
        text: "ä".repeat(length),
        enter: false,
    };
    assert_eq!(ron::from_str::<Kind>(r#"Text(text: "ä")"#), Ok(text(1)));
    let named = |name: &str| {
        let (code, name) = (20, name.to_owned());
        Kind::Shortcut(Shortcut {
            key: Some(Key { code, name }),
            ..Shortcut::default()
        })
    };
    let Fixture { deck, .. } = fixture();
    let add = |kind| {
        let added = deck.add_component(kind, Style::default());
        added.map(|(deck, _)| deck.validate())
    };
    assert_eq!(add(shortcut), Ok(Ok(())));
    assert_eq!(add(text(MAX_TYPED)), Ok(Ok(())));
    assert_eq!(add(text(MAX_TYPED + 1)), Err(DeckError::LongText));
    assert_eq!(add(named("T")), Ok(Ok(())));
    assert_eq!(add(named("two\nlines")), Err(DeckError::BadText));
}

#[test]
fn steps_stay_within_limits() {
    let Fixture { deck, mic, .. } = fixture();
    let add = |steps: Vec<Step>| {
        let kind = Kind::Sequence {
            steps: steps.clone(),
        };
        let tapped = deck.add_component(kind, Style::default()).map(|_| ());
        let component = deck.component(mic).unwrap().clone();
        let held = Component {
            hold: steps,
            ..component
        };
        assert_eq!(tapped, deck.update_component(held).map(|_| ()));
        tapped
    };
    let text = |length| Step::Text {
        text: "ä".repeat(length),
        enter: false,
    };
    let wait = |tenths| Step::Wait { tenths };
    assert_eq!(add(vec![Step::Mute; MAX_STEPS]), Ok(()));
    let more = vec![Step::Mute; MAX_STEPS + 1];
    assert_eq!(add(more), Err(DeckError::TooManySteps));
    assert_eq!(add(vec![wait(MAX_WAIT), text(MAX_TYPED)]), Ok(()));
    assert_eq!(add(vec![wait(MAX_WAIT + 1)]), Err(DeckError::LongWait));
    let long = vec![Step::Mute, text(MAX_TYPED + 1)];
    assert_eq!(add(long), Err(DeckError::LongText));
}

#[test]
fn steps_of_an_added_profile_go_to_its_own_pages() {
    let Fixture {
        deck,
        profile,
        page,
        mic,
        ..
    } = fixture();
    let to = |page| Step::Page { page };
    let gone = PageId(999);
    let sequence = Kind::Sequence {
        steps: vec![Step::Mute, to(Some(page)), to(Some(gone))],
    };
    let changed = Component {
        kind: sequence,
        hold: vec![to(Some(page))],
        ..deck.component(mic).unwrap().clone()
    };
    let deck = deck.update_component(changed).unwrap();
    let deck = deck
        .place(profile, page, mic, Area::new(2, 2, 1, 1))
        .unwrap();
    let (both, added) = deck.with_profiles_of(&deck.only(profile).unwrap()).unwrap();
    let first = &both.profile(added).unwrap().pages[0];
    assert_ne!(first.id, page);
    let copy = both.component(first.placements[1].component).unwrap();
    let here = to(Some(first.id));
    assert_eq!(copy.kind.steps(), [Step::Mute, here.clone(), to(None)]);
    assert_eq!(copy.hold, [here]);
}

fn page_button(page: PageId) -> Kind {
    Kind::Page { page: Some(page) }
}

#[test]
fn a_profile_alone_keeps_only_what_it_shows() {
    let Fixture {
        deck,
        profile,
        volume,
        ..
    } = fixture();
    let grid = Grid::new(2, 2).unwrap();
    let (deck, other) = deck
        .add_profile("Tablet", grid, Orientation::Landscape)
        .unwrap();
    let alone = deck.only(profile).unwrap();
    alone.validate().unwrap();
    assert_eq!(alone.profiles, [deck.profile(profile).unwrap().clone()]);
    let ids: Vec<_> = alone.library.iter().map(|component| component.id).collect();
    assert_eq!(ids, [volume], "the microphone is on no page");
    assert!(deck.only(other).unwrap().library.is_empty());
    assert_eq!(deck.only(ProfileId(999)), Err(DeckError::NoProfile));
}

#[test]
fn a_profile_added_from_another_deck_gets_ids_of_its_own() {
    let Fixture {
        deck,
        profile,
        page,
        ..
    } = fixture();
    let (deck, second) = deck.add_page(profile, "Second").unwrap();
    let (deck, button) = deck
        .add_component(page_button(second), Style::default())
        .unwrap();
    let area = Area::new(2, 2, 1, 1);
    let deck = deck.place(profile, page, button, area).unwrap();

    let file = deck.only(profile).unwrap();
    let (both, added) = deck.with_profiles_of(&file).unwrap();
    both.validate().unwrap();
    assert_eq!(both.profiles.len(), 2);
    assert_eq!(both.profile(profile), deck.profile(profile));
    let (old, new) = (deck.profile(profile).unwrap(), both.profile(added).unwrap());
    assert_ne!(added, profile);
    assert_eq!((&*new.name, new.grid), ("Phone (1)", old.grid));
    assert_eq!(new.pages[1].name, "Second");
    let copy = new.pages[0].placements[1];
    assert_eq!(copy.area, area);
    assert_eq!(
        both.component(copy.component).unwrap().kind,
        page_button(new.pages[1].id),
        "it goes to the page that came with it"
    );
}

#[test]
fn a_button_to_a_page_that_did_not_come_along_goes_nowhere() {
    let Fixture {
        deck,
        profile,
        page,
        ..
    } = fixture();
    let grid = Grid::new(2, 2).unwrap();
    let (deck, other) = deck
        .add_profile("Tablet", grid, Orientation::Portrait)
        .unwrap();
    let elsewhere = deck.profile(other).unwrap().pages[0].id;
    let (deck, button) = deck
        .add_component(page_button(elsewhere), Style::default())
        .unwrap();
    let deck = deck
        .place(profile, page, button, Area::new(2, 2, 1, 1))
        .unwrap();
    let (both, added) = deck.with_profiles_of(&deck.only(profile).unwrap()).unwrap();
    let copy = both.profile(added).unwrap().pages[0].placements[1].component;
    assert_eq!(
        both.component(copy).unwrap().kind,
        Kind::Page { page: None }
    );
}

#[test]
fn an_added_profile_gets_a_number_if_its_name_is_taken() {
    let Fixture { deck, profile, .. } = fixture();
    let add = |deck: &Deck, name: &str| {
        let file = deck.only(profile).unwrap();
        let file = file.rename_profile(profile, name).unwrap();
        let (deck, added) = deck.with_profiles_of(&file).unwrap();
        deck.validate().unwrap();
        let name = deck.profile(added).unwrap().name.clone();
        (deck, name)
    };
    let (deck, first) = add(&deck, "Phone");
    assert_eq!(first, "Phone (1)");
    let (deck, second) = add(&deck, "Phone");
    assert_eq!(second, "Phone (2)");
    let (deck, third) = add(&deck, "Phone (1)");
    assert_eq!(third, "Phone (3)", "numbers do not pile up");
    assert_eq!(add(&deck, "Tablet (1)").1, "Tablet (1)");
    assert_eq!(add(&deck, "").1, "");

    let long = "é".repeat(MAX_TEXT);
    let (deck, _) = add(&deck, &long);
    let (_, cut) = add(&deck, &long);
    assert_eq!(cut.chars().count(), MAX_TEXT);
    assert!(cut.ends_with("é (1)"));
}

#[test]
fn a_page_follows_apps_that_no_other_page_follows() {
    let Fixture {
        deck,
        profile,
        page,
        ..
    } = fixture();
    let (deck, media) = deck.add_page(profile, "Media").unwrap();
    let apps =
        |names: &[&str]| -> Vec<String> { names.iter().map(|&name| name.to_owned()).collect() };
    let follow = |deck: &Deck, page, names| deck.set_page_apps(profile, page, &apps(names));
    let deck = follow(&deck, page, &["firefox", "gimp"]).unwrap();
    let deck = follow(&deck, media, &["firefox"]).unwrap();
    let pages = |deck: &Deck, app| deck.profile(profile).unwrap().page_for(app);
    assert_eq!(pages(&deck, "firefox"), Some(media));
    assert_eq!(pages(&deck, "gimp"), Some(page));
    assert_eq!(pages(&deck, "vlc"), None);

    assert_eq!(follow(&deck, media, &["a", "a"]), Err(DeckError::BadApps));
    assert_eq!(follow(&deck, media, &[""]), Err(DeckError::BadApps));
    let many: Vec<String> = (0..=MAX_APPS).map(|n| n.to_string()).collect();
    let too_many = deck.set_page_apps(profile, media, &many);
    assert_eq!(too_many, Err(DeckError::BadApps));

    let (both, added) = deck.with_profiles_of(&deck.only(profile).unwrap()).unwrap();
    let copy = both.profile(added).unwrap();
    assert_eq!(copy.page_for("firefox"), Some(copy.pages[1].id));
    let mut broken = deck.clone();
    broken.profiles[0].pages[0].apps = apps(&["a", "a"]);
    assert_eq!(broken.validate(), Err(DeckError::BadApps));
}
