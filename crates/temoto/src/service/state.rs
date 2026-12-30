//! What the components show right now.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use temoto_deck::{
    Component, ComponentId, Deck, Kind, MAX_TEXT, Measure, OutputDevice, PageId, Profile,
    StatusShown, Style, TemperatureUnit,
};
use temoto_protocol::{ActionStatus, BlobId, ComponentState, Pair, Progress, State};
use temoto_system::audio::{Level, Sound};
use temoto_system::focused::Focused;
use temoto_system::launch::Found;
use temoto_system::media::Players;
use temoto_system::metrics::Reading;

use super::watching::Watch;

/// Everything that was heard and measured last.
#[derive(Debug, Default)]
pub struct World {
    pub sound: Sound,
    pub players: Players,
    /// The pictures of covers by where they came from, or nothing for those that cannot be shown.
    pub covers: HashMap<String, Option<BlobId>>,
    /// Nothing for what this computer cannot measure.
    pub readings: HashMap<Measure, Option<Reading>>,
    pub actions: HashMap<ComponentId, ActionStatus>,
    /// What the status commands found last, or nothing if they did not end.
    pub found: HashMap<ComponentId, Option<Found>>,
    /// Whether the screen is locked.
    pub locked: bool,
    /// Whether the user allowed touchpads to move the pointer.
    pub pointer: bool,
    /// The app that is used right now.
    pub front: Focused,
}

impl World {
    /// What a component shows. Nothing if it only shows what the phone knows itself, or if it was
    /// not measured yet.
    pub fn state(&self, component: &Component, unit: TemperatureUnit) -> Option<State> {
        let state = match &component.kind {
            Kind::Volume(_) => audio(self.sound.output),
            Kind::Microphone | Kind::MicrophoneLevel => audio(self.sound.microphone),
            Kind::AppVolume { app } => audio(self.sound.apps.get(app).copied()),
            Kind::Output { device } => self.output(component.id, device.as_ref()),
            Kind::Media { player } => self.media(player.as_deref()),
            Kind::App { .. }
            | Kind::Command { .. }
            | Kind::Website { .. }
            | Kind::Shortcut(_)
            | Kind::Text { .. }
            | Kind::Sequence { .. } => self.action(component),
            Kind::Touchpad(_) if !self.pointer => State::Unavailable,
            Kind::Touchpad(_) => State::Action {
                status: ActionStatus::Idle,
                on: None,
                text: None,
            },
            Kind::Clock { .. }
            | Kind::Countdown { .. }
            | Kind::Stopwatch
            | Kind::PreciseStopwatch
            | Kind::Page { .. } => return None,
            kind @ Kind::System { .. } => match self.readings.get(&kind.measure()?)? {
                Some(reading) => gauge(reading, &component.style, unit),
                None => State::Unavailable,
            },
        };
        Some(state)
    }

    /// Lets the time pass since the player was asked. Only for what is sent, as it would always be
    /// new otherwise.
    fn as_of_now(&self, component: &Component, mut state: State) -> State {
        if let (Kind::Media { player }, State::Media { progress, .. }) =
            (&component.kind, &mut state)
            && let Some(said) = progress
            && let Some(player) = self.players.pick(player.as_deref())
            && let Some(progress) = player.track.progress
        {
            said.position = millis(progress.position_at(Instant::now()));
        }
        state
    }

    fn action(&self, component: &Component) -> State {
        let found = self.found.get(&component.id).and_then(Option::as_ref);
        let shows = match &component.kind {
            Kind::Command {
                status: Some(status),
                ..
            } => found.map(|found| (status.shows, found)),
            _ => None,
        };
        let (on, text) = match shows {
            Some((StatusShown::OnOff, found)) => (Some(found.is_ok), None),
            Some((StatusShown::Text, found)) => (None, Some(&found.line)),
            None => (None, None),
        };
        let status = self.actions.get(&component.id).copied();
        State::Action {
            status: status.unwrap_or(ActionStatus::Idle),
            on,
            text: text
                .filter(|text| !text.is_empty())
                .map(|text| text.chars().take(MAX_TEXT).collect()),
        }
    }

    fn output(&self, id: ComponentId, device: Option<&OutputDevice>) -> State {
        let used = self.sound.used_output();
        let status = self.actions.get(&id).copied();
        State::Action {
            status: status.unwrap_or(ActionStatus::Idle),
            on: device.map(|device| used.is_some_and(|used| used.id == device.id)),
            text: used
                .filter(|_| device.is_none())
                .map(|used| used.name.chars().take(MAX_TEXT).collect()),
        }
    }

    fn media(&self, wanted: Option<&str>) -> State {
        let Some(player) = self.players.pick(wanted) else {
            return State::Unavailable;
        };
        let track = &player.track;
        let cover = track.art.as_ref().and_then(|art| *self.covers.get(art)?);
        State::Media {
            playing: track.playing,
            title: track.title.clone(),
            artist: track.artist.clone(),
            cover,
            can_previous: track.can_previous,
            can_next: track.can_next,
            progress: track.progress.map(|progress| Progress {
                position: millis(progress.position),
                length: millis(progress.length),
                speed: progress.speed,
                can_seek: progress.can_seek,
            }),
        }
    }
}

fn millis(time: Duration) -> u32 {
    u32::try_from(time.as_millis()).unwrap_or(u32::MAX)
}

fn gauge(reading: &Reading, style: &Style, unit: TemperatureUnit) -> State {
    let background = reading
        .celsius
        .and_then(|celsius| style.heated(celsius, unit));
    State::Gauge {
        fill: reading.fill.into(),
        text: reading
            .celsius
            .map_or_else(|| reading.text.clone(), |celsius| unit.text(celsius)),
        second: reading.second.map(Into::into),
        full: reading.full,
        pair: reading.pair.as_ref().map(|pair| Pair {
            first: pair.first.clone(),
            second: pair.second.clone(),
            unit: pair.unit.clone(),
        }),
        background: background.map(|color| color.to_string()),
    }
}

fn audio(level: Option<Level>) -> State {
    level.map_or(State::Unavailable, |level| State::Audio {
        level: level.volume.into(),
        muted: level.muted,
    })
}

/// What a phone was told, to tell it only what is new.
#[derive(Debug, Default)]
pub struct Told {
    states: HashMap<ComponentId, State>,
    locked: Option<bool>,
}

impl Told {
    pub fn news(&mut self, deck: &Deck, profile: &Profile, world: &World) -> Vec<ComponentState> {
        let shown: HashSet<ComponentId> = profile
            .pages
            .iter()
            .flat_map(|page| &page.placements)
            .map(|placement| placement.component)
            .collect();
        deck.library
            .iter()
            .filter(|component| shown.contains(&component.id))
            .filter_map(|component| {
                let state = world.state(component, profile.temperature)?;
                if self.states.get(&component.id) == Some(&state) {
                    return None;
                }
                self.states.insert(component.id, state.clone());
                Some(ComponentState {
                    component: component.id.0,
                    state: world.as_of_now(component, state),
                })
            })
            .collect()
    }

    /// Whether the screen is locked, if the phone does not know that yet.
    pub fn lock_news(&mut self, world: &World) -> Option<bool> {
        let is_new = self.locked.replace(world.locked) != Some(world.locked);
        is_new.then_some(world.locked)
    }
}

/// What must be measured for the page that a phone shows.
pub fn measured(deck: &Deck, profile: &Profile, page: PageId) -> HashSet<Measure> {
    visible(deck, profile, page)
        .filter_map(|component| component.kind.measure())
        .collect()
}

/// The status commands to run for the page that a phone shows.
pub fn watched(deck: &Deck, profile: &Profile, page: PageId) -> HashMap<ComponentId, Watch> {
    visible(deck, profile, page)
        .filter_map(|component| Some((component.id, Watch::of(&component.kind)?)))
        .collect()
}

fn visible<'a>(
    deck: &'a Deck,
    profile: &'a Profile,
    page: PageId,
) -> impl Iterator<Item = &'a Component> {
    let page = profile.page(page).into_iter();
    page.flat_map(|page| &page.placements)
        .filter_map(|placement| deck.component(placement.component))
}

/// Where the covers come from that the profile's media components show.
pub fn covers(deck: &Deck, profile: &Profile, players: &Players) -> HashSet<String> {
    profile
        .pages
        .iter()
        .flat_map(|page| &page.placements)
        .filter_map(
            |placement| match &deck.component(placement.component)?.kind {
                Kind::Media { player } => players.pick(player.as_deref())?.track.art.clone(),
                _ => None,
            },
        )
        .collect()
}

#[cfg(test)]
mod tests {
    use temoto_deck::{
        Area, Grid, Heat, Metric, MetricView, Orientation, Rgb, Shell, StatusCommand, VolumeControl,
    };

    use temoto_system::audio::Output;
    use temoto_system::media;

    use super::*;

    fn gauge(metric: Metric) -> Kind {
        let view = MetricView::Bar;
        Kind::gauge(metric, view)
    }

    /// One page per list of components.
    fn deck(pages: [Vec<Kind>; 2]) -> Deck {
        let grid = Grid::new(4, 6).unwrap();
        let (deck, profile) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let (mut deck, _) = deck.add_page(profile, "").unwrap();
        for (number, kinds) in pages.into_iter().enumerate() {
            let page = deck.profiles[0].pages[number].id;
            for (column, kind) in (0..).zip(kinds) {
                let (added, id) = deck.add_component(kind, Style::default()).unwrap();
                let area = Area::new(column, 0, 1, 1);
                deck = added.place(profile, page, id, area).unwrap();
            }
        }
        deck
    }

    #[test]
    fn a_phone_hears_only_what_is_new() {
        let deck = deck([
            vec![Kind::Volume(VolumeControl::Slider), Kind::Stopwatch],
            vec![Kind::Microphone],
        ]);
        let profile = &deck.profiles[0];
        let mut world = World::default();
        let mut told = Told::default();
        let news = told.news(&deck, profile, &world);
        assert_eq!(news.len(), 2, "the phone runs the stopwatch");
        assert!(news.iter().all(|new| new.state == State::Unavailable));
        assert!(told.news(&deck, profile, &world).is_empty());
        world.sound.output = Some(Level {
            volume: 1.5,
            muted: true,
        });
        let news = told.news(&deck, profile, &world);
        let full = State::Audio {
            level: 1.0.into(),
            muted: true,
        };
        assert_eq!(news.len(), 1);
        assert_eq!(news[0].state, full);
    }

    #[test]
    fn a_track_is_told_once_and_as_far_as_it_got() {
        let deck = deck([vec![Kind::Media { player: None }], vec![]]);
        let asked = Instant::now().checked_sub(Duration::from_secs(30));
        let progress = media::Progress {
            position: Duration::from_secs(10),
            length: Duration::from_secs(200),
            speed: 1.0,
            can_seek: true,
            asked: asked.unwrap(),
        };
        let track = media::Track {
            playing: true,
            progress: Some(progress),
            ..media::Track::default()
        };
        let name = "vlc".to_owned();
        let world = World {
            players: [media::Player { name, track }].into_iter().collect(),
            ..World::default()
        };
        let mut told = Told::default();
        let news = told.news(&deck, &deck.profiles[0], &world);
        let State::Media {
            progress: Some(progress),
            ..
        } = &news[0].state
        else {
            panic!("{news:?}");
        };
        assert_eq!(progress.position / 1000, 40);
        assert_eq!(progress.length, 200_000);
        assert!(told.news(&deck, &deck.profiles[0], &world).is_empty());
    }

    #[test]
    fn outputs_and_apps_show_how_they_are() {
        let device = |id: &str| OutputDevice {
            id: id.into(),
            name: id.to_uppercase(),
        };
        let output = |device| Kind::Output { device };
        let volume = |app: &str| Kind::AppVolume { app: app.into() };
        let kinds = vec![
            output(None),
            output(Some(device("desk"))),
            output(Some(device("tv"))),
        ];
        let deck = deck([kinds, vec![volume("Radio"), volume("Game")]]);
        let level = Level {
            volume: 0.5,
            muted: false,
        };
        let mut world = World::default();
        world.sound.apps = [("Radio".to_owned(), level)].into();
        world.sound.used = Some("desk".into());
        world.sound.outputs = vec![Output {
            id: "desk".into(),
            name: "Desk".into(),
            description: "Desk speakers".into(),
        }];
        let shown = |on, text: Option<&str>| State::Action {
            status: ActionStatus::Idle,
            on,
            text: text.map(str::to_owned),
        };
        let states: Vec<State> = deck
            .library
            .iter()
            .filter_map(|component| world.state(component, TemperatureUnit::Celsius))
            .collect();
        let radio = State::Audio {
            level: 0.5.into(),
            muted: false,
        };
        let expected = [
            shown(None, Some("Desk")),
            shown(Some(true), None),
            shown(Some(false), None),
            radio,
            State::Unavailable,
        ];
        assert_eq!(states, expected);
    }

    #[test]
    fn only_the_visible_page_is_measured() {
        let deck = deck([
            vec![gauge(Metric::Cpu), gauge(Metric::PhoneBattery)],
            vec![gauge(Metric::Gpu), Kind::Microphone],
        ]);
        let profile = &deck.profiles[0];
        let on = |page: usize| measured(&deck, profile, profile.pages[page].id);
        assert_eq!(on(0), HashSet::from([Metric::Cpu.into()]));
        assert_eq!(on(1), HashSet::from([Metric::Gpu.into()]));
        assert!(measured(&deck, profile, PageId(999)).is_empty());
    }

    #[test]
    fn a_command_shows_what_its_status_command_found() {
        let command = |shows| {
            let status = StatusCommand {
                script: "check".into(),
                shows,
                every: 5,
            };
            Kind::Command {
                script: "toggle".into(),
                confirm: false,
                shell: Shell::Plain,
                status: Some(status),
            }
        };
        let shown = |shows, found: Option<(bool, &str)>| {
            let deck = deck([vec![command(shows)], vec![]]);
            let component = &deck.library[0];
            let found = found.map(|(is_ok, line)| Found {
                is_ok,
                line: line.into(),
            });
            let world = World {
                found: [(component.id, found)].into(),
                ..World::default()
            };
            match world.state(component, TemperatureUnit::Celsius) {
                Some(State::Action { on, text, .. }) => (on, text),
                other => panic!("{other:?}"),
            }
        };
        let (switch, text) = (StatusShown::OnOff, StatusShown::Text);
        assert_eq!(shown(switch, Some((true, "yes"))), (Some(true), None));
        assert_eq!(shown(switch, Some((false, ""))), (Some(false), None));
        assert_eq!(shown(switch, None), (None, None), "it did not end");
        let warm = Some("21 °C".to_owned());
        assert_eq!(shown(text, Some((true, "21 °C"))), (None, warm));
        assert_eq!(shown(text, Some((false, ""))), (None, None));

        let deck = deck([vec![Kind::Microphone], vec![command(text)]]);
        let profile = &deck.profiles[0];
        let on = |page: usize| watched(&deck, profile, profile.pages[page].id).len();
        assert_eq!((on(0), on(1)), (0, 1));
    }

    #[test]
    fn a_gauge_waits_for_its_first_reading() {
        let deck = deck([vec![gauge(Metric::Cpu)], vec![]]);
        let component = &deck.library[0];
        let mut world = World::default();
        let unit = TemperatureUnit::Fahrenheit;
        assert_eq!(world.state(component, unit), None);
        world.readings.insert(Metric::Cpu.into(), None);
        assert_eq!(world.state(component, unit), Some(State::Unavailable));
        let reading = Reading::percent(0.42);
        world.readings.insert(Metric::Cpu.into(), Some(reading));
        let shown = State::Gauge {
            fill: 0.42.into(),
            text: "42 %".into(),
            second: None,
            full: None,
            pair: None,
            background: None,
        };
        assert_eq!(world.state(component, unit), Some(shown));
    }

    #[test]
    fn a_temperature_is_told_in_the_unit_and_color_of_the_profile() {
        let deck = deck([vec![gauge(Metric::CpuTemperature)], vec![]]);
        let hot = Rgb([0xb9, 0x1c, 0x1c]);
        let style = Style {
            heat: vec![Heat::new(85.0, hot)],
            ..Style::default()
        };
        let component = Component {
            style,
            ..deck.library[0].clone()
        };
        let mut world = World::default();
        let mut shown = |celsius: f32, unit| {
            let reading = Reading {
                fill: celsius / 100.0,
                text: TemperatureUnit::Celsius.text(celsius),
                celsius: Some(celsius),
                ..Reading::default()
            };
            world
                .readings
                .insert(Metric::CpuTemperature.into(), Some(reading));
            match world.state(&component, unit) {
                Some(State::Gauge {
                    text, background, ..
                }) => (text, background),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(
            shown(61.0, TemperatureUnit::Celsius),
            ("61 °C".into(), None)
        );
        let (text, background) = shown(88.0, TemperatureUnit::Fahrenheit);
        assert_eq!(text, "190 °F");
        assert_eq!(background.as_deref(), Some("#b91c1c"));
        let deck = deck.update_component(component.clone()).unwrap();
        let deck = deck.set_temperature(deck.profiles[0].id, TemperatureUnit::Fahrenheit);
        let deck = deck.unwrap();
        let news = Told::default().news(&deck, &deck.profiles[0], &world);
        let told = State::Gauge {
            fill: 0.88.into(),
            text: "190 °F".into(),
            second: None,
            full: None,
            pair: None,
            background: Some("#b91c1c".into()),
        };
        assert_eq!(news[0].state, told);
    }
}
