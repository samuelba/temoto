//! What can be added to a deck, and what things are called.

use temoto_deck::{
    ClockFace, Component, IconSource, Kind, Metric, MetricView, PageId, Shell, Shortcut, Touchpad,
    VolumeControl,
};

use crate::service::layout::{usual_icon, usual_label};

const FIVE_MINUTES: u32 = 300;

/// An entry of the list of new components.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    pub words: &'static str,
}

fn entry(kind: Kind, words: &'static str) -> Entry {
    Entry { kind, words }
}

fn gauge(metric: Metric) -> Kind {
    Kind::gauge(metric, MetricView::Bar)
}

/// Every kind of component, in groups with a title.
pub fn groups() -> Vec<(&'static str, Vec<Entry>)> {
    let app = Kind::App { id: String::new() };
    let command = Kind::Command {
        script: String::new(),
        confirm: false,
        shell: Shell::Plain,
        status: None,
    };
    let text = Kind::Text {
        text: String::new(),
        enter: false,
    };
    let website = Kind::Website { url: String::new() };
    let clock = Kind::Clock {
        seconds: false,
        date: true,
        face: ClockFace::Digital,
    };
    vec![
        (
            "Sound",
            vec![
                entry(
                    Kind::Volume(VolumeControl::Slider),
                    "sound audio slider mute",
                ),
                entry(Kind::Volume(VolumeControl::Mute), "sound audio silent"),
                entry(Kind::Volume(VolumeControl::Up), "sound audio louder"),
                entry(Kind::Volume(VolumeControl::Down), "sound audio quieter"),
                entry(
                    Kind::AppVolume { app: String::new() },
                    "sound audio slider mute program single mixer",
                ),
                entry(
                    Kind::Output { device: None },
                    "sound audio device speakers headphones headset switch",
                ),
                entry(Kind::Microphone, "sound audio mute talk"),
                entry(
                    Kind::MicrophoneLevel,
                    "sound audio slider volume gain input talk",
                ),
                entry(
                    Kind::Media { player: None },
                    "music video player play pause next song",
                ),
            ],
        ),
        (
            "Actions",
            vec![
                entry(app, "program launch start open"),
                entry(command, "script shell run terminal bash"),
                entry(
                    Kind::Shortcut(Shortcut::default()),
                    "keyboard keys press hotkey macro combination",
                ),
                entry(text, "keyboard keys write snippet macro"),
                entry(website, "browser web page url link address internet open"),
                entry(
                    Kind::Sequence { steps: Vec::new() },
                    "actions multi macro sequence chain one after the other",
                ),
                entry(
                    Kind::Touchpad(Touchpad::default()),
                    "mouse trackpad pointer cursor click scroll zoom remote control",
                ),
                entry(
                    Kind::Page { page: None },
                    "switch jump open turn view swipe profile",
                ),
            ],
        ),
        (
            "Time",
            vec![
                entry(clock, "time date"),
                entry(Kind::countdown(FIVE_MINUTES), "timer alarm"),
                entry(Kind::Stopwatch, "timer"),
            ],
        ),
        (
            "System",
            vec![
                entry(gauge(Metric::Cpu), "processor load usage"),
                entry(gauge(Metric::Memory), "ram swap usage"),
                entry(gauge(Metric::Gpu), "graphics load usage"),
                entry(gauge(Metric::GpuMemory), "vram graphics usage"),
                entry(gauge(Metric::CpuTemperature), "processor heat"),
                entry(gauge(Metric::GpuTemperature), "graphics heat"),
                entry(gauge(Metric::Network), "download upload internet speed"),
                entry(gauge(Metric::DiskSpace), "storage drive ssd full"),
                entry(gauge(Metric::DiskActivity), "storage drive ssd read write"),
                entry(gauge(Metric::Fan), "cooling speed rpm"),
                entry(gauge(Metric::Battery), "power charge laptop"),
                entry(gauge(Metric::PhoneBattery), "power charge"),
            ],
        ),
    ]
}

/// The entries whose name or description has all of these words.
pub fn found(search: &str) -> Vec<(&'static str, Vec<Entry>)> {
    groups()
        .into_iter()
        .filter_map(|(title, entries)| {
            let entries: Vec<Entry> = entries
                .into_iter()
                .filter(|entry| {
                    matches(
                        search,
                        &format!("{title} {} {}", name(&entry.kind), entry.words),
                    )
                })
                .collect();
            (!entries.is_empty()).then_some((title, entries))
        })
        .collect()
}

pub fn matches(search: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    search
        .to_lowercase()
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// What a kind of component is called.
pub fn name(kind: &Kind) -> &'static str {
    match kind {
        Kind::Volume(VolumeControl::Slider) => "Volume",
        Kind::Volume(VolumeControl::Up) => "Volume up",
        Kind::Volume(VolumeControl::Down) => "Volume down",
        Kind::Volume(VolumeControl::Mute) => "Mute",
        Kind::Microphone => "Microphone",
        Kind::MicrophoneLevel => "Microphone level",
        Kind::AppVolume { .. } => "App volume",
        Kind::Output { .. } => "Sound output",
        Kind::Media { .. } => "Media",
        Kind::Clock { .. } => "Clock",
        Kind::Countdown { .. } => "Countdown",
        Kind::Stopwatch | Kind::PreciseStopwatch => "Stopwatch",
        Kind::Page { .. } => "Go to page",
        Kind::App { .. } => "App",
        Kind::Command { .. } => "Command",
        Kind::Website { .. } => "Website",
        Kind::Shortcut(_) => "Shortcut",
        Kind::Text { .. } => "Type text",
        Kind::Sequence { .. } => "Several steps",
        Kind::Touchpad(_) => "Touchpad",
        Kind::System { metric, .. } => metric_name(metric),
    }
}

pub fn metric_name(metric: &Metric) -> &'static str {
    match metric {
        Metric::Cpu => "CPU",
        Metric::CpuTemperature => "CPU temperature",
        Metric::Memory => "Memory (RAM)",
        Metric::Swap => "Swap",
        Metric::MemoryAndSwap => "Memory and swap",
        Metric::Gpu => "GPU",
        Metric::GpuMemory => "GPU memory",
        Metric::GpuTemperature => "GPU temperature",
        Metric::Network => "Network",
        Metric::Download => "Download",
        Metric::Upload => "Upload",
        Metric::DiskSpace => "Disk space",
        Metric::DiskActivity => "Disk activity",
        Metric::Fan => "Fan",
        Metric::Battery => "Computer battery",
        Metric::DeviceBattery(_) => "Device battery",
        Metric::PhoneBattery => "Phone battery",
    }
}

/// What a component is called in lists: its label, its app or website, or its kind.
pub fn title(
    component: &Component,
    app_name: impl Fn(&str) -> Option<String>,
    page_name: impl Fn(PageId) -> Option<String>,
) -> String {
    let label = component
        .style
        .label
        .clone()
        .filter(|label| !label.is_empty());
    label.unwrap_or_else(|| match &component.kind {
        kind @ Kind::App { id } if !id.is_empty() => {
            usual_label(kind, app_name, page_name).unwrap_or_else(|| name(kind).to_owned())
        }
        kind @ Kind::Page { page: Some(page) } => {
            page_name(*page).map_or_else(|| name(kind).to_owned(), |page| format!("Go to {page}"))
        }
        kind @ Kind::Shortcut(shortcut) if !shortcut.is_empty() => {
            usual_label(kind, app_name, page_name).unwrap_or_else(|| name(kind).to_owned())
        }
        Kind::AppVolume { app } if !app.is_empty() => format!("{app} volume"),
        kind @ (Kind::Website { .. } | Kind::Output { .. }) => {
            usual_label(kind, app_name, page_name).unwrap_or_else(|| name(kind).to_owned())
        }
        kind => name(kind).to_owned(),
    })
}

/// The label a component has when none is set.
pub fn label(
    kind: &Kind,
    app_name: impl Fn(&str) -> Option<String>,
    page_name: impl Fn(PageId) -> Option<String>,
) -> Option<String> {
    usual_label(kind, app_name, page_name).filter(|label| !label.is_empty())
}

/// The icon of a component, also for lists.
pub fn icon(component: &Component) -> IconSource {
    component
        .style
        .icon
        .clone()
        .unwrap_or_else(|| kind_icon(&component.kind))
}

pub fn kind_icon(kind: &Kind) -> IconSource {
    let library = |name: &str| IconSource::Library(name.to_owned());
    match kind {
        Kind::Clock { .. } => library("clock"),
        kind => usual_icon(kind).unwrap_or_else(|| library("square")),
    }
}

/// Whether the phone shows a label on it.
pub fn has_label(kind: &Kind) -> bool {
    !matches!(
        kind,
        Kind::Volume(VolumeControl::Slider)
            | Kind::MicrophoneLevel
            | Kind::AppVolume { .. }
            | Kind::Clock { .. }
    )
}

/// Whether the phone shows an icon on it.
pub fn has_icon(kind: &Kind) -> bool {
    !matches!(kind, Kind::Clock { .. })
}

#[cfg(test)]
mod tests {
    use temoto_deck::{ComponentId, Style};
    use temoto_system::icons;

    use super::*;

    #[test]
    fn searching_looks_at_names_and_descriptions() {
        assert_eq!(found("").iter().flat_map(|(_, all)| all).count(), 32);
        let names = |search| -> Vec<&str> {
            let groups = found(search);
            let entries = groups.iter().flat_map(|(_, entries)| entries);
            entries.map(|entry| name(&entry.kind)).collect()
        };
        assert_eq!(names("Script"), ["Command"]);
        assert_eq!(names("mouse"), ["Touchpad"]);
        assert_eq!(names("gpu temp"), ["GPU temperature"]);
        assert!(names("nonsense").is_empty());
    }

    #[test]
    fn every_entry_has_an_icon_of_the_library() {
        for (_, entries) in groups() {
            for entry in entries {
                let IconSource::Library(icon) = kind_icon(&entry.kind) else {
                    panic!("{:?} has no icon", entry.kind);
                };
                assert!(icons::library(&icon).is_some(), "{icon}");
            }
        }
    }

    #[test]
    fn a_component_is_called_by_its_label_app_or_kind() {
        let component = |kind, label: Option<&str>| Component {
            id: ComponentId(1),
            kind,
            style: Style {
                label: label.map(str::to_owned),
                ..Style::default()
            },
            hold: Vec::new(),
        };
        let app = || Kind::App {
            id: "org.gimp".to_owned(),
        };
        let names = |id: &str| (id == "org.gimp").then(|| "GIMP".to_owned());
        assert_eq!(title(&component(app(), None), names, |_| None), "GIMP");
        assert_eq!(
            title(&component(app(), Some("Paint")), names, |_| None),
            "Paint"
        );
        assert_eq!(
            title(&component(app(), None), |_| None, |_| None),
            "org.gimp"
        );
        assert_eq!(
            title(&component(Kind::Microphone, None), names, |_| None),
            "Microphone"
        );
        let volume = |app: &str| component(Kind::AppVolume { app: app.into() }, None);
        assert_eq!(title(&volume("Radio"), names, |_| None), "Radio volume");
        assert_eq!(title(&volume(""), names, |_| None), "App volume");
        let website = |url: &str| component(Kind::Website { url: url.into() }, None);
        assert_eq!(title(&website("a.io/b"), names, |_| None), "a.io");
        assert_eq!(title(&website(""), names, |_| None), "Website");
        let page = || Kind::Page {
            page: Some(PageId(7)),
        };
        let home = |id| (id == PageId(7)).then(|| "Home".to_owned());
        assert_eq!(title(&component(page(), None), names, home), "Go to Home");
        assert_eq!(
            title(&component(page(), None), names, |_| None),
            "Go to page"
        );
    }
}
