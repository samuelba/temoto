//! The lists to choose an app or an icon from.

use iced::widget::{Column, Row, button, column, container, row, text};
use iced::{Alignment, Element, Length};
use temoto_deck::IconSource;
use temoto_system::icons;
use temoto_ui::icon::Icon;
use temoto_ui::space;
use temoto_ui::widget::ghost;

use crate::editor::app::{App, Chooser, Dialog, Message};
use crate::editor::dialogs::{DIALOG_LIST, DIALOG_SEARCH};
use crate::editor::style;
use crate::templates::Template;

/// More are found by searching.
const MOST_ICONS: usize = 180;
pub const ICON: f32 = 44.0;
/// How many icons are in a row of the dialog.
pub const COLUMNS: usize = 11;
/// The height of an app in the list.
pub const ROW: f32 = 40.0;

/// What a new page can start with: nothing, or one of the templates.
fn page_starts() -> impl Iterator<Item = Option<Template>> {
    std::iter::once(None).chain(Template::ALL.map(Some))
}

impl App {
    /// How many entries an open list has.
    pub fn choices(&self) -> usize {
        match &self.dialog {
            Some(Dialog::Apps(_, chooser)) => self.pictures.apps(&chooser.search).len(),
            Some(Dialog::Icons(_, chooser)) => icons::search(&chooser.search).len().min(MOST_ICONS),
            Some(Dialog::Pages(_)) => page_starts().count(),
            _ => 0,
        }
    }

    /// Chooses the entry that the keys are at.
    pub fn highlighted(&self) -> Option<Message> {
        match self.dialog.as_ref()? {
            Dialog::Apps(_, chooser) => {
                let apps = self.pictures.apps(&chooser.search);
                Some(Message::AppChosen(apps.get(chooser.at)?.id.clone()))
            }
            Dialog::Icons(_, chooser) => {
                let found = icons::search(&chooser.search);
                let name = found.get(chooser.at)?.name.to_owned();
                Some(Message::IconChosen(IconSource::Library(name)))
            }
            Dialog::Pages(chooser) => page_starts().nth(chooser.at).map(Message::PageChosen),
            Dialog::Devices(_) | Dialog::Script(..) => None,
        }
    }

    pub(super) fn pages_view<'a>(&'a self, chooser: &Chooser) -> Element<'a, Message> {
        let palette = self.palette;
        let starts = page_starts().enumerate().map(|(index, template)| {
            let (name, about, icon) = match template {
                Some(template) => (template.name(), template.about(), template.icon()),
                None => ("Empty", "To fill it yourself", "square-dashed"),
            };
            let icon = IconSource::Library(icon.to_owned());
            let mark = (index == chooser.at).then_some(palette.surface[2]);
            button(
                row![
                    self.pictures.show(&icon, 24.0, palette.accent),
                    column![
                        text(name).size(style::TEXT).font(style::BOLD),
                        style::note(about, palette)
                    ]
                    .spacing(2),
                ]
                .spacing(space::L)
                .align_y(Alignment::Center),
            )
            .padding([space::S, space::M])
            .width(Length::Fill)
            .on_press(Message::PageChosen(template))
            .style(ghost(palette, mark))
            .into()
        });
        column![
            Column::from_iter(starts).spacing(space::XS),
            style::note("↑ ↓ to move, Enter to choose", palette),
        ]
        .spacing(space::M)
        .into()
    }

    fn dialog_search<'a>(&self, placeholder: &str, search: &str) -> Element<'a, Message> {
        style::input(
            placeholder,
            search,
            false,
            self.palette,
            Message::SearchDialog,
        )
        .id(DIALOG_SEARCH)
        .on_submit_maybe(self.highlighted())
        .into()
    }

    pub(super) fn apps_view<'a>(&'a self, chooser: &Chooser) -> Element<'a, Message> {
        let palette = self.palette;
        let apps = self.pictures.apps(&chooser.search);
        let list: Element<'a, Message> = if apps.is_empty() {
            style::note("No installed app is called that.", palette)
        } else {
            let rows = apps.into_iter().enumerate().map(|(index, app)| {
                let icon = IconSource::App(app.id.clone());
                let mark = (index == chooser.at).then_some(palette.surface[2]);
                button(
                    row![
                        self.pictures.show(&icon, 24.0, palette.text),
                        text(&app.name)
                            .size(style::TEXT)
                            .wrapping(text::Wrapping::None)
                    ]
                    .spacing(space::M)
                    .height(Length::Fill)
                    .align_y(Alignment::Center),
                )
                .padding([0.0, space::M])
                .width(Length::Fill)
                .height(ROW)
                .on_press_with(|| Message::AppChosen(app.id.clone()))
                .style(ghost(palette, mark))
                .into()
            });
            Column::from_iter(rows).into()
        };
        column![
            self.dialog_search("Search your apps", &chooser.search),
            style::scroll(list, palette)
                .id(DIALOG_LIST)
                .height(Length::Fill)
                .width(Length::Fill),
            style::note("↑ ↓ to move, Enter to choose", palette),
        ]
        .spacing(space::M)
        .into()
    }

    pub(super) fn icons_view<'a>(&'a self, chooser: &Chooser) -> Element<'a, Message> {
        let palette = self.palette;
        let found = icons::search(&chooser.search);
        let count = found.len();
        let shown: Vec<_> = found
            .into_iter()
            .take(MOST_ICONS)
            .enumerate()
            .map(|(index, icon)| {
                let source = IconSource::Library(icon.name.to_owned());
                let picture = self.pictures.show(&source, 22.0, palette.text);
                let mark = (index == chooser.at).then_some(palette.surface[2]);
                let choose = button(container(picture).center(Length::Fill))
                    .width(ICON)
                    .height(ICON)
                    .padding(0)
                    .on_press(Message::IconChosen(source))
                    .style(ghost(palette, mark));
                temoto_ui::widget::hint(choose.into(), icon.name, palette)
            })
            .collect();
        let note = match count {
            0 => Some("No icon is called that.".to_owned()),
            count if count > MOST_ICONS => {
                Some(format!("{} more. Search to find them.", count - MOST_ICONS))
            }
            _ => None,
        };
        let mut shown = shown.into_iter();
        let rows = std::iter::from_fn(|| {
            let row: Vec<_> = shown.by_ref().take(COLUMNS).collect();
            (!row.is_empty()).then(|| Row::from_vec(row).into())
        });
        let grid = column![Column::from_iter(rows)]
            .push(note.map(|note| style::note(note, palette)))
            .spacing(space::M);
        column![
            self.dialog_search("Search, such as “light” or “game”", &chooser.search),
            style::scroll(grid, palette)
                .id(DIALOG_LIST)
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
