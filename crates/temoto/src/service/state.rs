//! What the components show right now.

use std::collections::{HashMap, HashSet};

use temoto_deck::{Component, ComponentId, Deck, Kind, Metric, PageId, Profile};
use temoto_protocol::{ActionStatus, BlobId, ComponentState, State};
use temoto_system::audio::{Level, Sound};
use temoto_system::media::Players;
use temoto_system::metrics::Reading;

/// Everything that was heard and measured last.
#[derive(Debug, Default)]
pub struct World {
    pub sound: Sound,
    pub players: Players,
    /// The pictures of covers by where they came from, or nothing for those that cannot be shown.
    pub covers: HashMap<String, Option<BlobId>>,
    /// Nothing for what this computer cannot measure.
    pub readings: HashMap<Metric, Option<Reading>>,
    pub actions: HashMap<ComponentId, ActionStatus>,
}

impl World {
    /// What a component shows. Nothing if it only shows what the phone knows itself, or if it was
    /// not measured yet.
    pub fn state(&self, component: &Component) -> Option<State> {
        let state = match &component.kind {
            Kind::Volume(_) => audio(self.sound.output),
            Kind::Microphone => audio(self.sound.microphone),
            Kind::Media { player } => self.media(player.as_deref()),
            Kind::App { .. } | Kind::Command { .. } | Kind::Website { .. } => State::Action {
                status: self
                    .actions
                    .get(&component.id)
                    .copied()
                    .unwrap_or(ActionStatus::Idle),
            },
            Kind::System {
                metric: Metric::PhoneBattery,
                ..
            }
            | Kind::Clock { .. }
            | Kind::Countdown { .. }
            | Kind::Stopwatch
            | Kind::PreciseStopwatch
            | Kind::Page { .. } => return None,
            Kind::System { metric, .. } => match self.readings.get(metric)? {
                Some(reading) => State::Gauge {
                    fill: reading.fill.into(),
                    text: reading.text.clone(),
                    second: reading.second.map(Into::into),
                },
                None => State::Unavailable,
            },
        };
        Some(state)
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
        }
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
pub struct Told(HashMap<ComponentId, State>);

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
                let state = world.state(component)?;
                if self.0.get(&component.id) == Some(&state) {
                    return None;
                }
                self.0.insert(component.id, state.clone());
                Some(ComponentState {
                    component: component.id.0,
                    state,
                })
            })
            .collect()
    }
}

/// What must be measured for the page that a phone shows.
pub fn measured(deck: &Deck, profile: &Profile, page: PageId) -> HashSet<Metric> {
    profile
        .page(page)
        .into_iter()
        .flat_map(|page| &page.placements)
        .filter_map(
            |placement| match &deck.component(placement.component)?.kind {
                Kind::System { metric, .. } if *metric != Metric::PhoneBattery => {
                    Some(metric.clone())
                }
                _ => None,
            },
        )
        .collect()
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
    use temoto_deck::{Area, Grid, MetricView, Orientation, Style, VolumeControl};

    use super::*;

    fn gauge(metric: Metric) -> Kind {
        let view = MetricView::Bar;
        Kind::System { metric, view }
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
    fn only_the_visible_page_is_measured() {
        let deck = deck([
            vec![gauge(Metric::Cpu), gauge(Metric::PhoneBattery)],
            vec![gauge(Metric::Gpu), Kind::Microphone],
        ]);
        let profile = &deck.profiles[0];
        let on = |page: usize| measured(&deck, profile, profile.pages[page].id);
        assert_eq!(on(0), HashSet::from([Metric::Cpu]));
        assert_eq!(on(1), HashSet::from([Metric::Gpu]));
        assert!(measured(&deck, profile, PageId(999)).is_empty());
    }

    #[test]
    fn a_gauge_waits_for_its_first_reading() {
        let deck = deck([vec![gauge(Metric::Cpu)], vec![]]);
        let component = &deck.library[0];
        let mut world = World::default();
        assert_eq!(world.state(component), None);
        world.readings.insert(Metric::Cpu, None);
        assert_eq!(world.state(component), Some(State::Unavailable));
        let reading = Reading::percent(0.42);
        world.readings.insert(Metric::Cpu, Some(reading));
        let shown = State::Gauge {
            fill: 0.42.into(),
            text: "42 %".into(),
            second: None,
        };
        assert_eq!(world.state(component), Some(shown));
    }
}
