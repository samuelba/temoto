use temoto_deck::{
    Area, Grid, Heat, Modifier, Orientation, Rgb, Shell, Shortcut, StatusCommand, StatusShown,
    Step, Style, TemperatureUnit,
};

use iced::widget::text_editor::{Action, Motion};

use super::*;
use crate::editor::steps::{Press, StepAt};
use crate::editor::tile::Pose;
use crate::editor::view::pickers::COLUMNS;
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
    let _ = app.update(Message::Edit(Box::new(Edit::TakeOff(vec![id]))));
    let _ = app.update(Message::CloseRequested(window));
    assert!(app.may_discard);
    assert!(app.toast.as_ref().unwrap().text.contains("Try again"));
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
fn reopening_after_an_update_also_saves_first() {
    let mut app = app();
    app.link = Link::Gone("it stopped".to_owned());
    let reopen = || Message::Update(updates::Message::Reopen);
    let _ = app.update(Message::Edit(Box::new(Edit::AddPage)));
    let _ = app.update(reopen());
    assert!(app.may_discard);
    assert!(app.toast.as_ref().unwrap().text.contains("not saved"));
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
fn a_switch_is_shown_on_while_its_color_for_that_is_set() {
    let mut app = app();
    let id = select(&mut app, 0);
    let blue = Hsv::new(215.0, 0.6, 0.8);
    let _ = app.update(Message::PickColor(Field::Background(id), blue));
    assert_eq!(app.posed(), None);
    let _ = app.update(Message::PickColor(Field::OnBackground(id), blue));
    assert_eq!(app.posed(), Some((id, Pose::On)));
    let _ = app.update(Message::Typed(Field::OnForeground(id), "010203".to_owned()));
    assert_eq!(app.posed(), Some((id, Pose::On)));
    let style = &draft(&app).selected().unwrap().style;
    assert_eq!(style.on_background, style.background);
    assert_eq!(style.on_foreground, Some(Rgb([1, 2, 3])));
    let _ = app.update(Message::ClearColor(Field::OnBackground(id)));
    let style = &draft(&app).selected().unwrap().style;
    assert_eq!(style.on_background, None);
    assert!(style.background.is_some() && style.on_foreground.is_some());
}

#[test]
fn a_color_in_use_is_taken_over_exactly() {
    let mut app = app();
    let violet = Rgb([0x7a, 0x4f, 0xd1]);
    let first = Field::Background(select(&mut app, 0));
    let _ = app.update(Message::Typed(first, violet.to_string()));
    let second = Field::Background(select(&mut app, 1));
    let used = draft(&app).used_colors(second);
    assert_eq!(used, [violet]);
    let _ = app.update(Message::Typed(second, used[0].to_string()));
    assert_eq!(background(&app), Some(violet));
    assert!(app.color.is_some(), "the picker follows and stays open");
}

#[test]
fn a_quick_choice_replaces_what_was_typed() {
    let mut app = app();
    let id = select(&mut app, 4);
    let field = Field::Seconds(id);
    let _ = app.update(Message::Typed(field, "7".to_owned()));
    assert!(app.typed.is_some());
    let component = temoto_deck::Component {
        kind: Kind::countdown(1500),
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
    let _ = app.update(Message::Board(board::Touch::Dragged(board::Dragged::One(
        id, area,
    ))));
    let delete = Key::Named(Named::Delete);
    let _ = app.update(Message::Key(delete.clone(), Modifiers::empty()));
    assert!(app.shows(id));
    let _ = app.update(Message::Board(board::Touch::Canceled));
    let _ = app.update(Message::Key(delete, Modifiers::empty()));
    assert!(!app.shows(id));
}

fn press(app: &mut App, key: Named) {
    let _ = app.update(Message::Key(Key::Named(key), Modifiers::empty()));
}

fn at(app: &App) -> usize {
    match &app.dialog {
        Some(Dialog::Apps(_, chooser) | Dialog::Icons(_, chooser)) => chooser.at,
        _ => panic!("no list is open"),
    }
}

fn with_apps(app: &mut App, names: &[&str]) {
    let apps = names.iter().map(|name| temoto_system::apps::App {
        id: format!("org.{name}"),
        name: (*name).to_owned(),
        icon: None,
    });
    let _ = app.update(Message::AppsFound(apps.collect()));
}

#[test]
fn an_app_is_chosen_with_the_keys() {
    let mut app = app();
    with_apps(&mut app, &["Files", "Firefox", "Maps"]);
    let id = select(&mut app, 4);
    let _ = app.update(Message::ChooseApp(id.into()));
    press(&mut app, Named::ArrowUp);
    assert_eq!(at(&app), 0);
    for _ in 0..5 {
        press(&mut app, Named::ArrowDown);
    }
    assert_eq!(at(&app), 2);
    let _ = app.update(Message::SearchDialog("fi".to_owned()));
    assert_eq!(at(&app), 0);
    press(&mut app, Named::ArrowDown);
    press(&mut app, Named::Enter);
    assert!(app.dialog.is_none());
    let app_id = "org.Firefox".to_owned();
    assert_eq!(
        draft(&app).selected().unwrap().kind,
        Kind::App { id: app_id }
    );
}

#[test]
fn a_page_follows_the_apps_that_were_chosen() {
    let mut app = app();
    with_apps(&mut app, &["Files", "Firefox"]);
    for steps in [0, 1, 1] {
        let _ = app.update(Message::ChooseApp(AppFor::Page));
        for _ in 0..steps {
            press(&mut app, Named::ArrowDown);
        }
        press(&mut app, Named::Enter);
        assert!(app.dialog.is_none());
    }
    let followed = |app: &App| -> Vec<String> {
        let apps = draft(app).page().apps.iter();
        apps.map(|app| app.id.clone()).collect()
    };
    assert_eq!(followed(&app), ["org.Files", "org.Firefox"]);
    let _ = app.update(Message::Undo);
    assert_eq!(followed(&app), ["org.Files"]);
}

#[test]
fn enter_chooses_nothing_from_an_empty_list() {
    let mut app = app();
    with_apps(&mut app, &["Files"]);
    let id = select(&mut app, 4);
    let before = draft(&app).deck().clone();
    let _ = app.update(Message::ChooseApp(id.into()));
    let _ = app.update(Message::SearchDialog("nothing".to_owned()));
    press(&mut app, Named::ArrowDown);
    press(&mut app, Named::Enter);
    assert!(app.dialog.is_some());
    assert_eq!(*draft(&app).deck(), before);
    press(&mut app, Named::Escape);
    assert!(app.dialog.is_none());
}

#[test]
fn the_keys_move_through_the_icons_in_both_directions() {
    let mut app = app();
    let id = select(&mut app, 4);
    let _ = app.update(Message::ChooseIcon(id));
    press(&mut app, Named::ArrowDown);
    press(&mut app, Named::ArrowRight);
    assert_eq!(at(&app), COLUMNS + 1);
    press(&mut app, Named::ArrowUp);
    press(&mut app, Named::ArrowUp);
    assert_eq!(at(&app), 1);
    let letter = Key::Character("w".into());
    let _ = app.update(Message::Key(letter, Modifiers::empty()));
    assert_eq!(at(&app), 0);
    press(&mut app, Named::Enter);
    let expected = temoto_system::icons::search("w")[0].name.to_owned();
    let icon = draft(&app).selected().unwrap().style.icon.clone();
    assert_eq!(icon, Some(temoto_deck::IconSource::Library(expected)));
}

#[test]
fn typing_goes_on_after_a_walk_through_the_icons() {
    let mut app = app();
    let id = select(&mut app, 4);
    let _ = app.update(Message::ChooseIcon(id));
    let _ = app.update(Message::SearchDialog("light".into()));
    for key in [
        Named::ArrowDown,
        Named::Space,
        Named::Backspace,
        Named::Backspace,
    ] {
        press(&mut app, key);
    }
    let Some(Dialog::Icons(_, chooser)) = &app.dialog else {
        panic!("the dialog closed");
    };
    assert_eq!((&*chooser.search, chooser.at), ("ligh", 0));
}

#[test]
fn a_new_page_button_goes_to_another_page() {
    let mut app = app();
    let (home, system) = {
        let pages = &draft(&app).profile().pages;
        (pages[0].id, pages[1].id)
    };
    let _ = app.update(Message::OpenPage(system));
    let area = Area::new(2, 0, 1, 1);
    let first = draft(&app).page().placements[0].component;
    let _ = app.update(Message::Edit(Box::new(Edit::TakeOff(vec![first]))));
    let create = Edit::Create(Kind::Page { page: None }, Some(area));
    let _ = app.update(Message::Edit(Box::new(create)));
    let made = draft(&app).selected().unwrap();
    assert_eq!(made.kind, Kind::Page { page: Some(home) });
    assert_eq!(app.title(made), "Go to Home");
}

#[test]
fn typing_minutes_keeps_how_a_countdown_ends() {
    let mut app = app();
    let id = select(&mut app, 4);
    let kind = Kind::Countdown {
        seconds: 60,
        notify: false,
        sound: true,
    };
    let component = temoto_deck::Component {
        kind,
        ..draft(&app).selected().unwrap().clone()
    };
    let _ = app.update(Message::Edit(Box::new(Edit::Change(component, None))));
    let _ = app.update(Message::Typed(Field::Seconds(id), "7".to_owned()));
    let kind = &draft(&app).selected().unwrap().kind;
    let expected = Kind::Countdown {
        seconds: 420,
        notify: false,
        sound: true,
    };
    assert_eq!(*kind, expected);
}

#[test]
fn a_background_of_a_temperature_is_set_in_the_unit_of_the_profile() {
    let mut app = app();
    let system = draft(&app).profile().pages[1].id;
    let _ = app.update(Message::OpenPage(system));
    let id = select(&mut app, 4);
    let heat = |app: &App| draft(app).selected().unwrap().style.heat.clone();
    let warm = Heat::new(70.0, Rgb([1, 2, 3]));
    let component = temoto_deck::Component {
        style: Style {
            heat: vec![warm, Heat::new(85.0, Rgb([4, 5, 6]))],
            ..Style::default()
        },
        ..draft(&app).selected().unwrap().clone()
    };
    let _ = app.update(Message::Edit(Box::new(Edit::Change(component, None))));
    assert_eq!(app.posed(), None);
    let fahrenheit = TemperatureUnit::Fahrenheit;
    let _ = app.update(Message::Edit(Box::new(Edit::SetTemperature(fahrenheit))));
    let (from, color) = (Field::HeatFrom(id, 1), Field::Heat(id, 1));
    let other = Field::Heat(id, 0);
    let _ = app.update(Message::OpenColor(Some((other, Hsv::new(0.0, 0.5, 0.5)))));
    assert_eq!(app.posed(), Some((id, Pose::Heated(0))));
    let _ = app.update(Message::Typed(from, "20".to_owned()));
    let _ = app.update(Message::Typed(from, "200".to_owned()));
    assert_eq!(app.posed(), Some((id, Pose::Heated(1))));
    let hot = heat(&app)[1];
    assert_eq!(fahrenheit.shown(hot.celsius()), 200.0);
    let _ = app.update(Message::Typed(from, "hot".to_owned()));
    assert_eq!(
        heat(&app),
        [warm, hot],
        "what is no temperature changes nothing"
    );
    let _ = app.update(Message::Typed(color, "#0a0b0c".to_owned()));
    let recolored = Heat {
        background: Rgb([10, 11, 12]),
        ..hot
    };
    assert_eq!(heat(&app), [warm, recolored]);
    let _ = app.update(Message::ClearColor(Field::Heat(id, 0)));
    assert_eq!(heat(&app), [recolored]);
    assert_eq!(app.posed(), None);
    let _ = app.update(Message::Undo);
    let _ = app.update(Message::Undo);
    assert_eq!(heat(&app), [warm, hot], "typing is one step");
}

#[test]
fn a_profile_is_added_from_a_file_unless_that_was_canceled() {
    let mut app = app();
    let read = |deck| Message::Transfer(transfer::Message::Read(deck));
    let before = draft(&app).deck().clone();
    let _ = app.update(read(Ok(None)));
    assert_eq!((draft(&app).deck(), &app.toast), (&before, &None));
    let _ = app.update(read(Err("Not imported: it is damaged.".to_owned())));
    assert!(app.toast.as_ref().unwrap().is_error);
    let file = before.only(before.profiles[0].id).unwrap();
    let _ = app.update(read(Ok(Some(Box::new(file)))));
    assert_eq!(draft(&app).deck().profiles.len(), 2);
    assert!(app.toast.as_ref().unwrap().can_undo);
}

#[test]
fn an_export_without_all_icons_is_told() {
    let mut app = app();
    let done = |left_out| {
        let path = "/tmp/Phone.temoto".into();
        Message::Transfer(transfer::Message::Exported(Ok(Some((path, left_out)))))
    };
    let _ = app.update(done(0));
    assert!(!app.toast.as_ref().unwrap().is_error);
    let _ = app.update(done(2));
    let toast = app.toast.as_ref().unwrap();
    assert!(toast.is_error && toast.text.contains("missing: 2"));
}

#[test]
fn a_shortcut_takes_the_keys_while_it_records() {
    let mut app = app();
    let create = Edit::Create(Kind::Shortcut(Shortcut::default()), None);
    let _ = app.update(Message::Edit(Box::new(Edit::AddPage)));
    let _ = app.update(Message::Edit(Box::new(create)));
    let id = draft(&app).selected().unwrap().id;
    let kind = |app: &App| draft(app).deck().component(id).unwrap().kind.clone();
    let shortcut = Shortcut::default().toggled(Modifier::Ctrl);
    let recorded = || Message::Recorded(Recorded::Shortcut(shortcut.clone()));

    let _ = app.update(recorded());
    assert_eq!(kind(&app), Kind::Shortcut(Shortcut::default()), "too late");
    let _ = app.update(Message::Record(Some(id.into())));
    assert!(app.is_recording());
    let _ = app.update(Message::Recorded(Recorded::Canceled));
    assert!(!app.is_recording());
    let _ = app.update(Message::Record(Some(id.into())));
    let _ = app.update(recorded());
    assert_eq!(kind(&app), Kind::Shortcut(shortcut.clone()));
    assert!(!app.is_recording());

    let _ = app.update(Message::Record(Some(id.into())));
    let _ = app.update(Message::Select(None));
    assert!(!app.is_recording(), "another component is selected");
}

#[test]
fn a_shortcut_among_the_steps_takes_the_keys() {
    let mut app = app();
    let shortcut = Shortcut::default().toggled(Modifier::Ctrl);
    let empty = Step::Shortcut(Shortcut::default());
    let steps = vec![Step::Mute, empty.clone(), empty.clone()];
    let _ = app.update(Message::Edit(Box::new(Edit::AddPage)));
    let create = Edit::Create(Kind::Sequence { steps }, None);
    let _ = app.update(Message::Edit(Box::new(create)));
    let id = draft(&app).selected().unwrap().id;
    let record = |index| {
        let press = Press::Tap;
        let step = Some(StepAt { press, index });
        Message::Record(Some(Slot {
            component: id,
            step,
        }))
    };
    let _ = app.update(record(0));
    assert!(!app.is_recording(), "it is no shortcut");
    let _ = app.update(record(2));
    assert!(app.is_recording());
    let recorded = Recorded::Shortcut(shortcut.clone());
    let _ = app.update(Message::Recorded(recorded));
    let kind = &draft(&app).deck().component(id).unwrap().kind;
    let expected = [Step::Mute, empty, Step::Shortcut(shortcut)];
    assert_eq!(kind.steps(), expected);
}

#[test]
fn a_status_command_does_not_count_while_it_is_typed() {
    let mut app = app();
    let status = StatusCommand {
        script: "true".to_owned(),
        shows: StatusShown::OnOff,
        every: 5,
    };
    let command = Kind::Command {
        script: String::new(),
        confirm: false,
        shell: Shell::Plain,
        status: Some(status),
    };
    let _ = app.update(Message::Edit(Box::new(Edit::AddPage)));
    let _ = app.update(Message::Edit(Box::new(Edit::Create(command, None))));
    let id = draft(&app).selected().unwrap().id;
    let before = draft(&app).deck().clone();
    let field = Field::StatusScript(id);
    write(&mut app, field, "; false");
    assert_eq!(*draft(&app).deck(), before, "half a command must never run");
    let _ = app.update(Message::OpenScript(field));
    write(&mut app, field, " || true");
    assert_eq!(*draft(&app).deck(), before);
    press(&mut app, Named::Escape);
    assert!(app.is_script_unused(field), "closing keeps what was typed");
    let _ = app.update(Message::UseScript(field));
    let Kind::Command { status, .. } = &draft(&app).selected().unwrap().kind else {
        panic!("it is a command");
    };
    assert_eq!(status.as_ref().unwrap().script, "true; false || true");
    assert!(!app.is_script_unused(field));
}

fn write(app: &mut App, field: Field, text: &str) {
    for letter in text.chars() {
        act(app, field, Action::Edit(text_editor::Edit::Insert(letter)));
    }
}

fn act(app: &mut App, field: Field, action: Action) {
    let _ = app.update(Message::Write(field, action));
}

fn script_of(app: &App) -> &str {
    match &draft(app).selected().unwrap().kind {
        Kind::Command { script, .. } => script,
        kind => panic!("{kind:?} is no command"),
    }
}

fn add_command(app: &mut App, script: &str) -> Field {
    let kind = Kind::Command {
        script: script.to_owned(),
        confirm: false,
        shell: Shell::Plain,
        status: None,
    };
    let _ = app.update(Message::Edit(Box::new(Edit::AddPage)));
    let _ = app.update(Message::Edit(Box::new(Edit::Create(kind, None))));
    Field::Script(draft(app).selected().unwrap().id)
}

#[test]
fn the_cursor_stays_where_a_command_is_typed() {
    let mut app = app();
    let field = add_command(&mut app, "echo world");
    for _ in 0.."world".len() {
        act(&mut app, field, Action::Move(Motion::Left));
    }
    write(&mut app, field, "hello ");
    assert_eq!(script_of(&app), "echo hello world");
    let _ = app.update(Message::Undo);
    assert_eq!(script_of(&app), "echo world", "typing is one step");
    write(&mut app, field, "!");
    assert_eq!(script_of(&app), "echo world!", "the field follows");
}

#[test]
fn a_command_is_written_in_a_dialog() {
    let mut app = app();
    let field = add_command(&mut app, "cd /tmp");
    let _ = app.update(Message::OpenScript(field));
    let pasted = "\r\nls\r\n".to_owned().into();
    act(
        &mut app,
        field,
        Action::Edit(text_editor::Edit::Paste(pasted)),
    );
    write(&mut app, field, "pwd");
    assert_eq!(script_of(&app), "cd /tmp\nls\npwd");
    command(&mut app, "z");
    assert_eq!(script_of(&app), "cd /tmp");
    command(&mut app, "y");
    let _ = app.update(Message::UseScript(field));
    assert!(app.dialog.is_none());
    write(&mut app, field, "!");
    assert_eq!(script_of(&app), "cd /tmp\nls\npwd!", "both show the same");

    let _ = app.update(Message::OpenScript(field));
    let _ = app.update(Message::Select(None));
    assert!(app.dialog.is_none(), "its command is no longer shown");
}

#[test]
fn a_command_among_the_steps_is_written() {
    let mut app = app();
    let script = |script: &str| Step::Command {
        script: script.to_owned(),
        shell: Shell::Own,
    };
    let steps = vec![script("one"), Step::Mute, script("two")];
    let _ = app.update(Message::Edit(Box::new(Edit::AddPage)));
    let create = Edit::Create(Kind::Sequence { steps }, None);
    let _ = app.update(Message::Edit(Box::new(create)));
    let id = draft(&app).selected().unwrap().id;
    let press = Press::Tap;
    write(&mut app, Field::Step(id, StepAt { press, index: 2 }), "!");
    let steps = draft(&app).selected().unwrap().kind.steps();
    assert_eq!(steps, [script("one"), Step::Mute, script("two!")]);
}

fn command(app: &mut App, letter: &str) {
    let key = Key::Character(letter.into());
    let _ = app.update(Message::Key(key, Modifiers::COMMAND));
}

#[test]
fn ctrl_q_closes_the_window_even_with_a_dialog_open() {
    let mut app = app();
    let work = |app: &mut App, modifiers| {
        let key = Key::Character("q".into());
        app.update(Message::Key(key, modifiers)).units()
    };
    assert_eq!(work(&mut app, Modifiers::empty()), 0);
    assert_eq!(work(&mut app, Modifiers::COMMAND), 1);
    let _ = app.update(Message::NewPage);
    assert!(app.dialog.is_some());
    assert_eq!(work(&mut app, Modifiers::COMMAND), 1);
}

#[test]
fn everything_on_the_page_is_selected_colored_and_taken_off_at_once() {
    let mut app = app();
    let shown = draft(&app).page().placements.len();
    let before = draft(&app).deck().clone();
    command(&mut app, "a");
    assert_eq!(draft(&app).selected_ids().len(), shown);
    assert!(draft(&app).selected().is_none(), "there is not just one");

    let picked = |hue| Message::PickColor(Field::Backgrounds, Hsv::new(hue, 0.5, 0.5));
    let _ = app.update(picked(200.0));
    let _ = app.update(picked(220.0));
    let is_painted = |app: &App| {
        let mut all = draft(app).selection();
        all.all(|component| component.style.background.is_some())
    };
    assert!(is_painted(&app));
    let _ = app.update(Message::Undo);
    assert_eq!(*draft(&app).deck(), before, "picking is one step");
    assert_eq!(draft(&app).selected_ids().len(), shown);

    press(&mut app, Named::Delete);
    assert!(draft(&app).page().placements.is_empty());
    assert_eq!(draft(&app).deck().library, before.library);
    assert!(draft(&app).selected_ids().is_empty());
}

#[test]
fn several_components_move_as_far_as_all_of_them_can() {
    let mut app = app();
    let grid = Grid::new(4, 4).unwrap();
    let (deck, _) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
    app.draft = Draft::new(deck);
    for column in [0, 1] {
        let area = Area::new(column, 0, 1, 1);
        let create = Edit::Create(Kind::Stopwatch, Some(area));
        let _ = app.update(Message::Edit(Box::new(create)));
    }
    command(&mut app, "a");
    let columns = |app: &App| {
        let placements = draft(app).page().placements.iter();
        placements
            .map(|placement| placement.area.column)
            .collect::<Vec<_>>()
    };
    let _ = app.update(Message::Nudge((1, 0), false));
    assert_eq!(columns(&app), [1, 2]);
    let _ = app.update(Message::Nudge((1, 0), true));
    assert_eq!(columns(&app), [1, 2], "several are not resized");
    let _ = app.update(Message::Nudge((5, 0), false));
    assert_eq!(columns(&app), [2, 3]);
    let _ = app.update(Message::Nudge((1, 0), false));
    assert_eq!((columns(&app), &app.toast), (vec![2, 3], &None));

    let dragged = board::Dragged::All((-2, 1));
    let _ = app.update(Message::Board(board::Touch::Dragged(dragged)));
    assert_eq!(app.drag_targets(dragged, true)[0].area.row, 1);
    let _ = app.update(Message::Board(board::Touch::Released));
    assert_eq!(columns(&app), [0, 1]);
    assert_eq!(draft(&app).selected_ids().len(), 2, "they stay selected");
}

#[test]
fn a_click_that_adds_or_leaves_out_changes_no_deck() {
    let mut app = app();
    let first = select(&mut app, 0);
    let second = draft(&app).page().placements[1].component;
    let toggle = |id| Message::Board(board::Touch::Toggled(id));
    let _ = app.update(toggle(second));
    assert_eq!(draft(&app).selected_ids().len(), 2);
    let _ = app.update(toggle(first));
    assert_eq!(draft(&app).selected().unwrap().id, second);
    let _ = app.update(toggle(second));
    assert!(draft(&app).selected_ids().is_empty());
    assert!(!draft(&app).can_undo());
}

#[test]
fn keys_copy_cut_and_paste_what_is_selected() {
    let mut app = app();
    let before = draft(&app).deck().clone();
    command(&mut app, "v");
    command(&mut app, "x");
    command(&mut app, "d");
    assert_eq!(
        *draft(&app).deck(),
        before,
        "there is nothing to do it with"
    );

    let id = select(&mut app, 0);
    let kind = draft(&app).selected().unwrap().kind.clone();
    command(&mut app, "x");
    assert!(draft(&app).deck().component(id).is_none());
    assert!(app.toast.as_ref().unwrap().can_undo);
    command(&mut app, "c");
    command(&mut app, "v");
    let pasted = draft(&app).selected().unwrap();
    assert_eq!(pasted.kind, kind, "an empty selection copies nothing");
    assert_ne!(pasted.id, id);

    select(&mut app, 0);
    command(&mut app, "c");
    let _ = app.update(Message::OpenPage(draft(&app).profile().pages[1].id));
    let count = draft(&app).deck().library.len();
    command(&mut app, "v");
    assert_eq!(draft(&app).deck().library.len(), count + 1);
}

#[test]
fn a_page_starts_from_a_template_chosen_with_the_keys() {
    let mut app = app();
    let count = draft(&app).profile().pages.len();
    let _ = app.update(Message::NewPage);
    let _ = app.update(Message::CloseDialog);
    assert_eq!(draft(&app).profile().pages.len(), count);

    let _ = app.update(Message::NewPage);
    press(&mut app, Named::ArrowDown);
    press(&mut app, Named::Enter);
    assert!(app.dialog.is_none());
    assert_eq!(draft(&app).page().name, Template::Meeting.name());
    assert!(!draft(&app).page().placements.is_empty());
    let _ = app.update(Message::Undo);
    assert_eq!(draft(&app).profile().pages.len(), count, "it is one step");

    let _ = app.update(Message::NewPage);
    press(&mut app, Named::Enter);
    assert!(draft(&app).page().placements.is_empty());
    assert_eq!(draft(&app).page_index(), count);
}

#[test]
fn a_text_to_type_is_written_in_several_lines() {
    let mut app = app();
    let kind = Kind::Text {
        text: "Regards".to_owned(),
        enter: true,
    };
    let _ = app.update(Message::Edit(Box::new(Edit::AddPage)));
    let _ = app.update(Message::Edit(Box::new(Edit::Create(kind, None))));
    let field = Field::Text(draft(&app).selected().unwrap().id);
    let _ = app.update(Message::OpenScript(field));
    act(&mut app, field, Action::Edit(text_editor::Edit::Enter));
    write(&mut app, field, "Sam");
    let typed = |text: &str| Kind::Text {
        text: text.to_owned(),
        enter: true,
    };
    let kind = |app: &App| draft(app).selected().unwrap().kind.clone();
    assert_eq!(kind(&app), typed("Regards\nSam"));
    command(&mut app, "z");
    assert_eq!(kind(&app), typed("Regards"));
}

#[test]
fn a_text_that_gets_too_long_keeps_its_end_and_the_cursor() {
    let mut app = app();
    let text = "a".repeat(temoto_deck::MAX_TYPED - 2) + "z";
    let steps = vec![Step::Text { text, enter: false }];
    let _ = app.update(Message::Edit(Box::new(Edit::AddPage)));
    let create = Edit::Create(Kind::Sequence { steps }, None);
    let _ = app.update(Message::Edit(Box::new(create)));
    let id = draft(&app).selected().unwrap().id;
    let press = Press::Tap;
    let field = Field::Step(id, StepAt { press, index: 0 });
    act(&mut app, field, Action::Move(Motion::DocumentStart));
    write(&mut app, field, "b");
    assert_eq!(app.toast, None);
    write(&mut app, field, "c");
    assert!(app.toast.as_ref().unwrap().is_error);
    act(&mut app, field, Action::Edit(text_editor::Edit::Delete));
    write(&mut app, field, "d");
    let steps = draft(&app).selected().unwrap().kind.steps();
    let text = "bd".to_owned() + &"a".repeat(temoto_deck::MAX_TYPED - 3) + "z";
    assert_eq!(steps, [Step::Text { text, enter: false }]);
}
