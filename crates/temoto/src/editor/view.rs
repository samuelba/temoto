//! The window: the library on the left, the phone in the middle, and what is selected on the
//! right.

mod colors;
mod command;
mod goals;
mod group;
mod inspector;
mod keys;
mod library;
mod measures;
mod phone;
pub mod pickers;
mod script;
mod settings;
mod sound;
mod steps;
mod touchpad;
mod trying;

use iced::widget::{Space, button, center, column, container, mouse_area, opaque, pin, row, text};
use iced::widget::{Stack, stack};
use iced::{Alignment, Background, Border, Element, Length};
use temoto_deck::Profile;
use temoto_ui::icon::Icon;
use temoto_ui::widget::{divider, floating, icon_button, primary_button, secondary_button};
use temoto_ui::{radius, space};

use super::app::{App, Carried, Dialog, Link, Message, Toast};
use super::catalog;
use super::devices::profile_name;
use super::draft::{Draft, Edit, Field};
use super::style;
use super::updates::Step;

const LIBRARY: f32 = 248.0;
const INSPECTOR: f32 = 296.0;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Choice(temoto_deck::ProfileId, String);

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

impl From<&Profile> for Choice {
    fn from(profile: &Profile) -> Self {
        Self(profile.id, profile_name(profile))
    }
}

impl App {
    pub fn view(&self) -> Element<'_, Message> {
        let content = match &self.draft {
            Some(draft) => self.editor(draft),
            None => self.waiting(),
        };
        let base = container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(space::M)
            .style(style::background(self.palette));
        stack![base]
            .push(
                self.carry
                    .as_ref()
                    .map(|carry| self.chip(&carry.what, carry.at)),
            )
            .push(self.dialog.as_ref().map(|dialog| self.dialog(dialog)))
            .push(self.toast.as_ref().map(|toast| self.toast_view(toast)))
            .into()
    }

    fn editor<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let inspector = match draft.selected() {
            Some(component) => self.component_view(component),
            None if draft.selected_ids().is_empty() => self.settings_view(draft),
            None => self.group_view(draft),
        };
        let panels = row![
            container(self.library_view(draft)).width(LIBRARY),
            self.phone_view(draft),
            container(inspector)
                .width(INSPECTOR)
                .height(Length::Fill)
                .padding(space::M)
                .style(style::panel(self.palette)),
        ]
        .spacing(space::M)
        .height(Length::Fill);
        let lost = match &self.link {
            // The installer restarts it.
            Link::Gone(_) if matches!(self.updates.step, Step::Installing(_)) => None,
            Link::Gone(reason) => Some(self.lost_view(reason)),
            _ => None,
        };
        column![self.header(draft)]
            .push(self.news_view())
            .push(lost)
            .push(self.lost_deck_view())
            .push(panels)
            .spacing(space::M)
            .into()
    }

    fn header<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let profiles: Vec<Choice> = draft.deck().profiles.iter().map(Choice::from).collect();
        let shown = Choice::from(draft.profile());
        let profile = style::choice(profiles, Some(shown), "Profile", palette, |choice| {
            Message::OpenProfile(choice.0)
        });
        let when = |is_possible: bool, message| is_possible.then_some(message);
        row![
            text("Temoto").size(18).font(style::BOLD),
            divider(palette),
            container(profile).width(180),
            icon_button(
                Icon::Plus,
                "New profile",
                palette,
                false,
                Some(Message::Edit(Box::new(Edit::AddProfile)))
            ),
            icon_button(
                Icon::Tune,
                "Page and profile",
                palette,
                false,
                when(!draft.selected_ids().is_empty(), Message::Select(None))
            ),
            Space::new().width(Length::Fill),
            icon_button(
                Icon::Undo,
                "Undo (Ctrl+Z)",
                palette,
                false,
                when(draft.can_undo(), Message::Undo)
            ),
            icon_button(
                Icon::Redo,
                "Redo (Ctrl+Shift+Z)",
                palette,
                false,
                when(draft.can_redo(), Message::Redo)
            ),
            divider(palette),
            self.phones_button(),
        ]
        .spacing(space::S)
        .align_y(Alignment::Center)
        .into()
    }

    /// Tells which phones are connected, and opens their dialog.
    fn phones_button(&self) -> Element<'_, Message> {
        let palette = self.palette;
        if self.status.phones.is_empty() {
            let pair = Message::OpenDevices { pair: true };
            return primary_button(Icon::Phone, "Pair a phone", palette, pair);
        }
        let mut connected = self
            .status
            .phones
            .iter()
            .filter(|phone| phone.connected.is_some());
        let (label, tone) = match (connected.next(), connected.count()) {
            (None, _) => ("No phone connected".to_owned(), palette.muted),
            (Some(phone), 0) => (phone.name.clone(), palette.success),
            (Some(_), more) => (format!("{} phones connected", more + 1), palette.success),
        };
        let content = row![
            style::icon(Icon::Phone, 16.0, tone),
            text(label).size(style::TEXT)
        ]
        .spacing(space::S)
        .align_y(Alignment::Center);
        button(content)
            .padding([space::S, space::M])
            .on_press(Message::OpenDevices { pair: false })
            .style(temoto_ui::widget::ghost(palette, None))
            .into()
    }

    fn lost_view<'a>(&'a self, reason: &'a str) -> Element<'a, Message> {
        let palette = self.palette;
        let note = "Changes are kept here until it runs again.";
        let content = row![
            style::icon(Icon::Warning, 18.0, palette.warning),
            column![
                text(reason).size(style::TEXT).font(style::BOLD),
                style::note(note, palette)
            ]
            .width(Length::Fill),
            secondary_button("Start it", palette, Message::StartService),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center);
        style::banner(content, palette.warning, palette)
    }

    fn news_view(&self) -> Option<Element<'_, Message>> {
        let news = self.updates.news(&self.status)?;
        let view = news.view(self.updates.is_by_script, self.palette);
        Some(view.map(Message::Update))
    }

    fn waiting(&self) -> Element<'_, Message> {
        let content: Element<'_, Message> = match &self.link {
            Link::Gone(reason) => container(self.lost_view(reason)).max_width(520).into(),
            _ => style::note("Starting Temoto…", self.palette),
        };
        center(content).into()
    }

    fn chip(&self, what: &Carried, at: iced::Point) -> Element<'_, Message> {
        let palette = self.palette;
        let (icon, label) = match what {
            Carried::New(kind) => (catalog::kind_icon(kind), catalog::name(kind).to_owned()),
            Carried::Yours(id) => {
                let deck = self.draft.as_ref().map(Draft::deck);
                match deck.and_then(|deck| deck.component(*id)) {
                    Some(component) => (catalog::icon(component), self.title(component)),
                    None => return Space::new().into(),
                }
            }
        };
        let chip = container(
            row![
                self.pictures.show(&icon, 18.0, palette.text),
                text(label).size(style::TEXT)
            ]
            .spacing(space::S)
            .align_y(Alignment::Center),
        )
        .padding([space::S, space::M])
        .style(floating(palette));
        pin(chip).x(at.x + 12.0).y(at.y + 12.0).into()
    }

    pub fn title(&self, component: &temoto_deck::Component) -> String {
        catalog::title(
            component,
            |id| self.pictures.app_name(id),
            |page| self.draft.as_ref()?.profile().page_name(page),
        )
    }

    fn dialog<'a>(&'a self, dialog: &'a Dialog) -> Element<'a, Message> {
        let palette = self.palette;
        let (title, width, content) = match dialog {
            Dialog::Devices(devices) => {
                let profiles = self
                    .draft
                    .as_ref()
                    .map_or(&[][..], |draft| &draft.deck().profiles);
                let view = devices.view(&self.status, &self.updates, profiles, palette);
                ("Phones", 620.0, view.map(Message::Devices))
            }
            Dialog::Apps(_, chooser) => ("Choose an app", 520.0, self.apps_view(chooser)),
            Dialog::Icons(_, chooser) => ("Choose an icon", 560.0, self.icons_view(chooser)),
            Dialog::Pages(chooser) => ("New page", 440.0, self.pages_view(chooser)),
            Dialog::Script(field, script) => {
                let title = match field {
                    Field::StatusScript(_) => "Status command",
                    _ if self.is_text(*field) => "Text",
                    _ => "Command",
                };
                (title, 760.0, self.script_dialog(*field, script))
            }
        };
        let head = row![
            text(title).size(18).font(style::BOLD).width(Length::Fill),
            icon_button(
                Icon::Close,
                "Close (Esc)",
                palette,
                false,
                Some(Message::CloseDialog)
            ),
        ]
        .align_y(Alignment::Center);
        let card = container(column![head, content].spacing(space::L))
            .padding(space::XL)
            .width(width)
            .max_height(640)
            .style(style::dialog(palette));
        let scrim = center(opaque(card))
            .padding(space::XL)
            .style(style::scrim(palette));
        opaque(mouse_area(scrim).on_press(Message::CloseDialog))
    }

    fn toast_view<'a>(&'a self, toast: &'a Toast) -> Element<'a, Message> {
        let palette = self.palette;
        let (icon, tone) = if toast.is_error {
            (Icon::Warning, palette.danger)
        } else {
            (Icon::Info, palette.accent)
        };
        let undo = toast.can_undo.then(|| {
            style::action(
                Icon::Undo,
                "Undo",
                palette.text,
                palette,
                Some(Message::Undo),
            )
        });
        let note = container(
            row![
                style::icon(icon, 16.0, tone),
                text(&toast.text).size(style::TEXT)
            ]
            .push(undo)
            .push(temoto_ui::widget::small_icon_button(
                Icon::Close,
                "Dismiss",
                palette,
                Some(Message::DismissToast),
            ))
            .spacing(space::S)
            .align_y(Alignment::Center),
        )
        .padding([space::S, space::M])
        .style(move |_| container::Style {
            text_color: Some(palette.text),
            background: Some(Background::Color(palette.surface[2])),
            border: Border {
                color: palette.border,
                width: 1.0,
                radius: radius::CARD.into(),
            },
            ..container::Style::default()
        });
        container(opaque(note))
            .center_x(Length::Fill)
            .align_bottom(Length::Fill)
            .padding(space::XL)
            .into()
    }
}

/// Layers of the same size as the first.
fn over<'a>(
    base: impl Into<Element<'a, Message>>,
    above: impl Into<Element<'a, Message>>,
) -> Stack<'a, Message> {
    stack![base.into(), above.into()]
}
