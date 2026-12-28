//! The properties of the selected component.

use iced::widget::{Column, Row, Space, button, column, container, row, text};
use iced::{Alignment, Color, Element, Font, Length};
use temoto_deck::{
    Component, Heat, IconSource, Kind, MAX_TEXT, Metric, MetricView, PageId, Rgb, Shell, Style,
    TemperatureUnit, VolumeControl, Website,
};
use temoto_ui::color_picker::color_picker;
use temoto_ui::hsv::Hsv;
use temoto_ui::icon::Icon;
use temoto_ui::widget::{ghost, pill, secondary_button, small_icon_button};
use temoto_ui::{radius, readable_on, space};

use crate::editor::app::{App, Message};
use crate::editor::draft::{Draft, Edit, Field};
use crate::editor::editing::{color_in, degrees_in};
use crate::editor::tile::{color, duration, phone_palette};
use crate::editor::{catalog, style};

const VOLUME_CONTROLS: [(VolumeControl, &str); 4] = [
    (VolumeControl::Slider, "Slider"),
    (VolumeControl::Mute, "Mute"),
    (VolumeControl::Down, "Down"),
    (VolumeControl::Up, "Up"),
];
const VIEWS: [(MetricView, &str); 3] = [
    (MetricView::Value, "Number"),
    (MetricView::Bar, "Bar"),
    (MetricView::Graph, "Graph"),
];
const SHELLS: [(Shell, &str, &str); 3] = [
    (
        Shell::Plain,
        "Plain",
        "Runs in sh, which does not read your .bashrc.",
    ),
    (
        Shell::Own,
        "Your shell",
        "Runs in your own shell with its settings, such as aliases from .bashrc.",
    ),
    (
        Shell::Terminal,
        "Terminal",
        "Opens a terminal with your own shell, which stays open until you press Enter.",
    ),
];
const TIMES: [(u32, &str); 5] = [
    (60, "1"),
    (300, "5"),
    (600, "10"),
    (1500, "25"),
    (3600, "60"),
];
const LAST_USED: &str = "The one used last";
const MAX_HEAT: usize = 4;
const WARM: Heat = Heat {
    from: 700,
    background: Rgb([0xb4, 0x53, 0x09]),
};
const HOT: Rgb = Rgb([0xb9, 0x1c, 0x1c]);
/// How much warmer the next background begins, in tenths of a degree Celsius.
const WARMER: i16 = 150;

#[derive(Debug, Clone, PartialEq, Eq)]
struct MetricChoice(Metric, String);

impl std::fmt::Display for MetricChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PageChoice(PageId, String);

impl std::fmt::Display for PageChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

pub fn change(component: Component, field: Option<Field>) -> Message {
    Message::Edit(Box::new(Edit::Change(component, field)))
}

pub(super) fn with_kind(component: &Component, kind: Kind) -> Component {
    Component {
        kind,
        ..component.clone()
    }
}

fn with_style(component: &Component, style: Style) -> Component {
    Component {
        style,
        ..component.clone()
    }
}

/// What fits into a label or name.
pub fn cut(text: &str) -> String {
    text.chars()
        .filter(|letter| !letter.is_control())
        .take(MAX_TEXT)
        .collect()
}

impl App {
    pub(super) fn component_view<'a>(&'a self, component: &'a Component) -> Element<'a, Message> {
        let palette = self.palette;
        let kind = catalog::name(&component.kind);
        let title = self.title(component);
        let head = row![
            self.pictures
                .show(&catalog::icon(component), 26.0, palette.accent),
            column![text(title.clone()).size(16).font(style::BOLD)]
                .push((title != kind).then(|| style::note(kind, palette)))
                .width(Length::Fill),
            small_icon_button(
                Icon::Close,
                "Done (Esc)",
                palette,
                Some(Message::Select(None))
            ),
        ]
        .spacing(space::M)
        .align_y(Alignment::Center);
        let content = Column::new()
            .push(head)
            .push(self.kind_view(component))
            .push(self.trying_view(component))
            .push(self.label_view(component))
            .push(catalog::has_icon(&component.kind).then(|| self.icon_view(component)))
            .push(self.colors_view(component))
            .push(self.heat_view(component))
            .push(self.actions_view(component))
            .spacing(space::L);
        style::scroll(container(content).padding(space::L), palette).into()
    }

    fn kind_view<'a>(&'a self, component: &'a Component) -> Option<Element<'a, Message>> {
        let palette = self.palette;
        let set = move |kind| change(with_kind(component, kind), None);
        Some(match &component.kind {
            Kind::Volume(control) => {
                let pills = VOLUME_CONTROLS.map(|(each, name)| {
                    pill(name, each == *control, palette, set(Kind::Volume(each)))
                });
                style::field("Control", Row::from_iter(pills), palette).into()
            }
            Kind::Microphone => return None,
            Kind::Stopwatch | Kind::PreciseStopwatch => {
                let is_precise = component.kind == Kind::PreciseStopwatch;
                style::switch("Show milliseconds", is_precise, palette, move |precise| {
                    set(if precise {
                        Kind::PreciseStopwatch
                    } else {
                        Kind::Stopwatch
                    })
                })
            }
            Kind::Page { page } => self.page_view(component, *page),
            Kind::Media { player } => self.player_view(component, player.as_ref()),
            Kind::Clock { seconds, date } => {
                let (seconds, date) = (*seconds, *date);
                column![
                    style::switch("Show seconds", seconds, palette, move |seconds| set(
                        Kind::Clock { seconds, date }
                    )),
                    style::switch("Show the date", date, palette, move |date| set(
                        Kind::Clock { seconds, date }
                    )),
                ]
                .spacing(space::S)
                .into()
            }
            Kind::Countdown {
                seconds,
                notify,
                sound,
            } => self.countdown_view(component, *seconds, *notify, *sound),
            Kind::App { id } => {
                let name = match id.as_str() {
                    "" => "Choose an app…".to_owned(),
                    id => self.pictures.app_name(id).unwrap_or_else(|| id.to_owned()),
                };
                let choose = secondary_button(name, palette, Message::ChooseApp(component.id));
                style::field("Starts", choose, palette).into()
            }
            Kind::Command {
                script,
                confirm,
                shell,
            } => self.command_view(component, script, *confirm, *shell),
            Kind::Website { url } => self.website_view(component, url),
            Kind::Shortcut(shortcut) => self.shortcut_view(component, shortcut),
            Kind::Text { text, enter } => self.text_view(component, text, *enter),
            Kind::System { metric, view } => self.metric_view(component, metric, *view),
        })
    }

    fn command_view<'a>(
        &'a self,
        component: &'a Component,
        script: &'a str,
        confirm: bool,
        shell: Shell,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let kind = move |script: String, confirm, shell| {
            let kind = Kind::Command {
                script,
                confirm,
                shell,
            };
            with_kind(component, kind)
        };
        let field = Field::Script(component.id);
        let command = style::input("notify-send Hello", script, false, palette, move |script| {
            change(kind(script, confirm, shell), Some(field))
        })
        .font(Font::MONOSPACE);
        let pills = SHELLS.map(|(each, name, _)| {
            let choose = change(kind(script.to_owned(), confirm, each), None);
            pill(name, each == shell, palette, choose)
        });
        let hint = SHELLS.iter().find(|(each, ..)| *each == shell);
        let ask = style::switch("Ask before running it", confirm, palette, move |confirm| {
            change(kind(script.to_owned(), confirm, shell), None)
        });
        column![
            style::field("Command", command, palette),
            style::field("Runs in", Row::from_iter(pills), palette)
                .push(hint.map(|(.., hint)| style::note(*hint, palette))),
            ask,
        ]
        .spacing(space::M)
        .into()
    }

    fn website_view<'a>(&'a self, component: &'a Component, url: &'a str) -> Element<'a, Message> {
        let palette = self.palette;
        let is_wrong = !url.is_empty() && Website::read(url).is_none();
        let input = style::input("example.com", url, is_wrong, palette, |url| {
            let kind = Kind::Website { url };
            change(
                with_kind(component, kind),
                Some(Field::Website(component.id)),
            )
        });
        let hint = "Opens in this computer's browser, with https:// unless you type http://.";
        style::field("Address", input, palette)
            .push(style::note(hint, palette))
            .into()
    }

    fn page_view<'a>(
        &'a self,
        component: &'a Component,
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
        let list = style::choice(pages, chosen, "Choose a page", self.palette, |page| {
            let page = Some(page.0);
            change(with_kind(component, Kind::Page { page }), None)
        });
        let note = is_elsewhere.then(|| {
            let text = "It goes to a page of another profile. Make a new button for this one.";
            style::note(text, self.palette)
        });
        column![style::field("Goes to", list, self.palette)]
            .push(note)
            .spacing(space::S)
            .into()
    }

    fn player_view<'a>(
        &'a self,
        component: &'a Component,
        player: Option<&String>,
    ) -> Element<'a, Message> {
        let mut names: Vec<String> = self.players.clone();
        if let Some(player) = player
            && !names.contains(player)
        {
            names.push(player.clone());
        }
        names.insert(0, LAST_USED.to_owned());
        let chosen = player.cloned().unwrap_or_else(|| LAST_USED.to_owned());
        let list = style::choice(names, Some(chosen), "", self.palette, |name| {
            let player = (name != LAST_USED).then_some(name);
            change(with_kind(component, Kind::Media { player }), None)
        });
        let note = style::note("Players are listed while they run.", self.palette);
        column![style::field("Player", list, self.palette), note]
            .spacing(space::XS)
            .into()
    }

    fn countdown_view<'a>(
        &'a self,
        component: &'a Component,
        seconds: u32,
        notify: bool,
        sound: bool,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let field = Field::Seconds(component.id);
        let typed = self.typed_in(field);
        let shown = typed.map_or_else(|| duration(seconds), str::to_owned);
        let is_wrong =
            typed.is_some_and(|text| crate::editor::tile::parse_duration(text).is_none());
        let input = style::input("5:00", &shown, is_wrong, palette, move |text| {
            Message::Typed(field, text)
        });
        let set = move |notify, sound| {
            let kind = Kind::Countdown {
                seconds,
                notify,
                sound,
            };
            change(with_kind(component, kind), None)
        };
        let quick = TIMES.map(|(each, name)| {
            let kind = Kind::Countdown {
                seconds: each,
                notify,
                sound,
            };
            pill(
                name,
                each == seconds,
                palette,
                change(with_kind(component, kind), None),
            )
        });
        column![
            style::field("Minutes and seconds", input, palette),
            row![
                Row::from_iter(quick).width(Length::Fill),
                style::note("min", palette)
            ]
            .align_y(Alignment::Center),
            style::note("Hold it on the phone to set another time there.", palette),
            style::field(
                "When it ends, this computer",
                column![
                    style::switch("Shows a message", notify, palette, move |notify| set(
                        notify, sound
                    )),
                    style::switch("Plays a sound", sound, palette, move |sound| set(
                        notify, sound
                    )),
                ]
                .spacing(space::S),
                palette
            ),
        ]
        .spacing(space::S)
        .into()
    }

    fn metric_view<'a>(
        &'a self,
        component: &'a Component,
        metric: &Metric,
        view: MetricView,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let choices = self.metrics(metric);
        let chosen = choices.iter().find(|choice| choice.0 == *metric).cloned();
        let list = style::choice(choices, chosen, "", palette, move |choice| {
            let kind = Kind::System {
                metric: choice.0,
                view,
            };
            change(with_kind(component, kind), None)
        });
        let pills = VIEWS.map(|(each, name)| {
            let kind = Kind::System {
                metric: metric.clone(),
                view: each,
            };
            pill(
                name,
                each == view,
                palette,
                change(with_kind(component, kind), None),
            )
        });
        column![
            style::field("Measures", list, palette),
            style::field("Shown as", Row::from_iter(pills), palette),
        ]
        .spacing(space::M)
        .into()
    }

    /// Everything that can be measured, with the connected devices by name.
    fn metrics(&self, chosen: &Metric) -> Vec<MetricChoice> {
        let usual = [
            Metric::Cpu,
            Metric::CpuTemperature,
            Metric::Memory,
            Metric::Swap,
            Metric::MemoryAndSwap,
            Metric::Gpu,
            Metric::GpuMemory,
            Metric::GpuTemperature,
            Metric::Battery,
            Metric::PhoneBattery,
        ];
        let named = |metric: Metric| {
            let name = catalog::metric_name(&metric).to_owned();
            MetricChoice(metric, name)
        };
        let devices = self
            .batteries
            .iter()
            .filter(|battery| !battery.is_own)
            .map(|battery| {
                let name = format!("{} battery", battery.name);
                MetricChoice(Metric::DeviceBattery(battery.id.clone()), name)
            });
        let mut all: Vec<MetricChoice> = usual.into_iter().map(named).chain(devices).collect();
        if !all.iter().any(|choice| choice.0 == *chosen) {
            all.push(named(chosen.clone()));
        }
        all
    }

    fn label_view<'a>(&'a self, component: &'a Component) -> Option<Element<'a, Message>> {
        if !catalog::has_label(&component.kind) {
            return None;
        }
        let palette = self.palette;
        let label = &component.style;
        let usual = catalog::label(
            &component.kind,
            |id| self.pictures.app_name(id),
            |page| self.draft.as_ref()?.profile().page_name(page),
        );
        let input = style::input(
            usual.as_deref().unwrap_or("None"),
            label.label.as_deref().unwrap_or_default(),
            false,
            palette,
            move |text| {
                let text = cut(&text);
                let style = Style {
                    label: (!text.is_empty()).then_some(text),
                    ..component.style.clone()
                };
                let field = Field::Label(component.id);
                change(with_style(component, style), Some(field))
            },
        );
        let has_label = usual.is_some() || label.label.is_some();
        let show = has_label.then(|| {
            style::switch("Show the label", !label.hide_label, palette, |show| {
                let style = Style {
                    hide_label: !show,
                    ..component.style.clone()
                };
                change(with_style(component, style), None)
            })
        });
        Some(
            column![style::field("Label", input, palette)]
                .push(show)
                .spacing(space::S)
                .into(),
        )
    }

    fn icon_view<'a>(&'a self, component: &'a Component) -> Element<'a, Message> {
        let palette = self.palette;
        let chosen = component.style.icon.as_ref();
        let name = match chosen {
            None => "Usual icon".to_owned(),
            Some(IconSource::Library(name)) => name.clone(),
            Some(IconSource::App(id)) => self.pictures.app_name(id).unwrap_or_else(|| id.clone()),
            Some(IconSource::File(path)) => path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Some(IconSource::Website(origin)) => origin.clone(),
        };
        let is_broken = chosen.is_some_and(|icon| self.pictures.is_broken(icon));
        let reset = chosen.is_some().then(|| {
            let style = Style {
                icon: None,
                ..component.style.clone()
            };
            let usual = change(with_style(component, style), None);
            small_icon_button(Icon::Reset, "Usual icon", palette, Some(usual))
        });
        let choose = button(
            row![
                self.pictures
                    .show(&catalog::icon(component), 20.0, palette.text),
                container(text(name).size(style::TEXT).wrapping(text::Wrapping::None))
                    .width(Length::Fill)
                    .clip(true),
            ]
            .spacing(space::M)
            .align_y(Alignment::Center),
        )
        .padding([space::S, space::S + 2.0])
        .on_press(Message::ChooseIcon(component.id))
        .style(ghost(palette, Some(palette.surface[1])));
        let line = row![choose]
            .push(reset)
            .spacing(space::S)
            .align_y(Alignment::Center);
        style::field("Icon", line, palette)
            .push(is_broken.then(|| {
                text("This picture cannot be shown.")
                    .size(style::SMALL)
                    .color(palette.danger)
            }))
            .into()
    }

    fn colors_view<'a>(&'a self, component: &'a Component) -> Element<'a, Message> {
        let style = &component.style;
        let phone = self
            .draft
            .as_ref()
            .map_or(self.palette, |draft| phone_palette(draft.profile().theme));
        let on_background = style
            .background
            .map_or(phone.text, |background| readable_on(color(background)));
        let (background, foreground) = (
            Field::Background(component.id),
            Field::Foreground(component.id),
        );
        style::field(
            "Colors",
            column![
                self.color_view("Background", background, style.background, phone.surface[0]),
                self.color_view("Text and icon", foreground, style.foreground, on_background),
            ]
            .spacing(space::XS),
            self.palette,
        )
        .into()
    }

    /// A color that opens a picker below it.
    pub(super) fn color_view<'a>(
        &'a self,
        name: &'a str,
        field: Field,
        chosen: Option<Rgb>,
        usual: Color,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let open = self
            .color
            .filter(|(open, _)| *open == field)
            .map(|(_, hsv)| hsv);
        let shown = chosen.map_or(usual, color);
        let [red, green, blue, _] = shown.into_rgba8();
        let start = Hsv::from_rgb([red, green, blue]);
        let placeholder = Rgb([red, green, blue]).to_string();
        let toggle = Message::OpenColor(open.is_none().then_some((field, start)));
        let swatch = container("").width(22).height(22).style(style::boxed(
            shown,
            palette.muted.scale_alpha(0.6),
            6.0,
        ));
        let state = chosen.map_or_else(|| "As the theme".to_owned(), |color| color.to_string());
        let line = button(
            row![
                swatch,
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
                .or_else(|| chosen.map(|color| color.to_string()))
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
                chosen.map(|_| Message::ClearColor(field)),
            );
            self.picker_view(field, hsv, row![hex, reset])
        });
        column![line].push(picker).spacing(space::XS).into()
    }

    /// The picker of an open color, above the color as text.
    fn picker_view<'a>(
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

    /// The backgrounds of a component that measures a temperature.
    fn heat_view<'a>(&'a self, component: &'a Component) -> Option<Element<'a, Message>> {
        let Kind::System {
            metric: Metric::CpuTemperature | Metric::GpuTemperature,
            ..
        } = component.kind
        else {
            return None;
        };
        let palette = self.palette;
        let heat = &component.style.heat;
        let unit = self
            .draft
            .as_ref()
            .map(|draft| draft.profile().temperature)
            .unwrap_or_default();
        let steps = heat
            .iter()
            .enumerate()
            .map(|(index, heat)| self.step_view(component, index, *heat, unit));
        let add = (heat.len() < MAX_HEAT).then(|| {
            let style = Style {
                heat: heat.iter().copied().chain([next_heat(heat)]).collect(),
                ..component.style.clone()
            };
            let add = change(with_style(component, style), None);
            style::action(Icon::Plus, "Add a color", palette.text, palette, Some(add))
        });
        let hint = "The background changes once it is this warm.";
        Some(
            style::field(
                "Colors by temperature",
                Column::from_iter(steps).push(add).spacing(space::XS),
                palette,
            )
            .push(style::note(hint, palette))
            .into(),
        )
    }

    /// A background and the temperature it begins at, which opens a picker below it.
    fn step_view<'a>(
        &'a self,
        component: &'a Component,
        index: usize,
        heat: Heat,
        unit: TemperatureUnit,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let (background, from) = (
            Field::Heat(component.id, index),
            Field::HeatFrom(component.id, index),
        );
        let open = self
            .color
            .filter(|(open, _)| *open == background)
            .map(|(_, hsv)| hsv);
        let Rgb(channels) = heat.background;
        let toggle = Message::OpenColor(
            open.is_none()
                .then(|| (background, Hsv::from_rgb(channels))),
        );
        let swatch = container("").width(22).height(22).style(style::boxed(
            color(heat.background),
            palette.muted.scale_alpha(0.6),
            6.0,
        ));
        let swatch = button(swatch)
            .padding(space::XS)
            .on_press(toggle)
            .style(ghost(palette, None));
        let typed = self.typed_in(from);
        let is_wrong = typed.is_some_and(|text| degrees_in(text).is_none());
        let shown = typed.map_or_else(
            || format!("{:.0}", unit.shown(heat.celsius())),
            str::to_owned,
        );
        let degrees = style::input("", &shown, is_wrong, palette, move |text| {
            Message::Typed(from, text)
        })
        .width(64);
        let remove = small_icon_button(
            Icon::Close,
            "Remove this color",
            palette,
            Some(Message::ClearColor(background)),
        );
        let line = row![
            swatch,
            text("from").size(style::TEXT),
            degrees,
            text(unit.symbol()).size(style::TEXT),
            Space::new().width(Length::Fill),
            remove,
        ]
        .spacing(space::S)
        .align_y(Alignment::Center);
        let picker = open.map(|hsv| {
            let typed = self.typed_in(background).map(str::to_owned);
            let is_wrong = typed
                .as_deref()
                .is_some_and(|text| color_in(text).is_none());
            let shown = typed.unwrap_or_else(|| heat.background.to_string());
            let hex = style::input("", &shown, is_wrong, palette, move |text| {
                Message::Typed(background, text)
            })
            .font(Font::MONOSPACE);
            self.picker_view(background, hsv, row![hex])
        });
        column![line].push(picker).spacing(space::XS).into()
    }

    pub(super) fn typed_in(&self, field: Field) -> Option<&str> {
        let (typed, text) = self.typed.as_ref()?;
        (*typed == field).then_some(text.as_str())
    }

    fn actions_view<'a>(&'a self, component: &'a Component) -> Element<'a, Message> {
        let palette = self.palette;
        let id = component.id;
        let edit = |edit| Some(Message::Edit(Box::new(edit)));
        let place = if self.shows(id) {
            style::action(
                Icon::Remove,
                "Take off this page (Del)",
                palette.text,
                palette,
                edit(Edit::TakeOff(id)),
            )
        } else {
            style::action(
                Icon::Plus,
                "Put on this page",
                palette.text,
                palette,
                edit(Edit::Place(id, None)),
            )
        };
        column![
            place,
            style::action(
                Icon::Duplicate,
                "Duplicate (Ctrl+D)",
                palette.text,
                palette,
                edit(Edit::Duplicate(id))
            ),
            style::action(
                Icon::Delete,
                "Delete everywhere",
                palette.danger,
                palette,
                edit(Edit::Delete(id))
            ),
        ]
        .into()
    }
}

/// What a new background begins with: warmer than the others, and red after the first.
fn next_heat(heat: &[Heat]) -> Heat {
    match heat.iter().map(|heat| heat.from).max() {
        None => WARM,
        Some(warmest) => Heat {
            from: warmest.saturating_add(WARMER),
            background: HOT,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_new_background_begins_warmer() {
        let first = next_heat(&[]);
        let second = next_heat(&[first]);
        assert_eq!((first.celsius(), second.celsius()), (70.0, 85.0));
        assert_ne!(first.background, second.background);
        assert_eq!(next_heat(&[second, first]).celsius(), 100.0);
    }

    #[test]
    fn labels_stay_on_one_line_and_short() {
        assert_eq!(cut("two\nlines"), "twolines");
        assert_eq!(cut(&"ü".repeat(100)).chars().count(), MAX_TEXT);
    }
}
