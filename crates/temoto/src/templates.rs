//! Pages to start from, for things that many people do.

use std::collections::BTreeSet;

use temoto_deck::{
    Area, ClockFace, Deck, DeckError, Grid, IconSource, Key, Kind, Metric, MetricView, Modifier,
    Orientation, PageId, ProfileId, Shortcut, Style, VolumeControl,
};

/// The columns and rows that the areas below are for, on a phone that is held upright.
const UPRIGHT: (u8, u8) = (4, 7);
const SIDEWAYS: (u8, u8) = (7, 4);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Template {
    Meeting,
    Media,
    Coding,
    System,
}

struct Part {
    kind: Kind,
    style: Style,
    upright: Area,
    sideways: Area,
}

/// The areas are column, row, width and height.
fn part(kind: Kind, upright: [u8; 4], sideways: [u8; 4]) -> Part {
    let area = |[column, row, width, height]: [u8; 4]| Area::new(column, row, width, height);
    Part {
        kind,
        style: Style::default(),
        upright: area(upright),
        sideways: area(sideways),
    }
}

/// Keys as in VS Code. The letters are at the same place on QWERTY, QWERTZ and AZERTY keyboards.
fn keys(
    (label, icon): (&str, &str),
    modifiers: &[Modifier],
    (code, name): (u16, &str),
    upright: [u8; 4],
    sideways: [u8; 4],
) -> Part {
    let shortcut = Shortcut {
        modifiers: modifiers.iter().copied().collect::<BTreeSet<_>>(),
        key: Some(Key {
            code,
            name: name.to_owned(),
        }),
    };
    Part {
        style: Style {
            label: Some(label.to_owned()),
            icon: Some(IconSource::Library(icon.to_owned())),
            ..Style::default()
        },
        ..part(Kind::Shortcut(shortcut), upright, sideways)
    }
}

const CLOCK: Kind = Kind::Clock {
    seconds: false,
    date: true,
    face: ClockFace::Digital,
};
const MEDIA: Kind = Kind::Media { player: None };
const NEXT_OUTPUT: Kind = Kind::Output { device: None };

fn gauge(metric: Metric, view: MetricView) -> Kind {
    Kind::gauge(metric, view)
}

fn meeting() -> Vec<Part> {
    vec![
        part(Kind::Microphone, [0, 0, 4, 2], [0, 0, 3, 3]),
        part(
            Kind::Volume(VolumeControl::Slider),
            [0, 2, 1, 3],
            [3, 0, 1, 4],
        ),
        part(Kind::MicrophoneLevel, [1, 2, 1, 3], [4, 0, 1, 4]),
        part(NEXT_OUTPUT, [2, 2, 2, 1], [0, 3, 2, 1]),
        part(
            Kind::Volume(VolumeControl::Mute),
            [2, 3, 2, 1],
            [2, 3, 1, 1],
        ),
        part(Kind::Stopwatch, [2, 4, 2, 1], [5, 2, 2, 1]),
        part(CLOCK, [0, 5, 2, 2], [5, 0, 2, 2]),
        part(Kind::countdown(1800), [2, 5, 2, 2], [5, 3, 2, 1]),
    ]
}

fn media() -> Vec<Part> {
    vec![
        part(MEDIA, [0, 0, 4, 3], [0, 0, 4, 3]),
        part(
            Kind::Volume(VolumeControl::Slider),
            [0, 3, 1, 4],
            [4, 0, 1, 4],
        ),
        part(
            Kind::Volume(VolumeControl::Down),
            [1, 3, 1, 1],
            [0, 3, 1, 1],
        ),
        part(
            Kind::Volume(VolumeControl::Mute),
            [2, 3, 1, 1],
            [1, 3, 2, 1],
        ),
        part(Kind::Volume(VolumeControl::Up), [3, 3, 1, 1], [3, 3, 1, 1]),
        part(NEXT_OUTPUT, [1, 4, 3, 1], [5, 2, 2, 2]),
        part(CLOCK, [1, 5, 3, 2], [5, 0, 2, 2]),
    ]
}

fn coding() -> Vec<Part> {
    use Modifier::{Ctrl, Shift};
    let (cpu, memory) = (Metric::Cpu, Metric::Memory);
    vec![
        keys(
            ("Save", "save"),
            &[Ctrl],
            (31, "S"),
            [0, 0, 2, 1],
            [0, 0, 2, 1],
        ),
        keys(
            ("Commands", "terminal"),
            &[Ctrl, Shift],
            (25, "P"),
            [2, 0, 2, 1],
            [2, 0, 2, 1],
        ),
        keys(
            ("Go to file", "file-search"),
            &[Ctrl],
            (25, "P"),
            [0, 1, 2, 1],
            [0, 1, 2, 1],
        ),
        keys(
            ("Find in files", "search"),
            &[Ctrl, Shift],
            (33, "F"),
            [2, 1, 2, 1],
            [2, 1, 2, 1],
        ),
        keys(
            ("Build", "hammer"),
            &[Ctrl, Shift],
            (48, "B"),
            [0, 2, 2, 1],
            [0, 2, 2, 1],
        ),
        keys(
            ("Debug", "bug"),
            &[],
            (63, "F5"),
            [2, 2, 2, 1],
            [2, 2, 2, 1],
        ),
        part(Kind::countdown(1500), [0, 3, 2, 2], [4, 1, 3, 1]),
        part(CLOCK, [2, 3, 2, 2], [4, 0, 3, 1]),
        part(gauge(cpu, MetricView::Graph), [0, 5, 2, 1], [4, 2, 3, 1]),
        part(gauge(memory, MetricView::Bar), [2, 5, 2, 1], [4, 3, 3, 1]),
        part(MEDIA, [0, 6, 4, 1], [0, 3, 4, 1]),
    ]
}

fn system() -> Vec<Part> {
    use MetricView::{Bar, Graph, Value};
    let part = |metric, view, upright, sideways| self::part(gauge(metric, view), upright, sideways);
    vec![
        part(Metric::Cpu, Graph, [0, 0, 4, 2], [0, 0, 3, 2]),
        part(Metric::Gpu, Graph, [0, 2, 4, 2], [0, 2, 3, 2]),
        part(Metric::Memory, Bar, [0, 4, 2, 1], [3, 0, 2, 1]),
        part(Metric::GpuMemory, Bar, [2, 4, 2, 1], [5, 0, 2, 1]),
        part(Metric::CpuTemperature, Value, [0, 5, 2, 1], [3, 1, 2, 2]),
        part(Metric::GpuTemperature, Value, [2, 5, 2, 1], [5, 1, 2, 2]),
        part(Metric::PhoneBattery, Bar, [0, 6, 4, 1], [3, 3, 4, 1]),
    ]
}

/// The area on another grid. On a grid with fewer cells there may be no room for it.
fn scaled(area: Area, (columns, rows): (u8, u8), grid: Grid) -> Option<Area> {
    // Neighbours stay neighbours, as an edge that two of them share goes to one place.
    let edge = |at: u8, from: u8, to: u8| {
        let (at, from, to) = (u16::from(at), u16::from(from), u16::from(to));
        u8::try_from((at * to + from / 2) / from).ok()
    };
    let span = |start: u8, length: u8, from: u8, to: u8| {
        let (low, high) = (edge(start, from, to)?, edge(start + length, from, to)?);
        (high > low).then(|| (low, high - low))
    };
    let (column, width) = span(area.column, area.width, columns, grid.columns())?;
    let (row, height) = span(area.row, area.height, rows, grid.rows())?;
    Some(Area::new(column, row, width, height))
}

impl Template {
    pub const ALL: [Self; 4] = [Self::Meeting, Self::Media, Self::Coding, Self::System];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Meeting => "Meeting",
            Self::Media => "Media",
            Self::Coding => "Coding",
            Self::System => "System",
        }
    }

    pub const fn about(self) -> &'static str {
        match self {
            Self::Meeting => "The microphone, the volume and the time",
            Self::Media => "What is playing, and how loud",
            Self::Coding => "Keys as in VS Code, a timer and the load",
            Self::System => "Load, memory and temperature",
        }
    }

    pub const fn icon(self) -> &'static str {
        match self {
            Self::Meeting => "video",
            Self::Media => "list-music",
            Self::Coding => "code",
            Self::System => "activity",
        }
    }

    fn parts(self) -> Vec<Part> {
        match self {
            Self::Meeting => meeting(),
            Self::Media => media(),
            Self::Coding => coding(),
            Self::System => system(),
        }
    }

    /// Adds a page made from it to a profile. What has no room on a small grid is left out.
    pub fn add_to(self, deck: &Deck, profile: ProfileId) -> Result<(Deck, PageId), DeckError> {
        let (deck, page) = deck.add_page(profile, self.name())?;
        let shape = deck.profile(profile).ok_or(DeckError::NoProfile)?;
        let (grid, is_upright) = (shape.grid, shape.orientation == Orientation::Portrait);
        let deck = self.parts().into_iter().try_fold(deck, |deck, part| {
            let area = if is_upright {
                scaled(part.upright, UPRIGHT, grid)
            } else {
                scaled(part.sideways, SIDEWAYS, grid)
            };
            let Some(area) = area else {
                return Ok(deck);
            };
            let (deck, id) = deck.add_component(part.kind, part.style)?;
            deck.place(profile, page, id, area)
        })?;
        Ok((deck, page))
    }
}

#[cfg(test)]
mod tests {
    use temoto_system::icons;

    use super::*;

    fn page(template: Template, columns: u8, rows: u8, held: Orientation) -> Vec<Area> {
        let grid = Grid::new(columns, rows).unwrap();
        let (deck, profile) = Deck::new("Phone", grid, held).unwrap();
        let (deck, page) = template.add_to(&deck, profile).unwrap();
        deck.validate().unwrap();
        let page = deck.profile(profile).unwrap().page(page).unwrap().clone();
        assert_eq!(page.name, template.name());
        page.placements.iter().map(|on| on.area).collect()
    }

    #[test]
    fn templates_fill_the_grid_they_are_made_for() {
        for template in Template::ALL {
            for (held, (columns, rows)) in [
                (Orientation::Portrait, UPRIGHT),
                (Orientation::Landscape, SIDEWAYS),
            ] {
                let areas = page(template, columns, rows, held);
                assert_eq!(areas.len(), template.parts().len());
                let cells = areas.iter().map(|area| area.width * area.height);
                assert_eq!(cells.sum::<u8>(), 28, "{template:?} {held:?}");
            }
        }
    }

    #[test]
    fn templates_fit_every_grid() {
        for template in Template::ALL {
            for held in [Orientation::Portrait, Orientation::Landscape] {
                for (columns, rows) in [(1, 1), (2, 3), (3, 5), (5, 4), (8, 14), (64, 64)] {
                    assert!(!page(template, columns, rows, held).is_empty());
                }
            }
        }
        let fine = page(Template::Media, 8, 14, Orientation::Portrait);
        assert_eq!(fine[0], Area::new(0, 0, 8, 6));
        assert_eq!(fine.len(), Template::Media.parts().len());
    }

    #[test]
    fn the_icons_exist() {
        for template in Template::ALL {
            assert!(icons::library(template.icon()).is_some());
            for part in template.parts() {
                if let Some(IconSource::Library(name)) = part.style.icon {
                    assert!(icons::library(&name).is_some(), "{name}");
                }
            }
        }
    }
}
