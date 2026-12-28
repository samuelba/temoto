//! Things that one press does, one after the other.

use serde::{Deserialize, Serialize};

use crate::component::{Component, Kind, Shell, VolumeControl};
use crate::deck::PageId;
use crate::keys::Shortcut;

/// More of them on one press are hard to follow.
pub const MAX_STEPS: usize = 20;
/// The longest wait, in tenths of a second.
pub const MAX_WAIT: u16 = 600;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    App {
        id: String,
    },
    Command {
        script: String,
        #[serde(default)]
        shell: Shell,
    },
    Website {
        url: String,
    },
    Shortcut(Shortcut),
    Text {
        text: String,
        #[serde(default)]
        enter: bool,
    },
    /// Turns the phone that was pressed to this page.
    Page {
        page: Option<PageId>,
    },
    Mute,
    Microphone,
    PlayPause,
    Wait {
        /// Of a second.
        tenths: u16,
    },
}

impl Step {
    /// The component that does the same. Nothing for a wait, which no component does.
    pub fn as_kind(&self) -> Option<Kind> {
        Some(match self.clone() {
            Self::App { id } => Kind::App { id },
            Self::Command { script, shell } => Kind::Command {
                script,
                confirm: false,
                shell,
                status: None,
            },
            Self::Website { url } => Kind::Website { url },
            Self::Shortcut(shortcut) => Kind::Shortcut(shortcut),
            Self::Text { text, enter } => Kind::Text { text, enter },
            Self::Page { page } => Kind::Page { page },
            Self::Mute => Kind::Volume(VolumeControl::Mute),
            Self::Microphone => Kind::Microphone,
            Self::PlayPause => Kind::Media { player: None },
            Self::Wait { .. } => return None,
        })
    }
}

/// The same steps with the pages that they go to renamed, or going nowhere.
pub(crate) fn with_pages(steps: &[Step], new: impl Fn(PageId) -> Option<PageId>) -> Vec<Step> {
    let step = |step: &Step| match step {
        Step::Page { page } => Step::Page {
            page: page.and_then(&new),
        },
        step => step.clone(),
    };
    steps.iter().map(step).collect()
}

impl Kind {
    /// Whether the phone shows it as a button, which can also be held.
    pub const fn is_button(&self) -> bool {
        matches!(
            self,
            Self::App { .. }
                | Self::Command { .. }
                | Self::Website { .. }
                | Self::Shortcut(_)
                | Self::Text { .. }
                | Self::Output { .. }
                | Self::Sequence { .. }
        )
    }

    /// What it does one after the other.
    pub fn steps(&self) -> &[Step] {
        match self {
            Self::Sequence { steps } => steps,
            _ => &[],
        }
    }
}

impl Component {
    /// All that it can do, as components that do only that.
    pub fn deeds(&self) -> impl Iterator<Item = Kind> {
        let steps = self.kind.steps().iter().chain(&self.hold);
        std::iter::once(self.kind.clone()).chain(steps.filter_map(Step::as_kind))
    }
}
