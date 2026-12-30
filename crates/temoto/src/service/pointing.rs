//! What a touchpad does to the pointer of the computer.

use temoto_deck::Touchpad;
use temoto_protocol::{Gesture, PointerButton, Side};
use temoto_system::keys::Button;

const MOST_STEPS: i32 = 10;
const CTRL: u16 = 29;
const ALT: u16 = 56;
const SUPER: u16 = 125;
const UP: u16 = 103;
const LEFT: u16 = 105;
const RIGHT: u16 = 106;
const DOWN: u16 = 108;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pointing {
    /// To the right and down.
    Move(f64, f64),
    /// To what is further right and down.
    Scroll(f64, f64),
    /// Above 0 it zooms in.
    Zoom(i32),
    Click(Button),
    /// Until [`Pointing::Release`].
    Press(Button),
    Release,
    /// Pushes the workspace out to this side, so that the one from the other side comes.
    PushWorkspace(Side),
}

impl Pointing {
    /// What a gesture on a touchpad means with its settings.
    pub fn of(gesture: Gesture, settings: Touchpad) -> Option<Self> {
        Some(match gesture {
            Gesture::Move { x, y } => {
                let speed = settings.speed.factor();
                Self::Move((x.get() * speed).into(), (y.get() * speed).into())
            }
            Gesture::Scroll { x, y } => {
                let way = if settings.natural { -1.0 } else { 1.0 };
                Self::Scroll((x.get() * way).into(), (y.get() * way).into())
            }
            Gesture::Zoom { steps } => Self::Zoom(steps.clamp(-MOST_STEPS, MOST_STEPS)),
            Gesture::Click { button } => Self::Click(pressed(button)),
            Gesture::Press { button } => Self::Press(pressed(button)),
            Gesture::Release => Self::Release,
            Gesture::Swipe { to } => Self::PushWorkspace(to),
            _ => return None,
        })
    }

    /// Both in one, if nothing is lost by that.
    pub fn with(self, next: Self) -> Option<Self> {
        match (self, next) {
            (Self::Move(x, y), Self::Move(right, down)) => Some(Self::Move(x + right, y + down)),
            (Self::Scroll(x, y), Self::Scroll(right, down)) => {
                Some(Self::Scroll(x + right, y + down))
            }
            _ => None,
        }
    }
}

const fn pressed(button: PointerButton) -> Button {
    match button {
        PointerButton::Left => Button::Left,
        PointerButton::Right => Button::Right,
        PointerButton::Middle => Button::Middle,
    }
}

/// The usual keys that bring the next workspace once this one was pushed out to a side, as there is
/// no other way to ask for it. `desktop` is what `XDG_CURRENT_DESKTOP` says, such as `ubuntu:GNOME`.
pub fn workspace_keys(desktop: &str, pushed_to: Side) -> [u16; 3] {
    let is_gnome = desktop.split(':').any(|name| name == "GNOME");
    let (arrow, is_upright) = match pushed_to {
        Side::Left => (RIGHT, false),
        Side::Right => (LEFT, false),
        Side::Up => (DOWN, true),
        Side::Down => (UP, true),
    };
    match (is_gnome, is_upright) {
        (true, true) => [CTRL, ALT, arrow],
        (true, false) => [SUPER, ALT, arrow],
        (false, _) => [CTRL, SUPER, arrow],
    }
}

#[cfg(test)]
mod tests {
    use temoto_deck::PointerSpeed;

    use super::*;

    #[test]
    fn the_settings_decide_how_far_and_where_to() {
        let moved = Gesture::Move {
            x: 10.0.into(),
            y: (-20.0).into(),
        };
        let usual = Touchpad::default();
        assert_eq!(
            Pointing::of(moved, usual),
            Some(Pointing::Move(10.0, -20.0))
        );
        let slow = Touchpad {
            speed: PointerSpeed::Slow,
            ..usual
        };
        let Some(Pointing::Move(x, _)) = Pointing::of(moved, slow) else {
            panic!("it moves");
        };
        assert!((x - 6.0).abs() < 0.001);
        let down = Gesture::Scroll {
            x: 0.0.into(),
            y: 5.0.into(),
        };
        let scrolled = |natural| Pointing::of(down, Touchpad { natural, ..usual });
        assert_eq!(scrolled(true), Some(Pointing::Scroll(0.0, -5.0)));
        assert_eq!(scrolled(false), Some(Pointing::Scroll(0.0, 5.0)));
    }

    #[test]
    fn only_what_a_touchpad_does_moves_the_pointer() {
        let usual = Touchpad::default();
        for gesture in [Gesture::Tap, Gesture::Hold, Gesture::Unknown] {
            assert_eq!(Pointing::of(gesture, usual), None);
        }
        let zoom = Gesture::Zoom { steps: i32::MAX };
        assert_eq!(Pointing::of(zoom, usual), Some(Pointing::Zoom(MOST_STEPS)));
        let to = Side::Up;
        let pushed = Pointing::of(Gesture::Swipe { to }, usual);
        assert_eq!(pushed, Some(Pointing::PushWorkspace(to)));
    }

    #[test]
    fn only_moves_of_the_same_kind_are_added_up() {
        let moved = Pointing::Move(1.0, 2.0);
        assert_eq!(moved.with(moved), Some(Pointing::Move(2.0, 4.0)));
        assert_eq!(moved.with(Pointing::Scroll(1.0, 1.0)), None);
        assert_eq!(moved.with(Pointing::Release), None);
        let click = Pointing::Click(Button::Left);
        assert_eq!(click.with(click), None);
    }

    #[test]
    fn every_desktop_has_its_keys_for_workspaces() {
        let gnome = "ubuntu:GNOME";
        assert_eq!(workspace_keys("COSMIC", Side::Left), [CTRL, SUPER, RIGHT]);
        assert_eq!(workspace_keys("COSMIC", Side::Up), [CTRL, SUPER, DOWN]);
        assert_eq!(workspace_keys("KDE", Side::Right), [CTRL, SUPER, LEFT]);
        assert_eq!(workspace_keys("KDE", Side::Down), [CTRL, SUPER, UP]);
        assert_eq!(workspace_keys(gnome, Side::Left), [SUPER, ALT, RIGHT]);
        assert_eq!(workspace_keys(gnome, Side::Up), [CTRL, ALT, DOWN]);
    }
}
