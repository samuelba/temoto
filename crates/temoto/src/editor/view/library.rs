//! What can be put on a page: new components, and those that exist.

use iced::widget::{Column, column, container, row, text};
use iced::{Alignment, Element, Length};
use temoto_deck::{Component, IconSource};
use temoto_ui::icon::Icon;
use temoto_ui::space;
use temoto_ui::widget::{mix, pill};

use crate::editor::app::{App, Carried, Message, SEARCH, Tab};
use crate::editor::draft::Draft;
use crate::editor::source::source;
use crate::editor::{catalog, style};

impl App {
    pub(super) fn library_view<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let tabs = row![
            pill(
                "New",
                self.tab == Tab::New,
                palette,
                Message::OpenTab(Tab::New)
            ),
            pill(
                "Yours",
                self.tab == Tab::Yours,
                palette,
                Message::OpenTab(Tab::Yours)
            ),
        ]
        .spacing(space::XS);
        let search =
            style::input("Search", &self.search, false, palette, Message::Search).id(SEARCH);
        let list = match self.tab {
            Tab::New => self.new_components(),
            Tab::Yours => self.your_components(draft),
        };
        let hint = match self.tab {
            Tab::New => "Drag onto the page, or click to add.",
            Tab::Yours => "Drag onto the page, or click to edit.",
        };
        container(
            column![
                tabs,
                search,
                style::scroll(list, palette).height(Length::Fill),
                style::note(hint, palette),
            ]
            .spacing(space::M),
        )
        .padding(space::M)
        .height(Length::Fill)
        .style(style::panel(palette))
        .into()
    }

    fn new_components(&self) -> Element<'_, Message> {
        let groups = catalog::found(&self.search);
        if groups.is_empty() {
            return style::note("Nothing is called that.", self.palette);
        }
        let groups = groups.into_iter().map(|(title, entries)| {
            let entries = entries.into_iter().map(|entry| {
                let icon = catalog::kind_icon(&entry.kind);
                let name = catalog::name(&entry.kind).to_owned();
                self.entry(&icon, name, None, Carried::New(entry.kind))
            });
            Column::new()
                .push(container(style::caption(title, self.palette)).padding([space::XS, space::S]))
                .extend(entries)
                .into()
        });
        Column::from_iter(groups).spacing(space::M).into()
    }

    fn your_components<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let components: Vec<&Component> = draft
            .deck()
            .library
            .iter()
            .filter(|component| {
                let names = format!(
                    "{} {}",
                    self.title(component),
                    catalog::name(&component.kind)
                );
                catalog::matches(&self.search, &names)
            })
            .collect();
        if components.is_empty() {
            let text = if draft.deck().library.is_empty() {
                "You have no components yet."
            } else {
                "None of yours is called that."
            };
            return style::note(text, self.palette);
        }
        let entries = components.into_iter().map(|component| {
            let pages = draft
                .profile()
                .pages
                .iter()
                .filter(|page| {
                    let mut placements = page.placements.iter();
                    placements.any(|placement| placement.component == component.id)
                })
                .count();
            let state = match pages {
                0 => "Not shown",
                _ if self.shows(component.id) => "On this page",
                1 => "On another page",
                _ => "On other pages",
            };
            self.entry(
                &catalog::icon(component),
                self.title(component),
                Some(state),
                Carried::Yours(component.id),
            )
        });
        Column::from_iter(entries).into()
    }

    fn entry<'a>(
        &self,
        icon: &IconSource,
        name: String,
        state: Option<&'a str>,
        what: Carried,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let is_shown = matches!(&what, Carried::Yours(id) if self.shows(*id));
        let tint = if is_shown {
            palette.accent
        } else {
            palette.muted
        };
        let names = column![text(name).size(style::TEXT).wrapping(text::Wrapping::None)]
            .push(state.map(|state| style::note(state, palette)));
        let content = row![
            self.pictures.show(icon, 18.0, tint),
            container(names).width(Length::Fill).clip(true),
            style::icon(
                Icon::Plus,
                14.0,
                mix(palette.surface[0], palette.muted, 0.6)
            ),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center);
        let hover = palette.text.scale_alpha(0.06);
        source(
            container(content)
                .padding([space::XS + 3.0, space::S])
                .width(Length::Fill),
            hover,
            move |touch| Message::Carry(what.clone(), touch),
        )
    }
}
