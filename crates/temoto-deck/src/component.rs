//! The things a deck can show.

use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::deck::PageId;
use crate::grid::Size;
use crate::keys::Shortcut;
use crate::metric::{Measure, Metric, MetricOptions, MetricView};
use crate::steps::Step;
use crate::temperature::TemperatureUnit;

/// Names a component for as long as it exists; never used again after it is deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ComponentId(pub u32);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Component {
    pub id: ComponentId,
    pub kind: Kind,
    #[serde(default)]
    pub style: Style,
    /// What a long press does. Only for buttons.
    #[serde(default)]
    pub hold: Vec<Step>,
}

/// What a component does. Only the desktop knows these; a phone learns how to draw a component,
/// not what it runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Volume(VolumeControl),
    Microphone,
    MicrophoneLevel,
    /// The volume of all that an app plays, by the name it tells the sound server.
    AppVolume {
        app: String,
    },
    /// Lets the sound go to this output, or to the next one on every press.
    Output {
        device: Option<OutputDevice>,
    },
    /// Controls the player with this MPRIS name, or the one used last.
    Media {
        player: Option<String>,
    },
    Clock {
        seconds: bool,
        date: bool,
        #[serde(default)]
        face: ClockFace,
    },
    Countdown {
        seconds: u32,
        /// Whether the computer says when it ends.
        #[serde(default = "yes")]
        notify: bool,
        /// Whether the computer plays a sound when it ends.
        #[serde(default)]
        sound: bool,
    },
    Stopwatch,
    /// Shows milliseconds. A kind of its own, because decks were saved with a plain `Stopwatch`.
    PreciseStopwatch,
    /// Turns to a page of the profile that shows it.
    Page {
        page: Option<PageId>,
    },
    /// Starts the app with this desktop file ID, such as `org.gnome.Calculator`.
    App {
        id: String,
    },
    Command {
        script: String,
        /// Whether the phone asks before running it.
        confirm: bool,
        #[serde(default)]
        shell: Shell,
        /// What tells how things are, such as whether the light is on.
        #[serde(default)]
        status: Option<StatusCommand>,
    },
    /// Opens a website in the browser, by the address as it was typed.
    Website {
        url: String,
    },
    /// Presses keys on the computer.
    Shortcut(Shortcut),
    /// Types on the computer.
    Text {
        text: String,
        /// Whether to press Enter after it.
        #[serde(default)]
        enter: bool,
    },
    /// Does several things one after the other, until one fails.
    Sequence {
        steps: Vec<Step>,
    },
    System {
        metric: Metric,
        view: MetricView,
        #[serde(default, skip_serializing_if = "MetricOptions::is_usual")]
        options: MetricOptions,
    },
    /// Moves the pointer of the computer.
    Touchpad(Touchpad),
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Touchpad {
    pub speed: PointerSpeed,
    /// Whether the page follows the fingers when they scroll, as on a phone.
    pub natural: bool,
    /// Whether it shows a left and a right button.
    pub buttons: bool,
    /// Whether it shows arrows that turn the page.
    pub pages: bool,
}

impl Default for Touchpad {
    fn default() -> Self {
        Self {
            speed: PointerSpeed::default(),
            natural: true,
            buttons: false,
            pages: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PointerSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
}

impl PointerSpeed {
    pub const fn factor(self) -> f32 {
        match self {
            Self::Slow => 0.6,
            Self::Normal => 1.0,
            Self::Fast => 1.7,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputDevice {
    /// What the sound server calls it.
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ClockFace {
    #[default]
    Digital,
    Analog,
    /// As in the stations of the Swiss railways.
    Station,
}

/// What runs a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Shell {
    /// `sh`, which reads no settings.
    #[default]
    Plain,
    /// The user's own shell with its settings, such as `.bashrc`.
    Own,
    /// The user's own shell in a terminal window.
    Terminal,
}

/// Runs by itself while a phone shows the component.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusCommand {
    pub script: String,
    #[serde(default)]
    pub shows: StatusShown,
    /// In seconds.
    pub every: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StatusShown {
    /// On if the command ends with 0.
    #[default]
    OnOff,
    /// The first line that it prints.
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum VolumeControl {
    /// Drag to set, tap to mute.
    #[default]
    Slider,
    Up,
    Down,
    Mute,
}

impl Kind {
    pub fn gauge(metric: Metric, view: MetricView) -> Self {
        Self::System {
            metric,
            view,
            options: MetricOptions::default(),
        }
    }

    /// What must be measured for it.
    pub fn measure(&self) -> Option<Measure> {
        match self {
            Self::System {
                metric, options, ..
            } if *metric != Metric::PhoneBattery => Some(Measure {
                metric: metric.clone(),
                options: options.clone(),
            }),
            _ => None,
        }
    }

    /// One that says on the computer when it ends.
    pub const fn countdown(seconds: u32) -> Self {
        Self::Countdown {
            seconds,
            notify: true,
            sound: false,
        }
    }

    /// Whether it can be on or off, and is filled while it is on.
    pub const fn is_switch(&self) -> bool {
        matches!(
            self,
            Self::Command {
                status: Some(StatusCommand {
                    shows: StatusShown::OnOff,
                    ..
                }),
                ..
            } | Self::Output { device: Some(_) }
        )
    }

    /// The size a component gets when it is first put on a page.
    pub fn default_size(&self) -> Size {
        let (width, height) = match self {
            Self::Volume(VolumeControl::Slider)
            | Self::MicrophoneLevel
            | Self::AppVolume { .. } => (1, 2),
            Self::Media { .. }
            | Self::Clock { .. }
            | Self::System {
                view: MetricView::Graph,
                ..
            } => (2, 1),
            Self::Touchpad(_) => (4, 3),
            _ => (1, 1),
        };
        Size { width, height }
    }
}

/// How a component looks. What is left out follows the theme, or the app it starts.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub label: Option<String>,
    pub hide_label: bool,
    pub icon: Option<IconSource>,
    pub background: Option<Rgb>,
    pub foreground: Option<Rgb>,
    /// In place of the accent, while what it switches is on.
    pub on_background: Option<Rgb>,
    pub on_foreground: Option<Rgb>,
    /// The backgrounds of a temperature, in no order.
    pub heat: Vec<Heat>,
}

/// The background of a component from a temperature on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Heat {
    /// In tenths of a degree Celsius, which a whole degree of any unit comes back from.
    pub from: i16,
    pub background: Rgb,
}

impl Heat {
    #[expect(clippy::cast_possible_truncation, reason = "cut to what fits")]
    pub fn new(celsius: f32, background: Rgb) -> Self {
        let tenths = (celsius * 10.0).round();
        Self {
            from: tenths.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16,
            background,
        }
    }

    pub fn celsius(self) -> f32 {
        f32::from(self.from) / 10.0
    }
}

impl Style {
    /// The background at a temperature, if it has one of its own. Compares the degrees as they
    /// are shown, so that a component changes its color together with its number.
    pub fn heated(&self, celsius: f32, unit: TemperatureUnit) -> Option<Rgb> {
        let shown = unit.shown(celsius);
        self.heat
            .iter()
            .filter(|heat| unit.shown(heat.celsius()) <= shown)
            .max_by_key(|heat| heat.from)
            .map(|heat| heat.background)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IconSource {
    /// An app's own icon, by desktop file ID.
    App(String),
    /// An icon of the bundled library, by name.
    Library(String),
    File(PathBuf),
    /// What a website shows for itself, by its origin. Only ever the usual icon, never chosen.
    #[serde(skip)]
    Website(String),
}

/// An opaque color, saved as `#rrggbb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb(pub [u8; 3]);

impl fmt::Display for Rgb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [red, green, blue] = self.0;
        write!(f, "#{red:02x}{green:02x}{blue:02x}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a color looks like #e4572e")]
pub struct BadColor;

impl FromStr for Rgb {
    type Err = BadColor;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let digits = text.strip_prefix('#').ok_or(BadColor)?;
        if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(BadColor);
        }
        let value = u32::from_str_radix(digits, 16).map_err(|_| BadColor)?;
        let [_, red, green, blue] = value.to_be_bytes();
        Ok(Self([red, green, blue]))
    }
}

impl TryFrom<String> for Rgb {
    type Error = BadColor;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<Rgb> for String {
    fn from(color: Rgb) -> Self {
        color.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_read_back() {
        let shu = Rgb([0xe4, 0x57, 0x2e]);
        assert_eq!(shu.to_string(), "#e4572e");
        assert_eq!("#E4572E".parse(), Ok(shu));
        for odd in ["", "e4572e", "#e4572", "#e4572eff", "#gggggg", "#ééé"] {
            assert_eq!(odd.parse::<Rgb>(), Err(BadColor), "{odd}");
        }
    }

    #[test]
    fn the_warmest_step_reached_gives_the_background() {
        let (warm, hot) = (Rgb([1, 1, 1]), Rgb([2, 2, 2]));
        let style = Style {
            heat: vec![Heat::new(85.0, hot), Heat::new(70.0, warm)],
            ..Style::default()
        };
        let celsius = |degrees| style.heated(degrees, TemperatureUnit::Celsius);
        assert_eq!(celsius(69.4), None);
        assert_eq!(celsius(69.6), Some(warm), "it is shown as 70 °C");
        assert_eq!(celsius(84.0), Some(warm));
        assert_eq!(celsius(120.0), Some(hot));
        assert_eq!(
            Style::default().heated(120.0, TemperatureUnit::Celsius),
            None
        );
    }

    #[test]
    fn a_step_set_in_fahrenheit_stays_where_it_was_set() {
        let unit = TemperatureUnit::Fahrenheit;
        for degrees in [-40_i16, 0, 100, 161, 162, 163, 212] {
            let heat = Heat::new(unit.celsius(f32::from(degrees)), Rgb([0, 0, 0]));
            assert_eq!(unit.shown(heat.celsius()), f32::from(degrees));
        }
        let style = Style {
            heat: vec![Heat::new(unit.celsius(161.0), Rgb([1, 1, 1]))],
            ..Style::default()
        };
        assert_eq!(style.heated(unit.celsius(160.4), unit), None);
        assert!(style.heated(unit.celsius(160.6), unit).is_some());
    }

    #[test]
    fn only_what_is_on_or_off_is_a_switch() {
        let command = |shows: Option<StatusShown>| Kind::Command {
            script: "toggle".into(),
            confirm: false,
            shell: Shell::Plain,
            status: shows.map(|shows| StatusCommand {
                script: "check".into(),
                shows,
                every: 5,
            }),
        };
        assert!(command(Some(StatusShown::OnOff)).is_switch());
        assert!(!command(Some(StatusShown::Text)).is_switch());
        assert!(!command(None).is_switch());
        let device = OutputDevice {
            id: "desk".into(),
            name: "Desk".into(),
        };
        let output = |device| Kind::Output { device };
        assert!(output(Some(device)).is_switch());
        assert!(!output(None).is_switch());
    }

    #[test]
    fn a_clock_saved_before_there_were_hands_stays_digital() {
        let saved = "Clock(seconds: true, date: false)";
        let clock = Kind::Clock {
            seconds: true,
            date: false,
            face: ClockFace::Digital,
        };
        assert_eq!(ron::from_str::<Kind>(saved).unwrap(), clock);
    }

    #[test]
    fn a_touchpad_saved_with_fewer_settings_gets_the_usual_ones() {
        let saved = "Touchpad((speed: Fast))";
        let touchpad = Touchpad {
            speed: PointerSpeed::Fast,
            ..Touchpad::default()
        };
        let read = ron::from_str::<Kind>(saved).unwrap();
        assert_eq!(read, Kind::Touchpad(touchpad));
        let written = ron::to_string(&read).unwrap();
        assert_eq!(ron::from_str::<Kind>(&written).unwrap(), read);
    }

    #[test]
    fn sliders_start_tall_and_media_wide() {
        let size = |kind: Kind| {
            let size = kind.default_size();
            (size.width, size.height)
        };
        assert_eq!(size(Kind::Volume(VolumeControl::Slider)), (1, 2));
        assert_eq!(size(Kind::MicrophoneLevel), (1, 2));
        assert_eq!(size(Kind::Media { player: None }), (2, 1));
        assert_eq!(size(Kind::Microphone), (1, 1));
    }
}
