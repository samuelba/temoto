//! What the user does to the deck: dragging, carrying, typing and picking colors.

use iced::Task;
use temoto_deck::{Area, Component, ComponentId, Kind, Rgb, Style, Theme};
use temoto_ui::hsv::Hsv;

use super::app::{App, Carried, Carry, Dialog, Message};
use super::board::{self, Target};
use super::draft::{Draft, Edit, Field, Note};
use super::geometry::{Sides, moved, stretched};
use super::source;
use super::tile::parse_duration;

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
            Ok(Some(Note::Lost(text))) => self.toast(text, false, true),
            Ok(Some(Note::PageFull)) => {
                let text = "This page is full. The new component is under “Yours”.";
                self.toast(text.to_owned(), false, false)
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

    pub fn with_selected(&mut self, edit: impl FnOnce(ComponentId) -> Edit) -> Task<Message> {
        let selected = self.draft.as_ref().and_then(Draft::selected);
        match selected.map(|component| component.id) {
            Some(id) => self.edit(edit(id)),
            None => Task::none(),
        }
    }

    /// Only for a selected component that is on the page.
    pub fn with_placed(&mut self, edit: impl FnOnce(ComponentId) -> Edit) -> Task<Message> {
        match self.placed() {
            Some((id, _)) => self.edit(edit(id)),
            None => Task::none(),
        }
    }

    /// The selected component and where it is on the page.
    pub fn placed(&self) -> Option<(ComponentId, Area)> {
        let draft = self.draft.as_ref()?;
        let id = draft.selected()?.id;
        let placements = &draft.page().placements;
        let placement = placements
            .iter()
            .find(|placement| placement.component == id)?;
        Some((id, placement.area))
    }

    pub fn nudge(&mut self, by: (i16, i16), resizes: bool) -> Task<Message> {
        let (Some((id, area)), Some(draft)) = (self.placed(), &self.draft) else {
            return Task::none();
        };
        let grid = draft.profile().grid;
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
                let selected = self.draft.as_ref().and_then(Draft::selected);
                if selected.map(|component| component.id) == id {
                    return Task::none();
                }
                self.change_draft(|draft| draft.select(id))
            }
            board::Touch::Dragged(id, area) => {
                self.drag = Some((id, area));
                Task::none()
            }
            board::Touch::Released => match self.drag.take() {
                Some((id, area)) => self.edit(Edit::Arrange(id, area)),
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
                        Task::batch([added, self.update(Message::ChooseApp(id))])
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

    /// Where the carried component would go.
    pub fn carry_target(&self) -> Option<Target> {
        let (carry, draft) = (self.carry.as_ref()?, self.draft.as_ref()?);
        let (column, row) = carry.over?;
        let kind = match &carry.what {
            Carried::New(kind) => kind,
            Carried::Yours(id) => &draft.deck().component(*id)?.kind,
        };
        let is_shown = matches!(carry.what, Carried::Yours(id) if self.shows(id));
        let spot = draft
            .page()
            .spot_around(draft.profile().grid, column, row, kind.default_size());
        Some(match spot {
            Some(area) if !is_shown => Target { area, fits: true },
            _ => Target {
                area: Area::new(column, row, 1, 1),
                fits: false,
            },
        })
    }

    pub fn typed(&mut self, field: Field, text: String) -> Task<Message> {
        let edit = if let Field::Seconds(_) = field {
            self.timed(field, &text)
        } else {
            let color = color_in(&text);
            if let Some(Rgb(channels)) = color {
                self.color = Some((field, Hsv::from_rgb(channels)));
            }
            color.and_then(|color| self.colored(field, Some(color)))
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

    pub fn pick_color(&mut self, field: Field, hsv: Hsv) -> Task<Message> {
        self.color = Some((field, hsv));
        self.typed = None;
        match self.colored(field, Some(Rgb(hsv.to_rgb()))) {
            Some(edit) => self.edit(edit),
            None => Task::none(),
        }
    }

    /// Goes back to the usual color.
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
        let component = draft.selected()?.clone();
        let style = match field {
            Field::Background(_) => Style {
                background: color,
                ..component.style
            },
            Field::Foreground(_) => Style {
                foreground: color,
                ..component.style
            },
            _ => return None,
        };
        Some(Edit::Change(Component { style, ..component }, typing))
    }

    /// Draws the icons that an open list of apps needs.
    pub fn draw_dialog(&mut self) -> Task<Message> {
        match self.dialog {
            Some(Dialog::Apps(_)) => self.pictures.draw_apps().map(Message::Drawn),
            _ => Task::none(),
        }
    }
}

/// Reads a color with or without its `#`.
pub fn color_in(text: &str) -> Option<Rgb> {
    let digits = text.trim();
    let digits = digits.strip_prefix('#').unwrap_or(digits);
    format!("#{digits}").parse().ok()
}
