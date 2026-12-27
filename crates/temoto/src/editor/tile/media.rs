//! What plays, with its buttons: more of it as the tile grows.

use iced::widget::{Column, Row, column, container, row};
use iced::{Alignment, Background, Border, Color, Element, Length};
use temoto_ui::icon::Icon;

use super::{BOLD, Face, MEDIUM};

const TITLE: &str = "Song title";
const ARTIST: &str = "Artist";

pub(super) fn media<'a, Message: 'a>(face: &Face<'_>) -> Element<'a, Message> {
    let (width, height) = (face.size.width, face.size.height);
    let is_tall = height >= width && height >= 220.0;
    let background = Background::Color(face.background);
    if width < 150.0 && !is_tall {
        return play(face);
    }
    if is_tall {
        let cover = (width - 28.0).min(height - 28.0 - 48.0 - 40.0 - 20.0);
        let content = column![
            cover_of(face, cover),
            track(face, Alignment::Center),
            buttons(face, 48.0)
        ];
        return face.tile_on(
            content.spacing(face.px(10.0)).align_x(Alignment::Center),
            background,
            14.0,
        );
    }
    if height >= 120.0 {
        let cover = (width >= 260.0).then(|| cover_of(face, (height - 28.0).min(width / 2.0)));
        let right = column![track(face, Alignment::Center), buttons(face, 48.0)]
            .spacing(face.px(10.0))
            .width(Length::Fill)
            .align_x(Alignment::Center);
        let content = Row::new()
            .push(cover)
            .push(right)
            .spacing(face.px(14.0))
            .align_y(Alignment::Center);
        return face.tile_on(content, background, 14.0);
    }
    if width >= 260.0 {
        let content = row![
            container(track(face, Alignment::Start)).width(Length::Fill),
            buttons(face, 44.0)
        ];
        return face.tile_on(
            content.spacing(face.px(8.0)).align_y(Alignment::Center),
            background,
            [0.0, 14.0],
        );
    }
    face.tile(buttons(face, 44.0))
}

fn glyph<'a, Message: 'a>(
    face: &Face<'_>,
    icon: Icon,
    side: f32,
    tint: Color,
) -> Element<'a, Message> {
    iced::widget::svg(icon.handle())
        .width(face.px(side))
        .height(face.px(side))
        .style(move |_, _| iced::widget::svg::Style { color: Some(tint) })
        .into()
}

fn play<'a, Message: 'a>(face: &Face<'_>) -> Element<'a, Message> {
    let side = (face.short_side() * 0.44).clamp(18.0, 64.0);
    let label = face
        .label
        .clone()
        .filter(|_| face.size.height >= 64.0)
        .map(|label| face.line(label, 14.0, face.foreground, MEDIUM));
    face.tile(
        Column::new()
            .push(glyph(face, Icon::Play, side, face.foreground))
            .push(label)
            .spacing(face.px(6.0))
            .align_x(Alignment::Center),
    )
}

fn cover_of<'a, Message: 'a>(face: &Face<'_>, side: f32) -> Element<'a, Message> {
    let side = face.px(side.max(24.0));
    let (fill, corner) = (face.foreground.scale_alpha(0.06), face.px(10.0));
    container(face.icon(32.0, face.quiet()))
        .center(side)
        .style(move |_| container::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                radius: corner.into(),
                ..Border::default()
            },
            ..container::Style::default()
        })
        .into()
}

fn track<'a, Message: 'a>(face: &Face<'_>, align: Alignment) -> Element<'a, Message> {
    column![
        face.line(TITLE, 16.0, face.foreground, BOLD),
        face.line(ARTIST, 12.0, face.quiet(), MEDIUM)
    ]
    .align_x(align)
    .into()
}

fn buttons<'a, Message: 'a>(face: &Face<'_>, side: f32) -> Element<'a, Message> {
    let button = |icon, tint, fill: Option<Color>| {
        let radius = face.px(side / 2.0);
        container(glyph(face, icon, side * 0.45, tint))
            .center(face.px(side))
            .style(move |_| container::Style {
                background: fill.map(Background::Color),
                border: Border {
                    radius: radius.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            })
    };
    let palette = face.palette;
    row![
        button(Icon::Previous, face.foreground, None),
        button(Icon::Play, palette.on_accent, Some(palette.accent)),
        button(Icon::Next, face.foreground, None),
    ]
    .spacing(face.px(6.0))
    .into()
}
