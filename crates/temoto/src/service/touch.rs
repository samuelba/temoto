//! What a touch on the phone means. The phone only says which component was touched and how.

use temoto_deck::{
    Component, ComponentId, Deck, Kind, PageId, Profile, Shell, Step, VolumeControl,
};
use temoto_protocol::Gesture;
use temoto_system::audio::{Change, Source};
use temoto_system::media::Button;

use super::keyboard::Strokes;
use super::pointing::Pointing;
use super::steps::{Stage, stages};

const STEP: f32 = 0.05;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Sound(Change),
    Media {
        player: Option<String>,
        button: Button,
    },
    /// Turns the phone that was pressed to a page.
    Turn(PageId),
    Start(Program),
    /// One after the other.
    Steps(Vec<Stage>),
    Point(Pointing),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Program {
    App(String),
    Command(String, Shell),
    Website(String),
    Keys(Strokes),
}

/// What to do, if the component is on a page of this profile and takes the gesture.
pub fn action(
    deck: &Deck,
    profile: &Profile,
    touched: ComponentId,
    gesture: Gesture,
) -> Option<Action> {
    meaning(shown(deck, profile, touched)?, gesture)
}

/// The component, if it is on a page of this profile.
pub fn shown<'a>(deck: &'a Deck, profile: &Profile, id: ComponentId) -> Option<&'a Component> {
    let mut placements = profile.pages.iter().flat_map(|page| &page.placements);
    let is_shown = placements.any(|placement| placement.component == id);
    deck.component(id).filter(|_| is_shown)
}

/// What a press on the computer means. Nothing for what only the phone can do.
pub fn press(deck: &Deck, pressed: ComponentId) -> Option<Action> {
    meaning(deck.component(pressed)?, Gesture::Tap)
}

pub fn meaning(component: &Component, gesture: Gesture) -> Option<Action> {
    let action = match (&component.kind, gesture) {
        (kind, Gesture::Hold) if kind.is_button() => return all_of(&component.hold),
        (Kind::Sequence { steps }, Gesture::Tap) => return all_of(steps),
        (Kind::Volume(control), gesture) => {
            let change = match (control, gesture) {
                (VolumeControl::Slider, gesture) => return slide(Source::Output, gesture),
                (VolumeControl::Mute, Gesture::Tap) => Change::Toggle(Source::Output),
                (VolumeControl::Up, Gesture::Tap) => Change::StepVolume(Source::Output, STEP),
                (VolumeControl::Down, Gesture::Tap) => Change::StepVolume(Source::Output, -STEP),
                _ => return None,
            };
            Action::Sound(change)
        }
        (Kind::Microphone, Gesture::Tap) => Action::Sound(Change::Toggle(Source::Microphone)),
        (Kind::MicrophoneLevel, gesture) => return slide(Source::Microphone, gesture),
        (Kind::AppVolume { app }, gesture) => return slide(Source::App(app.clone()), gesture),
        (Kind::Output { device }, Gesture::Tap) => {
            let id = device.as_ref().map(|device| device.id.clone());
            Action::Sound(Change::UseOutput(id))
        }
        (Kind::Media { player }, gesture) => Action::Media {
            player: player.clone(),
            button: match gesture {
                Gesture::Tap | Gesture::PlayPause => Button::PlayPause,
                Gesture::Previous => Button::Previous,
                Gesture::Next => Button::Next,
                Gesture::Set { value } => Button::Seek(value.get()),
                _ => return None,
            },
        },
        (Kind::Touchpad(settings), gesture) => Action::Point(Pointing::of(gesture, *settings)?),
        (Kind::App { id }, Gesture::Tap) => Action::Start(Program::App(id.clone())),
        (Kind::Command { script, shell, .. }, Gesture::Tap) => {
            Action::Start(Program::Command(script.clone(), *shell))
        }
        (Kind::Website { url }, Gesture::Tap) => Action::Start(Program::Website(url.clone())),
        (Kind::Shortcut(shortcut), Gesture::Tap) if !shortcut.is_empty() => {
            Action::Start(Program::Keys(Strokes::Shortcut(shortcut.clone())))
        }
        (Kind::Text { text, enter }, Gesture::Tap) if *enter || !text.is_empty() => {
            Action::Start(Program::Keys(Strokes::Text {
                text: text.clone(),
                enter: *enter,
            }))
        }
        _ => return None,
    };
    Some(action)
}

fn all_of(steps: &[Step]) -> Option<Action> {
    let stages = stages(steps);
    (!stages.is_empty()).then_some(Action::Steps(stages))
}

fn slide(source: Source, gesture: Gesture) -> Option<Action> {
    match gesture {
        Gesture::Set { value } => Some(Action::Sound(Change::SetVolume(source, value.get()))),
        Gesture::Tap => Some(Action::Sound(Change::Toggle(source))),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use temoto_deck::{Area, Grid, Modifier, Orientation, OutputDevice, Shortcut, Style, Touchpad};
    use temoto_protocol::Fraction;

    use super::*;

    fn touch(kind: Kind, gesture: Gesture) -> Option<Action> {
        let component = Component {
            id: ComponentId(1),
            kind,
            style: Style::default(),
            hold: vec![Step::Mute],
        };
        meaning(&component, gesture)
    }

    #[test]
    fn only_buttons_can_be_held() {
        let mute = Some(Action::Steps(stages(&[Step::Mute])));
        let sequence = |steps| Kind::Sequence { steps };
        for kind in [Kind::Output { device: None }, sequence(vec![])] {
            assert_eq!(touch(kind, Gesture::Hold), mute);
        }
        for kind in [Kind::Microphone, Kind::Media { player: None }] {
            assert_eq!(touch(kind, Gesture::Hold), None);
        }
        assert_eq!(touch(sequence(vec![Step::Mute]), Gesture::Tap), mute);
        assert_eq!(touch(sequence(vec![]), Gesture::Tap), None);
    }

    #[test]
    fn touches_control_the_sound() {
        let volume = |control, gesture| touch(Kind::Volume(control), gesture);
        let sound = |change| Some(Action::Sound(change));
        let half = Gesture::Set {
            value: Fraction::from(0.5),
        };
        assert_eq!(
            volume(VolumeControl::Slider, half),
            sound(Change::SetVolume(Source::Output, 0.5))
        );
        assert_eq!(
            volume(VolumeControl::Slider, Gesture::Tap),
            sound(Change::Toggle(Source::Output))
        );
        assert_eq!(
            volume(VolumeControl::Down, Gesture::Tap),
            sound(Change::StepVolume(Source::Output, -STEP))
        );
        assert_eq!(volume(VolumeControl::Up, half), None);
        assert_eq!(
            touch(Kind::Microphone, Gesture::Tap),
            sound(Change::Toggle(Source::Microphone))
        );
    }

    #[test]
    fn touches_control_single_apps_outputs_and_the_microphone_level() {
        let sound = |change| Some(Action::Sound(change));
        let half = Gesture::Set {
            value: Fraction::from(0.5),
        };
        let radio = || Kind::AppVolume {
            app: "Radio".into(),
        };
        let app = || Source::App("Radio".into());
        assert_eq!(touch(radio(), half), sound(Change::SetVolume(app(), 0.5)));
        assert_eq!(touch(radio(), Gesture::Tap), sound(Change::Toggle(app())));
        assert_eq!(
            touch(Kind::MicrophoneLevel, half),
            sound(Change::SetVolume(Source::Microphone, 0.5))
        );
        let output = |device| touch(Kind::Output { device }, Gesture::Tap);
        assert_eq!(output(None), sound(Change::UseOutput(None)));
        let desk = OutputDevice {
            id: "desk".into(),
            name: "Desk".into(),
        };
        let use_desk = Change::UseOutput(Some("desk".into()));
        assert_eq!(output(Some(desk)), sound(use_desk));
        assert_eq!(touch(Kind::Output { device: None }, half), None);
    }

    #[test]
    fn only_a_touchpad_moves_the_pointer() {
        let release = Gesture::Release;
        let touchpad = || Kind::Touchpad(Touchpad::default());
        let up = Some(Action::Point(Pointing::Release));
        assert_eq!(touch(touchpad(), release), up);
        assert_eq!(touch(touchpad(), Gesture::Tap), None);
        for kind in [Kind::Microphone, Kind::Media { player: None }] {
            assert_eq!(touch(kind, release), None);
        }
    }

    #[test]
    fn components_ignore_gestures_that_are_not_theirs() {
        let command = || Kind::Command {
            script: "true".into(),
            confirm: false,
            shell: Shell::Own,
            status: None,
        };
        assert_eq!(touch(command(), Gesture::Next), None);
        for kind in [Kind::Stopwatch, Kind::Page { page: None }] {
            assert_eq!(touch(kind, Gesture::Tap), None, "the phone does it");
        }
        let program = Program::Command("true".into(), Shell::Own);
        assert_eq!(touch(command(), Gesture::Tap), Some(Action::Start(program)));
        let url = || "example.com".to_owned();
        let website = Action::Start(Program::Website(url()));
        assert_eq!(
            touch(Kind::Website { url: url() }, Gesture::Tap),
            Some(website)
        );
        let media = Kind::Media {
            player: Some("vlc".into()),
        };
        let next = Action::Media {
            player: Some("vlc".into()),
            button: Button::Next,
        };
        assert_eq!(touch(media.clone(), Gesture::Next), Some(next));
        let half = Gesture::Set { value: 0.5.into() };
        let Some(Action::Media { button, .. }) = touch(media, half) else {
            panic!("it goes elsewhere in the track");
        };
        assert_eq!(button, Button::Seek(0.5));
    }

    #[test]
    fn keys_are_pressed_once_there_are_some() {
        let text = |text: &str, enter| Kind::Text {
            text: text.into(),
            enter,
        };
        let pressed = |kind| touch(kind, Gesture::Tap);
        assert_eq!(pressed(Kind::Shortcut(Shortcut::default())), None);
        assert_eq!(pressed(text("", false)), None);
        assert!(pressed(text("", true)).is_some());
        let shortcut = Shortcut::default().toggled(Modifier::Super);
        let keys = Program::Keys(Strokes::Shortcut(shortcut.clone()));
        assert_eq!(pressed(Kind::Shortcut(shortcut)), Some(Action::Start(keys)));
    }

    #[test]
    fn only_what_the_phone_shows_can_be_touched() {
        let grid = Grid::new(4, 6).unwrap();
        let (deck, profile) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let command = Kind::Command {
            script: "true".into(),
            confirm: false,
            shell: Shell::Plain,
            status: None,
        };
        let (deck, id) = deck.add_component(command, Style::default()).unwrap();
        let touched = |deck: &Deck, id| action(deck, &deck.profiles[0], id, Gesture::Tap);
        assert_eq!(touched(&deck, id), None, "only in the library");
        let page = deck.profiles[0].pages[0].id;
        let deck = deck
            .place(profile, page, id, Area::new(0, 0, 1, 1))
            .unwrap();
        assert!(touched(&deck, id).is_some());
        assert_eq!(touched(&deck, ComponentId(999)), None);
        let (deck, other) = deck
            .add_profile("Tablet", grid, Orientation::Portrait)
            .unwrap();
        let other = deck.profile(other).unwrap();
        assert_eq!(action(&deck, other, id, Gesture::Tap), None);
    }
}
