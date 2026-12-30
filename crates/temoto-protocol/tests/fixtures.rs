//! Checks the messages against `protocol/fixtures`, which the Android app's tests read too.
//! After changing a message on purpose, run with `UPDATE_FIXTURES=1`.

use std::path::PathBuf;

use serde_json::Value;
use temoto_protocol::{
    ActionStatus, Area, BlobId, ComponentState, Control, Countdown, Dial, Distance, Face,
    FromDesktop, FromPhone, Gesture, Grid, Hex, Icon, Layout, MAX_MESSAGE, MAX_WANTED,
    Message as _, Orientation, Page, Pair, Placed, PointerButton, Progress, Refusal, Secret, Side,
    State, VERSION, View, VolumeControl,
};

fn from_phone() -> Vec<FromPhone> {
    let touched = |component, gesture| FromPhone::Touched { component, gesture };
    let click = |button| Gesture::Click { button };
    vec![
        FromPhone::Hello {
            version: VERSION,
            app: "0.1.0".into(),
            device: "Pixel 6".into(),
            width: 411,
            height: 914,
            knows: ["on".to_owned()].into(),
        },
        FromPhone::PairWithSecret {
            secret: Secret(Hex([1; 16])),
        },
        FromPhone::PairWithCode {
            commitment: Hex([2; 32]),
        },
        FromPhone::PairReveal {
            nonce: Hex([3; 32]),
        },
        FromPhone::PageShown { page: 2 },
        touched(1, Gesture::Tap),
        touched(1, Gesture::Set { value: 0.5.into() }),
        touched(2, Gesture::Previous),
        touched(2, Gesture::PlayPause),
        touched(2, Gesture::Next),
        touched(3, Gesture::Hold),
        touched(
            4,
            Gesture::Move {
                x: 1.5.into(),
                y: (-2.0).into(),
            },
        ),
        touched(
            4,
            Gesture::Scroll {
                x: 0.0.into(),
                y: 12.5.into(),
            },
        ),
        touched(4, Gesture::Zoom { steps: -1 }),
        touched(4, click(PointerButton::Left)),
        touched(4, click(PointerButton::Right)),
        touched(4, click(PointerButton::Middle)),
        touched(
            4,
            Gesture::Press {
                button: PointerButton::Left,
            },
        ),
        touched(4, Gesture::Release),
        touched(4, Gesture::Swipe { to: Side::Left }),
        touched(4, Gesture::Swipe { to: Side::Right }),
        touched(4, Gesture::Swipe { to: Side::Up }),
        touched(4, Gesture::Swipe { to: Side::Down }),
        FromPhone::WantBlobs {
            ids: [Hex([0xab; 16])].into(),
        },
        FromPhone::Countdowns {
            running: vec![
                Countdown {
                    component: 8,
                    left: 299_500,
                    seconds: Some(300),
                },
                Countdown {
                    component: 9,
                    left: 0,
                    seconds: Some(90),
                },
            ],
        },
        FromPhone::Countdowns { running: vec![] },
        FromPhone::Alive,
    ]
}

fn states() -> Vec<State> {
    let action = |status| State::Action {
        status,
        on: None,
        text: None,
    };
    vec![
        State::Audio {
            level: 0.25.into(),
            muted: false,
        },
        State::Media {
            playing: true,
            title: "Song".into(),
            artist: "Artist".into(),
            cover: Some(Hex([0xcd; 16])),
            can_previous: false,
            can_next: true,
            progress: Some(Progress {
                position: 61_500,
                length: 245_000,
                speed: 1.5,
                can_seek: true,
            }),
        },
        State::Media {
            playing: false,
            title: String::new(),
            artist: String::new(),
            cover: None,
            can_previous: false,
            can_next: false,
            progress: None,
        },
        State::Gauge {
            fill: 0.5.into(),
            text: "61 °C".into(),
            second: None,
            full: None,
            pair: None,
            background: None,
        },
        State::Gauge {
            fill: 0.5.into(),
            text: "15.5 | 1.0 GB".into(),
            second: Some(0.25.into()),
            full: Some(1.5e9),
            pair: Some(Pair {
                first: "15.5".into(),
                second: "1.0".into(),
                unit: "GB".into(),
            }),
            background: None,
        },
        State::Gauge {
            fill: 0.75.into(),
            text: "190 °F".into(),
            second: None,
            full: None,
            pair: None,
            background: Some("#b91c1c".into()),
        },
        action(ActionStatus::Idle),
        action(ActionStatus::Running),
        action(ActionStatus::Done),
        action(ActionStatus::Failed),
        State::Action {
            status: ActionStatus::Idle,
            on: Some(true),
            text: None,
        },
        State::Action {
            status: ActionStatus::Idle,
            on: None,
            text: Some("21 °C".into()),
        },
        State::Unavailable,
    ]
}

fn controls() -> Vec<Control> {
    vec![
        Control::Volume {
            control: VolumeControl::Slider,
        },
        Control::Volume {
            control: VolumeControl::Up,
        },
        Control::Volume {
            control: VolumeControl::Down,
        },
        Control::Volume {
            control: VolumeControl::Mute,
        },
        Control::Microphone,
        Control::Media,
        Control::Clock {
            seconds: true,
            date: false,
            dial: None,
        },
        Control::Countdown { seconds: 300 },
        Control::Stopwatch { millis: false },
        Control::Stopwatch { millis: true },
        Control::Page { page: Some(101) },
        Control::Page { page: None },
        Control::Button {
            confirm: true,
            hold: false,
        },
        Control::Button {
            confirm: false,
            hold: true,
        },
        Control::Gauge { view: View::Value },
        Control::Gauge { view: View::Bar },
        Control::Gauge { view: View::Graph },
        Control::PhoneBattery { view: View::Bar },
        Control::Clock {
            seconds: true,
            date: true,
            dial: Some(Dial::Plain),
        },
        Control::Clock {
            seconds: true,
            date: false,
            dial: Some(Dial::Station),
        },
        Control::Touchpad {
            buttons: true,
            pages: false,
        },
    ]
}

fn from_desktop() -> Vec<FromDesktop> {
    let refused = |reason| FromDesktop::Refused { reason };
    let faces = [
        Face {
            label: Some("Grüezi".into()),
            icon: Some(Icon {
                blob: Hex([0xab; 16]),
                tint: true,
            }),
            background: Some("#1d2027".into()),
            foreground: Some("#e6e8ee".into()),
            on_background: Some("#2f6fed".into()),
            on_foreground: Some("#ffffff".into()),
        },
        Face::default(),
    ];
    let components = (0_u8..)
        .zip(controls())
        .map(|(index, control)| Placed {
            id: u32::from(index) + 1,
            area: Area {
                column: index % 4,
                row: index / 4,
                width: 1,
                height: 1,
            },
            control,
            face: faces[usize::from(index != 0)].clone(),
        })
        .collect();
    vec![
        FromDesktop::Welcome {
            version: VERSION,
            app: "0.1.0".into(),
            desktop: "fedora".into(),
        },
        FromDesktop::PairFirst,
        FromDesktop::PairNonce {
            nonce: Hex([4; 32]),
        },
        refused(Refusal::Version),
        refused(Refusal::NotPaired),
        refused(Refusal::Expired),
        refused(Refusal::Declined),
        refused(Refusal::Busy),
        FromDesktop::Layout(Layout {
            columns: 4,
            rows: 6,
            orientation: Orientation::Portrait,
            light: false,
            accent: "#e4572e".into(),
            pages: vec![
                Page {
                    id: 100,
                    name: "Main".into(),
                    grid: None,
                    components,
                },
                Page {
                    id: 101,
                    name: String::new(),
                    grid: Some(Grid {
                        columns: 3,
                        rows: 5,
                    }),
                    components: vec![],
                },
            ],
        }),
        FromDesktop::States {
            states: (1..)
                .zip(states())
                .map(|(component, state)| ComponentState { component, state })
                .collect(),
            locked: None,
            page: None,
        },
        FromDesktop::States {
            states: vec![],
            locked: Some(true),
            page: None,
        },
        FromDesktop::States {
            states: Vec::new(),
            locked: None,
            page: Some(2),
        },
        FromDesktop::Alive,
    ]
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../protocol/fixtures")
        .join(name)
}

fn check<T>(name: &str, messages: &[T])
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let path = path(name);
    let written = serde_json::to_value(messages).unwrap();
    if std::env::var_os("UPDATE_FIXTURES").is_some() {
        let text = serde_json::to_string_pretty(&written).unwrap() + "\n";
        std::fs::write(&path, text).unwrap();
    }
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), written);
    assert_eq!(serde_json::from_str::<Vec<T>>(&text).unwrap(), messages);
}

#[test]
fn what_phones_say_matches_the_fixtures() {
    check("from_phone.json", &from_phone());
}

#[test]
fn what_the_desktop_says_matches_the_fixtures() {
    check("from_desktop.json", &from_desktop());
}

#[test]
fn fields_a_newer_side_adds_are_ignored() {
    let alive = FromDesktop::from_json(br#"{"type":"alive","later":true}"#).unwrap();
    assert_eq!(alive, FromDesktop::Alive);
}

#[test]
fn what_only_a_newer_phone_says_means_nothing() {
    let run = FromPhone::from_json(br#"{"type":"run","script":"reboot"}"#).unwrap();
    assert_eq!(run, FromPhone::Unknown);
    let swiped = br#"{"type":"touched","component":1,"gesture":{"type":"swiped","by":2}}"#;
    let gesture = Gesture::Unknown;
    assert_eq!(
        FromPhone::from_json(swiped).unwrap(),
        FromPhone::Touched {
            component: 1,
            gesture
        }
    );
    assert!(FromPhone::from_json(br#"{"type":"touched"}"#).is_err());
}

#[test]
fn odd_numbers_never_break_a_message() {
    for (value, sent) in [
        (f32::NAN, 0.0),
        (f32::INFINITY, 0.0),
        (-5.0, 0.0),
        (1.5, 1.0),
    ] {
        let state = State::Gauge {
            fill: value.into(),
            text: String::new(),
            second: None,
            full: None,
            pair: None,
            background: None,
        };
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["fill"], sent, "{value}");
    }
    let far = br#"{"type":"touched","component":1,"gesture":{"type":"set","value":1e9}}"#;
    let gesture = Gesture::Set { value: 1.0.into() };
    assert_eq!(
        FromPhone::from_json(far).unwrap(),
        FromPhone::Touched {
            component: 1,
            gesture
        }
    );
}

#[test]
fn a_finger_never_moves_further_than_a_screen() {
    for (value, sent) in [
        (f32::NAN, 0.0),
        (f32::NEG_INFINITY, -4096.0),
        (1e9, 4096.0),
        (-3.5, -3.5),
    ] {
        assert_eq!(Distance::from(value).get(), sent, "{value}");
    }
    let far = br#"{"type":"touched","component":1,"gesture":{"type":"move","x":1e99,"y":0}}"#;
    let gesture = Gesture::Move {
        x: 4096.0.into(),
        y: 0.0.into(),
    };
    assert_eq!(
        FromPhone::from_json(far).unwrap(),
        FromPhone::Touched {
            component: 1,
            gesture
        }
    );
}

#[test]
fn a_phone_cannot_ask_for_endless_pictures() {
    let ask = |ids: Vec<BlobId>| {
        let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
        let json = serde_json::json!({ "type": "want_blobs", "ids": ids });
        FromPhone::from_json(json.to_string().as_bytes())
    };
    let same = ask(vec![Hex([1; 16]); MAX_WANTED]).unwrap();
    assert_eq!(
        same,
        FromPhone::WantBlobs {
            ids: [Hex([1; 16])].into()
        }
    );
    assert!(ask(vec![Hex([1; 16]); MAX_WANTED + 1]).is_err());
}

#[test]
fn secrets_stay_out_of_debug_output() {
    let message = FromPhone::PairWithSecret {
        secret: Secret(Hex([0xab; 16])),
    };
    assert!(!format!("{message:?}").contains("ab"));
}

#[test]
fn a_countdown_need_not_say_how_long_it_runs() {
    let said = br#"{"type":"countdowns","running":[{"component":8,"left":5}]}"#;
    let running = vec![Countdown {
        component: 8,
        left: 5,
        seconds: None,
    }];
    assert_eq!(
        FromPhone::from_json(said).unwrap(),
        FromPhone::Countdowns { running }
    );
}

/// The limits of `temoto-deck`: 20 pages of 256 components on 64 by 64 cells, and labels of 64
/// characters.
#[test]
fn the_largest_layout_fits_a_message() {
    let color = Some("#e4572e".to_owned());
    let text = "😀".repeat(64);
    let placed = Placed {
        id: u32::MAX,
        area: Area {
            column: 63,
            row: 63,
            width: 64,
            height: 64,
        },
        control: Control::Volume {
            control: VolumeControl::Slider,
        },
        face: Face {
            label: Some(text.clone()),
            icon: Some(Icon {
                blob: Hex([0xff; 16]),
                tint: false,
            }),
            background: color.clone(),
            foreground: color.clone(),
            on_background: color.clone(),
            on_foreground: color,
        },
    };
    let page = Page {
        id: u32::MAX,
        name: text,
        grid: Some(Grid {
            columns: 64,
            rows: 64,
        }),
        components: vec![placed; 256],
    };
    let layout = FromDesktop::Layout(Layout {
        columns: 64,
        rows: 64,
        orientation: Orientation::Landscape,
        light: false,
        accent: "#e4572e".into(),
        pages: vec![page; 20],
    });
    assert!(serde_json::to_vec(&layout).unwrap().len() < MAX_MESSAGE);
}
