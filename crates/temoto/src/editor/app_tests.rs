use temoto_deck::Rgb;

use super::*;
use crate::starter;

fn app() -> App {
    let (mut app, _) = App::new(false, None);
    let draft = Draft::new(starter::deck().unwrap()).unwrap();
    app.saved = Some(draft.deck().clone());
    app.draft = Some(draft);
    app
}

fn draft(app: &App) -> &Draft {
    app.draft.as_ref().unwrap()
}

/// Selects the component at a position of the page.
fn select(app: &mut App, index: usize) -> ComponentId {
    let id = draft(app).page().placements[index].component;
    let _ = app.update(Message::Select(Some(id)));
    id
}

fn background(app: &App) -> Option<Rgb> {
    draft(app).selected().unwrap().style.background
}

#[test]
fn closing_without_the_service_warns_before_changes_are_lost() {
    let mut app = app();
    app.link = Link::Gone("it stopped".to_owned());
    let window = window::Id::unique();
    let _ = app.update(Message::CloseRequested(window));
    assert!(!app.may_discard, "there is nothing to lose");
    select(&mut app, 0);
    let _ = app.update(Message::Nudge((0, 1), true));
    let id = select(&mut app, 0);
    let _ = app.update(Message::Edit(Box::new(Edit::TakeOff(id))));
    let _ = app.update(Message::CloseRequested(window));
    assert!(app.may_discard);
    assert!(app.toast.as_ref().unwrap().text.contains("Close again"));
    let deck = Box::new(draft(&app).deck().clone());
    let _ = app.update(Message::Saved(deck, Ok(())));
    assert_eq!((app.may_discard, &app.toast), (false, &None));
    let _ = app.update(Message::Edit(Box::new(Edit::AddPage)));
    let _ = app.update(Message::CloseRequested(window));
    assert!(app.may_discard);
    let _ = app.update(Message::Edit(Box::new(Edit::AddPage)));
    assert!(!app.may_discard, "a new change needs a new warning");
}

#[test]
fn starting_the_service_keeps_the_way_to_try_again() {
    let mut app = app();
    app.link = Link::Gone("it stopped".to_owned());
    let _ = app.update(Message::StartService);
    let _ = app.update(Message::Done(Err("no such program".to_owned())));
    assert!(matches!(app.link, Link::Gone(_)));
    assert!(app.toast.is_some());
}

#[test]
fn going_back_to_the_usual_color_is_undone_by_itself() {
    let mut app = app();
    let id = select(&mut app, 0);
    let field = Field::Background(id);
    let _ = app.update(Message::PickColor(field, Hsv::new(200.0, 0.5, 0.5)));
    let _ = app.update(Message::PickColor(field, Hsv::new(215.0, 0.6, 0.8)));
    let blue = background(&app);
    assert!(blue.is_some());
    let _ = app.update(Message::ClearColor(field));
    assert_eq!(background(&app), None);
    let _ = app.update(Message::Undo);
    assert_eq!(background(&app), blue);
    let _ = app.update(Message::Undo);
    assert_eq!(background(&app), None, "picking is one step");
}

#[test]
fn a_quick_choice_replaces_what_was_typed() {
    let mut app = app();
    let id = select(&mut app, 4);
    let field = Field::Seconds(id);
    let _ = app.update(Message::Typed(field, "7".to_owned()));
    assert!(app.typed.is_some());
    let component = temoto_deck::Component {
        kind: Kind::Countdown { seconds: 1500 },
        ..draft(&app).selected().unwrap().clone()
    };
    let _ = app.update(Message::Edit(Box::new(Edit::Change(component, None))));
    assert_eq!(app.typed, None);
}

#[test]
fn dropping_what_the_page_shows_already_selects_it() {
    let mut app = app();
    let id = draft(&app).page().placements[1].component;
    let deck = draft(&app).deck().clone();
    let what = Carried::Yours(id);
    let picked_up = source::Touch::PickedUp(Point::ORIGIN);
    let _ = app.update(Message::Carry(what.clone(), picked_up));
    let _ = app.update(Message::Board(board::Touch::CarriedOver(Some((0, 0)))));
    let _ = app.update(Message::Carry(what, source::Touch::Dropped));
    assert_eq!(draft(&app).selected().unwrap().id, id);
    assert_eq!(*draft(&app).deck(), deck);
    assert_eq!(app.toast, None);
}

#[test]
fn keys_wait_while_something_is_dragged() {
    let mut app = app();
    let id = select(&mut app, 4);
    let area = Area::new(0, 0, 2, 2);
    let _ = app.update(Message::Board(board::Touch::Dragged(id, area)));
    let delete = Key::Named(Named::Delete);
    let _ = app.update(Message::Key(delete.clone(), Modifiers::empty()));
    assert!(app.shows(id));
    let _ = app.update(Message::Board(board::Touch::Canceled));
    let _ = app.update(Message::Key(delete, Modifiers::empty()));
    assert!(!app.shows(id));
}
