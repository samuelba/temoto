//! What components press and type on the computer.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};

/// More takes too long to type.
pub const MAX_TYPED: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Super,
}

/// A key by its place on the keyboard, so it is the same one in every layout.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Key {
    /// As Linux numbers them, see `input-event-codes.h`.
    pub code: u16,
    /// What was written on it when it was chosen.
    pub name: String,
}

/// Keys that are pressed together.
#[derive(Debug, Clone, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcut {
    pub modifiers: BTreeSet<Modifier>,
    pub key: Option<Key>,
}

impl Modifier {
    pub const ALL: [Self; 4] = [Self::Ctrl, Self::Alt, Self::Shift, Self::Super];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Ctrl => "Ctrl",
            Self::Alt => "Alt",
            Self::Shift => "Shift",
            Self::Super => "Super",
        }
    }

    const fn code(self) -> u16 {
        match self {
            Self::Ctrl => 29,
            Self::Alt => 56,
            Self::Shift => 42,
            Self::Super => 125,
        }
    }
}

impl Shortcut {
    pub fn is_empty(&self) -> bool {
        self.modifiers.is_empty() && self.key.is_none()
    }

    /// The keys in the order to press them.
    pub fn codes(&self) -> Vec<u16> {
        let modifiers = self.modifiers.iter().map(|modifier| modifier.code());
        modifiers
            .chain(self.key.iter().map(|key| key.code))
            .collect()
    }

    /// With the modifier if it was without, and the other way around.
    #[must_use]
    pub fn toggled(&self, modifier: Modifier) -> Self {
        let mut toggled = self.clone();
        if !toggled.modifiers.remove(&modifier) {
            toggled.modifiers.insert(modifier);
        }
        toggled
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// Such as `Ctrl + Shift + T`.
impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let modifiers = self.modifiers.iter().map(|modifier| modifier.name());
        let names: Vec<&str> = modifiers
            .chain(self.key.iter().map(|key| key.name.as_str()))
            .collect();
        f.write_str(&names.join(" + "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modifiers_come_before_the_key() {
        let key = Key {
            code: 20,
            name: "T".to_owned(),
        };
        let plain = Shortcut {
            key: Some(key),
            ..Shortcut::default()
        };
        let shortcut = plain.toggled(Modifier::Shift).toggled(Modifier::Ctrl);
        assert_eq!(shortcut.to_string(), "Ctrl + Shift + T");
        assert_eq!(shortcut.codes(), [29, 42, 20]);
        let without = shortcut.toggled(Modifier::Shift).toggled(Modifier::Ctrl);
        assert_eq!(without, plain);
        assert_eq!(plain.to_string(), "T");
    }

    #[test]
    fn a_modifier_alone_is_a_shortcut() {
        assert!(Shortcut::default().is_empty());
        let menu = Shortcut::default().toggled(Modifier::Super);
        assert!(!menu.is_empty());
        assert_eq!(
            (menu.to_string(), menu.codes()),
            ("Super".into(), vec![125])
        );
    }
}
