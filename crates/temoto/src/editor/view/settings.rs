//! The settings of the shown page and profile, while no component is selected.

use iced::widget::{Column, column, row, text};
use iced::{Alignment, Element, Length};
use temoto_deck::{Grid, IconSource, MAX_APPS, MAX_PAGES, Orientation, TemperatureUnit, Theme};
use temoto_ui::icon::Icon;
use temoto_ui::widget::{pill, secondary_button, small_icon_button};
use temoto_ui::{Palette, SHU, space};

use super::inspector::cut;
use crate::editor::app::{App, Message};
use crate::editor::dialogs::AppFor;
use crate::editor::draft::{Draft, Edit, Field};
use crate::editor::{style, transfer};

const OTHER_GRIDS: &str = "Pages with a grid of their own keep it.";
const TITLES: &str = "Experimental: type a part of a window title, such as YouTube for a browser, to \
                      follow only windows with that title.";

fn edit(edit: Edit) -> Message {
    Message::Edit(Box::new(edit))
}

impl App {
    pub(super) fn settings_view<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let content = column![self.page_settings(draft), self.profile_settings(draft)]
            .push(self.backups_view());
        style::scroll(content.spacing(space::XL), palette).into()
    }

    fn page_settings<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let page = draft.page();
        let (index, count) = (draft.page_index(), draft.profile().pages.len());
        let name = style::input(&page_name_hint(index), &page.name, false, palette, |name| {
            edit(Edit::RenamePage(cut(&name)))
        });
        let moves = row![
            style::action(
                Icon::Left,
                "Earlier",
                palette.text,
                palette,
                index
                    .checked_sub(1)
                    .map(|before| edit(Edit::MovePage(before)))
            ),
            style::action(
                Icon::Right,
                "Later",
                palette.text,
                palette,
                (index + 1 < count).then(|| edit(Edit::MovePage(index + 1)))
            ),
        ];
        let changes = row![
            style::action(
                Icon::Duplicate,
                "Duplicate",
                palette.text,
                palette,
                (count < MAX_PAGES).then(|| edit(Edit::DuplicatePage))
            ),
            style::action(
                Icon::Delete,
                "Delete",
                palette.danger,
                palette,
                (count > 1).then(|| edit(Edit::DeletePage))
            ),
        ];
        let full =
            (count == MAX_PAGES).then(|| style::note("A profile has no more pages.", palette));
        column![
            style::heading(draft.profile().page_name(page.id).unwrap_or_default()),
            style::field("Name of the page", name, palette),
            self.page_grid(draft),
            column![moves, changes]
        ]
        .push(full)
        .push(self.status.knows_front.then(|| self.followed_view(draft)))
        .spacing(space::M)
        .into()
    }

    fn page_grid<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let is_own = draft.page().grid.is_some();
        let set = |grid| Edit::SetPageGrid(Some(grid));
        let reset = style::action(
            Icon::Reset,
            "Use the grid of the profile",
            palette.text,
            palette,
            Some(edit(Edit::SetPageGrid(None))),
        );
        style::field(
            "Grid of this page",
            self.steppers(draft.grid(), set),
            palette,
        )
        .push(is_own.then_some(reset))
        .push(is_own.then(|| self.too_old_view("grids")).flatten())
        .into()
    }

    /// The apps that phones turn to this page for.
    fn followed_view<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let page = draft.page();
        let apps = (0..page.apps.len()).map(|index| self.followed_app(draft, index));
        let apps = Column::with_children(apps).spacing(space::M);
        let add = (page.apps.len() < MAX_APPS)
            .then(|| secondary_button("Add an app…", palette, Message::ChooseApp(AppFor::Page)));
        let hint = "Phones turn here while one of these apps is in front, and back afterwards.";
        let has_apps = !page.apps.is_empty();
        let too_old = has_apps.then(|| self.too_old_view("turn"));
        style::field("Follows apps", apps, palette)
            .push(has_apps.then(|| style::note(TITLES, palette)))
            .push(add)
            .push(style::note(hint, palette))
            .push(too_old.flatten())
            .into()
    }

    fn followed_app<'a>(&'a self, draft: &'a Draft, index: usize) -> Element<'a, Message> {
        let palette = self.palette;
        let page = draft.page();
        let app = &page.apps[index];
        let others = page.apps.iter().enumerate();
        let others = others.filter(|(other, _)| *other != index);
        let without = others.map(|(_, other)| other.clone()).collect();
        let name = self.pictures.app_name(&app.id);
        let name = row![
            self.pictures
                .show(&IconSource::App(app.id.clone()), 20.0, palette.text),
            text(name.unwrap_or_else(|| app.id.clone()))
                .size(style::TEXT)
                .wrapping(text::Wrapping::None)
                .width(Length::Fill),
            small_icon_button(
                Icon::Remove,
                "Remove",
                palette,
                Some(edit(Edit::FollowApps(without, None)))
            ),
        ];
        let title = app.title.as_deref().unwrap_or_default();
        let title = style::input("Any window title", title, false, palette, move |title| {
            let mut apps = page.apps.clone();
            apps[index] = apps[index].clone().with_title(cut(&title));
            let field = Field::AppTitle(page.id, index);
            edit(Edit::FollowApps(apps, Some(field)))
        });
        let profile = draft.profile();
        let before = profile.followed_before(page.id, app);
        let before = before.and_then(|before| profile.page_name(before));
        let before = before.map(|name| {
            let text = format!("“{name}” follows this too and comes first.");
            style::note(text, palette)
        });
        column![name.spacing(space::S).align_y(Alignment::Center), title]
            .push(before)
            .spacing(space::XS)
            .into()
    }

    fn profile_settings<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let profile = draft.profile();
        let name = style::input(
            "Such as Phone or Tablet",
            &profile.name,
            false,
            palette,
            |name| edit(Edit::RenameProfile(cut(&name))),
        );
        let turn = |orientation, label| {
            pill(
                label,
                profile.orientation == orientation,
                palette,
                edit(Edit::Turn(orientation)),
            )
        };
        let theme = |light, label| {
            let theme = Theme {
                light,
                ..profile.theme
            };
            pill(
                label,
                profile.theme.light == light,
                palette,
                edit(Edit::SetTheme(theme, None)),
            )
        };
        let degrees = |unit: TemperatureUnit| {
            pill(
                unit.symbol(),
                profile.temperature == unit,
                palette,
                edit(Edit::SetTemperature(unit)),
            )
        };
        let has_other_grids = profile.pages.iter().any(|page| page.grid.is_some());
        let can_delete = draft.deck().profiles.len() > 1;
        column![
            style::heading("Profile"),
            style::note(
                "Every phone shows one profile. Give a tablet its own.",
                palette
            ),
            style::field("Name of the profile", name, palette),
            style::field("Grid", self.steppers(profile.grid, Edit::SetGrid), palette)
                .push(has_other_grids.then(|| style::note(OTHER_GRIDS, palette))),
            style::field(
                "Held",
                row![
                    turn(Orientation::Portrait, "Upright"),
                    turn(Orientation::Landscape, "Sideways")
                ],
                palette
            ),
            style::field(
                "Look",
                row![theme(false, "Dark"), theme(true, "Light")],
                palette
            ),
            self.color_view(
                "Accent",
                Field::Accent(profile.id),
                profile.theme.accent,
                SHU
            ),
            style::field(
                "Temperatures",
                row![
                    degrees(TemperatureUnit::Celsius),
                    degrees(TemperatureUnit::Fahrenheit)
                ],
                palette
            ),
            file_field(palette),
            profile_actions(can_delete, palette),
        ]
        .spacing(space::M)
        .into()
    }

    fn steppers<'a>(&self, grid: Grid, set: fn(Grid) -> Edit) -> Column<'a, Message> {
        let (columns, rows) = (grid.columns(), grid.rows());
        let to = |columns, rows| Some(edit(set(Grid::new(columns, rows).ok()?)));
        column![
            self.stepper("Columns", columns, |columns| to(columns, rows)),
            self.stepper("Rows", rows, |rows| to(columns, rows)),
        ]
    }

    fn stepper<'a>(
        &self,
        name: &'a str,
        value: u8,
        to: impl Fn(u8) -> Option<Message>,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let step = |value: Option<u8>| to(value?);
        row![
            text(name).size(style::TEXT).width(Length::Fill),
            small_icon_button(Icon::Remove, "Fewer", palette, step(value.checked_sub(1))),
            text(value.to_string())
                .size(style::TEXT)
                .font(style::BOLD)
                .width(28)
                .align_x(Alignment::Center),
            small_icon_button(Icon::Plus, "More", palette, step(value.checked_add(1))),
        ]
        .align_y(Alignment::Center)
        .into()
    }
}

fn profile_actions<'a>(can_delete: bool, palette: Palette) -> Element<'a, Message> {
    column![
        style::action(
            Icon::Duplicate,
            "Duplicate this profile",
            palette.text,
            palette,
            Some(edit(Edit::DuplicateProfile))
        ),
        style::action(
            Icon::Delete,
            "Delete this profile",
            palette.danger,
            palette,
            can_delete.then(|| edit(Edit::DeleteProfile))
        ),
    ]
    .into()
}

fn file_field<'a>(palette: Palette) -> Element<'a, Message> {
    style::field(
        "File",
        row![
            style::action(
                Icon::Export,
                "Export",
                palette.text,
                palette,
                Some(Message::Transfer(transfer::Message::Export))
            ),
            style::action(
                Icon::Import,
                "Import",
                palette.text,
                palette,
                Some(Message::Transfer(transfer::Message::Import))
            ),
        ],
        palette,
    )
    .push(style::note(
        "The file holds this profile with its commands. Importing one adds a profile.",
        palette,
    ))
    .into()
}

fn page_name_hint(index: usize) -> String {
    format!("Page {}", index + 1)
}
