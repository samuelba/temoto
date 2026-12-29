//! What the user does to the deck: dragging, carrying, typing and picking colors.

use iced::Task;
use temoto_deck::{Area, Component, ComponentId, Heat, Kind, Placement, Rgb, Style, Theme};
use temoto_ui::hsv::Hsv;

use super::app::{App, Carried, Carry, Dialog, Message};
use super::board::{self, Dragged, Target};
use super::draft::{Draft, Edit, Field, Note};
use super::geometry::{Room, Sides, moved, stretched};
use super::source;
use super::tile::{Pose, parse_duration};

impl App {
    pub fn edit(&mut self, edit: Edit) -> Task<Message> {
        let Some(draft) = &mut self.draft else {
            return Task::none();
        };
        let result = draft.edit(edit);
        self.may_discard = false;
        let told = match result {
            Ok(None) => {
                self.toast = None;
                Task::none()
            }
            Ok(Some(Note::Lost(text) | Note::Imported(text))) => self.toast(text, false, true),
            Ok(Some(Note::PageFull(count))) => {
                let what = match count {
                    1 => "The new component is".to_owned(),
                    count => format!("{count} new components are"),
                };
                let text = format!("This page is full. {what} under “Yours”.");
                self.toast(text, false, false)
            }
            Err(error) => self.warn(format!("That does not work: {error}.")),
        };
        Task::batch([told, self.draw_deck(), self.save()])
    }

    /// Goes somewhere in the deck or its history, which closes what was open for the selection.
    pub fn change_draft(&mut self, change: impl FnOnce(&mut Draft)) -> Task<Message> {
        let Some(draft) = &mut self.draft else {
            return Task::none();
        };
        change(draft);
        self.color = None;
        self.typed = None;
        self.drag = None;
        self.toast = None;
        Task::batch([self.draw_deck(), self.save()])
    }

    pub fn with_selected(&mut self, edit: impl FnOnce(Vec<ComponentId>) -> Edit) -> Task<Message> {
        let selected = self.draft.as_ref().map(Draft::selected_ids);
        let ids: Vec<_> = selected.into_iter().flatten().copied().collect();
        if ids.is_empty() {
            return Task::none();
        }
        self.edit(edit(ids))
    }

    /// Only for what is selected and on the page.
    pub fn with_placed(&mut self, edit: impl FnOnce(Vec<ComponentId>) -> Edit) -> Task<Message> {
        let placed = self.placed();
        if placed.is_empty() {
            return Task::none();
        }
        let ids = placed.iter().map(|placement| placement.component);
        self.edit(edit(ids.collect()))
    }

    /// Keeps what is selected to paste it. Without a selection, what was copied before stays.
    pub fn copy(&mut self) {
        let copied = self.draft.as_ref().and_then(Draft::copied);
        self.clip = copied.or_else(|| self.clip.take());
    }

    pub fn paste(&mut self) -> Task<Message> {
        match self.clip.clone() {
            Some(clip) => self.edit(Edit::Paste(clip)),
            None => Task::none(),
        }
    }

    /// What is selected and on the page.
    pub fn placed(&self) -> Vec<Placement> {
        let Some(draft) = &self.draft else {
            return Vec::new();
        };
        let placements = draft.page().placements.iter().copied();
        placements
            .filter(|placement| draft.selected_ids().contains(&placement.component))
            .collect()
    }

    pub fn nudge(&mut self, by: (i16, i16), resizes: bool) -> Task<Message> {
        let Some(draft) = &self.draft else {
            return Task::none();
        };
        let grid = draft.profile().grid;
        let placed = self.placed();
        let (id, area) = match placed.as_slice() {
            [] => return Task::none(),
            [one] => (one.component, one.area),
            _ if resizes => return Task::none(),
            several => {
                let room = Room::of(grid, several.iter().map(|placement| placement.area));
                return self.edit(Edit::Shift(room.clamp(by)));
            }
        };
        let to = if resizes {
            let sides = Sides {
                right: true,
                bottom: true,
                ..Sides::default()
            };
            stretched(grid, area, sides, by)
        } else {
            moved(grid, area, by)
        };
        self.edit(Edit::Arrange(id, to))
    }

    pub fn touch_board(&mut self, touch: board::Touch) -> Task<Message> {
        match touch {
            board::Touch::Selected(id) => {
                let is_same = |draft: &Draft| draft.selected_ids().iter().copied().eq(id);
                if self.draft.as_ref().is_some_and(is_same) {
                    return Task::none();
                }
                self.change_draft(|draft| draft.select(id))
            }
            board::Touch::Toggled(id) => self.change_draft(|draft| draft.toggle(id)),
            board::Touch::Dragged(dragged) => {
                self.drag = Some(dragged);
                Task::none()
            }
            board::Touch::Released => match self.drag.take() {
                Some(Dragged::One(id, area)) => self.edit(Edit::Arrange(id, area)),
                Some(Dragged::All(by)) => self.edit(Edit::Shift(by)),
                None => Task::none(),
            },
            board::Touch::Canceled => {
                self.drag = None;
                Task::none()
            }
            board::Touch::CarriedOver(over) => {
                if let Some(carry) = &mut self.carry {
                    carry.over = over;
                }
                Task::none()
            }
        }
    }

    pub fn carry(&mut self, what: Carried, touch: source::Touch) -> Task<Message> {
        match touch {
            source::Touch::Clicked => self.put(what, None),
            source::Touch::PickedUp(at) => {
                self.carry = Some(Carry {
                    what,
                    at,
                    over: None,
                });
                Task::none()
            }
            source::Touch::Carried(at) => {
                if let Some(carry) = &mut self.carry {
                    carry.at = at;
                }
                Task::none()
            }
            source::Touch::Dropped => {
                let target = self.carry_target();
                let was_over = self.carry.take().and_then(|carry| carry.over);
                let is_shown = matches!(what, Carried::Yours(id) if self.shows(id));
                match target {
                    Some(_) if is_shown => self.put(what, None),
                    Some(target) if target.fits => self.put(what, Some(target.area)),
                    _ if was_over.is_some() => {
                        self.warn("There is no room for it there.".to_owned())
                    }
                    _ => Task::none(),
                }
            }
            source::Touch::Canceled => {
                self.carry = None;
                Task::none()
            }
        }
    }

    /// Adds something to the page. What it shows already is only selected.
    fn put(&mut self, what: Carried, area: Option<Area>) -> Task<Message> {
        match what {
            Carried::New(kind) => {
                let needs_app = matches!(kind, Kind::App { .. });
                let added = self.edit(Edit::Create(kind, area));
                let id = self
                    .draft
                    .as_ref()
                    .and_then(Draft::selected)
                    .map(|component| component.id);
                self.color = None;
                match id {
                    Some(id) if needs_app => {
                        Task::batch([added, self.update(Message::ChooseApp(id.into()))])
                    }
                    _ => added,
                }
            }
            Carried::Yours(id) => {
                let is_shown = self.shows(id);
                let selected = self.change_draft(|draft| draft.select(Some(id)));
                match area {
                    Some(_) if !is_shown => {
                        Task::batch([selected, self.edit(Edit::Place(id, area))])
                    }
                    _ => selected,
                }
            }
        }
    }

    pub fn shows(&self, id: ComponentId) -> bool {
        self.draft.as_ref().is_some_and(|draft| {
            let placements = &draft.page().placements;
            placements.iter().any(|placement| placement.component == id)
        })
    }

    /// Where what is dragged would go, and whether it can.
    pub fn drag_targets(&self, dragged: Dragged, fits: bool) -> Vec<Target> {
        let areas = match dragged {
            Dragged::One(_, area) => vec![area],
            Dragged::All(by) => {
                let placed = self.placed().into_iter();
                placed
                    .filter_map(|placement| placement.area.shifted(by))
                    .collect()
            }
        };
        areas
            .into_iter()
            .map(|area| Target { area, fits })
            .collect()
    }

    /// Where the carried component would go.
    pub fn carry_target(&self) -> Option<Target> {
        let (carry, draft) = (self.carry.as_ref()?, self.draft.as_ref()?);
        let (column, row) = carry.over?;
        let kind = match &carry.what {
            Carried::New(kind) => kind,
            Carried::Yours(id) => &draft.deck().component(*id)?.kind,
        };
        let is_shown = matches!(carry.what, Carried::Yours(id) if self.shows(id));
        let grid = draft.profile().grid;
        let size = grid.scaled(kind.default_size());
        let spot = draft.page().spot_around(grid, column, row, size);
        Some(match spot {
            Some(area) if !is_shown => Target { area, fits: true },
            _ => Target {
                area: Area::new(column, row, 1, 1),
                fits: false,
            },
        })
    }

    pub fn typed(&mut self, field: Field, text: String) -> Task<Message> {
        let edit = match field {
            Field::Seconds(_) => self.timed(field, &text),
            // Only counts once the user says so.
            Field::StatusScript(_) => None,
            Field::HeatFrom(_, index) => self.heated_from(field, index, &text),
            _ => {
                let color = color_in(&text);
                if let Some(Rgb(channels)) = color {
                    self.color = Some((field, Hsv::from_rgb(channels)));
                }
                color.and_then(|color| self.colored(field, Some(color)))
            }
        };
        self.typed = Some((field, text));
        edit.map_or_else(Task::none, |edit| self.edit(edit))
    }

    fn timed(&self, field: Field, text: &str) -> Option<Edit> {
        let component = self.draft.as_ref()?.selected()?.clone();
        let Kind::Countdown { notify, sound, .. } = component.kind else {
            return None;
        };
        let kind = Kind::Countdown {
            seconds: parse_duration(text)?,
            notify,
            sound,
        };
        Some(Edit::Change(Component { kind, ..component }, Some(field)))
    }

    /// The change that lets a background begin at another temperature.
    fn heated_from(&self, field: Field, index: usize, text: &str) -> Option<Edit> {
        let draft = self.draft.as_ref()?;
        let component = draft.selected()?.clone();
        let celsius = draft.profile().temperature.celsius(degrees_in(text)?);
        let style = with_heat(&component.style, index, |heat| {
            Some(Heat::new(celsius, heat.background))
        })?;
        Some(Edit::Change(Component { style, ..component }, Some(field)))
    }

    /// How to show a component while one of its colors is set, so that the color is seen. What is
    /// typed comes first, as opening a color ends the typing.
    pub fn posed(&self) -> Option<(ComponentId, Pose)> {
        let color = self.color.map(|(field, _)| field);
        let typed = self.typed.as_ref().map(|(field, _)| *field);
        match typed.or(color)? {
            Field::Heat(id, index) | Field::HeatFrom(id, index) => Some((id, Pose::Heated(index))),
            Field::OnBackground(id) | Field::OnForeground(id) => Some((id, Pose::On)),
            _ => None,
        }
    }

    pub fn pick_color(&mut self, field: Field, hsv: Hsv) -> Task<Message> {
        self.color = Some((field, hsv));
        self.typed = None;
        match self.colored(field, Some(Rgb(hsv.to_rgb()))) {
            Some(edit) => self.edit(edit),
            None => Task::none(),
        }
    }

    /// Goes back to the usual color. A background of a temperature has none, and goes.
    pub fn clear_color(&mut self, field: Field) -> Task<Message> {
        self.color = None;
        self.typed = None;
        match self.colored(field, None) {
            Some(edit) => self.edit(edit),
            None => Task::none(),
        }
    }

    /// The change that gives a field a color, or its usual one.
    fn colored(&self, field: Field, color: Option<Rgb>) -> Option<Edit> {
        let draft = self.draft.as_ref()?;
        // Going back to the usual color is a step of its own to undo.
        let typing = color.map(|_| field);
        if let Field::Accent(_) = field {
            let theme = Theme {
                accent: color,
                ..draft.profile().theme
            };
            return Some(Edit::SetTheme(theme, typing));
        }
        if let Field::Backgrounds | Field::Foregrounds = field {
            let painted = draft.selection().map(|component| {
                let style = component.style.clone();
                let style = match field {
                    Field::Backgrounds => with_background(style, color),
                    _ => with_foreground(style, color),
                };
                Component {
                    style,
                    ..component.clone()
                }
            });
            return Some(Edit::ChangeAll(painted.collect(), typing));
        }
        let component = draft.selected()?.clone();
        let style = match field {
            Field::Background(_) => with_background(component.style, color),
            Field::Foreground(_) => with_foreground(component.style, color),
            Field::OnBackground(_) => Style {
                on_background: color,
                ..component.style
            },
            Field::OnForeground(_) => Style {
                on_foreground: color,
                ..component.style
            },
            Field::Heat(_, index) => with_heat(&component.style, index, |heat| {
                color.map(|background| Heat { background, ..heat })
            })?,
            _ => return None,
        };
        Some(Edit::Change(Component { style, ..component }, typing))
    }

    /// Draws the icons that an open list of apps needs.
    pub fn draw_dialog(&mut self) -> Task<Message> {
        match self.dialog {
            Some(Dialog::Apps(..)) => self.pictures.draw_apps().map(Message::Drawn),
            _ => Task::none(),
        }
    }
}

fn with_background(style: Style, background: Option<Rgb>) -> Style {
    Style {
        background,
        ..style
    }
}

fn with_foreground(style: Style, foreground: Option<Rgb>) -> Style {
    Style {
        foreground,
        ..style
    }
}

/// The style with one of its backgrounds of a temperature changed, or without it.
fn with_heat(
    style: &Style,
    index: usize,
    change: impl FnOnce(Heat) -> Option<Heat>,
) -> Option<Style> {
    let changed = change(*style.heat.get(index)?);
    let (before, after) = (&style.heat[..index], &style.heat[index + 1..]);
    Some(Style {
        heat: before
            .iter()
            .copied()
            .chain(changed)
            .chain(after.iter().copied())
            .collect(),
        ..style.clone()
    })
}

/// Reads whole degrees, of any unit.
pub fn degrees_in(text: &str) -> Option<f32> {
    let degrees: i16 = text.trim().parse().ok()?;
    (-999..=999).contains(&degrees).then(|| f32::from(degrees))
}

/// Reads a color with or without its `#`.
pub fn color_in(text: &str) -> Option<Rgb> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    format!("#{digits}").parse().ok()
}
