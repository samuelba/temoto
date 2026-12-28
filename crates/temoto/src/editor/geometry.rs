//! Where things are on the picture of the phone, and where they go when they are dragged. The
//! measures are those of the Android app.

use iced::{Point, Rectangle, Size, Vector};
use temoto_deck::{Area, Grid, Orientation};

const EDGE: f32 = 12.0;
/// Between cells, unless a fine grid leaves less room: a gap is never wider than a cell.
const GAP: f32 = 10.0;
/// The bar with the page dots.
pub const BAR: f32 = 40.0;
const LARGEST_SCALE: f32 = 1.4;

/// The screen of a phone in density-independent pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen(pub Size);

impl Screen {
    /// A phone reports its sides as it is held at that moment.
    pub fn new(width: u16, height: u16, orientation: Orientation) -> Self {
        let (short, long) = (width.min(height), width.max(height));
        let (short, long) = (f32::from(short.max(1)), f32::from(long.max(1)));
        Self(match orientation {
            Orientation::Portrait => Size::new(short, long),
            Orientation::Landscape => Size::new(long, short),
        })
    }

    pub fn is_wide(self) -> bool {
        self.0.width > self.0.height
    }

    /// How much larger it is drawn to fill `room`.
    pub fn scale_in(self, room: Size) -> f32 {
        (room.width / self.0.width)
            .min(room.height / self.0.height)
            .clamp(0.1, LARGEST_SCALE)
    }

    fn page(self) -> Size {
        if self.is_wide() {
            Size::new(self.0.width - BAR, self.0.height)
        } else {
            Size::new(self.0.width, self.0.height - BAR)
        }
    }
}

/// The cells of a page, on a picture of the phone at some scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cells {
    grid: Grid,
    cell: Size,
    gap: f32,
    pub scale: f32,
}

impl Cells {
    pub fn new(screen: Screen, grid: Grid, scale: f32) -> Self {
        let page = screen.page();
        let (columns, rows) = (f32::from(grid.columns()), f32::from(grid.rows()));
        let room = Size::new(page.width - 2.0 * EDGE, page.height - 2.0 * EDGE);
        let gap = GAP
            .min(room.width / (2.0 * columns - 1.0))
            .min(room.height / (2.0 * rows - 1.0))
            .max(0.0);
        let width = (room.width + gap) / columns - gap;
        let height = (room.height + gap) / rows - gap;
        Self {
            grid,
            cell: Size::new(width.max(1.0), height.max(1.0)),
            gap,
            scale,
        }
    }

    /// The size of an area on the phone.
    pub fn size(&self, area: Area) -> Size {
        let side = |cell: f32, count: u8| (cell + self.gap) * f32::from(count) - self.gap;
        Size::new(
            side(self.cell.width, area.width),
            side(self.cell.height, area.height),
        )
    }

    /// Where an area is on the picture.
    pub fn bounds(&self, area: Area) -> Rectangle {
        let corner = Point::new(
            EDGE + (self.cell.width + self.gap) * f32::from(area.column),
            EDGE + (self.cell.height + self.gap) * f32::from(area.row),
        );
        Rectangle::new(corner, self.size(area)) * self.scale
    }

    /// The cell at, or nearest to, a point inside the grid.
    pub fn cell_at(&self, point: Point) -> Option<(u8, u8)> {
        let step = self.step();
        let start = EDGE * self.scale;
        let half_gap = self.gap * self.scale / 2.0;
        let index = |offset: f32, step: f32, count: u8| {
            let index = ((offset + half_gap) / step).floor();
            (0..count).find(|&cell| (f32::from(cell) - index).abs() < 0.5)
        };
        Some((
            index(point.x - start, step.width, self.grid.columns())?,
            index(point.y - start, step.height, self.grid.rows())?,
        ))
    }

    /// How many cells a pointer moved.
    #[expect(clippy::cast_possible_truncation, reason = "a page has few cells")]
    pub fn steps(&self, moved: Vector) -> (i16, i16) {
        let step = self.step();
        (
            (moved.x / step.width).round() as i16,
            (moved.y / step.height).round() as i16,
        )
    }

    fn step(&self) -> Size {
        Size::new(self.cell.width + self.gap, self.cell.height + self.gap) * self.scale
    }

    pub fn grid(&self) -> Grid {
        self.grid
    }
}

/// The sides of a component that follow the pointer when it is resized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[expect(clippy::struct_excessive_bools, reason = "a corner is two sides")]
pub struct Sides {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl Sides {
    pub fn any(self) -> bool {
        self.left || self.right || self.top || self.bottom
    }

    /// The sides within reach of a point, on the edge of a selected component.
    pub fn near(point: Point, bounds: Rectangle, reach: f32) -> Self {
        if !bounds.expand(reach).contains(point) {
            return Self::default();
        }
        // A small component keeps room in its middle to be dragged by.
        let inside = |side: f32| reach.min(side / 4.0);
        let (across, down) = (inside(bounds.width), inside(bounds.height));
        Self {
            left: point.x < bounds.x + across,
            right: point.x > bounds.x + bounds.width - across,
            top: point.y < bounds.y + down,
            bottom: point.y > bounds.y + bounds.height - down,
        }
    }
}

/// `area` moved by some cells, as far as the page goes.
pub fn moved(grid: Grid, area: Area, (columns, rows): (i16, i16)) -> Area {
    let slide = |start: u8, by: i16, length: u8, count: u8| {
        between(i16::from(start) + by, 0, count.saturating_sub(length))
    };
    Area {
        column: slide(area.column, columns, area.width, grid.columns()),
        row: slide(area.row, rows, area.height, grid.rows()),
        ..area
    }
}

/// How far some areas can move together until one of them is at the edge of the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    columns: (i16, i16),
    rows: (i16, i16),
}

impl Room {
    pub fn of(grid: Grid, areas: impl IntoIterator<Item = Area>) -> Self {
        let within = |(low, high): (i16, i16), start: u8, length: u8, count: u8| {
            let start = i16::from(start);
            let left = i16::from(count) - start - i16::from(length);
            (low.max(-start), high.min(left.max(0)))
        };
        let all = (-i16::from(u8::MAX), i16::from(u8::MAX));
        let whole = Self {
            columns: all,
            rows: all,
        };
        areas.into_iter().fold(whole, |room, area| Self {
            columns: within(room.columns, area.column, area.width, grid.columns()),
            rows: within(room.rows, area.row, area.height, grid.rows()),
        })
    }

    pub fn clamp(self, (columns, rows): (i16, i16)) -> (i16, i16) {
        (
            columns.clamp(self.columns.0, self.columns.1),
            rows.clamp(self.rows.0, self.rows.1),
        )
    }
}

/// `area` with some of its sides moved, as far as the page goes and never to nothing.
pub fn stretched(grid: Grid, area: Area, sides: Sides, (columns, rows): (i16, i16)) -> Area {
    let stretch = |start: u8, length: u8, low: bool, high: bool, by: i16, count: u8| {
        let end = start + length;
        if low {
            let start = between(i16::from(start) + by, 0, end - 1);
            (start, end - start)
        } else if high {
            (
                start,
                between(i16::from(end) + by, start + 1, count) - start,
            )
        } else {
            (start, length)
        }
    };
    let (column, width) = stretch(
        area.column,
        area.width,
        sides.left,
        sides.right,
        columns,
        grid.columns(),
    );
    let (row, height) = stretch(
        area.row,
        area.height,
        sides.top,
        sides.bottom,
        rows,
        grid.rows(),
    );
    Area {
        column,
        row,
        width,
        height,
    }
}

fn between(value: i16, low: u8, high: u8) -> u8 {
    let value = value.clamp(i16::from(low), i16::from(high.max(low)));
    u8::try_from(value).unwrap_or(low)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(scale: f32) -> Cells {
        let screen = Screen::new(400, 840, Orientation::Portrait);
        Cells::new(screen, Grid::new(4, 7).unwrap(), scale)
    }

    #[test]
    fn a_screen_is_held_as_the_profile_wants_it() {
        let screen = Screen::new(840, 400, Orientation::Portrait);
        assert_eq!(screen.0, Size::new(400.0, 840.0));
        assert!(Screen::new(400, 840, Orientation::Landscape).is_wide());
        let scale = screen.scale_in(Size::new(1000.0, 420.0));
        assert!((scale - 0.5).abs() < f32::EPSILON);
    }

    #[test]
    fn cells_fill_the_page_whatever_their_shape() {
        let screen = Screen::new(400, 840, Orientation::Portrait);
        for (columns, rows) in [(4, 7), (1, 1), (12, 2), (2, 40)] {
            let cells = Cells::new(screen, Grid::new(columns, rows).unwrap(), 1.0);
            let all = cells.bounds(Area::new(0, 0, columns, rows));
            let edges = Point::new(EDGE, EDGE);
            assert!(all.position().distance(edges) < 0.01, "{all:?}");
            assert!((all.width - 376.0).abs() < 0.01, "{all:?}");
            assert!((all.height - 776.0).abs() < 0.01, "{all:?}");
        }
    }

    #[test]
    fn a_fine_grid_narrows_its_gaps_to_fit_the_page() {
        let screen = Screen::new(400, 840, Orientation::Portrait);
        let grid = Grid::new(64, 64).unwrap();
        let fine = Cells::new(screen, grid, 1.0);
        let all = fine.bounds(Area::new(0, 0, 64, 64));
        assert!((all.width - 376.0).abs() < 0.01, "{all:?}");
        assert!((all.height - 776.0).abs() < 0.01, "{all:?}");
        let one = fine.bounds(Area::new(0, 0, 1, 1));
        let next = fine.bounds(Area::new(1, 0, 1, 1));
        let gap = next.x - one.x - one.width;
        assert!(gap > 0.0 && (one.width - gap).abs() < 0.01, "{one:?} {gap}");
        let last = Area::new(63, 63, 1, 1);
        assert_eq!(fine.cell_at(fine.bounds(last).center()), Some((63, 63)));
    }

    #[test]
    fn a_point_finds_its_cell() {
        let cells = cells(0.5);
        for area in [Area::new(0, 0, 1, 1), Area::new(3, 6, 1, 1)] {
            let center = cells.bounds(area).center();
            assert_eq!(cells.cell_at(center), Some((area.column, area.row)));
        }
        assert_eq!(cells.cell_at(Point::new(-9.0, 5.0)), None);
        assert_eq!(cells.cell_at(Point::new(50.0, 900.0)), None);
    }

    #[test]
    fn dragging_moves_by_whole_cells_and_stops_at_the_edge() {
        let cells = cells(1.0);
        let grid = cells.grid();
        assert_eq!(cells.steps(Vector::new(40.0, -60.0)), (0, -1));
        let area = Area::new(1, 1, 2, 1);
        assert_eq!(moved(grid, area, (1, 2)), Area::new(2, 3, 2, 1));
        assert_eq!(moved(grid, area, (9, -9)), Area::new(2, 0, 2, 1));
    }

    #[test]
    fn stretching_moves_only_the_held_sides() {
        let grid = Grid::new(4, 7).unwrap();
        let area = Area::new(1, 1, 2, 2);
        let corner = Sides {
            right: true,
            bottom: true,
            ..Sides::default()
        };
        assert_eq!(stretched(grid, area, corner, (9, 1)), Area::new(1, 1, 3, 3));
        let left = Sides {
            left: true,
            ..Sides::default()
        };
        assert_eq!(stretched(grid, area, left, (-1, 5)), Area::new(0, 1, 3, 2));
        assert_eq!(stretched(grid, area, left, (9, 0)), Area::new(2, 1, 1, 2));
    }

    #[test]
    fn edges_and_corners_are_within_reach() {
        let bounds = Rectangle::new(Point::new(10.0, 10.0), Size::new(100.0, 100.0));
        let near = |x, y| Sides::near(Point::new(x, y), bounds, 8.0);
        assert!(!near(60.0, 60.0).any());
        assert!(!near(60.0, 130.0).any());
        let corner = near(112.0, 108.0);
        assert!(corner.right && corner.bottom && !corner.left && !corner.top);
    }

    #[test]
    fn areas_move_together_until_one_is_at_the_edge() {
        let grid = Grid::new(4, 7).unwrap();
        let room = Room::of(grid, [Area::new(1, 0, 1, 2), Area::new(2, 1, 1, 1)]);
        assert_eq!(room.clamp((5, -3)), (1, 0));
        assert_eq!(room.clamp((-5, 9)), (-1, 5));
        assert_eq!(room.clamp((1, 1)), (1, 1));
    }
}
