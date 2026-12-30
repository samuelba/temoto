//! Draws the window without a desktop. With `TEMOTO_PREVIEW` set to a folder, the pictures are
//! kept there to look at.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use iced::Point;
use iced::keyboard::{Key, Modifiers, key::Named};
use iced_test::simulator::Simulator;
use temoto_deck::{
    Area, ClockFace, Component, FollowedApp, Grid, Heat, Kind, Metric, MetricOptions, MetricView,
    Modifier, Orientation, OutputDevice, Rgb, Shell, Shortcut, SpaceShown, SpeedUnit,
    StatusCommand, StatusShown, Step, Style, TemperatureUnit, Theme, Touchpad,
};
use temoto_link::hub::UsbPhone;
use temoto_system::audio::Output;
use temoto_system::metrics::{Choice, Choices};
use temoto_ui::hsv::Hsv;
use temoto_ui::{Palette, Scheme};

use super::app::{App, Carried, Dialog, Link, Message, Tab};
use super::devices::{self, Devices};
use super::draft::{Draft, Edit, Field};
use super::source;
use super::updates::Step as UpdateStep;
use super::{backups, board};
use crate::service::request::{Comparing, KeyAccess, PhoneStatus, Status, Way};
use crate::starter;
use crate::storage::{Backups, Storage, UsbDevice};
use crate::templates::Template;

mod shots;

/// The headless renderer is not safe to use from several tests at once.
static RENDERER: Mutex<()> = Mutex::new(());

const OFFER: &str =
    "temoto:1?a=192.168.1.20:47810&f=0123456789abcdef0123456789abcdef&s=0123456789abcdef";

fn app() -> App {
    let (mut app, _) = App::new(false, None);
    let draft = Draft::new(starter::deck().unwrap()).unwrap();
    app.saved = Some(draft.deck().clone());
    app.status = Status {
        phones: vec![PhoneStatus {
            fingerprint: "ab".repeat(32),
            name: "Old phone".to_owned(),
            profile: draft.profile().id,
            width: 393,
            height: 873,
            connected: Some(Way::Usb),
            knows: BTreeSet::new(),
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
fn several_selected_components_draw_while_they_are_dragged() {
    let mut app = app();
    for index in [0, 1, 4] {
        let id = app.draft.as_ref().unwrap().page().placements[index].component;
        let _ = app.update(Message::Board(board::Touch::Toggled(id)));
    }
    let picked = Message::PickColor(Field::Backgrounds, Hsv::new(260.0, 0.6, 0.5));
    let _ = app.update(picked);
    render(&app, "several");
    let dragged = board::Dragged::All((0, 1));
    let _ = app.update(Message::Board(board::Touch::Dragged(dragged)));
    render(&app, "several-dragged");
}

#[test]
fn templates_and_their_choice_draw() {
    let mut app = app();
    let _ = app.update(Message::NewPage);
    render(&app, "new-page");
    let _ = app.update(Message::CloseDialog);
    for turned in [false, true] {
        for template in [Template::Meeting, Template::Media, Template::Coding] {
            let _ = app.update(Message::PageChosen(Some(template)));
            let held = if turned { "sideways" } else { "upright" };
            render(&app, &format!("template-{}-{held}", template.icon()));
        }
        if !turned {
            edit(&mut app, Edit::Turn(Orientation::Landscape));
        }
    }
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

fn plugged_in() -> (App, UsbDevice) {
    let mut app = app();
    let phone = UsbDevice {
        serial: "new".to_owned(),
        name: "New phone".to_owned(),
    };
    let mut devices = Devices::new();
    devices.plugged = vec![UsbPhone {
        serial: phone.serial.clone(),
        name: phone.name.clone(),
    }];
    app.dialog = Some(Dialog::Devices(devices));
    (app, phone)
}

fn devices(app: &mut App) -> &mut Devices {
    match &mut app.dialog {
        Some(Dialog::Devices(devices)) => devices,
        _ => panic!("the phones are not shown"),
    }
}

#[test]
fn a_plugged_in_phone_is_led_through_pairing() {
    let (mut app, phone) = plugged_in();
    render(&app, "usb-offer");
    devices(&mut app).show_code(OFFER);
    render(&app, "usb-offer-code");
    devices(&mut app).cable = Some(phone.clone());
    app.status.usb = vec![phone.clone()];
    render(&app, "usb-steps");
    app.status.usb_blocked = vec![phone.serial];
    render(&app, "usb-allow");
    let _ = app.update(Message::Devices(devices::Message::PairByCode));
    assert!(devices(&mut app).code.is_some());
    assert_eq!(devices(&mut app).cable, None);
}

#[test]
fn turning_usb_on_does_not_end_pairing_before_it_began() {
    let (mut app, phone) = plugged_in();
    devices(&mut app).cable = Some(phone.clone());
    let with = |pairing| Status {
        usb: vec![phone.clone()],
        pairing,
        ..Status::default()
    };
    let _ = app.with_status(with(false));
    assert!(devices(&mut app).cable.is_some());
    let _ = app.with_status(with(true));
    assert!(devices(&mut app).cable.is_some());
    assert!(!devices(&mut app).has_ended);
}

#[test]
fn pairing_over_usb_can_be_tried_again_until_a_phone_is_paired() {
    let (mut app, phone) = plugged_in();
    let paired = app.status.phones.clone();
    let with = |pairing, phones| Status {
        usb: vec![phone.clone()],
        pairing,
        phones,
        ..Status::default()
    };
    devices(&mut app).cable = Some(phone.clone());
    let _ = app.with_status(with(true, vec![]));
    let _ = app.with_status(with(false, vec![]));
    assert!(devices(&mut app).cable.is_some());
    render(&app, "usb-ended");

    devices(&mut app).show_code(OFFER);
    assert!(!devices(&mut app).has_ended);
    let _ = app.with_status(with(true, vec![]));
    let _ = app.with_status(with(false, paired));
    assert_eq!(devices(&mut app).cable, None);
    assert!(!devices(&mut app).has_ended);
}

#[test]
fn a_phone_in_use_over_usb_is_not_offered_again() {
    let (mut app, phone) = plugged_in();
    let offered = |app: &mut App| {
        let status = app.status.clone();
        devices(app).pairable(&status).count()
    };
    assert_eq!(offered(&mut app), 1);
    app.status.usb = vec![phone];
    assert_eq!(offered(&mut app), 0);
    app.status.phones[0].connected = None;
    assert_eq!(offered(&mut app), 1);
}

#[test]
fn without_the_service_no_pairing_begins() {
    let (mut app, phone) = plugged_in();
    app.link = Link::Gone("Temoto's service is not running".to_owned());
    let _ = app.update(Message::Devices(devices::Message::PairOverUsb(phone)));
    assert_eq!(devices(&mut app).cable, None);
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
fn a_temperature_draws_as_warm_as_the_background_that_is_set() {
    let mut app = app();
    let system = app.draft.as_ref().unwrap().profile().pages[1].id;
    let _ = app.update(Message::OpenPage(system));
    select(&mut app, 5);
    let selected = app.draft.as_ref().unwrap().selected().unwrap().clone();
    let id = selected.id;
    let style = Style {
        heat: vec![
            Heat::new(40.0, Rgb([0xb4, 0x53, 0x09])),
            Heat::new(85.0, Rgb([0xb9, 0x1c, 0x1c])),
        ],
        ..Style::default()
    };
    let kind = Kind::gauge(Metric::GpuTemperature, MetricView::Bar);
    let component = Component {
        kind,
        style,
        ..selected
    };
    edit(&mut app, Edit::Change(component, None));
    edit(&mut app, Edit::SetTemperature(TemperatureUnit::Fahrenheit));
    render(&app, "warm");
    let red = Hsv::from_rgb([0xb9, 0x1c, 0x1c]);
    let _ = app.update(Message::OpenColor(Some((Field::Heat(id, 1), red))));
    render(&app, "hot");
}

#[test]
fn clocks_with_hands_draw() {
    let mut app = app();
    edit(&mut app, Edit::AddPage);
    let clocks = [
        (ClockFace::Analog, true, Area::new(0, 0, 4, 2)),
        (ClockFace::Analog, false, Area::new(0, 2, 1, 1)),
        (ClockFace::Station, false, Area::new(1, 2, 1, 1)),
        (ClockFace::Analog, true, Area::new(2, 2, 2, 1)),
        (ClockFace::Station, true, Area::new(0, 3, 3, 3)),
    ];
    for (face, date, area) in clocks {
        let kind = Kind::Clock {
            seconds: true,
            date,
            face,
        };
        edit(&mut app, Edit::Create(kind, Some(area)));
    }
    render(&app, "clocks");
}

#[test]
fn a_page_with_its_own_grid_draws() {
    let mut app = app();
    edit(&mut app, Edit::AddPage);
    let grid = Grid::new(3, 4).unwrap();
    edit(&mut app, Edit::SetPageGrid(Some(grid)));
    edit(&mut app, Edit::Create(Kind::Microphone, None));
    app.draft.as_mut().unwrap().select(None);
    render(&app, "page_grid");
}

#[test]
fn dragging_shows_where_things_go() {
    let mut app = app();
    let id = app.draft.as_ref().unwrap().page().placements[4].component;
    select(&mut app, 4);
    let blocked = board::Touch::Dragged(board::Dragged::One(id, Area::new(0, 2, 2, 2)));
    let _ = app.update(Message::Board(blocked));
    render(&app, "blocked");
    let _ = app.update(Message::Board(board::Touch::Canceled));
    edit(&mut app, Edit::TakeOff(vec![id]));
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
    for (index, hue) in (0_u8..12).map(|step| (usize::from(step % 6), f32::from(step) * 30.0)) {
        select(&mut app, index);
        let id = app.draft.as_ref().unwrap().selected().unwrap().id;
        let field = match hue {
            hue if hue < 180.0 => Field::OnBackground(id),
            _ => Field::OnForeground(id),
        };
        let _ = app.update(Message::PickColor(field, Hsv::new(hue, 0.6, 0.8)));
    }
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
    devices.show_code(OFFER);
    app.dialog = Some(Dialog::Devices(devices));
    render(&app, "pairing");
    app.dialog = None;
    app.updates.is_by_script = true;
    app.status.updates.found = Some(temoto_update::Version::new(9, 1, 0));
    render(&app, "update");
    app.updates.step = UpdateStep::Installed(temoto_update::Version::new(9, 1, 0));
    render(&app, "updated");
    app.updates.step = UpdateStep::Idle;
    app.status.updates.found = None;
    app.link = Link::Gone("Temoto's service is not running".to_owned());
    let _ = app.warn("That does not work: another component is already there.".to_owned());
    render(&app, "gone");
}

#[test]
fn a_fine_grid_draws() {
    let mut app = app();
    let _ = app.update(Message::OpenTab(Tab::Yours));
    for placement in app.draft.as_ref().unwrap().page().placements.clone() {
        edit(&mut app, Edit::TakeOff(vec![placement.component]));
    }
    edit(&mut app, Edit::SetGrid(Grid::new(36, 64).unwrap()));
    let parts = [
        (Kind::Media { player: None }, Some(Area::new(0, 0, 36, 12))),
        (Kind::Stopwatch, Some(Area::new(0, 12, 9, 9))),
        (Kind::Microphone, None),
        (Kind::Stopwatch, Some(Area::new(35, 63, 1, 1))),
    ];
    for (kind, area) in parts {
        edit(&mut app, Edit::Create(kind, area));
    }
    let placed = app.draft.as_ref().unwrap().page().placements[2].area;
    assert_eq!(placed, Area::new(9, 12, 3, 4));
    render(&app, "fine");
}

#[test]
fn speeds_and_disks_draw() {
    let mut app = app();
    let placed = app.draft.as_ref().unwrap().page().placements.clone();
    for placement in placed {
        edit(&mut app, Edit::TakeOff(vec![placement.component]));
    }
    let parts = [
        (Metric::Network, MetricView::Graph, Area::new(0, 0, 4, 1)),
        (Metric::Network, MetricView::Bar, Area::new(0, 1, 1, 1)),
        (Metric::Network, MetricView::Value, Area::new(1, 1, 1, 1)),
        (Metric::Network, MetricView::Value, Area::new(2, 1, 2, 1)),
        (Metric::Download, MetricView::Bar, Area::new(0, 2, 2, 1)),
        (Metric::Upload, MetricView::Value, Area::new(2, 2, 1, 1)),
        (Metric::Fan, MetricView::Value, Area::new(3, 2, 1, 1)),
        (Metric::DiskSpace, MetricView::Bar, Area::new(0, 3, 2, 1)),
        (Metric::DiskActivity, MetricView::Bar, Area::new(2, 3, 2, 1)),
    ];
    for (metric, view, area) in parts {
        edit(
            &mut app,
            Edit::Create(Kind::gauge(metric, view), Some(area)),
        );
    }
    render(&app, "speeds");
}

#[test]
fn disks_and_fans_can_be_chosen() {
    let mut app = app();
    let placed = app.draft.as_ref().unwrap().page().placements.clone();
    for placement in placed {
        edit(&mut app, Edit::TakeOff(vec![placement.component]));
    }
    let choice = |id: &str, name: &str| Choice {
        id: id.into(),
        name: name.into(),
    };
    let sensors = Choices {
        disks: vec![
            choice("/", "/, /home (1.9 TB)"),
            choice("/data", "/data (4.0 TB)"),
        ],
        drives: vec![choice("Fast 1", "Fast 1 (nvme0n1)")],
        fans: Vec::new(),
    };
    let _ = app.update(Message::SensorsFound(sensors));
    let of = |device: Option<&str>, space, unit| MetricOptions {
        device: device.map(str::to_owned),
        space,
        unit,
    };
    let (bytes, bits) = (SpeedUnit::Bytes, SpeedUnit::Bits);
    let used = SpaceShown::Used;
    let parts = [
        (Metric::Network, of(None, used, bits), [0, 0, 2, 1]),
        (Metric::Download, of(None, used, bits), [2, 0, 2, 1]),
        (
            Metric::DiskActivity,
            of(Some("Gone"), used, bytes),
            [0, 1, 2, 1],
        ),
        (
            Metric::DiskSpace,
            of(None, SpaceShown::Free, bytes),
            [2, 1, 2, 1],
        ),
        (
            Metric::DiskSpace,
            of(None, SpaceShown::Both, bytes),
            [0, 2, 1, 1],
        ),
        (Metric::Fan, of(Some("gpu"), used, bytes), [1, 2, 1, 1]),
        (
            Metric::DiskSpace,
            of(Some("/data"), SpaceShown::Both, bytes),
            [0, 3, 2, 1],
        ),
    ];
    for (metric, options, [column, row, width, height]) in parts {
        let name = format!("choose-{metric:?}");
        let is_looked_at = matches!(metric, Metric::Network | Metric::Fan);
        let kind = Kind::System {
            metric,
            view: MetricView::Bar,
            options,
        };
        let area = Area::new(column, row, width, height);
        edit(&mut app, Edit::Create(kind, Some(area)));
        if is_looked_at {
            render(&app, &name);
        }
    }
    render(&app, "choose-disk");
}

#[test]
fn single_rows_and_two_memories_draw() {
    let mut app = app();
    let page = |app: &App| app.draft.as_ref().unwrap().page().placements.clone();
    let _ = app.update(Message::OpenTab(Tab::Yours));
    for placement in page(&app) {
        edit(&mut app, Edit::TakeOff(vec![placement.component]));
    }
    let both = |view| Kind::gauge(Metric::MemoryAndSwap, view);
    let media = || Kind::Media { player: None };
    let parts = [
        (media(), Area::new(0, 0, 4, 1)),
        (media(), Area::new(0, 1, 3, 1)),
        (both(MetricView::Bar), Area::new(0, 2, 4, 1)),
        (both(MetricView::Bar), Area::new(0, 3, 2, 1)),
        (both(MetricView::Value), Area::new(2, 3, 2, 1)),
        (both(MetricView::Graph), Area::new(0, 4, 4, 1)),
        (both(MetricView::Value), Area::new(0, 5, 1, 1)),
        (both(MetricView::Bar), Area::new(1, 5, 1, 1)),
        (Kind::PreciseStopwatch, Area::new(2, 5, 2, 1)),
        (Kind::Page { page: None }, Area::new(0, 6, 1, 1)),
        (Kind::countdown(300), Area::new(1, 6, 1, 1)),
        (
            Kind::Command {
                script: "ll ~".to_owned(),
                confirm: false,
                shell: Shell::Own,
                status: None,
            },
            Area::new(3, 6, 1, 1),
        ),
        (
            Kind::Website {
                url: "https://www.example.com/news".to_owned(),
            },
            Area::new(2, 6, 1, 1),
        ),
    ];
    for (kind, area) in parts {
        edit(&mut app, Edit::Create(kind, Some(area)));
    }
    render(&app, "rows");
    select(&mut app, 10);
    render(&app, "countdown");
    select(&mut app, 9);
    render(&app, "page");
    select(&mut app, 12);
    render(&app, "website");
    let apps = (0..20).map(|n| temoto_system::apps::App {
        id: n.to_string(),
        name: format!("App {n:02}"),
        icon: None,
    });
    let _ = app.update(Message::AppsFound(apps.collect()));
    let id = app.draft.as_ref().unwrap().selected().unwrap().id;
    let _ = app.update(Message::ChooseApp(id.into()));
    let down = Key::Named(Named::ArrowDown);
    let _ = app.update(Message::Key(down, Modifiers::empty()));
    render(&app, "apps");
}

#[test]
fn a_page_shows_the_apps_it_follows() {
    let mut app = app();
    app.status.knows_front = true;
    render(&app, "unfollowed");
    let found = ["Firefox", "VLC media player"].map(|name| temoto_system::apps::App {
        id: name.to_owned(),
        name: name.to_owned(),
        icon: None,
    });
    let _ = app.update(Message::AppsFound(found.to_vec()));
    let [browser, player] = found.map(|app| FollowedApp::from(app.id));
    edit(&mut app, Edit::FollowApps(vec![browser.clone()], None));
    edit(&mut app, Edit::AddPage);
    let video = browser.clone().with_title("YouTube".to_owned());
    let apps = vec![video, browser, player];
    edit(&mut app, Edit::FollowApps(apps, None));
    render(&app, "followed");
}

#[test]
fn a_lost_deck_offers_an_earlier_version() {
    let folder = tempfile::tempdir().unwrap();
    let storage = Storage::at(folder.path());
    let earlier = starter::deck().unwrap();
    storage.save_deck(&earlier).unwrap();
    storage.save_deck(&earlier).unwrap();
    let mut app = app();
    edit(&mut app, Edit::AddPage);
    app.status.deck_lost = Some("~/.config/temoto/backups/unreadable-1.ron".to_owned());
    render(&app, "no-backup");
    let _ = app.update(Message::Backups(backups::Message::Found(
        storage.backups().all(),
    )));
    render(&app, "lost-deck");
    let deck = Backups::read(&app.backups[0]).map(Box::new);
    let read = backups::Message::Read(deck.map_err(|error| error.to_string()));
    let _ = app.update(Message::Backups(read));
    assert_eq!(*app.draft.as_ref().unwrap().deck(), earlier);
    assert!(app.toast.as_ref().unwrap().can_undo);
}

#[test]
fn a_command_that_failed_says_why() {
    let mut app = app();
    let script = "curl -fsS http://lamp.local/toggle".to_owned();
    let command = Kind::Command {
        script,
        confirm: false,
        shell: Shell::Plain,
        status: None,
    };
    edit(&mut app, Edit::AddPage);
    edit(&mut app, Edit::Create(command, None));
    let id = app.draft.as_ref().unwrap().selected().unwrap().id;
    let error = "it ended with exit status: 6\ncurl: (6) Could not resolve host: lamp.local";
    app.status.failures.insert(id, error.to_owned());
    render(&app, "failed");
    let _ = app.update(Message::Try(id));
    assert!(app.toast.as_ref().unwrap().is_error, "nobody is there");
    app.trying = Some(id);
    let _ = app.update(Message::Tried(Err(error.to_owned())));
    assert_eq!(app.trying, None);
    let told = &app.toast.as_ref().unwrap().text;
    assert_eq!(told, "It ended with exit status: 6.");
}

#[test]
fn keys_draw_with_and_without_permission() {
    let mut app = app();
    edit(&mut app, Edit::AddPage);
    let shortcut = Shortcut::default().toggled(Modifier::Super);
    edit(&mut app, Edit::Create(Kind::Shortcut(shortcut), None));
    app.status.keys = KeyAccess::NotAllowed;
    render(&app, "shortcut");
    let id = app.draft.as_ref().unwrap().selected().unwrap().id;
    app.status.keys = KeyAccess::Allowed;
    let _ = app.update(Message::Record(Some(id.into())));
    render(&app, "recording");
    let text = Kind::Text {
        text: "Thank you for your message, I will answer it tomorrow.\nKind regards".to_owned(),
        enter: true,
    };
    edit(&mut app, Edit::Create(text, None));
    render(&app, "typing");
    let id = app.draft.as_ref().unwrap().selected().unwrap().id;
    let _ = app.update(Message::OpenScript(Field::Text(id)));
    render(&app, "typing-dialog");
    let step = Step::Text {
        text: "Kind regards".to_owned(),
        enter: false,
    };
    edit(
        &mut app,
        Edit::Create(Kind::Sequence { steps: vec![step] }, None),
    );
    render(&app, "typing-step");
}

#[test]
fn a_status_command_draws() {
    let mut app = app();
    edit(&mut app, Edit::AddPage);
    let status = StatusCommand {
        script: "systemctl is-active -q bluetooth".to_owned(),
        shows: StatusShown::OnOff,
        every: 5,
    };
    let command = Kind::Command {
        script: "bluetoothctl power on".to_owned(),
        confirm: false,
        shell: Shell::Plain,
        status: Some(status),
    };
    edit(&mut app, Edit::Create(command, None));
    let id = app.draft.as_ref().unwrap().selected().unwrap().id;
    render(&app, "status");
    let typed = "rfkill list bluetooth".to_owned();
    let _ = app.update(Message::Typed(Field::StatusScript(id), typed));
    app.status.phones[0].knows = ["on".to_owned()].into();
    render(&app, "newstatus");
}

#[test]
fn a_long_command_wraps_and_gets_more_room() {
    let mut app = app();
    let script = "for lamp in kitchen desk; do\n  curl -fsS -X POST -H 'Content-Type: \
                  application/json' -d '{\"on\": true}' \"http://$lamp.local/api/state\"\ndone";
    let command = Kind::Command {
        script: script.to_owned(),
        confirm: false,
        shell: Shell::Plain,
        status: None,
    };
    edit(&mut app, Edit::AddPage);
    edit(&mut app, Edit::Create(command, None));
    render(&app, "script");
    let id = app.draft.as_ref().unwrap().selected().unwrap().id;
    let _ = app.update(Message::OpenScript(Field::Script(id)));
    render(&app, "script-dialog");
}

#[test]
fn apps_and_outputs_are_listed() {
    let mut app = app();
    edit(&mut app, Edit::AddPage);
    let volume = Kind::AppVolume {
        app: "Firefox".to_owned(),
    };
    edit(&mut app, Edit::Create(volume, None));
    render(&app, "appvolume");
    let output = |id: &str, name: &str, description: &str| Output {
        id: id.to_owned(),
        name: name.to_owned(),
        description: description.to_owned(),
    };
    app.status.outputs = vec![
        output(
            "hdmi",
            "DELL U2719DC",
            "Digital Stereo (HDMI) [DELL U2719DC]",
        ),
        output("line", "Headphones", "Analog Stereo"),
    ];
    let device = Some(OutputDevice {
        id: "hdmi".to_owned(),
        name: "DELL U2719DC".to_owned(),
    });
    edit(&mut app, Edit::Create(Kind::Output { device }, None));
    render(&app, "output");
    let id = app.draft.as_ref().unwrap().selected().unwrap().id;
    let green = Hsv::from_rgb([0x2e, 0x7d, 0x32]);
    let _ = app.update(Message::PickColor(Field::OnBackground(id), green));
    render(&app, "output-on");
}

#[test]
fn steps_draw() {
    let mut app = app();
    edit(&mut app, Edit::AddPage);
    let steps = vec![
        Step::App { id: String::new() },
        Step::Wait { tenths: 10 },
        Step::Shortcut(Shortcut::default().toggled(Modifier::Super)),
        Step::Command {
            script: "notify-send Hello".to_owned(),
            shell: Shell::Plain,
        },
    ];
    edit(&mut app, Edit::Create(Kind::Sequence { steps }, None));
    app.status.keys = KeyAccess::NotAllowed;
    render(&app, "steps");
    let command = Kind::Website {
        url: "example.com".to_owned(),
    };
    edit(&mut app, Edit::Create(command, None));
    let website = app.draft.as_ref().unwrap().selected().unwrap().clone();
    let hold = vec![Step::Page { page: None }, Step::Mute];
    edit(&mut app, Edit::Change(Component { hold, ..website }, None));
    render(&app, "hold");
}

#[test]
fn a_touchpad_draws_with_and_without_permission() {
    let mut app = app();
    edit(&mut app, Edit::AddPage);
    let usual = Touchpad::default();
    edit(&mut app, Edit::Create(Kind::Touchpad(usual), None));
    app.status.pointer = KeyAccess::NotAllowed;
    render(&app, "touchpad");
    app.status.pointer = KeyAccess::Allowed;
    let touchpad = app.draft.as_ref().unwrap().selected().unwrap().clone();
    let buttons = Touchpad {
        buttons: true,
        pages: false,
        ..usual
    };
    let kind = Kind::Touchpad(buttons);
    edit(&mut app, Edit::Change(Component { kind, ..touchpad }, None));
    render(&app, "touchpad-buttons");
}

#[test]
fn a_click_into_a_long_command_puts_the_cursor_there() {
    let mut app = app();
    let script = "echo ".to_owned() + &"abcdefghi ".repeat(20);
    let command = Kind::Command {
        script: script.clone(),
        confirm: false,
        shell: Shell::Plain,
        status: None,
    };
    edit(&mut app, Edit::AddPage);
    edit(&mut app, Edit::Create(command, None));
    let messages: Vec<Message> = {
        let _one = RENDERER.lock().unwrap_or_else(PoisonError::into_inner);
        let size = iced::Size::new(1280.0, 840.0);
        let mut simulator = Simulator::with_size(iced::Settings::default(), size, app.view());
        // The start of the second line.
        simulator.point_at(Point::new(999.0, 175.0));
        let _ = simulator.simulate(iced_test::simulator::click());
        let _ = simulator.typewrite("XY");
        let left = simulator.tap_key(Key::Named(Named::Escape));
        assert_eq!(left, iced::event::Status::Captured, "it stays selected");
        simulator.into_messages().collect()
    };
    for message in messages {
        let _ = app.update(message);
    }
    let Kind::Command { script: typed, .. } = &app.draft.as_ref().unwrap().selected().unwrap().kind
    else {
        panic!("it is a command");
    };
    let at = typed.find("XY").expect("it was typed at one place");
    assert!((15..40).contains(&at), "the second line begins at {at}");
    assert_eq!(typed.replace("XY", ""), script);
}
