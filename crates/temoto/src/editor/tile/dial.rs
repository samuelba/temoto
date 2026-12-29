//! A clock with hands, as the Android app draws it. Lengths are in hundredths of its diameter.

use iced::widget::canvas::{self, Fill, Frame, Geometry, Path, Stroke};
use iced::widget::{Column, Row, canvas as canvas_widget};
use iced::{
    Alignment, Color, Element, Length, Point, Radians, Rectangle, Renderer, Theme, Vector, mouse,
};
use temoto_deck::ClockFace;
use temoto_ui::Scheme;

use super::{Face, MEDIUM};

const HOURS: f32 = 10.0;
const MINUTES: f32 = 24.0;
const SECONDS: f32 = 36.0;
/// The second hand of a station goes around faster, and waits at the top for the next minute.
const STATION_ROUND: f32 = 58.5;
/// How far out the disc of the second hand is, so that it ends just before the marks of the hours.
const STATION_DISC: f32 = 29.0;
/// Behind the marks on a dark deck: darker than the tile, but not black.
const STATION_NIGHT: Color = Color::from_rgb8(0x10, 0x12, 0x16);
const STATION_RED: Color = Color::from_rgb(0.92, 0.0, 0.0);

/// A hand or a mark, from `from` to `to` away from the center.
#[derive(Debug, Clone, Copy)]
struct Bar {
    from: f32,
    to: f32,
    width: f32,
    /// At its outer end.
    tip: f32,
}

const fn bar(from: f32, to: f32, width: f32, tip: f32) -> Bar {
    Bar {
        from,
        to,
        width,
        tip,
    }
}

struct Dial {
    /// Behind the marks and hands of a station, which has its own colors.
    plate: Option<Color>,
    has_seconds: bool,
    ink: Color,
    accent: Color,
}

pub(super) fn dial<'a, Message: 'a>(
    face: &Face<'_>,
    kind: ClockFace,
    seconds: bool,
    date: bool,
) -> Element<'a, Message> {
    let (plate, ink) = match (kind, face.palette.scheme) {
        (ClockFace::Station, Scheme::Light) => (Some(Color::WHITE), Color::BLACK),
        (ClockFace::Station, Scheme::Dark) => (Some(STATION_NIGHT), face.palette.text),
        _ => (None, face.foreground),
    };
    let picture = canvas_widget(Dial {
        plate,
        has_seconds: seconds,
        ink,
        accent: face.palette.accent,
    })
    .height(Length::Fill);
    let is_below = date && !face.is_wide() && face.size.height >= 110.0;
    let is_beside = date && !is_below && face.size.width > face.size.height * 1.4;
    let has_room = if is_beside {
        face.size.width - face.size.height >= 160.0
    } else {
        face.size.width >= 200.0
    };
    let day = match (has_room, is_beside) {
        (true, _) => "Monday, May 4",
        (false, true) => "Mon\nMay 4",
        (false, false) => "Mon, May 4",
    };
    let day = || face.line(day, 14.0, face.quiet(), MEDIUM);
    let content: Element<'a, Message> = if is_beside {
        Row::new()
            .push(picture.width(face.px(face.size.height - 16.0)))
            .push(day())
            .spacing(face.px(14.0))
            .align_y(Alignment::Center)
            .into()
    } else {
        Column::new()
            .push(picture.width(Length::Fill))
            .push(is_below.then(day))
            .spacing(face.px(4.0))
            .align_x(Alignment::Center)
            .into()
    };
    face.tile_on(content, face.background.into(), 8.0)
}

impl<Message> canvas::Program<Message> for Dial {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let center = frame.center();
        frame.translate(Vector::new(center.x, center.y));
        frame.scale(bounds.width.min(bounds.height) / 100.0);
        if let Some(plate) = self.plate {
            self.draw_station(&mut frame, plate);
        } else {
            self.draw_plain(&mut frame);
        }
        vec![frame.into_geometry()]
    }
}

impl Dial {
    fn draw_plain(&self, frame: &mut Frame) {
        for hour in 0_u8..12 {
            let mark = if hour.is_multiple_of(3) {
                bar(39.0, 48.0, 2.6, 2.6)
            } else {
                bar(42.0, 48.0, 1.6, 1.6)
            };
            line(frame, f32::from(hour) * 30.0, mark, self.ink);
        }
        let hour = (HOURS + MINUTES / 60.0) * 30.0;
        let minute = (MINUTES + SECONDS / 60.0) * 6.0;
        line(frame, hour, bar(0.0, 25.0, 4.6, 4.6), self.ink);
        line(frame, minute, bar(0.0, 38.0, 3.2, 3.2), self.ink);
        if self.has_seconds {
            line(frame, SECONDS * 6.0, bar(-9.0, 42.0, 1.2, 1.2), self.accent);
        }
        let hub = if self.has_seconds {
            self.accent
        } else {
            self.ink
        };
        frame.fill(&Path::circle(Point::ORIGIN, 3.0), hub);
    }

    fn draw_station(&self, frame: &mut Frame, plate: Color) {
        frame.fill(&Path::circle(Point::ORIGIN, 50.0), plate);
        for minute in 0_u8..60 {
            let mark = if minute.is_multiple_of(5) {
                bar(35.5, 47.5, 3.5, 3.5)
            } else {
                bar(44.0, 47.5, 1.4, 1.4)
            };
            block(frame, f32::from(minute) * 6.0, mark, self.ink);
        }
        let hour = (HOURS + MINUTES / 60.0) * 30.0;
        block(frame, hour, bar(-12.0, 32.0, 6.4, 5.2), self.ink);
        let minute = MINUTES * 6.0;
        block(frame, minute, bar(-12.0, 46.0, 5.2, 3.6), self.ink);
        if self.has_seconds {
            let angle = SECONDS / STATION_ROUND * 360.0;
            block(
                frame,
                angle,
                bar(-16.5, STATION_DISC, 1.4, 1.4),
                STATION_RED,
            );
            turned(frame, angle, |frame| {
                frame.fill(
                    &Path::circle(Point::new(0.0, -STATION_DISC), 5.25),
                    STATION_RED,
                );
            });
        }
    }
}

/// Draws something that points up, turned by some degrees.
fn turned(frame: &mut Frame, degrees: f32, draw: impl FnOnce(&mut Frame)) {
    frame.with_save(|frame| {
        frame.rotate(Radians(degrees.to_radians()));
        draw(frame);
    });
}

/// With round ends.
fn line(frame: &mut Frame, degrees: f32, bar: Bar, color: Color) {
    let path = Path::line(Point::new(0.0, -bar.from), Point::new(0.0, -bar.to));
    let stroke = Stroke::default()
        .with_color(color)
        .with_width(bar.width)
        .with_line_cap(canvas::LineCap::Round);
    turned(frame, degrees, |frame| frame.stroke(&path, stroke));
}

/// With square ends.
fn block(frame: &mut Frame, degrees: f32, bar: Bar, color: Color) {
    let (inner, outer) = (bar.width / 2.0, bar.tip / 2.0);
    let path = Path::new(|path| {
        path.move_to(Point::new(-inner, -bar.from));
        path.line_to(Point::new(-outer, -bar.to));
        path.line_to(Point::new(outer, -bar.to));
        path.line_to(Point::new(inner, -bar.from));
        path.close();
    });
    turned(frame, degrees, |frame| {
        frame.fill(&path, Fill::from(color));
    });
}
