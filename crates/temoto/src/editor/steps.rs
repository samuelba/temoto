//! Changing the steps of a component, and naming the part of it that is edited.

use std::mem::discriminant;

use temoto_deck::{Component, ComponentId, Kind, Shortcut, Step};

use super::draft::Field;

/// Which press does the steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Tap,
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepAt {
    pub press: Press,
    pub index: usize,
}

/// What a component does by itself, or one of its steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    pub component: ComponentId,
    pub step: Option<StepAt>,
}

impl From<ComponentId> for Slot {
    fn from(component: ComponentId) -> Self {
        Self {
            component,
            step: None,
        }
    }
}

impl Slot {
    /// The field that is typed into, which is `alone` without steps.
    pub fn field(self, alone: Field) -> Field {
        self.step
            .map_or(alone, |step| Field::Step(self.component, step))
    }

    /// The component with this in the slot. A slot that holds something else by now stays as it is.
    pub fn filled(self, component: &Component, with: Step) -> Component {
        let mut filled = component.clone();
        let Some(StepAt { press, index }) = self.step else {
            if let Some(kind) = with.as_kind() {
                filled.kind = kind;
            }
            return filled;
        };
        let mut steps = steps(component, press).to_vec();
        if let Some(step) = steps.get_mut(index)
            && discriminant(step) == discriminant(&with)
        {
            *step = with;
        }
        with_steps(component, press, steps)
    }

    /// Whether it has a shortcut, which can be recorded.
    pub fn is_shortcut(self, component: &Component) -> bool {
        match self.step {
            None => matches!(component.kind, Kind::Shortcut(_)),
            Some(StepAt { press, index }) => {
                let step = steps(component, press).get(index);
                matches!(step, Some(Step::Shortcut(_)))
            }
        }
    }
}

pub fn steps(component: &Component, press: Press) -> &[Step] {
    match press {
        Press::Tap => component.kind.steps(),
        Press::Hold => &component.hold,
    }
}

pub fn with_steps(component: &Component, press: Press, steps: Vec<Step>) -> Component {
    let mut changed = component.clone();
    match press {
        Press::Tap => changed.kind = Kind::Sequence { steps },
        Press::Hold => changed.hold = steps,
    }
    changed
}

/// What can be added, not set up yet.
pub fn choices() -> Vec<Step> {
    vec![
        Step::App { id: String::new() },
        Step::Command {
            script: String::new(),
            shell: temoto_deck::Shell::Plain,
        },
        Step::Shortcut(Shortcut::default()),
        Step::Text {
            text: String::new(),
            enter: false,
        },
        Step::Website { url: String::new() },
        Step::Page { page: None },
        Step::Mute,
        Step::Microphone,
        Step::PlayPause,
        Step::Wait { tenths: 10 },
    ]
}

pub fn name(step: &Step) -> &'static str {
    match step {
        Step::App { .. } => "App",
        Step::Command { .. } => "Command",
        Step::Website { .. } => "Website",
        Step::Shortcut(_) => "Shortcut",
        Step::Text { .. } => "Type text",
        Step::Page { .. } => "Go to page",
        Step::Mute => "Sound on or off",
        Step::Microphone => "Microphone on or off",
        Step::PlayPause => "Play or pause",
        Step::Wait { .. } => "Wait",
    }
}

/// Whether something presses keys, for which the right window must be in front.
pub fn presses_keys(kind: &Kind) -> bool {
    matches!(kind, Kind::Shortcut(_) | Kind::Text { .. })
}

/// Whether a tap does.
pub fn tap_presses_keys(component: &Component) -> bool {
    let steps = component.kind.steps().iter().filter_map(Step::as_kind);
    presses_keys(&component.kind) || steps.into_iter().any(|kind| presses_keys(&kind))
}

#[cfg(test)]
mod tests {
    use temoto_deck::Style;

    use super::*;

    #[test]
    fn only_the_right_slot_is_filled() {
        let app = |id: &str| Step::App { id: id.into() };
        let component = Component {
            id: ComponentId(1),
            kind: Kind::App { id: "one".into() },
            style: Style::default(),
            hold: vec![Step::Mute, app("two")],
        };
        let at = |index| Slot {
            component: component.id,
            step: Some(StepAt {
                press: Press::Hold,
                index,
            }),
        };
        let held = at(1).filled(&component, app("new"));
        assert_eq!(held.hold, [Step::Mute, app("new")]);
        assert_eq!(held.kind, component.kind);
        assert_eq!(at(0).filled(&component, app("new")), component);
        assert_eq!(at(2).filled(&component, app("new")), component);
        let tapped = Slot::from(component.id).filled(&component, app("new"));
        assert_eq!(tapped.kind, Kind::App { id: "new".into() });
        assert_eq!(tapped.hold, component.hold);
    }
}
