//! The page as it looks on the phone, and the tabs of the profile's pages.

use iced::widget::{Row, button, canvas, center, column, container, responsive, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Size, Vector};
use temoto_deck::Orientation;
use temoto_ui::icon::Icon;
use temoto_ui::widget::small_icon_button;
use temoto_ui::{Palette, radius, space};

use super::over;
use crate::editor::app::{App, Message};
use crate::editor::board::{Board, Target};
use crate::editor::draft::{Draft, Edit};
use crate::editor::geometry::{BAR, Cells, Screen};
use crate::editor::sheet::sheet;
use crate::editor::style;
use crate::editor::tile::{phone_palette, tile};

/// A common phone, until one is paired.
const USUAL_SCREEN: (u16, u16) = (411, 891);
const BEZEL: f32 = 8.0;
const DOT: f32 = 7.0;

impl App {
    pub(super) fn phone_view<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let picture = responsive(move |room| {
            let screen = self.screen(draft);
            let around = 2.0 * BEZEL;
            let scale = screen.scale_in(Size::new(room.width - around, room.height - around));
            center(self.phone(draft, screen, scale)).into()
        });
        column![self.page_tabs(draft), picture]
            .spacing(space::M)
            .width(Length::Fill)
            .into()
    }

    /// The screen of a phone with this profile, best of one that is connected.
    fn screen(&self, draft: &Draft) -> Screen {
        let profile = draft.profile();
        let phones = self.status.phones.iter();
        let (width, height) = phones
            .filter(|phone| phone.profile == profile.id && phone.width > 0 && phone.height > 0)
            .max_by_key(|phone| phone.connected.is_some())
            .map_or(USUAL_SCREEN, |phone| (phone.width, phone.height));
        Screen::new(width, height, profile.orientation)
    }

    fn page_tabs<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let shown = draft.page().id;
        let pages = &draft.profile().pages;
        let tabs = pages.iter().map(|page| {
            let is_shown = page.id == shown;
            button(text(draft.profile().page_name(page.id).unwrap_or_default()).size(style::TEXT))
                .padding([space::XS + 2.0, space::M])
                .on_press(Message::OpenPage(page.id))
                .style(tab(palette, is_shown))
                .into()
        });
        let add = small_icon_button(
            Icon::Plus,
            "New page",
            palette,
            Some(Message::Edit(Box::new(Edit::AddPage))),
        );
        container(
            Row::from_iter(tabs)
                .push(add)
                .spacing(space::XS)
                .align_y(Alignment::Center)
                .wrap(),
        )
        .center_x(Length::Fill)
        .into()
    }

    fn phone<'a>(&'a self, draft: &'a Draft, screen: Screen, scale: f32) -> Element<'a, Message> {
        let palette = phone_palette(draft.profile().theme);
        let cells = Cells::new(screen, draft.profile().grid, scale);
        let preview = self
            .drag
            .map(|(component, area)| (area, draft.arranged(component, area)));
        let target = match &preview {
            Some((area, result)) => Some(Target {
                area: *area,
                fits: result.is_ok(),
            }),
            None => self.carry_target(),
        };
        let page = draft.page();
        let shown = preview
            .as_ref()
            .and_then(|(_, result)| result.as_ref().ok())
            .and_then(|deck| deck.profile(draft.profile().id)?.page(page.id))
            .unwrap_or(page);
        let heat = self.heat_shown();
        let tiles = shown.placements.iter().filter_map(|placement| {
            let component = draft.deck().component(placement.component)?;
            let size = cells.size(placement.area);
            let heat = heat.filter(|(id, _)| *id == component.id);
            let tile = tile(
                component,
                draft.profile(),
                &self.pictures,
                palette,
                size,
                scale,
                heat.map(|(_, index)| index),
            );
            Some((cells.bounds(placement.area), tile))
        });
        let board = Board {
            cells,
            placements: shown.placements.clone(),
            selected: draft.selected().map(|component| component.id),
            target,
            is_carrying: self.carry.is_some(),
            palette,
        };
        let touches = canvas(board).width(Length::Fill).height(Length::Fill);
        let touches = Element::from(touches).map(Message::Board);
        let page = over(sheet(tiles), touches);
        let bar = BAR * scale;
        let dots = dots(draft, palette, scale);
        let content: Element<'a, Message> = if draft.profile().orientation == Orientation::Landscape
        {
            row![page, container(dots).center_y(Length::Fill).center_x(bar)].into()
        } else {
            column![page, container(dots).center_x(Length::Fill).center_y(bar)].into()
        };
        let corner = 28.0 * scale + BEZEL;
        container(
            container(content)
                .width(screen.0.width * scale)
                .height(screen.0.height * scale),
        )
        .padding(BEZEL)
        .style(move |_| container::Style {
            background: Some(Background::Color(palette.background)),
            border: Border {
                color: Color::from_rgb8(0x3a, 0x3f, 0x4b),
                width: BEZEL / 2.0,
                radius: corner.into(),
            },
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.28),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 28.0,
            },
            ..container::Style::default()
        })
        .into()
    }
}

fn dots<'a>(draft: &Draft, palette: Palette, scale: f32) -> Element<'a, Message> {
    let count = draft.profile().pages.len();
    let shown = draft.page_index();
    let dot = |index: usize| {
        let color = if index == shown {
            palette.accent
        } else {
            palette.muted.scale_alpha(0.4)
        };
        container("")
            .width(DOT * scale)
            .height(DOT * scale)
            .style(style::boxed(color, Color::TRANSPARENT, radius::PILL))
            .into()
    };
    if count < 2 {
        return text("").into();
    }
    let spacing = space::S * scale;
    if draft.profile().orientation == Orientation::Landscape {
        iced::widget::Column::from_iter((0..count).map(dot))
            .spacing(spacing)
            .into()
    } else {
        Row::from_iter((0..count).map(dot)).spacing(spacing).into()
    }
}

fn tab(palette: Palette, is_shown: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match (is_shown, status) {
            (true, _) => Some(Background::Color(palette.surface[2])),
            (false, button::Status::Hovered) => Some(Background::Color(palette.surface[1])),
            _ => None,
        },
        text_color: if is_shown {
            palette.text
        } else {
            palette.muted
        },
        border: Border {
            radius: radius::PILL.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}
