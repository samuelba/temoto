//! The grid of a page, in whole cells.

use serde::{Deserialize, Serialize};

/// How many cells a page has: between 1 and [`Grid::MAX_SIDE`] each way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Sides")]
pub struct Grid {
    columns: u8,
    rows: u8,
}

#[derive(Deserialize)]
struct Sides {
    columns: u8,
    rows: u8,
}

impl TryFrom<Sides> for Grid {
    type Error = GridError;

    fn try_from(sides: Sides) -> Result<Self, GridError> {
        Self::new(sides.columns, sides.rows)
    }
}

impl Grid {
    pub const MAX_SIDE: u8 = 64;
    /// Up to this many cells each way, a new component gets its default size.
    const COARSE_SIDE: u8 = 16;

    pub fn new(columns: u8, rows: u8) -> Result<Self, GridError> {
        let sides = 1..=Self::MAX_SIDE;
        if sides.contains(&columns) && sides.contains(&rows) {
            Ok(Self { columns, rows })
        } else {
            Err(GridError::BadGrid)
        }
    }

    pub const fn columns(self) -> u8 {
        self.columns
    }

    pub const fn rows(self) -> u8 {
        self.rows
    }

    /// With rows for columns.
    #[must_use]
    pub const fn turned(self) -> Self {
        Self {
            columns: self.rows,
            rows: self.columns,
        }
    }

    /// A default size in the cells of this grid: more of them on a fine grid, so that a new
    /// component starts about as large as on a coarse one.
    #[must_use]
    pub fn scaled(self, size: Size) -> Size {
        let cells = |length: u8, side: u8| {
            length
                .saturating_mul(side.div_ceil(Self::COARSE_SIDE))
                .min(side)
        };
        Size {
            width: cells(size.width, self.columns),
            height: cells(size.height, self.rows),
        }
    }

    pub fn holds(self, area: Area) -> bool {
        area.width > 0
            && area.height > 0
            && area.right() <= u16::from(self.columns)
            && area.bottom() <= u16::from(self.rows)
    }

    /// `area` pushed back inside, and shrunk when it is larger than the whole grid.
    #[must_use]
    pub fn clamp(self, area: Area) -> Area {
        let width = area.width.clamp(1, self.columns);
        let height = area.height.clamp(1, self.rows);
        Area {
            column: area.column.min(self.columns - width),
            row: area.row.min(self.rows - height),
            width,
            height,
        }
    }
}

/// Width and height in cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub width: u8,
    pub height: u8,
}

/// The cells a component covers, from its top left cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Area {
    pub column: u8,
    pub row: u8,
    pub width: u8,
    pub height: u8,
}

impl Area {
    pub const fn new(column: u8, row: u8, width: u8, height: u8) -> Self {
        Self {
            column,
            row,
            width,
            height,
        }
    }

    fn right(self) -> u16 {
        u16::from(self.column) + u16::from(self.width)
    }

    fn bottom(self) -> u16 {
        u16::from(self.row) + u16::from(self.height)
    }

    /// Whether all of `other` lies within this area.
    pub fn contains(self, other: Self) -> bool {
        self.column <= other.column
            && self.row <= other.row
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }

    /// The same area some columns and rows on, unless it starts before the page.
    pub fn shifted(self, (columns, rows): (i16, i16)) -> Option<Self> {
        let moved = |start: u8, by: i16| u8::try_from(i16::from(start).checked_add(by)?).ok();
        Some(Self {
            column: moved(self.column, columns)?,
            row: moved(self.row, rows)?,
            ..self
        })
    }

    pub fn overlaps(self, other: Self) -> bool {
        u16::from(self.column) < other.right()
            && u16::from(other.column) < self.right()
            && u16::from(self.row) < other.bottom()
            && u16::from(other.row) < self.bottom()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum GridError {
    #[error("a page has between 1 and {} columns and rows", Grid::MAX_SIDE)]
    BadGrid,
    #[error("that is outside the page")]
    Outside,
    #[error("another component is already there")]
    Occupied,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grids_have_sensible_sides() {
        assert!(Grid::new(4, 6).is_ok());
        assert!(Grid::new(64, 64).is_ok());
        for (columns, rows) in [(0, 4), (4, 0), (65, 4), (4, 65)] {
            assert_eq!(Grid::new(columns, rows), Err(GridError::BadGrid));
            let saved = format!("(columns: {columns}, rows: {rows})");
            assert!(ron::from_str::<Grid>(&saved).is_err(), "{saved}");
        }
    }

    #[test]
    fn a_default_size_grows_with_a_fine_grid() {
        let size = Size {
            width: 2,
            height: 1,
        };
        assert_eq!(Grid::new(16, 7).unwrap().scaled(size), size);
        let fine = Grid::new(64, 17).unwrap().scaled(size);
        assert_eq!((fine.width, fine.height), (8, 2));
        let narrow = Grid::new(1, 33).unwrap().scaled(size);
        assert_eq!((narrow.width, narrow.height), (1, 3));
    }

    #[test]
    fn an_area_must_fit_and_not_wrap_around() {
        let grid = Grid::new(4, 6).unwrap();
        assert!(grid.holds(Area::new(0, 0, 4, 6)));
        assert!(!grid.holds(Area::new(1, 0, 4, 1)));
        assert!(!grid.holds(Area::new(0, 0, 0, 1)));
        assert!(!grid.holds(Area::new(255, 0, 2, 1)));
    }

    #[test]
    fn neighbours_do_not_overlap() {
        let area = Area::new(1, 1, 2, 2);
        assert!(area.overlaps(Area::new(2, 2, 2, 2)));
        assert!(area.overlaps(area));
        assert!(!area.overlaps(Area::new(3, 1, 1, 2)));
        assert!(!area.overlaps(Area::new(1, 3, 2, 1)));
    }

    #[test]
    fn clamping_always_gives_an_area_that_fits() {
        let grid = Grid::new(3, 2).unwrap();
        assert_eq!(grid.clamp(Area::new(9, 9, 1, 1)), Area::new(2, 1, 1, 1));
        assert_eq!(grid.clamp(Area::new(1, 1, 9, 9)), Area::new(0, 0, 3, 2));
        for column in 0..6 {
            for width in 0..6 {
                assert!(grid.holds(grid.clamp(Area::new(column, column, width, width))));
            }
        }
    }
}
