//! Measurements, as a value, a bar or a graph.

use iced::widget::canvas::{self, Fill, Frame, Geometry, Path, Stroke};
use iced::widget::{Row, Space, canvas as canvas_widget, column, container, row};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme,
    mouse,
};
use temoto_deck::{Kind, Metric, MetricOptions, MetricView, SpaceShown, SpeedUnit};
use temoto_system::metrics::{Pair, Reading};
use temoto_ui::is_readable;

use super::{BOLD, Face, MEDIUM};

/// What a graph shows, from nothing to full.
const HISTORY: [f32; 16] = [
    0.22, 0.25, 0.2, 0.31, 0.45, 0.38, 0.3, 0.33, 0.52, 0.6, 0.48, 0.42, 0.36, 0.4, 0.46, 0.42,
];

/// What is full, in degrees Celsius.
const HOT: f32 = 100.0;

/// Two values are on two lines on a tile narrower than this.
const STACKED: f32 = 130.0;

/// How warm a component is that measures a temperature, in degrees Celsius.
pub(super) fn temperature(kind: &Kind) -> Option<f32> {
    match kind {
        Kind::System {
            metric: Metric::CpuTemperature,
            ..
        } => Some(54.0),
        Kind::System {
            metric: Metric::GpuTemperature,
            ..
        } => Some(47.0),
        _ => None,
    }
}

/// Two values, such as of the network, side by side.
fn both(marks: [&str; 2], [first, second]: [&str; 2], unit: &str, fills: [f32; 2]) -> Reading {
    let pair = Pair {
        first: format!("{}{first}", marks[0]),
        second: format!("{}{second}", marks[1]),
        unit: unit.to_owned(),
    };
    Reading::pair(fills[0], Some(fills[1]), pair)
}

fn sample(face: &Face<'_>, metric: &Metric, options: &MetricOptions) -> Reading {
    let in_bits = options.unit == SpeedUnit::Bits;
    let (text, fill) = match metric {
        Metric::MemoryAndSwap => return both(["", ""], ["12.4", "1.2"], "GB", [0.39, 0.15]),
        Metric::Network if in_bits => {
            return both(["↓ ", "↑ "], ["99.2", "6.4"], "Mbit/s", [0.7, 0.05]);
        }
        Metric::Network => return both(["↓ ", "↑ "], ["12.4", "0.8"], "MB/s", [0.7, 0.05]),
        Metric::DiskActivity => return both(["R ", "W "], ["48.0", "3.1"], "MB/s", [0.6, 0.04]),
        Metric::Download if in_bits => ("99.2 Mbit/s", 0.7),
        Metric::Download => ("12.4 MB/s", 0.7),
        Metric::Upload if in_bits => ("6.8 Mbit/s", 0.3),
        Metric::Upload => ("850 kB/s", 0.3),
        Metric::DiskSpace => match options.space {
            SpaceShown::Used => ("412 GB", 0.44),
            SpaceShown::Free => ("512 GB", 0.56),
            SpaceShown::Both => {
                let pair = Pair {
                    first: "412 GB used".to_owned(),
                    second: "512 GB free".to_owned(),
                    unit: String::new(),
                };
                return Reading::pair(0.44, None, pair);
            }
        },
        Metric::Fan => ("1200 rpm", 0.5),
        Metric::Swap => ("1.2 GB", 0.15),
        Metric::Cpu => ("42%", 0.42),
        Metric::Gpu => ("37%", 0.37),
        Metric::Memory => ("12.4 GB", 0.39),
        Metric::GpuMemory => ("3.1 GB", 0.2),
        Metric::CpuTemperature | Metric::GpuTemperature => {
            let celsius = face.celsius.unwrap_or_default();
            return Reading {
                fill: (celsius / HOT).clamp(0.0, 1.0),
                text: format!("{:.0}°", face.unit.shown(celsius)),
                ..Reading::default()
            };
        }
        Metric::Battery | Metric::DeviceBattery(_) | Metric::PhoneBattery => ("80%", 0.8),
    };
    Reading {
        fill,
        text: text.to_owned(),
        ..Reading::default()
    }
}

pub(super) fn gauge<'a, Message: 'a>(
    face: &Face<'_>,
    metric: &Metric,
    options: &MetricOptions,
    view: MetricView,
) -> Element<'a, Message> {
    let reading = sample(face, metric, options);
    // The accent may not show on a background that tells how warm it is.
    let accent = if face.is_heated {
        face.foreground
    } else {
        face.palette.accent
    };
    let is_narrow = face.size.width < one_line(&reading);
    if view == MetricView::Value {
        return value_only(face, &reading, is_narrow);
    }
    let head = head(face, &reading, is_narrow);
    let second = reading.second.map(|fill| (fill, face.palette.second()));
    let content = if view == MetricView::Bar {
        let bars = match second {
            None => column![bar(face, reading.fill, 8.0, accent)],
            Some((fill, color)) => {
                let (height, gap) = if is_narrow { (3.0, 2.0) } else { (6.0, 4.0) };
                column![
                    bar(face, reading.fill, height, accent),
                    bar(face, fill, height, color)
                ]
                .spacing(face.px(gap))
            }
        };
        column![container(head).center_y(Length::Fill), bars]
    } else {
        let graph = canvas_widget(Graph {
            color: accent,
            second,
            grid: face.foreground.scale_alpha(0.12),
            scale: face.scale,
        })
        .width(Length::Fill)
        .height(Length::Fill);
        column![head, graph]
    };
    face.tile_on(
        content.spacing(face.px(8.0)),
        Background::Color(face.background),
        12.0,
    )
}

fn value_only<'a, Message: 'a>(
    face: &Face<'_>,
    reading: &Reading,
    is_narrow: bool,
) -> Element<'a, Message> {
    let background = Background::Color(face.background);
    if !face.is_wide() {
        let Some(pair) = &reading.pair else {
            let text = Some(reading.text.clone());
            return face.tile(face.picture_and_text(text, face.label.clone()));
        };
        let icon =
            (face.size.height >= 64.0).then(|| face.icon(face.short_side() * 0.3, face.foreground));
        let value = if face.size.width < STACKED {
            stacked(face, reading, pair)
        } else {
            value(face, reading, 16.0)
        };
        let content = column![icon, value]
            .spacing(face.px(4.0))
            .align_x(Alignment::Center);
        return face.tile(content);
    }
    if reading.pair.is_some() && is_narrow {
        let content = column![name(face).spacing(face.px(8.0)), value(face, reading, 18.0)];
        return face.tile_on(content, background, [0.0, 14.0]);
    }
    let content = name(face)
        .push(value(face, reading, 22.0))
        .spacing(face.px(10.0));
    face.tile_on(content, background, [0.0, 14.0])
}

/// How wide a tile must be for its label beside the value.
fn one_line(reading: &Reading) -> f32 {
    if reading.pair.is_some() {
        250.0
    } else if reading.text.ends_with("bit/s") {
        200.0
    } else {
        160.0
    }
}

/// The label beside the value, or above it where there is little room, or none where there is
/// even less.
fn head<'a, Message: 'a>(
    face: &Face<'_>,
    reading: &Reading,
    is_narrow: bool,
) -> Element<'a, Message> {
    if let Some(pair) = &reading.pair
        && face.size.width < STACKED
    {
        return stacked(face, reading, pair);
    }
    if is_narrow && face.size.height < 88.0 {
        let margins = Size::new(24.0, 40.0);
        return value(
            face,
            reading,
            face.fitting_size(&reading.text, 16.0, margins),
        );
    }
    let size = if is_narrow {
        face.fitting_size(&reading.text, 16.0, Size::new(40.0, 0.0))
    } else {
        16.0
    };
    let value = value(face, reading, size);
    if !is_narrow || face.label.is_none() {
        return name(face)
            .push(value)
            .spacing(face.px(8.0))
            .height(face.px(24.0))
            .into();
    }
    column![name(face).spacing(face.px(8.0)), value].into()
}

/// The colors of two values, which are those of their bars and lines.
fn colors(face: &Face<'_>, reading: &Reading) -> [Color; 2] {
    let second = reading
        .second
        .map_or(face.foreground, |_| face.palette.second());
    [face.palette.accent, second].map(|color| {
        if is_readable(color, face.background) {
            color
        } else {
            face.foreground
        }
    })
}

fn value<'a, Message: 'a>(face: &Face<'_>, reading: &Reading, size: f32) -> Element<'a, Message> {
    let line = |text: String, color| face.line(text, size, color, BOLD);
    let Some(pair) = &reading.pair else {
        return line(reading.text.clone(), face.foreground);
    };
    let [first, second] = colors(face, reading);
    row![
        line(pair.first.clone(), first),
        line(" | ".to_owned(), face.quiet()),
        line(pair.second.clone(), second),
        (!pair.unit.is_empty()).then(|| line(format!(" {}", pair.unit), face.foreground)),
    ]
    .into()
}

/// Two values on two lines, and their unit if there is height for it.
fn stacked<'a, Message: 'a>(
    face: &Face<'_>,
    reading: &Reading,
    pair: &Pair,
) -> Element<'a, Message> {
    let [first, second] = colors(face, reading);
    let size = [&pair.first, &pair.second]
        .map(|value| face.fitting_size(value, 14.0, Size::new(28.0, 0.0)))
        .into_iter()
        .fold(14.0, f32::min);
    let unit = (face.size.height >= 96.0 && !pair.unit.is_empty())
        .then(|| face.line(pair.unit.clone(), 11.0, face.quiet(), MEDIUM));
    column![
        face.line(pair.first.clone(), size, first, BOLD),
        face.line(pair.second.clone(), size, second, BOLD),
        unit
    ]
    .into()
}

fn name<'a, Message: 'a>(face: &Face<'_>) -> Row<'a, Message> {
    let has_icon = face.size.width >= 110.0 || face.label.is_none();
    let label = face.line(
        face.label.clone().unwrap_or_default(),
        14.0,
        face.quiet(),
        MEDIUM,
    );
    Row::new()
        .push(has_icon.then(|| face.icon(18.0, face.quiet())))
        .push(container(label).width(Length::Fill))
        .align_y(Alignment::Center)
}

fn bar<'a, Message: 'a>(
    face: &Face<'_>,
    fill: f32,
    height: f32,
    color: Color,
) -> Element<'a, Message> {
    let height = face.px(height);
    let part = move |color: Color| {
        move |_: &Theme| container::Style {
            background: Some(Background::Color(color)),
            border: Border {
                radius: (height / 2.0).into(),
                ..Border::default()
            },
            ..container::Style::default()
        }
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "between 0 and 100"
    )]
    let percent = (fill * 100.0).round() as u16;
    let filled = container(Space::new())
        .width(Length::FillPortion(percent))
        .height(height)
        .style(part(color));
    let rest = Space::new().width(Length::FillPortion(100 - percent));
    container(row![filled, rest])
        .width(Length::Fill)
        .height(height)
        .style(part(face.foreground.scale_alpha(0.12)))
        .into()
}

struct Graph {
    color: Color,
    /// Where another line is, and its color.
    second: Option<(f32, Color)>,
    grid: Color,
    scale: f32,
}

impl<Message> canvas::Program<Message> for Graph {
    type State = ();

    #[expect(clippy::cast_precision_loss, reason = "a handful of points")]
    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let Size { width, height } = bounds.size();
        let mut frame = Frame::new(renderer, bounds.size());
        let base = height - self.scale;
        let floor = Path::line(Point::new(0.0, base), Point::new(width, base));
        frame.stroke(&floor, Stroke::default().with_color(self.grid));
        let step = width / (HISTORY.len() - 1) as f32;
        let points = HISTORY.iter().enumerate().map(|(index, value)| {
            Point::new(
                step * index as f32,
                base - (base - 2.0 * self.scale) * value,
            )
        });
        let line = Path::new(|path| points.clone().for_each(|point| path.line_to(point)));
        let area = Path::new(|path| {
            points.clone().for_each(|point| path.line_to(point));
            path.line_to(Point::new(width, base));
            path.line_to(Point::new(0.0, base));
            path.close();
        });
        let fade = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0.0, height))
            .add_stop(0.0, self.color.scale_alpha(0.35))
            .add_stop(1.0, self.color.scale_alpha(0.03));
        frame.fill(&area, Fill::from(canvas::Gradient::Linear(fade)));
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(2.0 * self.scale)
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);
        frame.stroke(&line, stroke);
        if let Some((fill, color)) = self.second {
            let height = base - (base - 2.0 * self.scale) * fill;
            let line = Path::line(Point::new(0.0, height), Point::new(width, height));
            frame.stroke(&line, stroke.with_color(color));
        }
        vec![frame.into_geometry()]
    }
}
