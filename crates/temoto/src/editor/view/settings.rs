//! The settings of the shown page and profile, while no component is selected.

use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Length};
use temoto_deck::{Grid, MAX_PAGES, Orientation, TemperatureUnit, Theme};
use temoto_ui::icon::Icon;
use temoto_ui::widget::{pill, small_icon_button};
use temoto_ui::{Palette, SHU, space};

use super::inspector::cut;
use crate::editor::app::{App, Message};
use crate::editor::draft::{Draft, Edit, Field};
use crate::editor::{style, transfer};

fn edit(edit: Edit) -> Message {
    Message::Edit(Box::new(edit))
}

impl App {
    pub(super) fn settings_view<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let content = column![self.page_settings(draft), self.profile_settings(draft)]
            .push(self.backups_view());
        style::scroll(
            container(content.spacing(space::XL)).padding(space::L),
            palette,
        )
        .into()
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
            moves
        ]
        .push(full)
        .spacing(space::M)
        .into()
    }

    fn profile_settings<'a>(&'a self, draft: &'a Draft) -> Element<'a, Message> {
        let palette = self.palette;
        let profile = draft.profile();
        let (columns, rows) = (profile.grid.columns(), profile.grid.rows());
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
        let can_delete = draft.deck().profiles.len() > 1;
        column![
            style::heading("Profile"),
            style::note(
                "Every phone shows one profile. Give a tablet its own.",
                palette
            ),
            style::field("Name of the profile", name, palette),
            style::field(
                "Grid",
                column![
                    self.stepper("Columns", columns, move |columns| Grid::new(columns, rows)),
                    self.stepper("Rows", rows, move |rows| Grid::new(columns, rows)),
                ],
                palette
            ),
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
            style::action(
                Icon::Delete,
                "Delete this profile",
                palette.danger,
                palette,
                can_delete.then(|| edit(Edit::DeleteProfile))
            ),
        ]
        .spacing(space::M)
        .into()
    }

    fn stepper<'a, E>(
        &self,
        name: &'a str,
        value: u8,
        grid: impl Fn(u8) -> Result<Grid, E>,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let step = |value: Option<u8>| {
            let grid = grid(value?).ok()?;
            Some(edit(Edit::SetGrid(grid)))
        };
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
