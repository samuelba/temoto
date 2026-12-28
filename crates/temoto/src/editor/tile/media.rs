//! What plays, with its buttons: more of it as the tile grows.

use iced::widget::{Column, Row, Space, column, container, row, stack};
use iced::{Alignment, Background, Border, Color, Element, Length};
use temoto_ui::icon::Icon;

use super::{BOLD, Face, MEDIUM};

const TITLE: &str = "Song title";
const ARTIST: &str = "Artist";
/// How high the bar for the progress is, with the room around it.
const SEEK: f32 = 32.0;
const TIMES_FROM: f32 = 150.0;

pub(super) fn media<'a, Message: 'a>(face: &Face<'_>) -> Element<'a, Message> {
    let (width, height) = (face.size.width, face.size.height);
    let is_tall = height >= width && height >= 220.0;
    let background = Background::Color(face.background);
    if width < 150.0 && !is_tall {
        return play(face);
    }
    if is_tall {
        let bar = (height >= 270.0).then(|| progress(face, width - 28.0));
        let room = if bar.is_some() { SEEK + 10.0 } else { 0.0 };
        let cover = (width - 28.0).min(height - 28.0 - 48.0 - 40.0 - 20.0 - room);
        let content = column![cover_of(face, cover), track(face, Alignment::Center)]
            .push(bar)
            .push(buttons(face, 48.0));
        return face.tile_on(
            content.spacing(face.px(10.0)).align_x(Alignment::Center),
            background,
            14.0,
        );
    }
    if height >= 120.0 {
        let cover = (width >= 260.0).then(|| cover_of(face, (height - 28.0).min(width / 2.0)));
        let beside = cover
            .as_ref()
            .map_or(0.0, |_| (height - 28.0).min(width / 2.0) + 14.0);
        let bar = (height >= 160.0).then(|| progress(face, width - 28.0 - beside));
        let right = column![track(face, Alignment::Center)]
            .push(bar)
            .push(buttons(face, 48.0))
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
    if width >= 260.0 && height >= 56.0 {
        return in_a_row(face, background);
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

/// The cover in a single row, with the buttons beside the track or below it. Where there is no
/// room for either, the cover is the button to play.
fn in_a_row<'a, Message: 'a>(face: &Face<'_>, background: Background) -> Element<'a, Message> {
    let side = (face.size.height - 16.0).min(96.0);
    let is_long = face.size.width >= 340.0;
    let is_stacked = !is_long && face.size.height >= 80.0;
    let align = if is_stacked {
        Alignment::Center
    } else {
        Alignment::Start
    };
    let track = container(track(face, align)).width(Length::Fill);
    let content = if is_long {
        row![cover_of(face, side), track, buttons(face, 44.0)]
    } else if is_stacked {
        let buttons = buttons(face, (face.size.height - 46.0).min(40.0));
        let below = column![track.align_x(Alignment::Center), buttons];
        row![cover_of(face, side), below.align_x(Alignment::Center)]
    } else {
        let around = |icon| round(face, icon, 44.0, face.foreground, None);
        row![
            stack![
                cover_of(face, side),
                container(play_button(face, side.min(44.0))).center(face.px(side)),
            ],
            track,
            row![around(Icon::Previous), around(Icon::Next)],
        ]
    };
    let content = content.spacing(face.px(8.0)).align_y(Alignment::Center);
    face.tile_on(content, background, [0.0, 8.0])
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

/// How far the track is, between how long it has played and how long it is if there is room.
fn progress<'a, Message: 'a>(face: &Face<'_>, width: f32) -> Element<'a, Message> {
    let time = |text: &'static str| {
        (width >= TIMES_FROM).then(|| face.line(text, 11.0, face.quiet(), MEDIUM))
    };
    let part = |portion, color: Color| {
        container(Space::new())
            .width(Length::FillPortion(portion))
            .height(face.px(4.0))
            .style(move |_| container::background(color))
    };
    let line = row![
        part(35, face.palette.accent),
        part(65, face.foreground.scale_alpha(0.14))
    ];
    let content = Row::new()
        .push(time("1:12"))
        .push(line)
        .push(time("3:26"))
        .spacing(face.px(8.0))
        .align_y(Alignment::Center);
    container(content).center_y(face.px(SEEK)).into()
}

fn round<'a, Message: 'a>(
    face: &Face<'_>,
    icon: Icon,
    side: f32,
    tint: Color,
    fill: Option<Color>,
) -> Element<'a, Message> {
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
        .into()
}

fn play_button<'a, Message: 'a>(face: &Face<'_>, side: f32) -> Element<'a, Message> {
    let palette = face.palette;
    let fill = Some(palette.accent);
    round(face, Icon::Play, side, palette.on_accent, fill)
}

fn buttons<'a, Message: 'a>(face: &Face<'_>, side: f32) -> Element<'a, Message> {
    row![
        round(face, Icon::Previous, side, face.foreground, None),
        play_button(face, side),
        round(face, Icon::Next, side, face.foreground, None),
    ]
    .spacing(face.px(6.0))
    .into()
}
