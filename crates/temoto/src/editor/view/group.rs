//! What several selected components have in common.

use iced::widget::{Column, column, container, row, text};
use iced::{Alignment, Element, Length};
use temoto_ui::icon::Icon;
use temoto_ui::space;
use temoto_ui::widget::small_icon_button;

use super::colors::Paint;
use crate::editor::app::{App, Message};
use crate::editor::draft::{Draft, Edit, Field};
use crate::editor::style;
use crate::editor::tile::phone_palette;

const HINT: &str = "Drag one to move them all. Shift+click adds one or leaves it out.";

impl App {
    pub(super) fn group_view<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let title = format!("{} components", draft.selected_ids().len());
        let head = row![
            column![
                text(title).size(16).font(style::BOLD),
                style::note(HINT, palette)
            ]
            .spacing(space::XS)
            .width(Length::Fill),
            small_icon_button(
                Icon::Close,
                "Done (Esc)",
                palette,
                Some(Message::Select(None))
            ),
        ]
        .spacing(space::M)
        .align_y(Alignment::Start);
        let content = Column::new()
            .push(head)
            .push(self.group_colors_view(draft))
            .push(self.group_actions_view(draft))
            .spacing(space::L);
        style::scroll(container(content).padding(space::L), palette).into()
    }

    fn group_colors_view<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let phone = phone_palette(draft.profile().theme);
        let styles = || draft.selection().map(|component| &component.style);
        let background = Paint::of_all(styles().map(|style| style.background));
        let foreground = Paint::of_all(styles().map(|style| style.foreground));
        style::field(
            "Colors",
            column![
                self.color_view(
                    "Background",
                    Field::Backgrounds,
                    background,
                    phone.surface[0]
                ),
                self.color_view("Text and icon", Field::Foregrounds, foreground, phone.text),
            ]
            .spacing(space::XS),
            self.palette,
        )
        .into()
    }

    fn group_actions_view<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let ids: Vec<_> = draft.selected_ids().iter().copied().collect();
        let edit = |edit| Some(Message::Edit(Box::new(edit)));
        column![
            style::action(
                Icon::Remove,
                "Take off this page (Del)",
                palette.text,
                palette,
                edit(Edit::TakeOff(ids.clone())),
            ),
            style::action(
                Icon::Duplicate,
                "Duplicate (Ctrl+D)",
                palette.text,
                palette,
                edit(Edit::Duplicate(ids.clone())),
            ),
            style::action(
                Icon::Delete,
                "Delete everywhere",
                palette.danger,
                palette,
                edit(Edit::Delete(ids)),
            ),
        ]
        .into()
    }
}
