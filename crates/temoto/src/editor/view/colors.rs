//! Colors, and the picker that opens below them.

use iced::widget::{Row, button, column, container, row, text};
use iced::{Alignment, Color, Element, Font, Length};
use temoto_deck::Rgb;
use temoto_ui::color_picker::color_picker;
use temoto_ui::hsv::Hsv;
use temoto_ui::icon::Icon;
use temoto_ui::widget::ghost;
use temoto_ui::{Palette, radius, space};

use crate::editor::app::{App, Message};
use crate::editor::draft::Field;
use crate::editor::editing::color_in;
use crate::editor::style;
use crate::editor::tile::color;

/// The color of something, or of several components.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Paint {
    Usual,
    Of(Rgb),
    Several,
}

impl From<Option<Rgb>> for Paint {
    fn from(color: Option<Rgb>) -> Self {
        color.map_or(Self::Usual, Self::Of)
    }
}

impl Paint {
    /// The color that all have, if it is the same.
    pub(super) fn of_all(colors: impl IntoIterator<Item = Option<Rgb>>) -> Self {
        let mut colors = colors.into_iter();
        let first = colors.next().flatten();
        if colors.all(|color| color == first) {
            first.into()
        } else {
            Self::Several
        }
    }

    fn color(self) -> Option<Rgb> {
        match self {
            Self::Of(color) => Some(color),
            Self::Usual | Self::Several => None,
        }
    }
}

impl App {
    /// A color that opens a picker below it.
    pub(super) fn color_view<'a>(
        &'a self,
        name: &'a str,
        field: Field,
        chosen: impl Into<Paint>,
        usual: Color,
    ) -> Element<'a, Message> {
        let chosen = chosen.into();
        let palette = self.palette;
        let open = self
            .color
            .filter(|(open, _)| *open == field)
            .map(|(_, hsv)| hsv);
        let shown = chosen.color().map_or(usual, color);
        let [red, green, blue, _] = shown.into_rgba8();
        let start = Hsv::from_rgb([red, green, blue]);
        let placeholder = Rgb([red, green, blue]).to_string();
        let toggle = Message::OpenColor(open.is_none().then_some((field, start)));
        let state = match chosen {
            Paint::Usual => "As the theme".to_owned(),
            Paint::Of(color) => color.to_string(),
            Paint::Several => "Different".to_owned(),
        };
        let line = button(
            row![
                swatch(shown, palette),
                text(name).size(style::TEXT).width(Length::Fill),
                style::note(state, palette),
            ]
            .spacing(space::M)
            .align_y(Alignment::Center),
        )
        .padding([space::XS + 2.0, space::XS])
        .on_press(toggle)
        .style(ghost(palette, None));
        let picker = open.map(|hsv| {
            let typed = self.typed_in(field).map(str::to_owned);
            let shown = typed
                .clone()
                .or_else(|| chosen.color().map(|color| color.to_string()))
                .unwrap_or_default();
            let is_wrong = typed.is_some_and(|text| color_in(&text).is_none());
            let hex = style::input(&placeholder, &shown, is_wrong, palette, move |text| {
                Message::Typed(field, text)
            })
            .font(Font::MONOSPACE);
            let reset = style::action(
                Icon::Reset,
                "As the theme",
                palette.text,
                palette,
                (chosen != Paint::Usual).then_some(Message::ClearColor(field)),
            );
            self.picker_view(field, hsv, row![hex, reset])
        });
        column![line].push(picker).spacing(space::XS).into()
    }

    /// The picker of an open color, above the color as text.
    pub(super) fn picker_view<'a>(
        &self,
        field: Field,
        hsv: Hsv,
        typed: Row<'a, Message>,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        container(
            column![
                color_picker(hsv, palette, move |hsv| Message::PickColor(field, hsv)),
                typed.spacing(space::S).align_y(Alignment::Center),
            ]
            .push(self.swatches_view(field))
            .spacing(space::S),
        )
        .padding(space::S)
        .style(style::boxed(
            palette.surface[1],
            palette.border,
            radius::CONTROL,
        ))
        .into()
    }

    /// The colors that the deck uses elsewhere.
    fn swatches_view<'a>(&self, field: Field) -> Option<Element<'a, Message>> {
        let palette = self.palette;
        let used = self.draft.as_ref()?.used_colors(field);
        if used.is_empty() {
            return None;
        }
        let swatches = used.into_iter().map(|used| {
            button(swatch(color(used), palette))
                .padding(0)
                .on_press(Message::Typed(field, used.to_string()))
                .style(ghost(palette, None))
                .into()
        });
        let swatches = Row::from_iter(swatches).spacing(space::S).wrap();
        Some(style::field("In use", swatches, palette).into())
    }
}

pub(super) fn swatch<'a>(fill: Color, palette: Palette) -> Element<'a, Message> {
    container("")
        .width(22)
        .height(22)
        .style(style::boxed(fill, palette.muted.scale_alpha(0.6), 6.0))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_components_have_a_color_if_it_is_the_same() {
        let (red, blue) = (Some(Rgb([255, 0, 0])), Some(Rgb([0, 0, 255])));
        assert_eq!(Paint::of_all([red, red]), Paint::Of(Rgb([255, 0, 0])));
        assert_eq!(Paint::of_all([None, None]), Paint::Usual);
        assert_eq!(Paint::of_all([red, blue]), Paint::Several);
        assert_eq!(Paint::of_all([None, blue]), Paint::Several);
    }
}
