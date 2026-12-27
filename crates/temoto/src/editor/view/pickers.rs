//! The lists to choose an app or an icon from.

use iced::widget::{Column, Row, button, column, container, row, text};
use iced::{Alignment, Element, Length};
use temoto_deck::IconSource;
use temoto_system::icons;
use temoto_ui::icon::Icon;
use temoto_ui::space;
use temoto_ui::widget::ghost;

use crate::editor::app::{App, Message};
use crate::editor::dialogs::DIALOG_SEARCH;
use crate::editor::style;

/// More are found by searching.
const MOST_ICONS: usize = 180;
const ICON: f32 = 44.0;

impl App {
    /// Return chooses the `first` that is found.
    fn dialog_search<'a>(
        &self,
        placeholder: &str,
        search: &str,
        first: Option<Message>,
    ) -> Element<'a, Message> {
        style::input(
            placeholder,
            search,
            false,
            self.palette,
            Message::SearchDialog,
        )
        .id(DIALOG_SEARCH)
        .on_submit_maybe(first.filter(|_| !search.trim().is_empty()))
        .into()
    }

    pub(super) fn apps_view<'a>(&'a self, search: &str) -> Element<'a, Message> {
        let palette = self.palette;
        let apps = self.pictures.apps(search);
        let first = apps.first().map(|app| Message::AppChosen(app.id.clone()));
        let list: Element<'a, Message> = if apps.is_empty() {
            style::note("No installed app is called that.", palette)
        } else {
            let rows = apps.into_iter().map(|app| {
                let icon = IconSource::App(app.id.clone());
                button(
                    row![
                        self.pictures.show(&icon, 24.0, palette.text),
                        text(&app.name).size(style::TEXT)
                    ]
                    .spacing(space::M)
                    .align_y(Alignment::Center),
                )
                .padding([space::S, space::M])
                .width(Length::Fill)
                .on_press_with(|| Message::AppChosen(app.id.clone()))
                .style(ghost(palette, None))
                .into()
            });
            Column::from_iter(rows).into()
        };
        column![
            self.dialog_search("Search your apps", search, first),
            style::scroll(list, palette)
                .height(Length::Fill)
                .width(Length::Fill)
        ]
        .spacing(space::M)
        .into()
    }

    pub(super) fn icons_view<'a>(&'a self, search: &str) -> Element<'a, Message> {
        let palette = self.palette;
        let found = icons::search(search);
        let count = found.len();
        let first = found
            .first()
            .map(|icon| Message::IconChosen(IconSource::Library(icon.name.to_owned())));
        let shown = found.into_iter().take(MOST_ICONS).map(|icon| {
            let source = IconSource::Library(icon.name.to_owned());
            let picture = self.pictures.show(&source, 22.0, palette.text);
            let choose = button(container(picture).center(Length::Fill))
                .width(ICON)
                .height(ICON)
                .padding(0)
                .on_press(Message::IconChosen(source))
                .style(ghost(palette, None));
            temoto_ui::widget::hint(choose.into(), icon.name, palette)
        });
        let note = match count {
            0 => Some("No icon is called that.".to_owned()),
            count if count > MOST_ICONS => {
                Some(format!("{} more. Search to find them.", count - MOST_ICONS))
            }
            _ => None,
        };
        let grid = column![Row::from_iter(shown).wrap()]
            .push(note.map(|note| style::note(note, palette)))
            .spacing(space::M);
        column![
            self.dialog_search("Search, such as “light” or “game”", search, first),
            style::scroll(grid, palette)
                .height(Length::Fill)
                .width(Length::Fill),
            style::action(
                Icon::Folder,
                "Use a picture of your own…",
                palette.text,
                palette,
                Some(Message::ChooseFile)
            ),
        ]
        .spacing(space::M)
        .into()
    }
}
