//! The keys of shortcuts: which ones there are, and reading them from the keyboard.

use iced::keyboard::key::{Code, NativeCode, Physical};
use iced::keyboard::{Event, Key as Logical, Modifiers};
use temoto_deck::{Key, MAX_TEXT, Modifier, Shortcut};

/// Numbers of X11 are higher by this.
const XKB: u32 = 8;

/// By place, with their numbers on Linux and what an American keyboard says there.
const KEYS: &[(Code, u16, &str)] = &[
    (Code::Escape, 1, "Esc"),
    (Code::Digit1, 2, "1"),
    (Code::Digit2, 3, "2"),
    (Code::Digit3, 4, "3"),
    (Code::Digit4, 5, "4"),
    (Code::Digit5, 6, "5"),
    (Code::Digit6, 7, "6"),
    (Code::Digit7, 8, "7"),
    (Code::Digit8, 9, "8"),
    (Code::Digit9, 10, "9"),
    (Code::Digit0, 11, "0"),
    (Code::Minus, 12, "-"),
    (Code::Equal, 13, "="),
    (Code::Backspace, 14, "Backspace"),
    (Code::Tab, 15, "Tab"),
    (Code::KeyQ, 16, "Q"),
    (Code::KeyW, 17, "W"),
    (Code::KeyE, 18, "E"),
    (Code::KeyR, 19, "R"),
    (Code::KeyT, 20, "T"),
    (Code::KeyY, 21, "Y"),
    (Code::KeyU, 22, "U"),
    (Code::KeyI, 23, "I"),
    (Code::KeyO, 24, "O"),
    (Code::KeyP, 25, "P"),
    (Code::BracketLeft, 26, "["),
    (Code::BracketRight, 27, "]"),
    (Code::Enter, 28, "Enter"),
    (Code::KeyA, 30, "A"),
    (Code::KeyS, 31, "S"),
    (Code::KeyD, 32, "D"),
    (Code::KeyF, 33, "F"),
    (Code::KeyG, 34, "G"),
    (Code::KeyH, 35, "H"),
    (Code::KeyJ, 36, "J"),
    (Code::KeyK, 37, "K"),
    (Code::KeyL, 38, "L"),
    (Code::Semicolon, 39, ";"),
    (Code::Quote, 40, "'"),
    (Code::Backquote, 41, "`"),
    (Code::Backslash, 43, "\\"),
    (Code::KeyZ, 44, "Z"),
    (Code::KeyX, 45, "X"),
    (Code::KeyC, 46, "C"),
    (Code::KeyV, 47, "V"),
    (Code::KeyB, 48, "B"),
    (Code::KeyN, 49, "N"),
    (Code::KeyM, 50, "M"),
    (Code::Comma, 51, ","),
    (Code::Period, 52, "."),
    (Code::Slash, 53, "/"),
    (Code::NumpadMultiply, 55, "Numpad *"),
    (Code::Space, 57, "Space"),
    (Code::F1, 59, "F1"),
    (Code::F2, 60, "F2"),
    (Code::F3, 61, "F3"),
    (Code::F4, 62, "F4"),
    (Code::F5, 63, "F5"),
    (Code::F6, 64, "F6"),
    (Code::F7, 65, "F7"),
    (Code::F8, 66, "F8"),
    (Code::F9, 67, "F9"),
    (Code::F10, 68, "F10"),
    (Code::Numpad7, 71, "Numpad 7"),
    (Code::Numpad8, 72, "Numpad 8"),
    (Code::Numpad9, 73, "Numpad 9"),
    (Code::NumpadSubtract, 74, "Numpad -"),
    (Code::Numpad4, 75, "Numpad 4"),
    (Code::Numpad5, 76, "Numpad 5"),
    (Code::Numpad6, 77, "Numpad 6"),
    (Code::NumpadAdd, 78, "Numpad +"),
    (Code::Numpad1, 79, "Numpad 1"),
    (Code::Numpad2, 80, "Numpad 2"),
    (Code::Numpad3, 81, "Numpad 3"),
    (Code::Numpad0, 82, "Numpad 0"),
    (Code::NumpadDecimal, 83, "Numpad ."),
    (Code::IntlBackslash, 86, "<"),
    (Code::F11, 87, "F11"),
    (Code::F12, 88, "F12"),
    (Code::NumpadEnter, 96, "Numpad Enter"),
    (Code::NumpadDivide, 98, "Numpad /"),
    (Code::PrintScreen, 99, "Print Screen"),
    (Code::Home, 102, "Home"),
    (Code::ArrowUp, 103, "↑"),
    (Code::PageUp, 104, "Page Up"),
    (Code::ArrowLeft, 105, "←"),
    (Code::ArrowRight, 106, "→"),
    (Code::End, 107, "End"),
    (Code::ArrowDown, 108, "↓"),
    (Code::PageDown, 109, "Page Down"),
    (Code::Insert, 110, "Insert"),
    (Code::Delete, 111, "Delete"),
    (Code::AudioVolumeMute, 113, "Mute key"),
    (Code::AudioVolumeDown, 114, "Volume down key"),
    (Code::AudioVolumeUp, 115, "Volume up key"),
    (Code::Pause, 119, "Pause"),
    (Code::ContextMenu, 127, "Menu"),
    (Code::BrowserBack, 158, "Back"),
    (Code::BrowserForward, 159, "Forward"),
    (Code::MediaTrackNext, 163, "Next track"),
    (Code::MediaPlayPause, 164, "Play or pause"),
    (Code::MediaTrackPrevious, 165, "Previous track"),
    (Code::MediaStop, 166, "Stop"),
    (Code::F13, 183, "F13"),
    (Code::F14, 184, "F14"),
    (Code::F15, 185, "F15"),
    (Code::F16, 186, "F16"),
    (Code::F17, 187, "F17"),
    (Code::F18, 188, "F18"),
    (Code::F19, 189, "F19"),
    (Code::F20, 190, "F20"),
    (Code::F21, 191, "F21"),
    (Code::F22, 192, "F22"),
    (Code::F23, 193, "F23"),
    (Code::F24, 194, "F24"),
];

/// Those that are hard to press here, as they are missing on many keyboards or do something.
pub fn listed() -> Vec<Key> {
    KEYS.iter()
        .filter(|(.., name)| name.chars().count() > 1 || !name.is_ascii())
        .map(|(_, code, name)| Key {
            code: *code,
            name: (*name).to_owned(),
        })
        .collect()
}

/// What a press while recording means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    Shortcut(Shortcut),
    /// Esc by itself.
    Canceled,
}

/// Nothing for modifiers, which wait for their key.
pub fn record(event: Event) -> Option<Recorded> {
    let Event::KeyPressed {
        key,
        physical_key,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    let modifiers = held(modifiers);
    if physical_key == Code::Escape && modifiers.is_empty() {
        return Some(Recorded::Canceled);
    }
    let key = Some(named(&key, physical_key)?);
    Some(Recorded::Shortcut(Shortcut { modifiers, key }))
}

fn held(modifiers: Modifiers) -> std::collections::BTreeSet<Modifier> {
    let each = [
        (Modifier::Ctrl, modifiers.control()),
        (Modifier::Alt, modifiers.alt()),
        (Modifier::Shift, modifiers.shift()),
        (Modifier::Super, modifiers.logo()),
    ];
    let held = each.into_iter().filter(|(_, is_held)| *is_held);
    held.map(|(modifier, _)| modifier).collect()
}

/// The key with the name it has in the user's layout.
fn named(logical: &Logical, physical: Physical) -> Option<Key> {
    let known = match physical {
        Physical::Code(code) => KEYS.iter().find(|(each, ..)| *each == code),
        Physical::Unidentified(_) => None,
    };
    let code = match (known, physical) {
        (Some((_, code, _)), _) => *code,
        (None, Physical::Unidentified(NativeCode::Xkb(code))) => {
            u16::try_from(code.checked_sub(XKB)?).ok()?
        }
        _ => return None,
    };
    let is_numpad = known.is_some_and(|(.., name)| name.starts_with("Numpad"));
    let name = match logical {
        Logical::Character(letters) if !is_numpad && !letters.trim().is_empty() => {
            letters.to_uppercase().chars().take(MAX_TEXT).collect()
        }
        _ => known.map_or_else(|| format!("Key {code}"), |(.., name)| (*name).to_owned()),
    };
    Some(Key { code, name })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use iced::keyboard::Location;

    use super::*;

    fn press(letter: &str, code: Code, modifiers: Modifiers) -> Option<Recorded> {
        let key = if letter.is_empty() {
            Logical::Unidentified
        } else {
            Logical::Character(letter.into())
        };
        record(Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: Physical::Code(code),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    fn shortcut(recorded: Option<Recorded>) -> (String, Vec<u16>) {
        let Some(Recorded::Shortcut(shortcut)) = recorded else {
            panic!("{recorded:?}");
        };
        (shortcut.to_string(), shortcut.codes())
    }

    #[test]
    fn a_key_is_named_as_in_the_layout_but_kept_by_its_place() {
        let held = Modifiers::CTRL | Modifiers::SHIFT;
        let (name, codes) = shortcut(press("z", Code::KeyY, held));
        assert_eq!(
            (name.as_str(), &codes[..]),
            ("Ctrl + Shift + Z", &[29, 42, 21][..])
        );
        let (name, codes) = shortcut(press("1", Code::Numpad1, Modifiers::empty()));
        assert_eq!((name.as_str(), &codes[..]), ("Numpad 1", &[79][..]));
        let (name, _) = shortcut(press("", Code::Escape, Modifiers::ALT));
        assert_eq!(name, "Alt + Esc");
    }

    #[test]
    fn modifiers_wait_and_escape_cancels() {
        assert_eq!(press("", Code::ControlLeft, Modifiers::CTRL), None);
        let escape = press("", Code::Escape, Modifiers::empty());
        assert_eq!(escape, Some(Recorded::Canceled));
    }

    #[test]
    fn every_key_is_there_once() {
        let codes: BTreeSet<_> = KEYS.iter().map(|(_, code, _)| code).collect();
        assert_eq!(codes.len(), KEYS.len());
        let listed = listed();
        assert!(
            listed
                .iter()
                .any(|key| key.name == "F24" && key.code == 194)
        );
        assert!(listed.iter().all(|key| key.name != "A"));
    }
}
