//! What lies over the picture of a page: empty cells, the selection, and the pointer that drags
//! and resizes components.

use iced::keyboard::{self, Key, key::Named};
use iced::widget::canvas::{self, Action, Event, Frame, Geometry, Path, Stroke};
use iced::{Color, Point, Rectangle, Renderer, Theme, mouse, window};
use temoto_deck::{Area, ComponentId, Placement};
use temoto_ui::Palette;

use super::geometry::{Cells, Sides, moved, stretched};

const REACH: f32 = 9.0;
const HANDLE: f32 = 4.5;
/// The corners of a tile on the phone.
pub const CORNER: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    Selected(Option<ComponentId>),
    /// Where the component would go if it were let go now.
    Dragged(ComponentId, Area),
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
    pub selected: Option<ComponentId>,
    pub target: Option<Target>,
    pub is_carrying: bool,
    pub palette: Palette,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Drag {
    component: ComponentId,
    start: Point,
    from: Area,
    to: Area,
    /// Those that are pulled, or none to move all of it.
    sides: Sides,
}

#[derive(Debug, Default)]
pub struct Held {
    drag: Option<Drag>,
    over: Option<(u8, u8)>,
}

impl Board {
    fn at(&self, point: Point) -> Option<&Placement> {
        self.placements
            .iter()
            .find(|placement| self.cells.bounds(placement.area).contains(point))
    }

    fn selection(&self) -> Option<&Placement> {
        self.placements
            .iter()
            .find(|placement| Some(placement.component) == self.selected)
    }

    fn sides_at(&self, point: Point) -> Option<(&Placement, Sides)> {
        let selection = self.selection()?;
        let sides = Sides::near(point, self.cells.bounds(selection.area), REACH);
        sides.any().then_some((selection, sides))
    }

    fn press(&self, held: &mut Held, point: Point) -> Touch {
        let (placement, sides) = match self.sides_at(point) {
            Some((placement, sides)) => (placement, sides),
            None => match self.at(point) {
                Some(placement) => (placement, Sides::default()),
                None => return Touch::Selected(None),
            },
        };
        held.drag = Some(Drag {
            component: placement.component,
            start: point,
            from: placement.area,
            to: placement.area,
            sides,
        });
        Touch::Selected(Some(placement.component))
    }

    fn follow(&self, held: &mut Held, point: Point) -> Option<Touch> {
        if let Some(drag) = &mut held.drag {
            let steps = self.cells.steps(point - drag.start);
            let grid = self.cells.grid();
            let to = if drag.sides.any() {
                stretched(grid, drag.from, drag.sides, steps)
            } else {
                moved(grid, drag.from, steps)
            };
            let has_changed = to != drag.to;
            drag.to = to;
            return has_changed.then_some(Touch::Dragged(drag.component, to));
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
                Some(self.press(held, point?))
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => self.follow(held, point?),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                held.drag.take().map(|_| Touch::Released)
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
        if let Some(target) = self.target {
            self.draw_target(&mut frame, target);
        }
        if let Some(selection) = self.selection() {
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
            return pointer_for(drag.sides, true);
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

    fn board(selected: Option<ComponentId>) -> Board {
        let screen = Screen::new(400, 840, Orientation::Portrait);
        Board {
            cells: Cells::new(screen, Grid::new(4, 7).unwrap(), 1.0),
            placements: vec![Placement {
                component: ComponentId(7),
                area: Area::new(1, 1, 1, 1),
            }],
            selected,
            target: None,
            is_carrying: false,
            palette: Palette::DARK,
        }
    }

    #[test]
    fn a_component_is_dragged_by_its_middle() {
        let board = board(None);
        let mut held = Held::default();
        let start = board.cells.bounds(Area::new(1, 1, 1, 1)).center();
        let to = board.cells.bounds(Area::new(2, 3, 1, 1)).center();
        let mut respond = |event, point| board.respond(&mut held, event, Some(point));
        let id = ComponentId(7);
        assert_eq!(respond(&PRESS, start), Some(Touch::Selected(Some(id))));
        assert_eq!(respond(&MOVE, start), None);
        assert_eq!(
            respond(&MOVE, to),
            Some(Touch::Dragged(id, Area::new(2, 3, 1, 1)))
        );
        assert_eq!(respond(&MOVE, to), None, "only changes are told");
        assert_eq!(respond(&RELEASE, to), Some(Touch::Released));
        assert_eq!(respond(&RELEASE, to), None);
    }

    #[test]
    fn a_selected_component_is_resized_by_its_edge() {
        let board = board(Some(ComponentId(7)));
        let mut held = Held::default();
        let bounds = board.cells.bounds(Area::new(1, 1, 1, 1));
        let edge = Point::new(bounds.x + bounds.width, bounds.center_y());
        let to = board.cells.bounds(Area::new(2, 1, 1, 1)).center();
        board.respond(&mut held, &PRESS, Some(edge));
        assert_eq!(
            board.respond(&mut held, &MOVE, Some(to)),
            Some(Touch::Dragged(ComponentId(7), Area::new(1, 1, 2, 1)))
        );
    }

    #[test]
    fn an_empty_cell_deselects_and_carrying_tells_the_cell() {
        let mut board = board(Some(ComponentId(7)));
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
