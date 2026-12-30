//! Turns a profile of the deck into what a phone draws. What a component runs stays here.

use temoto_deck::{
    ClockFace, Component, Deck, IconSource, Kind, MAX_TEXT, Metric, MetricOptions, MetricView,
    Orientation, PageId, Profile, Rgb, SpaceShown, VolumeControl, Website,
};
use temoto_protocol as protocol;
use temoto_system::icons::GLOBE;
use temoto_system::metrics::is_graphics;

const ACCENT: Rgb = Rgb([0xe4, 0x57, 0x2e]);

/// Finds what is not in the deck itself.
pub trait Looks {
    fn app_name(&self, id: &str) -> Option<String>;
    /// The picture to send for an icon, unless it cannot be drawn.
    fn icon(&self, source: &IconSource) -> Option<protocol::Icon>;
}

pub fn layout(deck: &Deck, profile: &Profile, looks: &impl Looks) -> protocol::Layout {
    let pages = profile.pages.iter().map(|page| protocol::Page {
        id: page.id.0,
        name: page.name.clone(),
        grid: page.grid.map(|grid| protocol::Grid {
            columns: grid.columns(),
            rows: grid.rows(),
        }),
        components: page
            .placements
            .iter()
            .filter_map(|placement| {
                let component = deck.component(placement.component)?;
                let area = placement.area;
                Some(protocol::Placed {
                    id: component.id.0,
                    area: protocol::Area {
                        column: area.column,
                        row: area.row,
                        width: area.width,
                        height: area.height,
                    },
                    control: control(component, profile),
                    face: face(component, profile, looks),
                })
            })
            .collect(),
    });
    protocol::Layout {
        columns: profile.grid.columns(),
        rows: profile.grid.rows(),
        orientation: match profile.orientation {
            Orientation::Portrait => protocol::Orientation::Portrait,
            Orientation::Landscape => protocol::Orientation::Landscape,
        },
        light: profile.theme.light,
        accent: profile.theme.accent.unwrap_or(ACCENT).to_string(),
        pages: pages.collect(),
    }
}

fn control(component: &Component, profile: &Profile) -> protocol::Control {
    let button = |confirm| protocol::Control::Button {
        confirm,
        hold: !component.hold.is_empty(),
    };
    match &component.kind {
        Kind::MicrophoneLevel | Kind::AppVolume { .. } => protocol::Control::Volume {
            control: protocol::VolumeControl::Slider,
        },
        Kind::Volume(control) => protocol::Control::Volume {
            control: match control {
                VolumeControl::Slider => protocol::VolumeControl::Slider,
                VolumeControl::Up => protocol::VolumeControl::Up,
                VolumeControl::Down => protocol::VolumeControl::Down,
                VolumeControl::Mute => protocol::VolumeControl::Mute,
            },
        },
        Kind::Microphone => protocol::Control::Microphone,
        Kind::Media { .. } => protocol::Control::Media,
        Kind::Clock {
            seconds,
            date,
            face,
        } => protocol::Control::Clock {
            seconds: *seconds,
            date: *date,
            dial: match face {
                ClockFace::Digital => None,
                ClockFace::Analog => Some(protocol::Dial::Plain),
                ClockFace::Station => Some(protocol::Dial::Station),
            },
        },
        Kind::Countdown { seconds, .. } => protocol::Control::Countdown { seconds: *seconds },
        Kind::Stopwatch => protocol::Control::Stopwatch { millis: false },
        Kind::PreciseStopwatch => protocol::Control::Stopwatch { millis: true },
        Kind::Page { page } => protocol::Control::Page {
            page: page
                .filter(|page| profile.page(*page).is_some())
                .map(|page| page.0),
        },
        Kind::App { .. }
        | Kind::Website { .. }
        | Kind::Shortcut(_)
        | Kind::Text { .. }
        | Kind::Output { .. }
        | Kind::Sequence { .. } => button(false),
        Kind::Command { confirm, .. } => button(*confirm),
        Kind::Touchpad(settings) => protocol::Control::Touchpad {
            buttons: settings.buttons,
            pages: settings.pages,
        },
        Kind::System { metric, view, .. } => {
            let view = match view {
                MetricView::Value => protocol::View::Value,
                MetricView::Bar => protocol::View::Bar,
                MetricView::Graph => protocol::View::Graph,
            };
            if *metric == Metric::PhoneBattery {
                protocol::Control::PhoneBattery { view }
            } else {
                protocol::Control::Gauge { view }
            }
        }
    }
}

fn face(component: &Component, profile: &Profile, looks: &impl Looks) -> protocol::Face {
    let style = &component.style;
    let label = style
        .label
        .clone()
        .or_else(|| {
            let page_name = |page| profile.page_name(page);
            usual_label(&component.kind, |id| looks.app_name(id), page_name)
        })
        .filter(|label| !style.hide_label && !label.is_empty());
    let usual = usual_icon(&component.kind);
    let icon = style
        .icon
        .as_ref()
        .and_then(|icon| looks.icon(icon))
        .or_else(|| looks.icon(usual.as_ref()?));
    protocol::Face {
        label,
        icon,
        background: style.background.map(|color| color.to_string()),
        foreground: style.foreground.map(|color| color.to_string()),
        on_background: style.on_background.map(|color| color.to_string()),
        on_foreground: style.on_foreground.map(|color| color.to_string()),
    }
}

pub fn usual_label(
    kind: &Kind,
    app_name: impl Fn(&str) -> Option<String>,
    page_name: impl Fn(PageId) -> Option<String>,
) -> Option<String> {
    let label = match kind {
        Kind::Page { page } => return page_name((*page)?),
        Kind::App { id } => {
            let name = app_name(id).unwrap_or_else(|| id.clone());
            return Some(name.chars().take(MAX_TEXT).collect());
        }
        Kind::Website { url } => {
            let host = Website::read(url)?.host;
            return Some(host.chars().take(MAX_TEXT).collect());
        }
        Kind::Shortcut(shortcut) => {
            return Some(shortcut.to_string().chars().take(MAX_TEXT).collect());
        }
        // A slider shows no label, but the phone reads it out.
        Kind::MicrophoneLevel => "Microphone",
        Kind::AppVolume { app } => return Some(app.chars().take(MAX_TEXT).collect()),
        Kind::Output { device } => {
            let name = &device.as_ref()?.name;
            return Some(name.chars().take(MAX_TEXT).collect());
        }
        Kind::System {
            metric, options, ..
        } => match metric {
            Metric::Cpu | Metric::CpuTemperature => "CPU",
            Metric::Memory => "RAM",
            Metric::Swap => "Swap",
            Metric::MemoryAndSwap => "RAM / swap",
            Metric::Gpu | Metric::GpuTemperature => "GPU",
            Metric::GpuMemory => "VRAM",
            Metric::Network => "Network",
            Metric::Download => "Down",
            Metric::Upload => "Up",
            Metric::DiskSpace => return Some(space_label(options)),
            Metric::DiskActivity => "Disk",
            Metric::Fan if options.device.as_deref().is_some_and(is_graphics) => "GPU fan",
            Metric::Fan => "Fan",
            Metric::Battery => "Battery",
            Metric::DeviceBattery(_) => "Device",
            Metric::PhoneBattery => "Phone",
        },
        _ => return None,
    };
    Some(label.to_owned())
}

/// Tells used from free space, as the number alone does not.
fn space_label(options: &MetricOptions) -> String {
    let folder = options.device.as_deref().unwrap_or_default();
    let name = match folder.rsplit('/').next() {
        None | Some("") => "Disk",
        Some(name) => name,
    };
    let shown = match options.space {
        SpaceShown::Used => " used",
        SpaceShown::Free => " free",
        SpaceShown::Both => "",
    };
    let room = MAX_TEXT - shown.len();
    name.chars().take(room).chain(shown.chars()).collect()
}

pub fn usual_icon(kind: &Kind) -> Option<IconSource> {
    let name = match kind {
        Kind::App { id } if id.is_empty() => "app-window",
        Kind::App { id } => return Some(IconSource::App(id.clone())),
        Kind::Volume(VolumeControl::Slider | VolumeControl::Up) => "volume-2",
        Kind::Volume(VolumeControl::Down) => "volume-1",
        Kind::Volume(VolumeControl::Mute) => "volume-x",
        Kind::Microphone | Kind::MicrophoneLevel => "mic",
        Kind::AppVolume { .. } => "audio-lines",
        Kind::Output { .. } => "speaker",
        Kind::Media { .. } => "eighth-notes",
        Kind::Countdown { .. } => "hourglass",
        Kind::Stopwatch | Kind::PreciseStopwatch => "timer",
        Kind::Page { .. } => "layers",
        Kind::Command { .. } => "terminal",
        Kind::Shortcut(_) => "keyboard",
        Kind::Text { .. } => "text-cursor-input",
        Kind::Sequence { .. } => "list-checks",
        Kind::Touchpad(_) => "touchpad",
        Kind::Website { url } => match Website::read(url) {
            Some(website) => return Some(IconSource::Website(website.origin)),
            None => GLOBE,
        },
        Kind::Clock { .. } => return None,
        Kind::System { metric, .. } => match metric {
            Metric::Cpu => "cpu",
            Metric::CpuTemperature | Metric::GpuTemperature => "thermometer",
            Metric::Memory | Metric::MemoryAndSwap | Metric::GpuMemory => "memory-stick",
            Metric::Swap | Metric::DiskSpace | Metric::DiskActivity => "hard-drive",
            Metric::Network => "arrow-down-up",
            Metric::Download => "arrow-down",
            Metric::Upload => "arrow-up",
            Metric::Fan => "fan",
            Metric::Gpu => "gpu",
            Metric::Battery => "battery",
            Metric::DeviceBattery(_) => "bluetooth",
            Metric::PhoneBattery => "smartphone",
        },
    };
    Some(IconSource::Library(name.to_owned()))
}

#[cfg(test)]
mod tests {
    use temoto_deck::{Area, Grid, Shell, Style};
    use temoto_protocol::{Control, Hex};

    use super::*;

    /// Draws library icons, and those of one app.
    struct Installed;

    impl Looks for Installed {
        fn app_name(&self, id: &str) -> Option<String> {
            (id == "calc").then(|| "Calculator".to_owned())
        }

        fn icon(&self, source: &IconSource) -> Option<protocol::Icon> {
            let (byte, tint) = match source {
                IconSource::Library(name) => {
                    (temoto_system::icons::library(name).map(|_| 1)?, true)
                }
                IconSource::App(id) => ((id == "calc").then_some(2)?, false),
                IconSource::Website(origin) => {
                    ((origin == "https://www.example.com").then_some(3)?, false)
                }
                IconSource::File(_) => return None,
            };
            let blob = Hex([byte; 16]);
            Some(protocol::Icon { blob, tint })
        }
    }

    fn shown(kind: Kind, style: Style) -> protocol::Placed {
        let grid = Grid::new(4, 6).unwrap();
        let (deck, profile) = Deck::new("Phone", grid, Orientation::Landscape).unwrap();
        let (deck, component) = deck.add_component(kind, style).unwrap();
        let page = deck.profiles[0].pages[0].id;
        let area = Area::new(1, 2, 2, 3);
        let deck = deck.place(profile, page, component, area).unwrap();
        let layout = layout(&deck, &deck.profiles[0], &Installed);
        assert_eq!((layout.columns, layout.rows), (4, 6));
        assert_eq!(layout.orientation, protocol::Orientation::Landscape);
        assert_eq!(layout.accent, "#e4572e");
        layout.pages[0].components[0].clone()
    }

    fn button(confirm: bool) -> Control {
        let hold = false;
        Control::Button { confirm, hold }
    }

    #[test]
    fn an_app_that_is_not_installed_has_a_short_label() {
        let id = "x".repeat(10_000);
        let label = shown(Kind::App { id }, Style::default()).face.label;
        assert_eq!(label.unwrap().len(), MAX_TEXT);
    }

    #[test]
    fn a_disk_and_a_fan_say_which_they_are() {
        let label = |metric, device: Option<&str>, space| {
            let options = MetricOptions {
                device: device.map(str::to_owned),
                space,
                ..MetricOptions::default()
            };
            let view = MetricView::Bar;
            let kind = Kind::System {
                metric,
                view,
                options,
            };
            shown(kind, Style::default()).face.label.unwrap()
        };
        let space = |device, shown| label(Metric::DiskSpace, device, shown);
        assert_eq!(space(None, SpaceShown::Used), "Disk used");
        assert_eq!(space(Some("/"), SpaceShown::Free), "Disk free");
        assert_eq!(space(Some("/mnt/data"), SpaceShown::Free), "data free");
        assert_eq!(space(Some("/boot"), SpaceShown::Both), "boot");
        let long = format!("/mnt/{}", "é".repeat(100));
        assert_eq!(
            space(Some(&long), SpaceShown::Used).chars().count(),
            MAX_TEXT
        );
        let fan = |device| label(Metric::Fan, device, SpaceShown::Used);
        assert_eq!(fan(None), "Fan");
        assert_eq!(fan(Some("nct6775/fan2")), "Fan");
        assert_eq!(fan(Some("gpu/amdgpu/fan1")), "GPU fan");
    }

    #[test]
    fn a_command_never_leaves_the_desktop() {
        let kind = Kind::Command {
            script: "reboot now".into(),
            confirm: true,
            shell: Shell::Plain,
            status: None,
        };
        let placed = shown(kind, Style::default());
        assert_eq!(placed.control, button(true));
        assert_eq!(placed.face.label, None);
        assert!(!format!("{placed:?}").contains("reboot"));
        let area = placed.area;
        assert_eq!(
            (area.column, area.row, area.width, area.height),
            (1, 2, 2, 3)
        );
    }

    #[test]
    fn an_app_looks_like_itself_unless_styled() {
        let app = || Kind::App { id: "calc".into() };
        let plain = shown(app(), Style::default()).face;
        assert_eq!(plain.label.as_deref(), Some("Calculator"));
        assert!(!plain.icon.unwrap().tint);
        let style = Style {
            label: Some("Sums".into()),
            icon: Some(IconSource::Library("play".into())),
            background: Some(Rgb([1, 2, 3])),
            on_background: Some(Rgb([4, 5, 6])),
            ..Style::default()
        };
        let styled = shown(app(), style.clone()).face;
        assert_eq!(styled.label.as_deref(), Some("Sums"));
        assert!(styled.icon.unwrap().tint);
        assert_eq!(styled.background.as_deref(), Some("#010203"));
        assert_eq!(styled.on_background.as_deref(), Some("#040506"));
        assert_eq!(styled.on_foreground, None);
        let hidden = Style {
            hide_label: true,
            icon: Some(IconSource::File("/gone.png".into())),
            ..style
        };
        let hidden = shown(app(), hidden).face;
        assert_eq!(hidden.label, None);
        assert!(!hidden.icon.unwrap().tint, "falls back to the app's own");
    }

    #[test]
    fn a_clock_has_hands_unless_it_is_digital() {
        let dial = |face| {
            let kind = Kind::Clock {
                seconds: true,
                date: false,
                face,
            };
            match shown(kind, Style::default()).control {
                Control::Clock { dial, .. } => dial,
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(dial(ClockFace::Digital), None);
        assert_eq!(dial(ClockFace::Analog), Some(protocol::Dial::Plain));
        assert_eq!(dial(ClockFace::Station), Some(protocol::Dial::Station));
    }

    #[test]
    fn only_a_page_with_its_own_grid_has_one() {
        let grid = Grid::new(4, 6).unwrap();
        let (deck, profile) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let (deck, page) = deck.add_page(profile, "").unwrap();
        let own = Grid::new(2, 3).unwrap();
        let deck = deck.set_page_grid(profile, page, Some(own)).unwrap();
        let layout = layout(&deck, &deck.profiles[0], &Installed);
        let grids: Vec<_> = layout.pages.iter().map(|page| page.grid).collect();
        let (columns, rows) = (2, 3);
        assert_eq!(grids, [None, Some(protocol::Grid { columns, rows })]);
        assert_eq!((layout.columns, layout.rows), (4, 6));
    }

    #[test]
    fn a_website_is_called_by_where_it_is() {
        let to = |url: &str| shown(Kind::Website { url: url.into() }, Style::default());
        let placed = to("https://www.example.com/private?token=1");
        assert_eq!(placed.control, button(false));
        assert_eq!(placed.face.label.as_deref(), Some("example.com"));
        assert!(!format!("{placed:?}").contains("private"));
        assert!(
            !placed.face.icon.unwrap().tint,
            "it has the icon of the website"
        );
        assert_eq!(to("").face.label, None);
        assert!(to("").face.icon.unwrap().tint);
        let long = to(&"a".repeat(MAX_TEXT + 1)).face.label.unwrap();
        assert_eq!(long.len(), MAX_TEXT);
    }

    #[test]
    fn a_page_is_only_turned_to_where_there_is_one() {
        let first = temoto_deck::Deck::new("", Grid::new(1, 1).unwrap(), Orientation::Portrait);
        let first = first.unwrap().0.profiles[0].pages[0].id;
        let to = |page| shown(Kind::Page { page }, Style::default());
        let placed = to(Some(first));
        assert_eq!(
            placed.control,
            Control::Page {
                page: Some(first.0)
            }
        );
        assert_eq!(placed.face.label.as_deref(), Some("Page 1"));
        for page in [None, Some(PageId(999))] {
            let placed = to(page);
            assert_eq!(placed.control, Control::Page { page: None });
            assert_eq!(placed.face.label, None);
        }
    }

    #[test]
    fn every_kind_has_an_icon_that_exists() {
        let metrics = [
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
            Metric::DeviceBattery("/a".into()),
            Metric::PhoneBattery,
        ];
        let system = metrics.map(|metric| Kind::gauge(metric, MetricView::Bar));
        let volume = [
            VolumeControl::Slider,
            VolumeControl::Up,
            VolumeControl::Down,
            VolumeControl::Mute,
        ]
        .map(Kind::Volume);
        let others = [
            Kind::Microphone,
            Kind::MicrophoneLevel,
            Kind::AppVolume { app: String::new() },
            Kind::Output { device: None },
            Kind::Media { player: None },
            Kind::countdown(60),
            Kind::Stopwatch,
            Kind::PreciseStopwatch,
            Kind::Page { page: None },
            Kind::App { id: String::new() },
            Kind::Website { url: String::new() },
            Kind::Sequence { steps: vec![] },
        ];
        for kind in system.into_iter().chain(volume).chain(others) {
            let placed = shown(kind.clone(), Style::default());
            assert!(placed.face.icon.is_some(), "{kind:?}");
        }
    }
}
