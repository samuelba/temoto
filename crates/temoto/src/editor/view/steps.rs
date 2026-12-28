//! Lists of things that one press does, one after the other.

use iced::widget::{Column, Row, column, container, row, text};
use iced::{Alignment, Element, Font, Length};
use temoto_deck::{Component, Kind, MAX_STEPS, Shell, Step};
use temoto_ui::icon::Icon;
use temoto_ui::widget::{pill, small_icon_button};
use temoto_ui::{radius, space};

use super::command::SHELLS;
use super::inspector::change;
use super::keys::NO_PASSWORDS;
use crate::editor::app::{App, Message};
use crate::editor::draft::Field;
use crate::editor::steps::{self, Press, Slot, StepAt, presses_keys};
use crate::editor::style;

const WAITS: [(u16, &str); 6] = [
    (2, "0.2"),
    (5, "0.5"),
    (10, "1"),
    (20, "2"),
    (50, "5"),
    (100, "10"),
];

/// A new step in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice(Step);

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(steps::name(&self.0))
    }
}

impl App {
    pub(super) fn sequence_view<'a>(&'a self, component: &'a Component) -> Element<'a, Message> {
        let steps = self.steps_view(component, Press::Tap);
        style::field("Does this in turn, until a step fails", steps, self.palette).into()
    }

    /// Only for what the phone shows as a button.
    pub(super) fn hold_view<'a>(
        &'a self,
        component: &'a Component,
    ) -> Option<Element<'a, Message>> {
        if !component.kind.is_button() {
            return None;
        }
        let steps = self.steps_view(component, Press::Hold);
        Some(style::field("A long press does", steps, self.palette).into())
    }

    fn steps_view<'a>(&'a self, component: &'a Component, press: Press) -> Element<'a, Message> {
        let palette = self.palette;
        let all = steps::steps(component, press);
        let cards = all.iter().enumerate().map(|(index, step)| {
            let at = StepAt { press, index };
            self.step_card(component, at, step, all)
        });
        let add = (all.len() < MAX_STEPS).then(|| {
            let choices = steps::choices().into_iter().map(Choice).collect();
            style::choice(choices, None, "Add a step", palette, move |choice| {
                let steps = all.iter().cloned().chain([choice.0]).collect();
                change(steps::with_steps(component, press, steps), None)
            })
        });
        let kinds = || all.iter().filter_map(Step::as_kind);
        let types = kinds().any(|kind| matches!(kind, Kind::Text { .. }));
        let turns = kinds().any(|kind| matches!(kind, Kind::Page { .. }));
        let needed = match press {
            Press::Hold => (!all.is_empty()).then_some("hold"),
            Press::Tap => turns.then_some("turn"),
        };
        let access = kinds().any(|kind| presses_keys(&kind));
        Column::from_iter(cards)
            .push(add)
            .push(types.then(|| style::note(NO_PASSWORDS, palette)))
            .push(needed.and_then(|feature| self.too_old_view(feature)))
            .push(access.then(|| self.key_access_view()).flatten())
            .spacing(space::S)
            .into()
    }

    fn step_card<'a>(
        &'a self,
        component: &'a Component,
        at: StepAt,
        step: &'a Step,
        all: &'a [Step],
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let StepAt { press, index } = at;
        let with = |steps| change(steps::with_steps(component, press, steps), None);
        let swapped = |one: usize, other: usize| {
            let mut steps = all.to_vec();
            steps.swap(one, other);
            with(steps)
        };
        let up = (index > 0).then(|| swapped(index, index - 1));
        let down = (index + 1 < all.len()).then(|| swapped(index, index + 1));
        let others = all.iter().enumerate().filter(|(each, _)| *each != index);
        let without = with(others.map(|(_, step)| step.clone()).collect());
        let title = format!("{}. {}", index + 1, steps::name(step));
        let head = row![
            text(title).size(style::TEXT).width(Length::Fill),
            small_icon_button(Icon::Up, "Earlier", palette, up),
            small_icon_button(Icon::Down, "Later", palette, down),
            small_icon_button(Icon::Close, "Remove this step", palette, Some(without)),
        ]
        .align_y(Alignment::Center);
        let content = column![head]
            .push(self.step_view(component, at, step))
            .spacing(space::XS);
        container(content)
            .padding(space::S)
            .style(style::boxed(
                palette.surface[1],
                palette.border,
                radius::CONTROL,
            ))
            .into()
    }

    /// Nothing for steps that have nothing to set.
    fn step_view<'a>(
        &'a self,
        component: &'a Component,
        at: StepAt,
        step: &'a Step,
    ) -> Option<Element<'a, Message>> {
        let slot = Slot {
            component: component.id,
            step: Some(at),
        };
        Some(match step {
            Step::App { id } => self.app_view(slot, id),
            Step::Command { script, shell } => self.script_view(component, slot, script, *shell),
            Step::Website { url } => self.website_view(component, slot, url),
            Step::Shortcut(shortcut) => self.shortcut_view(component, slot, shortcut),
            Step::Text { text, enter } => self.text_view(component, slot, text, *enter),
            Step::Page { page } => self.page_view(component, slot, *page),
            Step::Mute | Step::Microphone | Step::PlayPause => return None,
            Step::Wait { tenths } => {
                let pills = WAITS.map(|(each, name)| {
                    let wait = slot.filled(component, Step::Wait { tenths: each });
                    pill(name, each == *tenths, self.palette, change(wait, None))
                });
                row![Row::from_iter(pills), style::note("s", self.palette)]
                    .spacing(space::XS)
                    .align_y(Alignment::Center)
                    .into()
            }
        })
    }

    fn script_view<'a>(
        &'a self,
        component: &'a Component,
        slot: Slot,
        script: &'a str,
        shell: Shell,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let input = style::input("notify-send Hello", script, false, palette, move |script| {
            let field = slot.field(Field::Script(component.id));
            let step = Step::Command { script, shell };
            change(slot.filled(component, step), Some(field))
        });
        let shells = SHELLS.map(|(each, name, _)| {
            let script = script.to_owned();
            let step = Step::Command {
                script,
                shell: each,
            };
            let choose = change(slot.filled(component, step), None);
            pill(name, each == shell, palette, choose)
        });
        column![input.font(Font::MONOSPACE), Row::from_iter(shells)]
            .spacing(space::XS)
            .into()
    }
}
