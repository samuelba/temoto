//! Measurements, as a value, a bar or a graph.

use iced::widget::canvas::{self, Fill, Frame, Geometry, Path, Stroke};
use iced::widget::{Row, Space, canvas as canvas_widget, column, container, row, text};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme,
    mouse,
};
use temoto_deck::{Kind, Metric, MetricView};

use super::{BOLD, Face, MEDIUM};

/// What a graph shows, from nothing to full.
const HISTORY: [f32; 16] = [
    0.22, 0.25, 0.2, 0.31, 0.45, 0.38, 0.3, 0.33, 0.52, 0.6, 0.48, 0.42, 0.36, 0.4, 0.46, 0.42,
];

/// What is full, in degrees Celsius.
const HOT: f32 = 100.0;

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

/// The text, how full it is, and how full a second bar or line is.
fn sample(face: &Face<'_>, metric: &Metric) -> (String, f32, Option<f32>) {
    let (text, fill) = match metric {
        Metric::MemoryAndSwap => return ("12.4 + 1.2 GB".to_owned(), 0.39, Some(0.15)),
        Metric::Network => return ("12.4 + 0.8 MB/s".to_owned(), 0.7, Some(0.05)),
        Metric::DiskActivity => return ("48.0 + 3.1 MB/s".to_owned(), 0.6, Some(0.04)),
        Metric::Download => ("12.4 MB/s", 0.7),
        Metric::Upload => ("850 kB/s", 0.3),
        Metric::DiskSpace => ("412 GB", 0.44),
        Metric::Fan => ("1200 rpm", 0.5),
        Metric::Swap => ("1.2 GB", 0.15),
        Metric::Cpu => ("42%", 0.42),
        Metric::Gpu => ("37%", 0.37),
        Metric::Memory => ("12.4 GB", 0.39),
        Metric::GpuMemory => ("3.1 GB", 0.2),
        Metric::CpuTemperature | Metric::GpuTemperature => {
            let celsius = face.celsius.unwrap_or_default();
            let text = format!("{:.0}°", face.unit.shown(celsius));
            return (text, (celsius / HOT).clamp(0.0, 1.0), None);
        }
        Metric::Battery | Metric::DeviceBattery(_) | Metric::PhoneBattery => ("80%", 0.8),
    };
    (text.to_owned(), fill, None)
}

pub(super) fn gauge<'a, Message: 'a>(
    face: &Face<'_>,
    metric: &Metric,
    view: MetricView,
) -> Element<'a, Message> {
    let (value, fill, second) = sample(face, metric);
    let value = value.as_str();
    // The accent may not show on a background that tells how warm it is.
    let accent = if face.is_heated {
        face.foreground
    } else {
        face.palette.accent
    };
    let is_narrow = face.size.width < one_line(second);
    if view == MetricView::Value {
        if !face.is_wide() {
            let label = face.label.clone().filter(|_| second.is_none());
            // Two lines of numbers need more height, so the unit is left out.
            let is_low = second.is_some() && face.size.height < 96.0;
            let value = value
                .rsplit_once(' ')
                .filter(|_| is_low)
                .map_or(value, |(numbers, _)| numbers);
            return face.tile(face.picture_and_text(Some(value.to_owned()), label));
        }
        if second.is_some() && is_narrow {
            let content = column![
                name(face).spacing(face.px(8.0)),
                face.line(value, 18.0, face.foreground, BOLD)
            ];
            return face.tile_on(content, Background::Color(face.background), [0.0, 14.0]);
        }
        let content = name(face)
            .push(face.line(value, 22.0, face.foreground, BOLD))
            .spacing(face.px(10.0));
        return face.tile_on(content, Background::Color(face.background), [0.0, 14.0]);
    }
    let head = head(face, value, is_narrow);
    let content = if view == MetricView::Bar {
        let bars = match second {
            None => column![bar(face, fill, 8.0, accent)],
            Some(second) => {
                let (height, gap) = if is_narrow { (3.0, 2.0) } else { (6.0, 4.0) };
                column![
                    bar(face, fill, height, accent),
                    bar(face, second, height, face.quiet())
                ]
                .spacing(face.px(gap))
            }
        };
        column![container(head).center_y(Length::Fill), bars]
    } else {
        let graph = canvas_widget(Graph {
            color: accent,
            second: second.map(|fill| (fill, face.quiet())),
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

/// How wide a tile must be for its label beside the value.
fn one_line(second: Option<f32>) -> f32 {
    if second.is_some() { 250.0 } else { 160.0 }
}

/// The label beside the value, or above it where there is little room, or none where there is
/// even less.
fn head<'a, Message: 'a>(face: &Face<'_>, value: &str, is_narrow: bool) -> Element<'a, Message> {
    if is_narrow && face.size.height < 88.0 {
        return face.fitting(value, 16.0, Size::new(24.0, 40.0), face.foreground);
    }
    if is_narrow && face.size.width < 130.0 && value.contains(" + ") {
        let whole = text(value.to_owned())
            .size(face.px(14.0))
            .font(BOLD)
            .color(face.foreground);
        return container(whole).width(Length::Fill).into();
    }
    let value = face.line(value, 16.0, face.foreground, BOLD);
    if !is_narrow || face.label.is_none() {
        return name(face)
            .push(value)
            .spacing(face.px(8.0))
            .height(face.px(24.0))
            .into();
    }
    column![name(face).spacing(face.px(8.0)), value].into()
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
