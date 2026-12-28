//! What a gauge measures, of which disk or fan, and in which unit.

use iced::Element;
use iced::widget::{Column, Row, column};
use temoto_deck::{Component, Kind, Metric, MetricOptions, MetricView, SpaceShown, SpeedUnit};
use temoto_system::metrics::is_graphics;
use temoto_ui::space;
use temoto_ui::widget::pill;

use super::inspector::{change, with_kind};
use crate::editor::app::{App, Message};
use crate::editor::{catalog, style};

const VIEWS: [(MetricView, &str); 3] = [
    (MetricView::Value, "Number"),
    (MetricView::Bar, "Bar"),
    (MetricView::Graph, "Graph"),
];
const UNITS: [(SpeedUnit, &str); 2] = [(SpeedUnit::Bytes, "MB/s"), (SpeedUnit::Bits, "Mbit/s")];
const SPACES: [(SpaceShown, &str); 3] = [
    (SpaceShown::Used, "Used"),
    (SpaceShown::Free, "Free"),
    (SpaceShown::Both, "Both"),
];

/// Something to choose, and what it is called.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Named<T>(T, String);

impl<T> std::fmt::Display for Named<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

impl App {
    pub(super) fn metric_view<'a>(
        &'a self,
        component: &'a Component,
        metric: &Metric,
        view: MetricView,
        options: &MetricOptions,
    ) -> Element<'a, Message> {
        let palette = self.palette;
        let choices = self.metrics(metric);
        let chosen = choices.iter().find(|choice| choice.0 == *metric).cloned();
        let before = options.clone();
        let list = style::choice(choices, chosen, "", palette, move |Named(metric, _)| {
            let options = before.kept_for(&metric);
            let kind = Kind::System {
                metric,
                view,
                options,
            };
            change(with_kind(component, kind), None)
        });
        let pills = VIEWS.map(|(each, name)| {
            let kind = Kind::System {
                metric: metric.clone(),
                view: each,
                options: options.clone(),
            };
            pill(
                name,
                each == view,
                palette,
                change(with_kind(component, kind), None),
            )
        });
        let with = move |options| {
            let kind = Kind::System {
                metric: metric.clone(),
                view,
                options,
            };
            change(with_kind(component, kind), None)
        };
        let meaning = match metric {
            Metric::Network => Some("↓ is received, ↑ is sent."),
            Metric::DiskActivity => Some("R is read, W is written."),
            _ => None,
        };
        let measures = column![
            style::field("Measures", list, palette),
            meaning.map(|meaning| style::note(meaning, palette)),
        ]
        .spacing(space::XS);
        let units = metric.is_network().then(|| {
            let pills = UNITS.map(|(unit, name)| {
                let is_chosen = unit == options.unit;
                let options = MetricOptions {
                    unit,
                    ..options.clone()
                };
                pill(name, is_chosen, palette, with(options))
            });
            style::field("Unit", Row::from_iter(pills), palette)
        });
        let spaces = (*metric == Metric::DiskSpace).then(|| {
            let pills = SPACES.map(|(space, name)| {
                let is_chosen = space == options.space;
                let options = MetricOptions {
                    space,
                    ..options.clone()
                };
                pill(name, is_chosen, palette, with(options))
            });
            style::field("Space", Row::from_iter(pills), palette)
        });
        Column::new()
            .push(measures)
            .push(self.device_view(component, metric, view, options))
            .push(spaces)
            .push(units)
            .push(style::field("Shown as", Row::from_iter(pills), palette))
            .spacing(space::M)
            .into()
    }

    /// Which disk or fan.
    fn device_view<'a>(
        &'a self,
        component: &'a Component,
        metric: &Metric,
        view: MetricView,
        options: &MetricOptions,
    ) -> Option<Element<'a, Message>> {
        let (title, usual, found, note) = match metric {
            Metric::DiskSpace => (
                "Disk",
                "The one with your home folder",
                &self.sensors.disks,
                "Disks are listed while they are mounted.",
            ),
            Metric::DiskActivity => ("Disk", "All together", &self.sensors.drives, ""),
            Metric::Fan => (
                "Fan",
                "The fastest one",
                &self.sensors.fans,
                if self.sensors.fans.is_empty() {
                    "This computer does not tell of any fan."
                } else {
                    "Only fans that this computer tells of are listed."
                },
            ),
            _ => return None,
        };
        let mut choices = vec![Named(None, usual.to_owned())];
        choices.extend(
            found
                .iter()
                .map(|found| Named(Some(found.id.clone()), found.name.clone())),
        );
        if !choices.iter().any(|choice| choice.0 == options.device) {
            let missing = options.device.clone().unwrap_or_default();
            let known = if is_graphics(&missing) {
                "Graphics card"
            } else {
                &missing
            };
            let name = format!("{known} (not found)");
            choices.push(Named(Some(missing), name));
        }
        let chosen = choices
            .iter()
            .find(|choice| choice.0 == options.device)
            .cloned();
        let (metric, options) = (metric.clone(), options.clone());
        let list = style::choice(
            choices,
            chosen,
            "",
            self.palette,
            move |Named(device, _)| {
                let kind = Kind::System {
                    metric: metric.clone(),
                    view,
                    options: MetricOptions {
                        device,
                        ..options.clone()
                    },
                };
                change(with_kind(component, kind), None)
            },
        );
        let note = (!note.is_empty()).then(|| style::note(note, self.palette));
        let field = style::field(title, list, self.palette);
        Some(column![field, note].spacing(space::XS).into())
    }

    /// Everything that can be measured, with the connected devices by name.
    fn metrics(&self, chosen: &Metric) -> Vec<Named<Metric>> {
        let usual = [
            Metric::Cpu,
            Metric::CpuTemperature,
            Metric::Memory,
            Metric::Swap,
            Metric::MemoryAndSwap,
            Metric::Gpu,
            Metric::GpuMemory,
            Metric::GpuTemperature,
            Metric::Network,
            Metric::Download,
            Metric::Upload,
            Metric::DiskSpace,
            Metric::DiskActivity,
            Metric::Fan,
            Metric::Battery,
            Metric::PhoneBattery,
        ];
        let named = |metric: Metric| {
            let name = catalog::metric_name(&metric).to_owned();
            Named(metric, name)
        };
        let devices = self
            .batteries
            .iter()
            .filter(|battery| !battery.is_own)
            .map(|battery| {
                let name = format!("{} battery", battery.name);
                Named(Metric::DeviceBattery(battery.id.clone()), name)
            });
        let mut all: Vec<_> = usual.into_iter().map(named).chain(devices).collect();
        if !all.iter().any(|choice| choice.0 == *chosen) {
            all.push(named(chosen.clone()));
        }
        all
    }
}
