//! Where a button goes: an app, a website or a page.

use iced::Element;
use iced::widget::column;
use temoto_deck::{Component, PageId, Step, Website};
use temoto_ui::space;
use temoto_ui::widget::secondary_button;

use super::inspector::change;
use crate::editor::app::{App, Message};
use crate::editor::draft::{Draft, Field};
use crate::editor::steps::Slot;
use crate::editor::style;

#[derive(Debug, Clone, PartialEq, Eq)]
struct PageChoice(PageId, String);

impl std::fmt::Display for PageChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

impl App {
    pub(super) fn app_view(&self, slot: Slot, id: &str) -> Element<'_, Message> {
        let name = match id {
            "" => "Choose an app…".to_owned(),
            id => self.pictures.app_name(id).unwrap_or_else(|| id.to_owned()),
        };
        secondary_button(name, self.palette, Message::ChooseApp(slot.into()))
    }

    pub(super) fn website_view<'a>(
        &'a self,
        component: &'a Component,
        slot: Slot,
        url: &'a str,
    ) -> Element<'a, Message> {
        let is_wrong = !url.is_empty() && Website::read(url).is_none();
        style::input("example.com", url, is_wrong, self.palette, move |url| {
            let field = slot.field(Field::Website(component.id));
            change(slot.filled(component, Step::Website { url }), Some(field))
        })
        .into()
    }

    pub(super) fn page_view<'a>(
        &'a self,
        component: &'a Component,
        slot: Slot,
        chosen: Option<PageId>,
    ) -> Element<'a, Message> {
        let pages: Vec<PageChoice> = self
            .draft
            .iter()
            .flat_map(|draft| {
                let profile = draft.profile();
                let pages = profile.pages.iter();
                pages.filter_map(|page| Some(PageChoice(page.id, profile.page_name(page.id)?)))
            })
            .collect();
        let is_elsewhere = chosen.is_some_and(|chosen| {
            let deck = self.draft.as_ref().map(Draft::deck);
            let mut profiles = deck.iter().flat_map(|deck| &deck.profiles);
            pages.iter().all(|page| page.0 != chosen)
                && profiles.any(|profile| profile.page(chosen).is_some())
        });
        let chosen = pages.iter().find(|page| Some(page.0) == chosen).cloned();
        let list = style::choice(
            pages,
            chosen,
            "Choose a page",
            self.palette,
            move |choice| {
                let page = Some(choice.0);
                change(slot.filled(component, Step::Page { page }), None)
            },
        );
        let note = is_elsewhere.then(|| {
            let text = "It goes to a page of another profile. Make a new button for this one.";
            style::note(text, self.palette)
        });
        column![list].push(note).spacing(space::S).into()
    }
}
