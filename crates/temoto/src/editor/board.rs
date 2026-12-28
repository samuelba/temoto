//! What lies over the picture of a page: empty cells, the selection, and the pointer that drags
//! and resizes components.

use std::collections::BTreeSet;

use iced::keyboard::{self, Key, Modifiers, key::Named};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Theme, mouse, window};
use temoto_deck::{Area, ComponentId, Placement};
use temoto_ui::Palette;

use super::geometry::{Cells, Room, Sides, moved, stretched};

const REACH: f32 = 9.0;
const HANDLE: f32 = 4.5;
/// The corners of a tile on the phone.
pub const CORNER: f32 = 16.0;

/// Where something goes if it is let go now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dragged {
    One(ComponentId, Area),
    /// Everything that is selected, by some columns and rows.
    All((i16, i16)),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    Selected(Option<ComponentId>),
    /// Joins those that are selected, or leaves them.
    Toggled(ComponentId),
    Dragged(Dragged),
    Released,
    Canceled,
    /// The cell under something that is carried from the library.
    CarriedOver(Option<(u8, u8)>),
}

/// Where something would go, and whether it can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub area: Area,
    pub fits: bool,
}

#[derive(Debug, Clone)]
pub struct Board {
    pub cells: Cells,
    pub placements: Vec<Placement>,
    pub selected: BTreeSet<ComponentId>,
    pub targets: Vec<Target>,
    pub is_carrying: bool,
    pub palette: Palette,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Grip {
    One {
        component: ComponentId,
        from: Area,
        to: Area,
        /// Those that are pulled, or none to move all of it.
        sides: Sides,
    },
    All {
        /// The one under the pointer, which alone is selected if nothing moves.
        pressed: ComponentId,
        room: Room,
        by: (i16, i16),
        has_moved: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Drag {
    start: Point,
    grip: Grip,
}

#[derive(Debug, Default)]
pub struct Held {
    drag: Option<Drag>,
    over: Option<(u8, u8)>,
    modifiers: Modifiers,
}

impl Board {
    fn at(&self, point: Point) -> Option<&Placement> {
        self.placements
            .iter()
            .find(|placement| self.cells.bounds(placement.area).contains(point))
    }

    fn selection(&self) -> impl Iterator<Item = &Placement> {
        let is_selected = |placement: &&Placement| self.selected.contains(&placement.component);
        self.placements.iter().filter(is_selected)
    }

    fn has_several(&self) -> bool {
        self.selected.len() > 1
    }

    fn sides_at(&self, point: Point) -> Option<(&Placement, Sides)> {
        if self.has_several() {
            return None;
        }
        let selection = self.selection().next()?;
        let sides = Sides::near(point, self.cells.bounds(selection.area), REACH);
        sides.any().then_some((selection, sides))
    }

    fn press(&self, held: &mut Held, point: Point) -> Option<Touch> {
        if held.modifiers.shift() || held.modifiers.command() {
            return Some(Touch::Toggled(self.at(point)?.component));
        }
        let (placement, sides) = match self.sides_at(point) {
            Some((placement, sides)) => (placement, sides),
            None => match self.at(point) {
                Some(placement) => (placement, Sides::default()),
                None => return Some(Touch::Selected(None)),
            },
        };
        let component = placement.component;
        let is_one_of_several = self.has_several() && self.selected.contains(&component);
        let grip = if is_one_of_several {
            Grip::All {
                pressed: component,
                room: Room::of(
                    self.cells.grid(),
                    self.selection().map(|placement| placement.area),
                ),
                by: (0, 0),
                has_moved: false,
            }
        } else {
            Grip::One {
                component,
                from: placement.area,
                to: placement.area,
                sides,
            }
        };
        held.drag = Some(Drag { start: point, grip });
        (!is_one_of_several).then_some(Touch::Selected(Some(component)))
    }

    fn follow(&self, held: &mut Held, point: Point) -> Option<Touch> {
        if let Some(drag) = &mut held.drag {
            let steps = self.cells.steps(point - drag.start);
            let grid = self.cells.grid();
            let (has_changed, dragged) = match &mut drag.grip {
                Grip::One {
                    component,
                    from,
                    to,
                    sides,
                } => {
                    let area = if sides.any() {
                        stretched(grid, *from, *sides, steps)
                    } else {
                        moved(grid, *from, steps)
                    };
                    let before = std::mem::replace(to, area);
                    (before != area, Dragged::One(*component, area))
                }
                Grip::All {
                    room,
                    by,
                    has_moved,
                    ..
                } => {
                    let steps = room.clamp(steps);
                    let before = std::mem::replace(by, steps);
                    *has_moved |= before != steps;
                    (before != steps, Dragged::All(steps))
                }
            };
            return has_changed.then_some(Touch::Dragged(dragged));
        }
        if !self.is_carrying {
            return None;
        }
        let over = self.cells.cell_at(point);
        let has_changed = over != held.over;
        held.over = over;
        has_changed.then_some(Touch::CarriedOver(over))
    }

    fn respond(&self, held: &mut Held, event: &Event, point: Option<Point>) -> Option<Touch> {
        if !self.is_carrying && held.drag.is_none() {
            held.over = None;
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                self.press(held, point?)
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => self.follow(held, point?),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                Some(match held.drag.take()?.grip {
                    Grip::All {
                        pressed,
                        has_moved: false,
                        ..
                    } => Touch::Selected(Some(pressed)),
                    _ => Touch::Released,
                })
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                held.modifiers = *modifiers;
                None
            }
            Event::Window(window::Event::Unfocused)
            | Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }) => held.drag.take().map(|_| Touch::Canceled),
            _ => None,
        }
    }

    fn draw_empty_cells(&self, frame: &mut Frame) {
        let grid = self.cells.grid();
        let cells = (0..grid.rows())
            .flat_map(|row| (0..grid.columns()).map(move |column| Area::new(column, row, 1, 1)));
        let empty = cells.filter(|cell| {
            self.placements
                .iter()
                .all(|placement| !placement.area.overlaps(*cell))
        });
        for cell in empty {
            let line = Stroke::default().with_color(self.palette.border);
            frame.stroke(&self.outline(cell, 0.0), line);
        }
    }

    fn outline(&self, area: Area, grown: f32) -> Path {
        let bounds = self.cells.bounds(area).expand(grown);
        let corner = CORNER * self.cells.scale + grown;
        Path::rounded_rectangle(bounds.position(), bounds.size(), corner.into())
    }

    fn draw_selection(&self, frame: &mut Frame, area: Area) {
        let accent = self.palette.accent;
        let line = Stroke::default().with_color(accent).with_width(2.0);
        frame.stroke(&self.outline(area, 2.0), line);
        if self.has_several() {
            return;
        }
        let bounds = self.cells.bounds(area).expand(2.0);
        let (right, bottom) = (bounds.x + bounds.width, bounds.y + bounds.height);
        for handle in [
            Point::new(bounds.center_x(), bounds.y),
            Point::new(bounds.center_x(), bottom),
            Point::new(bounds.x, bounds.center_y()),
            Point::new(right, bounds.center_y()),
        ] {
            let dot = Path::circle(handle, HANDLE);
            frame.fill(&dot, Color::WHITE);
            frame.stroke(&dot, line);
        }
    }

    fn draw_target(&self, frame: &mut Frame, target: Target) {
        let color = if target.fits {
            self.palette.accent
        } else {
            self.palette.danger
        };
        let shape = self.outline(target.area, 0.0);
        frame.fill(&shape, color.scale_alpha(0.22));
        let line = Stroke::default().with_color(color).with_width(2.0);
        frame.stroke(&shape, line);
    }
}

impl canvas::Program<Touch> for Board {
    type State = Held;

    fn update(
        &self,
        held: &mut Held,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<Touch>> {
        let is_press = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(_)));
        let point = if is_press {
            cursor.position_in(bounds)
        } else {
            cursor.position_from(bounds.position())
        };
        self.respond(held, event, point).map(Action::publish)
    }

    fn draw(
        &self,
        _held: &Held,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        self.draw_empty_cells(&mut frame);
        for target in &self.targets {
            self.draw_target(&mut frame, *target);
        }
        for selection in self.selection() {
            self.draw_selection(&mut frame, selection.area);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        held: &Held,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if let Some(drag) = held.drag {
            let sides = match drag.grip {
                Grip::One { sides, .. } => sides,
                Grip::All { .. } => Sides::default(),
            };
            return pointer_for(sides, true);
        }
        let Some(point) = cursor.position_in(bounds) else {
            return mouse::Interaction::None;
        };
        if let Some((_, sides)) = self.sides_at(point) {
            pointer_for(sides, false)
        } else if self.at(point).is_some() {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::None
        }
    }
}

fn pointer_for(sides: Sides, is_held: bool) -> mouse::Interaction {
    let across = sides.left || sides.right;
    let down = sides.top || sides.bottom;
    match (across, down) {
        (true, true) if (sides.left && sides.top) || (sides.right && sides.bottom) => {
            mouse::Interaction::ResizingDiagonallyDown
        }
        (true, true) => mouse::Interaction::ResizingDiagonallyUp,
        (true, false) => mouse::Interaction::ResizingHorizontally,
        (false, true) => mouse::Interaction::ResizingVertically,
        (false, false) if is_held => mouse::Interaction::Grabbing,
        (false, false) => mouse::Interaction::Grab,
    }
}

#[cfg(test)]
mod tests {
    use temoto_deck::{Grid, Orientation};

    use super::super::geometry::Screen;
    use super::*;

    const PRESS: Event = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    const RELEASE: Event = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    const MOVE: Event = Event::Mouse(mouse::Event::CursorMoved {
        position: Point::ORIGIN,
    });

    fn board(selected: &[u32]) -> Board {
        let screen = Screen::new(400, 840, Orientation::Portrait);
        Board {
            cells: Cells::new(screen, Grid::new(4, 7).unwrap(), 1.0),
            placements: vec![
                Placement {
                    component: ComponentId(7),
                    area: Area::new(1, 1, 1, 1),
                },
                Placement {
                    component: ComponentId(8),
                    area: Area::new(2, 1, 1, 1),
                },
            ],
            selected: selected.iter().copied().map(ComponentId).collect(),
            targets: Vec::new(),
            is_carrying: false,
            palette: Palette::DARK,
        }
    }

    #[test]
    fn a_component_is_dragged_by_its_middle() {
        let board = board(&[]);
        let mut held = Held::default();
        let start = board.cells.bounds(Area::new(1, 1, 1, 1)).center();
        let to = board.cells.bounds(Area::new(2, 3, 1, 1)).center();
        let mut respond = |event, point| board.respond(&mut held, event, Some(point));
        let id = ComponentId(7);
        assert_eq!(respond(&PRESS, start), Some(Touch::Selected(Some(id))));
        assert_eq!(respond(&MOVE, start), None);
        assert_eq!(
            respond(&MOVE, to),
            Some(Touch::Dragged(Dragged::One(id, Area::new(2, 3, 1, 1))))
        );
        assert_eq!(respond(&MOVE, to), None, "only changes are told");
        assert_eq!(respond(&RELEASE, to), Some(Touch::Released));
        assert_eq!(respond(&RELEASE, to), None);
    }

    #[test]
    fn a_selected_component_is_resized_by_its_edge() {
        let board = board(&[7]);
        let mut held = Held::default();
        let bounds = board.cells.bounds(Area::new(1, 1, 1, 1));
        let edge = Point::new(bounds.x + bounds.width, bounds.center_y());
        let to = board.cells.bounds(Area::new(2, 1, 1, 1)).center();
        board.respond(&mut held, &PRESS, Some(edge));
        assert_eq!(
            board.respond(&mut held, &MOVE, Some(to)),
            Some(Touch::Dragged(Dragged::One(
                ComponentId(7),
                Area::new(1, 1, 2, 1)
            )))
        );
    }

    #[test]
    fn several_components_are_dragged_by_one_of_them() {
        let board = board(&[7, 8]);
        let mut held = Held::default();
        let start = board.cells.bounds(Area::new(1, 1, 1, 1)).center();
        let beyond = board.cells.bounds(Area::new(3, 3, 1, 1)).center();
        let mut respond = |event, point| board.respond(&mut held, event, Some(point));
        assert_eq!(respond(&PRESS, start), None, "all stay selected");
        let dragged = Touch::Dragged(Dragged::All((1, 2)));
        assert_eq!(respond(&MOVE, beyond), Some(dragged), "no further than all");
        assert_eq!(respond(&RELEASE, beyond), Some(Touch::Released));

        assert_eq!(respond(&PRESS, start), None);
        let alone = Touch::Selected(Some(ComponentId(7)));
        assert_eq!(respond(&RELEASE, start), Some(alone), "a click is for one");
    }

    #[test]
    fn a_click_with_shift_or_ctrl_adds_and_leaves_out() {
        let board = board(&[7]);
        let point = board.cells.bounds(Area::new(2, 1, 1, 1)).center();
        let empty = board.cells.bounds(Area::new(3, 5, 1, 1)).center();
        for modifiers in [Modifiers::SHIFT, Modifiers::COMMAND] {
            let mut held = Held::default();
            let mut respond = |event, point| board.respond(&mut held, event, Some(point));
            let changed = Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers));
            assert_eq!(respond(&changed, point), None);
            let toggled = Touch::Toggled(ComponentId(8));
            assert_eq!(respond(&PRESS, point), Some(toggled));
            assert_eq!(respond(&RELEASE, point), None);
            assert_eq!(respond(&PRESS, empty), None, "a miss loses nothing");
        }
    }

    #[test]
    fn an_empty_cell_deselects_and_carrying_tells_the_cell() {
        let mut board = board(&[7]);
        let mut held = Held::default();
        let empty = board.cells.bounds(Area::new(3, 5, 1, 1)).center();
        let pressed = board.respond(&mut held, &PRESS, Some(empty));
        assert_eq!(pressed, Some(Touch::Selected(None)));
        assert_eq!(board.respond(&mut held, &MOVE, Some(empty)), None);
        board.is_carrying = true;
        let over = board.respond(&mut held, &MOVE, Some(empty));
        assert_eq!(over, Some(Touch::CarriedOver(Some((3, 5)))));
        let outside = board.respond(&mut held, &MOVE, Some(Point::new(-50.0, 0.0)));
        assert_eq!(outside, Some(Touch::CarriedOver(None)));
    }
}
