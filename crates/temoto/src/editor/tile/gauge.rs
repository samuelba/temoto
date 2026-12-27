//! Measurements, as a value, a bar or a graph.

use iced::widget::canvas::{self, Fill, Frame, Geometry, Path, Stroke};
use iced::widget::{Row, Space, canvas as canvas_widget, column, container, row};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme,
    mouse,
};
use temoto_deck::{Metric, MetricView};

use super::{BOLD, Face, MEDIUM};

/// What a graph shows, from nothing to full.
const HISTORY: [f32; 16] = [
    0.22, 0.25, 0.2, 0.31, 0.45, 0.38, 0.3, 0.33, 0.52, 0.6, 0.48, 0.42, 0.36, 0.4, 0.46, 0.42,
];

fn sample(metric: &Metric) -> (&'static str, f32) {
    match metric {
        Metric::Cpu => ("42%", 0.42),
        Metric::Gpu => ("37%", 0.37),
        Metric::Memory => ("12.4 GB", 0.39),
        Metric::GpuMemory => ("3.1 GB", 0.2),
        Metric::CpuTemperature => ("54°", 0.54),
        Metric::GpuTemperature => ("47°", 0.47),
        Metric::Battery | Metric::DeviceBattery(_) | Metric::PhoneBattery => ("80%", 0.8),
    }
}

pub(super) fn gauge<'a, Message: 'a>(
    face: &Face<'_>,
    metric: &Metric,
    view: MetricView,
) -> Element<'a, Message> {
    let (value, fill) = sample(metric);
    if view == MetricView::Value {
        if !face.is_wide() {
            return face.tile(face.picture_and_text(Some(value.to_owned()), face.label.clone()));
        }
        let content = name(face)
            .push(face.line(value, 22.0, face.foreground, BOLD))
            .spacing(face.px(10.0));
        return face.tile_on(content, Background::Color(face.background), [0.0, 14.0]);
    }
    let head = head(face, value);
    let content = if view == MetricView::Bar {
        column![container(head).center_y(Length::Fill), bar(face, fill)]
    } else {
        let graph = canvas_widget(Graph {
            color: face.palette.accent,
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

/// The label beside the value, or above it where there is little room.
fn head<'a, Message: 'a>(face: &Face<'_>, value: &'static str) -> Element<'a, Message> {
    let value = face.line(value, 16.0, face.foreground, BOLD);
    if face.size.width >= 160.0 || face.label.is_none() {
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

fn bar<'a, Message: 'a>(face: &Face<'_>, fill: f32) -> Element<'a, Message> {
    let height = face.px(8.0);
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
        .style(part(face.palette.accent));
    let rest = Space::new().width(Length::FillPortion(100 - percent));
    container(row![filled, rest])
        .width(Length::Fill)
        .height(height)
        .style(part(face.foreground.scale_alpha(0.12)))
        .into()
}

struct Graph {
    color: Color,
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
        vec![frame.into_geometry()]
    }
}
