//! Components as the phone draws them, with made-up values. It mirrors the tiles of the Android
//! app, down to the sizes at which they change.

mod dial;
mod gauge;
mod media;

use iced::gradient::Linear;
use iced::widget::{Column, Row, Space, column, container, row, text};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Padding, Radians, Size, font,
};
use temoto_deck::{
    ClockFace, Component, IconSource, Kind, Profile, Rgb, TemperatureUnit, Theme, Touchpad,
    VolumeControl,
};
use temoto_ui::widget::mix;
use temoto_ui::{Palette, Scheme, readable_on};

use super::board::CORNER;
use super::catalog;
use super::pictures::Pictures;
pub use crate::service::countdowns::duration;
use crate::service::layout::usual_icon;

const LEVEL: f32 = 0.62;
/// How wide a digit is, compared to its height.
const DIGIT: f32 = 0.6;
const BOLD: Font = Font {
    weight: font::Weight::Bold,
    ..Font::DEFAULT
};
const MEDIUM: Font = Font {
    weight: font::Weight::Semibold,
    ..Font::DEFAULT
};

/// The colors of a phone that shows a profile.
pub fn phone_palette(theme: Theme) -> Palette {
    let palette = Palette::of(if theme.light {
        Scheme::Light
    } else {
        Scheme::Dark
    });
    let accent = theme.accent.map_or(palette.accent, color);
    Palette {
        accent,
        on_accent: readable_on(accent),
        ..palette
    }
}

pub fn color(Rgb([red, green, blue]): Rgb) -> Color {
    Color::from_rgb8(red, green, blue)
}

/// How to show a component, if not as usual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pose {
    /// As warm as this background of a temperature, by its place among them.
    Heated(usize),
    /// While what it switches is on.
    On,
}

/// Everything needed to draw one tile.
struct Face<'a> {
    label: Option<String>,
    icon: Option<IconSource>,
    pictures: &'a Pictures,
    palette: Palette,
    background: Color,
    foreground: Color,
    /// How warm it is in degrees Celsius, if it measures that.
    celsius: Option<f32>,
    /// Whether that gives it its background.
    is_heated: bool,
    unit: TemperatureUnit,
    /// On the phone.
    size: Size,
    scale: f32,
}

pub fn tile<'a, Message: 'a>(
    component: &Component,
    profile: &Profile,
    pictures: &Pictures,
    palette: Palette,
    size: Size,
    scale: f32,
    pose: Option<Pose>,
) -> Element<'a, Message> {
    let style = &component.style;
    let label = style
        .label
        .clone()
        .or_else(|| {
            let page_name = |page| profile.page_name(page);
            catalog::label(&component.kind, |id| pictures.app_name(id), page_name)
        })
        .filter(|label| !style.hide_label && !label.is_empty());
    let chosen = style.icon.clone().filter(|icon| !pictures.is_broken(icon));
    let unit = profile.temperature;
    let usual = gauge::temperature(&component.kind);
    let heat = match pose {
        Some(Pose::Heated(index)) => usual.and_then(|_| style.heat.get(index)),
        _ => None,
    };
    let celsius = usual.map(|usual| heat.map_or(usual, |heat| heat.celsius()));
    let heated = heat
        .map(|heat| heat.background)
        .or_else(|| style.heated(celsius?, unit));
    let is_on = pose == Some(Pose::On) && component.kind.is_switch();
    let (background, foreground) = if is_on {
        let background = style.on_background.map_or(palette.accent, color);
        (Some(background), style.on_foreground)
    } else {
        (heated.or(style.background).map(color), style.foreground)
    };
    let face = Face {
        label,
        icon: chosen.or_else(|| usual_icon(&component.kind)),
        pictures,
        palette,
        background: background.unwrap_or(palette.surface[0]),
        foreground: foreground
            .map(color)
            .or_else(|| background.map(readable_on))
            .unwrap_or(palette.text),
        celsius,
        is_heated: heated.is_some(),
        unit,
        size,
        scale,
    };
    face.draw(&component.kind)
}

impl Face<'_> {
    fn draw<'a, Message: 'a>(&self, kind: &Kind) -> Element<'a, Message> {
        match kind {
            Kind::Volume(VolumeControl::Slider)
            | Kind::MicrophoneLevel
            | Kind::AppVolume { .. } => self.slider(),
            Kind::Microphone => {
                let text = self.label.clone().or_else(|| Some("Live".to_owned()));
                self.tile(self.picture_and_text(text, None))
            }
            Kind::Volume(_)
            | Kind::App { .. }
            | Kind::Command { .. }
            | Kind::Website { .. }
            | Kind::Shortcut(_)
            | Kind::Text { .. }
            | Kind::Sequence { .. }
            | Kind::Output { .. }
            | Kind::Page { .. } => self.tile(self.picture_and_text(self.label.clone(), None)),
            Kind::Media { .. } => media::media(self),
            Kind::Touchpad(touchpad) => self.touchpad(*touchpad),
            Kind::Clock {
                seconds,
                date,
                face: ClockFace::Digital,
            } => self.clock(*seconds, *date),
            Kind::Clock {
                seconds,
                date,
                face,
            } => dial::dial(self, *face, *seconds, *date),
            Kind::Countdown { seconds, .. } => self.timer(&duration(*seconds)),
            Kind::Stopwatch => self.timer("0:00"),
            Kind::PreciseStopwatch => self.timer("0:00.000"),
            Kind::System {
                metric,
                view,
                options,
            } => gauge::gauge(self, metric, options, *view),
        }
    }

    fn quiet(&self) -> Color {
        // Drawings have no alpha of their own.
        mix(self.background, self.foreground, 0.65)
    }

    fn is_wide(&self) -> bool {
        self.size.width > self.size.height * 1.7
    }

    fn short_side(&self) -> f32 {
        self.size.width.min(self.size.height)
    }

    fn px(&self, length: f32) -> f32 {
        length * self.scale
    }

    fn tile<'a, Message: 'a>(
        &self,
        content: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        self.tile_on(content, Background::Color(self.background), 0.0)
    }

    /// `padding` is across and down, on the phone.
    fn tile_on<'a, Message: 'a>(
        &self,
        content: impl Into<Element<'a, Message>>,
        background: Background,
        padding: impl Into<Padding>,
    ) -> Element<'a, Message> {
        let border = Border {
            color: self.palette.border,
            width: 1.0,
            radius: self.px(CORNER).into(),
        };
        let padding: Padding = padding.into();
        let padding = Padding {
            top: self.px(padding.top),
            right: self.px(padding.right),
            bottom: self.px(padding.bottom),
            left: self.px(padding.left),
        };
        container(content)
            .center(Length::Fill)
            .padding(padding)
            .style(move |_| container::Style {
                background: Some(background),
                border,
                ..container::Style::default()
            })
            .into()
    }

    fn icon<'a, Message: 'a>(&self, side: f32, tint: Color) -> Element<'a, Message> {
        let Some(icon) = &self.icon else {
            return Space::new().width(self.px(side)).into();
        };
        // An app's own icon has its margins built in.
        let side = if self.pictures.is_shape(icon) {
            side
        } else {
            side * 1.25
        };
        self.pictures.show(icon, self.px(side), tint)
    }

    fn line<'a, Message: 'a>(
        &self,
        content: impl Into<String>,
        size: f32,
        tint: Color,
        font: Font,
    ) -> Element<'a, Message> {
        text(content.into())
            .size(self.px(size))
            .font(font)
            .color(tint)
            .wrapping(text::Wrapping::None)
            .into()
    }

    /// One line, as large as it fits into the tile without `margins`.
    fn fitting<'a, Message: 'a>(
        &self,
        content: &str,
        largest: f32,
        margins: Size,
        tint: Color,
    ) -> Element<'a, Message> {
        let size = self.fitting_size(content, largest, margins);
        self.line(content, size, tint, BOLD)
    }

    fn fitting_size(&self, content: &str, largest: f32, margins: Size) -> f32 {
        let letters = content.chars().fold(0.0, |sum, letter| {
            sum + if letter.is_alphanumeric() { DIGIT } else { 0.3 }
        });
        ((self.size.width - margins.width) / letters)
            .min((self.size.height - margins.height) / 1.3)
            .clamp(10.0, largest)
    }

    /// The picture above the text, or before it when there is more width than height.
    fn picture_and_text<'a, Message: 'a>(
        &self,
        label: Option<String>,
        detail: Option<String>,
    ) -> Element<'a, Message> {
        let has_text = label.is_some() || detail.is_some();
        let share = if self.is_wide() || !has_text {
            0.44
        } else {
            0.36
        };
        let side = (self.short_side() * share).clamp(18.0, 64.0);
        let picture = self.icon(side, self.foreground);
        let align = if self.is_wide() {
            Alignment::Start
        } else {
            Alignment::Center
        };
        let label = label.map(|label| {
            text(label)
                .size(self.px(14.0))
                .font(MEDIUM)
                .color(self.foreground)
                .align_x(align)
                .into()
        });
        let detail = detail.map(|detail| self.line(detail, 12.0, self.quiet(), Font::DEFAULT));
        let lines = || Column::from_iter(label.into_iter().chain(detail)).align_x(align);
        if self.is_wide() {
            Row::new()
                .push(picture)
                .push(has_text.then(lines))
                .spacing(self.px(12.0))
                .align_y(Alignment::Center)
                .into()
        } else {
            Column::new()
                .push(picture)
                .push((has_text && self.size.height >= 64.0).then(lines))
                .spacing(self.px(self.short_side() * 0.06))
                .align_x(Alignment::Center)
                .into()
        }
    }

    fn slider<'a, Message: 'a>(&self) -> Element<'a, Message> {
        let is_vertical = self.size.height >= self.size.width;
        let side = if self.short_side() < 90.0 { 24.0 } else { 30.0 };
        let icon = self.icon(side, self.foreground);
        let margins = Size::new(8.0, 60.0);
        let number = self.fitting("62", 24.0, margins, self.foreground);
        let gap = || Space::new().width(Length::Fill).height(Length::Fill);
        let (filled, empty) = (self.palette.accent, self.background);
        // The angle of a gradient is where it goes: up, or to the right.
        let angle = if is_vertical {
            0.0
        } else {
            std::f32::consts::FRAC_PI_2
        };
        let fill = Linear::new(Radians(angle))
            .add_stop(0.0, filled)
            .add_stop(LEVEL, filled)
            .add_stop(LEVEL + 0.001, empty)
            .add_stop(1.0, empty);
        let content: Element<'a, Message> = if is_vertical {
            column![number, gap(), icon]
                .align_x(Alignment::Center)
                .width(Length::Fill)
                .into()
        } else {
            row![icon, gap(), number].align_y(Alignment::Center).into()
        };
        let padding = if is_vertical {
            [14.0, 4.0]
        } else {
            [0.0, 18.0]
        };
        self.tile_on(content, Background::Gradient(fill.into()), padding)
    }

    /// The arrows show even if there is only one page yet.
    fn touchpad<'a, Message: 'a>(&self, touchpad: Touchpad) -> Element<'a, Message> {
        let gap = || Space::new().width(Length::Fill);
        let arrow = |arrow| self.line(arrow, 24.0, self.quiet(), MEDIUM);
        let arrows = touchpad.pages.then(|| {
            row![arrow("‹"), gap(), arrow("›")]
                .padding([0.0, self.px(14.0)])
                .height(self.px(40.0))
                .align_y(Alignment::Center)
        });
        let line = self.palette.border;
        let edge = move |_: &_| container::Style {
            background: Some(Background::Color(line)),
            ..container::Style::default()
        };
        let one = self.px(1.0).max(1.0);
        let buttons = touchpad.buttons.then(|| {
            let between = container(Space::new()).width(one).height(Length::Fill);
            column![
                container(Space::new())
                    .width(Length::Fill)
                    .height(one)
                    .style(edge),
                row![gap(), between.style(edge), gap()].height(self.px(52.0)),
            ]
        });
        let middle = container(self.picture_and_text(self.label.clone(), None));
        self.tile(
            Column::new()
                .push(arrows)
                .push(middle.center(Length::Fill))
                .push(buttons),
        )
    }

    fn clock<'a, Message: 'a>(&self, seconds: bool, date: bool) -> Element<'a, Message> {
        let time = if seconds { "10:24:36" } else { "10:24" };
        let has_date = date && self.size.height >= 60.0;
        let margins = Size::new(28.0, if has_date { 38.0 } else { 16.0 });
        let day = if self.size.width >= 200.0 {
            "Monday, May 4"
        } else {
            "Mon, May 4"
        };
        self.tile(
            column![self.fitting(time, 72.0, margins, self.foreground)]
                .push(has_date.then(|| self.line(day, 14.0, self.quiet(), MEDIUM)))
                .align_x(Alignment::Center),
        )
    }

    fn timer<'a, Message: 'a>(&self, time: &str) -> Element<'a, Message> {
        let has_icon = self.size.height >= 90.0;
        let has_label = self.size.height >= 110.0;
        let icon = (self.short_side() * 0.22).min(28.0);
        let used = f32::from(u8::from(has_icon)) * (icon + 4.0)
            + f32::from(u8::from(has_label && self.label.is_some())) * 20.0;
        let margins = Size::new(20.0, 16.0 + used);
        let label = self.label.clone().filter(|_| has_label);
        self.tile(
            Column::new()
                .push(has_icon.then(|| self.icon(icon, self.quiet())))
                .push(self.fitting(time, 48.0, margins, self.foreground))
                .push(label.map(|label| self.line(label, 12.0, self.quiet(), MEDIUM)))
                .spacing(self.px(4.0))
                .align_x(Alignment::Center),
        )
    }
}

/// Reads what [`duration`] writes, and plain minutes.
pub fn parse_duration(text: &str) -> Option<u32> {
    const DAY: u32 = 24 * 3600;
    let parts: Vec<u32> = text
        .trim()
        .split(':')
        .map(|part| part.trim().parse().ok())
        .collect::<Option<_>>()?;
    let seconds = match parts[..] {
        [minutes] => minutes.checked_mul(60)?,
        [minutes, seconds] if seconds < 60 => minutes.checked_mul(60)?.checked_add(seconds)?,
        [hours, minutes, seconds] if minutes < 60 && seconds < 60 => hours
            .checked_mul(3600)?
            .checked_add(minutes * 60 + seconds)?,
        _ => return None,
    };
    (1..=DAY).contains(&seconds).then_some(seconds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_read_as_they_are_written() {
        for (seconds, text) in [(300, "5:00"), (59, "0:59"), (5400, "1:30:00")] {
            assert_eq!(duration(seconds), text);
            assert_eq!(parse_duration(text), Some(seconds));
        }
        assert_eq!(parse_duration(" 25 "), Some(1500));
        for wrong in ["", "0", "1:75", "a", "99:00:00", "1:2:3:4", "99999999999"] {
            assert_eq!(parse_duration(wrong), None, "{wrong}");
        }
    }
}
