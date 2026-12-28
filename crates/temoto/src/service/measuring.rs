//! Measures what is on some phone's screen, and nothing otherwise.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use temoto_deck::{Measure, Metric};
use temoto_system::battery::{self, Battery};
use temoto_system::metrics::{Meter, Reading, takes_two};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep_until, timeout};
use tokio_util::task::AbortOnDropHandle;

const EVERY: Duration = Duration::from_secs(2);
/// A load or a speed is measured between two readings.
const SECOND_READING: Duration = Duration::from_millis(400);
/// However fast a phone turns its pages.
const AT_MOST_EVERY: Duration = Duration::from_millis(250);
const BATTERIES_EVERY: Duration = Duration::from_secs(30);

pub type Readings = HashMap<Measure, Option<Reading>>;

#[derive(Debug)]
pub struct Measuring {
    wanted: watch::Sender<HashSet<Measure>>,
    readings: mpsc::Receiver<Readings>,
    _task: AbortOnDropHandle<()>,
}

impl Measuring {
    pub fn start() -> Self {
        let (wanted, asked) = watch::channel(HashSet::new());
        let (publish, readings) = mpsc::channel(4);
        let task = tokio::spawn(measure(asked, publish));
        Self {
            wanted,
            readings,
            _task: AbortOnDropHandle::new(task),
        }
    }

    pub fn want(&self, measures: HashSet<Measure>) {
        self.wanted.send_if_modified(|wanted| {
            let changed = *wanted != measures;
            *wanted = measures;
            changed
        });
    }

    pub async fn next(&mut self) -> Option<Readings> {
        self.readings.recv().await
    }
}

async fn measure(mut wanted: watch::Receiver<HashSet<Measure>>, publish: mpsc::Sender<Readings>) {
    let mut meter = Meter::default();
    let mut batteries = Batteries::default();
    let mut begun: HashSet<Measure> = HashSet::new();
    loop {
        let now = wanted.borrow_and_update().clone();
        meter.keep(&now);
        begun.retain(|measure| now.contains(measure));
        if now.is_empty() {
            batteries = Batteries::default();
            if wanted.changed().await.is_err() {
                return;
            }
            continue;
        }
        let began = Instant::now();
        let (on_battery, metered): (Vec<_>, Vec<_>) = now.into_iter().partition(|measure| {
            matches!(measure.metric, Metric::Battery | Metric::DeviceBattery(_))
        });
        let measured = tokio::task::spawn_blocking(move || {
            let readings: Readings = metered
                .into_iter()
                .map(|measure| {
                    let reading = meter.read(&measure);
                    (measure, reading)
                })
                .collect();
            (meter, readings)
        });
        let Ok((returned, mut readings)) = measured.await else {
            tracing::error!("measuring failed");
            return;
        };
        meter = returned;
        let all = readings.len();
        // The second time, nothing means that it cannot be measured.
        readings.retain(|measure, reading| {
            reading.is_some() || !takes_two(&measure.metric) || !begun.insert(measure.clone())
        });
        let is_first = readings.len() < all;
        if !on_battery.is_empty() {
            let all = batteries.read().await;
            readings.extend(on_battery.into_iter().map(|measure| {
                let reading = charge(all, &measure.metric);
                (measure, reading)
            }));
        }
        if publish.send(readings).await.is_err() {
            return;
        }
        let pause = if is_first { SECOND_READING } else { EVERY };
        if matches!(timeout(pause, wanted.changed()).await, Ok(Err(_))) {
            return;
        }
        sleep_until(began + AT_MOST_EVERY).await;
    }
}

#[derive(Default)]
struct Batteries {
    bus: Option<zbus::Connection>,
    last: Option<(Instant, Vec<Battery>)>,
}

impl Batteries {
    async fn read(&mut self) -> &[Battery] {
        let is_old = self
            .last
            .as_ref()
            .is_none_or(|(at, _)| at.elapsed() >= BATTERIES_EVERY);
        if is_old {
            let all = self.ask().await.unwrap_or_else(|error| {
                tracing::debug!(%error, "cannot read the batteries");
                self.bus = None;
                Vec::new()
            });
            self.last = Some((Instant::now(), all));
        }
        self.last.as_ref().map_or(&[], |(_, all)| all)
    }

    async fn ask(&mut self) -> zbus::Result<Vec<Battery>> {
        let bus = match self.bus.take() {
            Some(bus) => bus,
            None => zbus::Connection::system().await?,
        };
        battery::all(self.bus.insert(bus)).await
    }
}

fn charge(batteries: &[Battery], metric: &Metric) -> Option<Reading> {
    batteries
        .iter()
        .find(|battery| match metric {
            Metric::Battery => battery.is_own,
            Metric::DeviceBattery(id) => battery.id == *id,
            _ => false,
        })
        .map(|battery| Reading::percent(battery.charge))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_load_comes_without_a_false_start() {
        let mut measuring = Measuring::start();
        let nothing = timeout(Duration::from_millis(100), measuring.next()).await;
        assert!(nothing.is_err(), "nobody watches");
        measuring.want([Metric::Cpu.into(), Metric::Memory.into()].into());
        let first = measuring.next().await.unwrap();
        assert!(!first.contains_key(&Metric::Cpu.into()));
        assert!(first[&Metric::Memory.into()].is_some());
        assert!(measuring.next().await.unwrap()[&Metric::Cpu.into()].is_some());
        measuring.want(
            [Metric::Cpu, Metric::Network, Metric::Memory]
                .map(Measure::from)
                .into(),
        );
        while !measuring
            .next()
            .await
            .unwrap()
            .contains_key(&Metric::Network.into())
        {}
        measuring.want([Metric::Memory.into()].into());
        while measuring
            .next()
            .await
            .unwrap()
            .contains_key(&Metric::Cpu.into())
        {}
        measuring.want([Metric::Cpu.into()].into());
        let again = measuring.next().await.unwrap();
        assert!(
            !again.contains_key(&Metric::Cpu.into()),
            "an average of long ago"
        );
    }

    #[test]
    fn batteries_are_told_apart() {
        let battery = |id: &str, charge, is_own| Battery {
            id: id.into(),
            name: String::new(),
            charge,
            charging: false,
            is_own,
        };
        let all = [battery("mouse", 0.5, false), battery("own", 0.9, true)];
        let text = |metric| charge(&all, &metric).map(|reading| reading.text);
        assert_eq!(text(Metric::Battery).as_deref(), Some("90 %"));
        let mouse = Metric::DeviceBattery("mouse".into());
        assert_eq!(text(mouse).as_deref(), Some("50 %"));
        assert_eq!(text(Metric::DeviceBattery("gone".into())), None);
    }
}
