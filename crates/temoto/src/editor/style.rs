//! The editor's look, drawn from the design tokens in `temoto-ui`.

use iced::advanced::text::highlighter::PlainText;
use iced::overlay::menu;
use iced::widget::{
    Column, Scrollable, TextEditor, button, column, container, pick_list, row, scrollable, svg,
    text, text_editor, text_input, toggler,
};
use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector, font,
};
use temoto_ui::icon::Icon;
use temoto_ui::widget::{ghost, mix};
use temoto_ui::{Palette, Scheme, radius, space};

pub const TEXT: f32 = 13.0;
pub const SMALL: f32 = 12.0;
pub const BOLD: Font = Font {
    weight: font::Weight::Semibold,
    ..Font::DEFAULT
};

/// An iced theme built from `palette`, so stock widgets match the custom ones.
pub fn theme(palette: Palette) -> Theme {
    let name = match palette.scheme {
        Scheme::Dark => "Temoto dark",
        Scheme::Light => "Temoto light",
    };
    Theme::custom(
        name,
        iced::theme::Palette {
            background: palette.background,
            text: palette.text,
            primary: palette.accent,
            success: palette.success,
            warning: palette.warning,
            danger: palette.danger,
        },
    )
}

pub fn background(palette: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(palette.text),
        background: Some(Background::Color(palette.background)),
        ..container::Style::default()
    }
}

/// A raised area, such as a sidebar.
pub fn panel(palette: Palette) -> impl Fn(&Theme) -> container::Style {
    boxed(palette.surface[0], palette.border, radius::CARD)
}

/// A group of settings inside a panel or dialog.
pub fn group(palette: Palette) -> impl Fn(&Theme) -> container::Style {
    boxed(palette.surface[1], palette.border, radius::CONTROL)
}

pub fn boxed(fill: Color, border: Color, corner: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: border,
            width: 1.0,
            radius: corner.into(),
        },
        ..container::Style::default()
    }
}

/// A line above the deck.
pub fn banner<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    tone: Color,
    palette: Palette,
) -> Element<'a, Message> {
    container(content)
        .padding(space::M)
        .style(boxed(
            mix(palette.surface[0], tone, 0.12),
            tone.scale_alpha(0.4),
            radius::CARD,
        ))
        .into()
}

/// A dialog floating over a dimmed window.
pub fn dialog(palette: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        text_color: Some(palette.text),
        background: Some(Background::Color(palette.surface[0])),
        border: Border {
            color: palette.border,
            width: 1.0,
            radius: radius::FLOATING.into(),
        },
        shadow: Shadow {
            color: Color::BLACK.scale_alpha(0.35),
            offset: Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        },
        snap: true,
    }
}

pub fn scrim(palette: Palette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(palette.scrim)),
        ..container::Style::default()
    }
}

pub fn icon<'a, Message: 'a>(icon: Icon, side: f32, color: Color) -> Element<'a, Message> {
    svg(icon.handle())
        .width(side)
        .height(side)
        .style(move |_, _| svg::Style { color: Some(color) })
        .into()
}

pub fn heading<'a, Message: 'a>(label: impl text::IntoFragment<'a>) -> Element<'a, Message> {
    text(label).size(15).font(BOLD).into()
}

/// A small title above a group of controls.
pub fn caption<'a, Message: 'a>(
    label: impl text::IntoFragment<'a>,
    palette: Palette,
) -> Element<'a, Message> {
    text(label)
        .size(SMALL)
        .font(BOLD)
        .color(palette.muted)
        .into()
}

pub fn note<'a, Message: 'a>(
    label: impl text::IntoFragment<'a>,
    palette: Palette,
) -> Element<'a, Message> {
    text(label).size(SMALL).color(palette.muted).into()
}

/// A caption with its control below.
pub fn field<'a, Message: 'a>(
    label: &'a str,
    control: impl Into<Element<'a, Message>>,
    palette: Palette,
) -> Column<'a, Message> {
    column![caption(label, palette), control.into()].spacing(space::XS + 2.0)
}

/// One line of text to edit.
pub fn input<'a, Message: Clone + 'a>(
    placeholder: &str,
    value: &str,
    is_wrong: bool,
    palette: Palette,
    on_input: impl Fn(String) -> Message + 'a,
) -> text_input::TextInput<'a, Message> {
    text_input(placeholder, value)
        .size(TEXT)
        .padding([7.0, space::S + 2.0])
        .on_input(on_input)
        .style(move |_, status| {
            let border = match (is_wrong, status) {
                (true, _) => palette.danger,
                (false, text_input::Status::Focused { .. }) => palette.accent,
                (false, text_input::Status::Hovered) => palette.muted.scale_alpha(0.6),
                _ => palette.border,
            };
            text_input::Style {
                background: Background::Color(palette.background),
                border: Border {
                    color: border,
                    width: 1.0,
                    radius: radius::CONTROL.into(),
                },
                icon: palette.muted,
                placeholder: palette.muted.scale_alpha(0.7),
                value: palette.text,
                selection: palette.accent.scale_alpha(0.35),
            }
        })
}

/// Several lines of text to edit, wrapped where they are too long.
pub fn editor<'a, Message: Clone + 'a>(
    placeholder: &'a str,
    content: &'a text_editor::Content,
    palette: Palette,
) -> TextEditor<'a, PlainText, Message> {
    text_editor(content)
        .placeholder(placeholder)
        .size(TEXT)
        .padding([7.0, space::S + 2.0])
        .wrapping(text::Wrapping::WordOrGlyph)
        .style(move |_, status| text_editor::Style {
            background: Background::Color(palette.background),
            border: Border {
                color: match status {
                    text_editor::Status::Focused { .. } => palette.accent,
                    text_editor::Status::Hovered => palette.muted.scale_alpha(0.6),
                    _ => palette.border,
                },
                width: 1.0,
                radius: radius::CONTROL.into(),
            },
            placeholder: palette.muted.scale_alpha(0.7),
            value: palette.text,
            selection: palette.accent.scale_alpha(0.35),
        })
}

/// A switch with its label on the left.
pub fn switch<'a, Message: Clone + 'a>(
    label: &'a str,
    is_on: bool,
    palette: Palette,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    let control = toggler(is_on)
        .size(18)
        .on_toggle(on_toggle)
        .style(move |_, status| {
            let is_on = match status {
                toggler::Status::Active { is_toggled }
                | toggler::Status::Hovered { is_toggled }
                | toggler::Status::Disabled { is_toggled } => is_toggled,
            };
            toggler::Style {
                background: Background::Color(if is_on {
                    palette.accent
                } else {
                    palette.surface[2]
                }),
                background_border_width: 1.0,
                background_border_color: palette.border,
                foreground: Background::Color(if is_on {
                    palette.on_accent
                } else {
                    palette.muted
                }),
                foreground_border_width: 0.0,
                foreground_border_color: Color::TRANSPARENT,
                text_color: None,
                border_radius: None,
                padding_ratio: 0.15,
            }
        });
    row![text(label).size(TEXT).width(Length::Fill), control]
        .align_y(Alignment::Center)
        .into()
}

/// A drop-down list as wide as its panel.
pub fn choice<'a, T, Message>(
    options: Vec<T>,
    selected: Option<T>,
    placeholder: &str,
    palette: Palette,
    on_select: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message>
where
    T: ToString + PartialEq + Clone + 'a,
    Message: Clone + 'a,
{
    pick_list(options, selected, on_select)
        .placeholder(placeholder.to_owned())
        .text_size(TEXT)
        .padding([7.0, space::S + 2.0])
        .width(Length::Fill)
        .style(move |_, status| pick_list::Style {
            text_color: palette.text,
            placeholder_color: palette.muted,
            handle_color: palette.muted,
            background: Background::Color(match status {
                pick_list::Status::Active => palette.background,
                _ => palette.surface[1],
            }),
            border: Border {
                color: palette.border,
                width: 1.0,
                radius: radius::CONTROL.into(),
            },
        })
        .menu_style(move |_| menu::Style {
            background: Background::Color(palette.surface[1]),
            border: Border {
                color: palette.border,
                width: 1.0,
                radius: radius::CONTROL.into(),
            },
            text_color: palette.text,
            selected_text_color: palette.on_accent,
            selected_background: Background::Color(palette.accent),
            shadow: Shadow::default(),
        })
        .into()
}

/// A flat button with an icon and a label, `tone` for both.
pub fn action<'a, Message: Clone + 'a>(
    glyph: Icon,
    label: impl text::IntoFragment<'a>,
    tone: Color,
    palette: Palette,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let tone = if on_press.is_some() {
        tone
    } else {
        mix(palette.surface[0], palette.muted, 0.5)
    };
    button(
        row![icon(glyph, 15.0, tone), text(label).size(TEXT).color(tone)]
            .spacing(space::S)
            .align_y(Alignment::Center),
    )
    .padding([space::XS + 2.0, space::S])
    .on_press_maybe(on_press)
    .style(ghost(palette, None))
    .into()
}

/// Scrolls with a slim bar beside the content.
pub fn scroll<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    palette: Palette,
) -> Scrollable<'a, Message> {
    let bar = scrollable::Scrollbar::new().width(5).scroller_width(5);
    scrollable(content)
        .direction(scrollable::Direction::Vertical(bar.spacing(space::XS)))
        .style(move |theme, status| {
            let is_used = !matches!(status, scrollable::Status::Active { .. });
            let shade = if is_used { 0.7 } else { 0.3 };
            let usual = scrollable::default(theme, status);
            let rail = scrollable::Rail {
                background: None,
                border: Border::default(),
                scroller: scrollable::Scroller {
                    background: Background::Color(palette.muted.scale_alpha(shade)),
                    border: Border {
                        radius: radius::PILL.into(),
                        ..Border::default()
                    },
                },
            };
            scrollable::Style {
                container: container::Style::default(),
                vertical_rail: rail,
                horizontal_rail: rail,
                ..usual
            }
        })
}
