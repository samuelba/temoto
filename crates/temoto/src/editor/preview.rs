//! Draws the window without a desktop. With `TEMOTO_PREVIEW` set to a folder, the pictures are
//! kept there to look at.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use iced::Point;
use iced_test::simulator::Simulator;
use temoto_deck::{Area, Kind, Orientation, Style, Theme};
use temoto_ui::hsv::Hsv;
use temoto_ui::{Palette, Scheme};

use super::app::{App, Carried, Dialog, Link, Message, Tab};
use super::board;
use super::devices::Devices;
use super::draft::{Draft, Edit, Field};
use super::source;
use crate::service::request::{Comparing, PhoneStatus, Status, Way};
use crate::starter;

/// The headless renderer is not safe to use from several tests at once.
static RENDERER: Mutex<()> = Mutex::new(());

fn app() -> App {
    let (mut app, _) = App::new(false, None);
    let draft = Draft::new(starter::deck().unwrap()).unwrap();
    app.saved = Some(draft.deck().clone());
    app.status = Status {
        phones: vec![PhoneStatus {
            fingerprint: "ab".repeat(32),
            name: "Nokia 5.3".to_owned(),
            profile: draft.profile().id,
            width: 393,
            height: 873,
            connected: Some(Way::Usb),
        }],
        ..Status::default()
    };
    app.draft = Some(draft);
    app
}

fn render(app: &App, name: &str) {
    let _one = RENDERER.lock().unwrap_or_else(PoisonError::into_inner);
    let size = iced::Size::new(1280.0, 840.0);
    let mut simulator = Simulator::with_size(iced::Settings::default(), size, app.view());
    let snapshot = simulator.snapshot(&app.theme).unwrap();
    let Ok(folder) = std::env::var("TEMOTO_PREVIEW") else {
        return;
    };
    // The file is named after the renderer too, and an existing one is only compared.
    for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().into_owned();
        if file.starts_with(&format!("{name}-")) {
            std::fs::remove_file(entry.path()).unwrap();
        }
    }
    assert!(
        snapshot
            .matches_image(Path::new(&folder).join(name))
            .unwrap()
    );
}

fn select(app: &mut App, index: usize) {
    let id = app.draft.as_ref().unwrap().page().placements[index].component;
    let _ = app.update(Message::Select(Some(id)));
}

#[test]
fn the_window_draws_in_both_schemes() {
    let mut app = app();
    render(&app, "page-dark");
    let _ = app.update(Message::Scheme(Scheme::Light));
    assert_eq!(app.palette, Palette::LIGHT);
    select(&mut app, 4);
    render(&app, "countdown-light");
}

#[test]
fn a_new_phone_is_asked_about() {
    let mut app = app();
    let comparing = Comparing {
        name: "Pixel".to_owned(),
        digits: "123456".to_owned(),
    };
    let status = Status {
        comparing: Some(comparing),
        ..app.status.clone()
    };
    let _ = app.with_status(status);
    render(&app, "compare");
}

fn edit(app: &mut App, edit: Edit) {
    let _ = app.update(Message::Edit(Box::new(edit)));
}

#[test]
fn gauges_and_a_wide_light_profile_draw() {
    let mut app = app();
    let system = app.draft.as_ref().unwrap().profile().pages[1].id;
    let _ = app.update(Message::OpenPage(system));
    let _ = app.update(Message::OpenTab(Tab::Yours));
    select(&mut app, 0);
    render(&app, "system");
    let theme = Theme {
        light: true,
        ..Theme::default()
    };
    edit(&mut app, Edit::SetTheme(theme, None));
    edit(&mut app, Edit::Turn(Orientation::Landscape));
    let _ = app.update(Message::Select(None));
    render(&app, "sideways");
}

#[test]
fn dragging_shows_where_things_go() {
    let mut app = app();
    let id = app.draft.as_ref().unwrap().page().placements[4].component;
    select(&mut app, 4);
    let blocked = board::Touch::Dragged(id, Area::new(0, 2, 2, 2));
    let _ = app.update(Message::Board(blocked));
    render(&app, "blocked");
    let _ = app.update(Message::Board(board::Touch::Canceled));
    edit(&mut app, Edit::TakeOff(id));
    let new = Carried::New(Kind::Microphone);
    let at = Point::new(620.0, 640.0);
    let _ = app.update(Message::Carry(new.clone(), source::Touch::PickedUp(at)));
    let _ = app.update(Message::Board(board::Touch::CarriedOver(Some((1, 5)))));
    render(&app, "carried");
    let _ = app.update(Message::Carry(new, source::Touch::Dropped));
    let draft = app.draft.as_ref().unwrap();
    assert_eq!(
        draft.page().placements.last().unwrap().area,
        Area::new(1, 5, 1, 1)
    );
}

#[test]
fn colors_and_dialogs_draw() {
    let mut app = app();
    select(&mut app, 3);
    let id = app.draft.as_ref().unwrap().selected().unwrap().id;
    let blue = Hsv::new(215.0, 0.6, 0.8);
    let _ = app.update(Message::PickColor(Field::Background(id), blue));
    let style = &app.draft.as_ref().unwrap().selected().unwrap().style;
    assert_ne!(*style, Style::default());
    render(&app, "color");
    let _ = app.update(Message::ChooseIcon(id));
    render(&app, "icons");
    let _ = app.update(Message::CloseDialog);
    let mut devices = Devices::new();
    devices.show_code(
        "temoto:1?a=192.168.1.20:47810&f=0123456789abcdef0123456789abcdef&s=0123456789abcdef",
    );
    app.dialog = Some(Dialog::Devices(devices));
    render(&app, "pairing");
    app.dialog = None;
    app.link = Link::Gone("Temoto's service is not running".to_owned());
    let _ = app.warn("That does not work: another component is already there.".to_owned());
    render(&app, "gone");
}
