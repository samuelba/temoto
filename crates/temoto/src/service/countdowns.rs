//! Countdowns run on the phones. The computer keeps their ends in mind, so that it can say when
//! one is over even if the phone has gone away meanwhile.

use std::collections::HashMap;

use rustix::time::{ClockId, clock_gettime};
use temoto_deck::{ComponentId, Deck, Kind, Profile};
use temoto_link::identity::Fingerprint;
use temoto_protocol::Countdown;
use temoto_system::{audio, notify};
use tokio::sync::mpsc;
use tokio::time::{Duration, sleep};
use zbus::Connection;

/// Longer ones are not kept in mind; the editor offers none.
const LONGEST: Duration = Duration::from_secs(48 * 3600);
/// Nobody needs to hear of the same countdown more often.
const AGAIN: Duration = Duration::from_secs(3);
/// Timers stand still while the computer sleeps, so an end is looked for at least this often.
const GLANCE: Duration = Duration::from_secs(5);
/// Alerts that wait to be told. More than that at once is not worth hearing.
pub const WAITING: usize = 8;

/// What to tell the user about a countdown that is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alert {
    pub title: String,
    pub text: String,
    pub notify: bool,
    pub sound: bool,
}

/// A countdown that has ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Over {
    pub id: ComponentId,
    /// How long it ran, if the phone said so.
    pub seconds: Option<u32>,
}

#[derive(Debug, Clone, Copy)]
struct End {
    at: Duration,
    seconds: Option<u32>,
}

/// All times are counted since the computer started, sleep included.
#[derive(Debug, Default)]
pub struct Countdowns {
    ends: HashMap<Fingerprint, HashMap<ComponentId, End>>,
    told: HashMap<(Fingerprint, ComponentId), Duration>,
}

impl Countdowns {
    /// Replaces what is known about a phone's countdowns. Returns those that the phone says are
    /// over before they were due here, as the two clocks never agree entirely.
    pub fn heard(&mut self, phone: Fingerprint, running: &[Countdown], now: Duration) -> Vec<Over> {
        let mut before = self.ends.remove(&phone).unwrap_or_default();
        let (over, ends): (Vec<&Countdown>, Vec<&Countdown>) =
            running.iter().partition(|countdown| countdown.left == 0);
        let ends: HashMap<_, _> = ends
            .into_iter()
            .map(|countdown| (countdown, Duration::from_millis(countdown.left)))
            .filter(|(_, left)| *left <= LONGEST)
            .map(|(countdown, left)| {
                let end = End {
                    at: now + left,
                    seconds: countdown.seconds,
                };
                (ComponentId(countdown.component), end)
            })
            .collect();
        if !ends.is_empty() {
            self.ends.insert(phone, ends);
        }
        over.into_iter()
            .map(|countdown| Over {
                id: ComponentId(countdown.component),
                seconds: countdown.seconds,
            })
            .filter(|over| before.remove(&over.id).is_some())
            .collect()
    }

    /// Whether the user has not just been told of this one.
    pub fn may_tell(&mut self, phone: Fingerprint, id: ComponentId, now: Duration) -> bool {
        self.told.retain(|_, told| now < *told + AGAIN);
        let is_new = !self.told.contains_key(&(phone, id));
        if is_new {
            self.told.insert((phone, id), now);
        }
        is_new
    }

    pub fn next(&self) -> Option<Duration> {
        let ends = self.ends.values().flat_map(HashMap::values);
        ends.map(|end| end.at).min()
    }

    /// Takes out those that are over by now.
    pub fn due(&mut self, now: Duration) -> Vec<(Fingerprint, Over)> {
        let mut due = Vec::new();
        self.ends.retain(|phone, ends| {
            ends.retain(|id, end| {
                let is_over = end.at <= now;
                if is_over {
                    let (id, seconds) = (*id, end.seconds);
                    due.push((*phone, Over { id, seconds }));
                }
                !is_over
            });
            !ends.is_empty()
        });
        due
    }

    pub fn forget(&mut self, phone: Fingerprint) {
        self.ends.remove(&phone);
    }
}

pub fn since_boot() -> Duration {
    clock_gettime(ClockId::Boottime)
        .try_into()
        .unwrap_or_default()
}

/// Waits for a time since the computer started, or forever if there is none.
pub async fn until(end: Option<Duration>) {
    let Some(end) = end else {
        return std::future::pending().await;
    };
    while let Some(left) = end.checked_sub(since_boot()).filter(|left| !left.is_zero()) {
        sleep(left.min(GLANCE)).await;
    }
}

/// Nothing if the user does not want to hear about it, or the phone does not show it any more.
pub fn alert(deck: &Deck, profile: &Profile, over: Over, phone: &str) -> Option<Alert> {
    let id = over.id;
    let mut placements = profile.pages.iter().flat_map(|page| &page.placements);
    placements.find(|placement| placement.component == id)?;
    let component = deck.component(id)?;
    let Kind::Countdown {
        seconds,
        notify,
        sound,
    } = component.kind
    else {
        return None;
    };
    let label = component.style.label.clone();
    let alert = Alert {
        title: label
            .filter(|label| !label.is_empty())
            .unwrap_or_else(|| "Countdown".to_owned()),
        text: format!(
            "Time is up: {} on {phone}.",
            duration(over.seconds.unwrap_or(seconds))
        ),
        notify,
        sound,
    };
    (notify || sound).then_some(alert)
}

/// Tells the user one by one, for as long as the service runs.
pub async fn tell(bus: Connection, mut alerts: mpsc::Receiver<Alert>) {
    while let Some(alert) = alerts.recv().await {
        let sound = async {
            if alert.sound
                && let Err(error) = audio::chime().await
            {
                tracing::warn!(%error, "cannot play the sound of a countdown");
            }
        };
        let message = async {
            if alert.notify
                && let Err(error) = notify::show(&bus, &alert.title, &alert.text).await
            {
                tracing::warn!(%error, "cannot say that a countdown is over");
            }
        };
        tokio::join!(sound, message);
    }
}

/// Such as `5:00` or `1:30:00`.
pub fn duration(seconds: u32) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use temoto_deck::{Area, Grid, Orientation, Style};

    use super::*;

    const NOW: Duration = Duration::from_secs(1_000);

    fn left(component: u32, left: u64) -> Countdown {
        Countdown {
            component,
            left,
            seconds: Some(90),
        }
    }

    fn over(id: u32) -> Over {
        Over {
            id: ComponentId(id),
            seconds: Some(90),
        }
    }

    fn phone(digits: &str) -> Fingerprint {
        digits.repeat(32).parse().unwrap()
    }

    #[test]
    fn a_countdown_ends_while_the_phone_is_away() {
        let mut countdowns = Countdowns::default();
        let now = NOW;
        let after = |millis| now + Duration::from_millis(millis);
        let running = [left(1, 5_000), left(2, 9_000)];
        assert!(countdowns.heard(phone("a1"), &running, now).is_empty());
        assert_eq!(countdowns.next(), Some(after(5_000)));
        assert!(countdowns.due(after(4_999)).is_empty());
        assert_eq!(countdowns.due(after(5_000)), [(phone("a1"), over(1))]);
        assert_eq!(countdowns.next(), Some(after(9_000)));
        countdowns.forget(phone("a1"));
        assert_eq!(countdowns.next(), None);
    }

    #[test]
    fn an_end_is_told_once_however_the_clocks_differ() {
        let mut countdowns = Countdowns::default();
        let now = NOW;
        countdowns.heard(phone("a1"), &[left(1, 5_000)], now);
        let ended = [left(1, 0)];
        assert_eq!(countdowns.heard(phone("a1"), &ended, now), [over(1)]);
        assert!(countdowns.heard(phone("a1"), &ended, now).is_empty());
        assert_eq!(countdowns.next(), None);
    }

    #[test]
    fn a_phone_cannot_make_the_computer_ring_on_and_on() {
        let mut countdowns = Countdowns::default();
        let (one, id) = (phone("a1"), ComponentId(1));
        countdowns.heard(one, &[left(1, 5_000)], NOW);
        let ended = vec![left(1, 0); 1024];
        assert_eq!(countdowns.heard(one, &ended, NOW), [over(1)]);
        assert!(countdowns.may_tell(one, id, NOW));
        assert!(!countdowns.may_tell(one, id, NOW + AGAIN / 2));
        assert!(countdowns.may_tell(one, ComponentId(2), NOW + AGAIN / 2));
        assert!(countdowns.may_tell(one, id, NOW + AGAIN));
    }

    #[tokio::test]
    async fn an_end_that_passed_during_sleep_is_not_waited_for() {
        let passed = since_boot().checked_sub(Duration::from_millis(1));
        until(passed).await;
        assert!(
            tokio::time::timeout(GLANCE / 100, until(None))
                .await
                .is_err()
        );
    }

    #[test]
    fn a_paused_countdown_does_not_end() {
        let mut countdowns = Countdowns::default();
        let now = NOW;
        countdowns.heard(phone("a1"), &[left(1, 5_000)], now);
        countdowns.heard(phone("b2"), &[left(1, 7_000)], now);
        assert!(countdowns.heard(phone("a1"), &[], now).is_empty());
        assert_eq!(countdowns.next(), Some(now + Duration::from_secs(7)));
        countdowns.heard(phone("b2"), &[left(1, u64::MAX)], now);
        assert_eq!(countdowns.next(), None);
    }

    #[test]
    fn the_user_chooses_what_is_told() {
        let grid = Grid::new(4, 6).unwrap();
        let (deck, profile) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let page = deck.profiles[0].pages[0].id;
        let told = |notify, sound, seconds| {
            let kind = Kind::Countdown {
                seconds: 240,
                notify,
                sound,
            };
            let style = Style {
                label: Some("Tea".into()),
                ..Style::default()
            };
            let (deck, id) = deck.add_component(kind, style).unwrap();
            let over = Over { id, seconds };
            let hidden = alert(&deck, &deck.profiles[0], over, "Pixel");
            assert_eq!(hidden, None, "only in the library");
            let area = Area::new(0, 0, 1, 1);
            let deck = deck.place(profile, page, id, area).unwrap();
            alert(&deck, &deck.profiles[0], over, "Pixel")
        };
        assert_eq!(told(false, false, None), None);
        let alert = told(true, false, None).unwrap();
        assert_eq!((&*alert.title, alert.sound), ("Tea", false));
        assert_eq!(alert.text, "Time is up: 4:00 on Pixel.");
        let other = told(false, true, Some(90)).unwrap();
        assert!(other.sound);
        assert_eq!(
            other.text, "Time is up: 1:30 on Pixel.",
            "as the phone set it"
        );
    }
}
