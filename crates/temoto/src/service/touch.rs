//! What a touch on the phone means. The phone only says which component was touched and how.

use temoto_deck::{Component, ComponentId, Deck, Kind, Profile, Shell, VolumeControl};
use temoto_protocol::Gesture;
use temoto_system::audio::Change;
use temoto_system::media::Button;

use super::keyboard::Strokes;

const STEP: f32 = 0.05;

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Sound(Change),
    Media {
        player: Option<String>,
        button: Button,
    },
    Start(Program),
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
    let is_shown = profile
        .pages
        .iter()
        .flat_map(|page| &page.placements)
        .any(|placement| placement.component == touched);
    let component = deck.component(touched).filter(|_| is_shown)?;
    meaning(component, gesture)
}

/// What a press on the computer means. Nothing for what only the phone can do.
pub fn press(deck: &Deck, pressed: ComponentId) -> Option<Action> {
    meaning(deck.component(pressed)?, Gesture::Tap)
}

fn meaning(component: &Component, gesture: Gesture) -> Option<Action> {
    let action = match (&component.kind, gesture) {
        (Kind::Volume(VolumeControl::Slider), Gesture::Set { value }) => {
            Action::Sound(Change::SetVolume(value.get()))
        }
        (Kind::Volume(VolumeControl::Slider | VolumeControl::Mute), Gesture::Tap) => {
            Action::Sound(Change::ToggleOutput)
        }
        (Kind::Volume(VolumeControl::Up), Gesture::Tap) => Action::Sound(Change::StepVolume(STEP)),
        (Kind::Volume(VolumeControl::Down), Gesture::Tap) => {
            Action::Sound(Change::StepVolume(-STEP))
        }
        (Kind::Microphone, Gesture::Tap) => Action::Sound(Change::ToggleMicrophone),
        (Kind::Media { player }, gesture) => Action::Media {
            player: player.clone(),
            button: match gesture {
                Gesture::Tap | Gesture::PlayPause => Button::PlayPause,
                Gesture::Previous => Button::Previous,
                Gesture::Next => Button::Next,
                Gesture::Set { .. } | Gesture::Unknown => return None,
            },
        },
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

#[cfg(test)]
mod tests {
    use temoto_deck::{Area, Grid, Modifier, Orientation, Shortcut, Style};
    use temoto_protocol::Fraction;

    use super::*;

    fn touch(kind: Kind, gesture: Gesture) -> Option<Action> {
        let id = ComponentId(1);
        let style = Style::default();
        meaning(&Component { id, kind, style }, gesture)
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
            sound(Change::SetVolume(0.5))
        );
        assert_eq!(
            volume(VolumeControl::Slider, Gesture::Tap),
            sound(Change::ToggleOutput)
        );
        assert_eq!(
            volume(VolumeControl::Down, Gesture::Tap),
            sound(Change::StepVolume(-STEP))
        );
        assert_eq!(volume(VolumeControl::Up, half), None);
        assert_eq!(
            touch(Kind::Microphone, Gesture::Tap),
            sound(Change::ToggleMicrophone)
        );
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
        assert_eq!(touch(media, Gesture::Next), Some(next));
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
