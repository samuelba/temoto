//! How much goes through the network and the disks, from what the kernel has counted.

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use temoto_deck::SpeedUnit;

use super::{Pair, Reading};

/// The kernel counts in these, whatever the disk has.
const SECTOR: u64 = 512;
const MB: f64 = 1e6;
/// A full bar is at least this much per second, so that next to nothing does not fill it.
const LEAST: f64 = MB;
/// How long it takes until a peak only counts half.
const FADES: f64 = 60.0;

/// Bytes since the start by device, in both directions: received and sent, or read and written.
pub type Counters = HashMap<String, (u64, u64)>;

/// Those of real devices. What goes through a bridge or a tunnel is counted there as well.
pub fn network(root: &Path) -> Option<Counters> {
    devices(&root.join("sys/class/net"), |device| {
        let bytes = |name: &str| {
            let text = std::fs::read_to_string(device.join("statistics").join(name)).ok()?;
            text.trim().parse().ok()
        };
        Some((bytes("rx_bytes")?, bytes("tx_bytes")?))
    })
}

pub fn disks(root: &Path) -> Option<Counters> {
    devices(&root.join("sys/block"), |device| {
        let stat = std::fs::read_to_string(device.join("stat")).ok()?;
        let sectors = |field: usize| -> Option<u64> {
            let count: u64 = stat.split_whitespace().nth(field)?.parse().ok()?;
            Some(count * SECTOR)
        };
        Some((sectors(2)?, sectors(6)?))
    })
}

fn devices(folder: &Path, read: impl Fn(&Path) -> Option<(u64, u64)>) -> Option<Counters> {
    let counters: Counters = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|entry| entry.path().join("device").exists())
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            Some((name, read(&entry.path())?))
        })
        .collect();
    (!counters.is_empty()).then_some(counters)
}

/// The largest value of the last while, which is a full bar.
#[derive(Debug, Clone, Copy)]
pub struct Peak(f64);

impl Peak {
    pub const fn new(least: f64) -> Self {
        Self(least)
    }

    fn after(self, value: f64, seconds: f64, least: f64) -> Self {
        let faded = self.0 * 0.5_f64.powf(seconds / FADES);
        Self(value.max(faded).max(least))
    }

    #[expect(clippy::cast_possible_truncation, reason = "for a bar")]
    fn share(self, value: f64) -> f32 {
        (value / self.0).clamp(0.0, 1.0) as f32
    }

    #[expect(clippy::cast_possible_truncation, reason = "for a graph")]
    fn full(self, reading: Reading) -> Reading {
        Reading {
            full: Some(self.0 as f32),
            ..reading
        }
    }
}

/// Bytes per second in both directions, measured from one time to the next.
#[derive(Debug)]
pub struct Rates {
    before: Option<(Instant, Counters)>,
    peak: Peak,
}

impl Default for Rates {
    fn default() -> Self {
        Self {
            before: None,
            peak: Peak::new(LEAST),
        }
    }
}

/// Received and sent.
pub const NETWORK: [&str; 2] = ["↓", "↑"];
/// Read and written.
pub const DISK: [&str; 2] = ["R", "W"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    In,
    Out,
    /// With what tells them apart.
    Both([&'static str; 2]),
}

impl Rates {
    /// Nothing the first time.
    pub fn next(
        &mut self,
        now: Instant,
        counters: Counters,
        direction: Direction,
        unit: SpeedUnit,
    ) -> Option<Reading> {
        let (at, before) = self.before.replace((now, counters))?;
        let (_, counters) = self.before.as_ref()?;
        let seconds = now.duration_since(at).as_secs_f64();
        if seconds <= 0.0 {
            return None;
        }
        // Only devices that were there before, as others would seem to do everything at once.
        let both = counters.iter().filter_map(|(name, now)| {
            let before = before.get(name)?;
            Some((
                now.0.saturating_sub(before.0),
                now.1.saturating_sub(before.1),
            ))
        });
        let (into, out) = both.fold((0, 0), |sum, more| (sum.0 + more.0, sum.1 + more.1));
        let (into, out) = (per_second(into, seconds), per_second(out, seconds));
        let largest = match direction {
            Direction::In => into,
            Direction::Out => out,
            Direction::Both(_) => into.max(out),
        };
        self.peak = self.peak.after(largest, seconds, LEAST);
        let reading = match direction {
            Direction::In | Direction::Out => {
                reading(self.peak.share(largest), speed(largest, unit))
            }
            Direction::Both([in_mark, out_mark]) => {
                let (factor, [_, unit]) = parts(unit);
                let pair = Pair {
                    first: format!("{in_mark} {:.1}", into * factor / MB),
                    second: format!("{out_mark} {:.1}", out * factor / MB),
                    // Small components leave it out, so it is always the same.
                    unit: unit.to_owned(),
                };
                let (fill, second) = (self.peak.share(into), self.peak.share(out));
                Reading::pair(fill, Some(second), pair)
            }
        };
        Some(self.peak.full(reading))
    }
}

#[expect(clippy::cast_precision_loss, reason = "shown with one decimal")]
fn per_second(bytes: u64, seconds: f64) -> f64 {
    bytes as f64 / seconds
}

fn reading(fill: f32, text: String) -> Reading {
    Reading {
        fill,
        text,
        ..Reading::default()
    }
}

/// How many of the unit are in a byte, and what a thousand and a million per second are called.
const fn parts(unit: SpeedUnit) -> (f64, [&'static str; 2]) {
    match unit {
        SpeedUnit::Bytes => (1.0, ["kB/s", "MB/s"]),
        SpeedUnit::Bits => (8.0, ["kbit/s", "Mbit/s"]),
    }
}

fn speed(bytes: f64, unit: SpeedUnit) -> String {
    let (factor, [small, large]) = parts(unit);
    let count = bytes * factor;
    if count >= 100.0 * MB {
        format!("{:.0} {large}", count / MB)
    } else if count >= MB {
        format!("{:.1} {large}", count / MB)
    } else {
        format!("{:.0} {small}", count / 1e3)
    }
}

/// The turns of a fan, whose fastest is not known.
#[derive(Debug)]
pub struct Turns {
    before: Option<Instant>,
    peak: Peak,
}

/// So that a fan that hardly turns does not fill the bar.
const LEAST_TURNS: f64 = 1500.0;

impl Default for Turns {
    fn default() -> Self {
        Self {
            before: None,
            peak: Peak::new(LEAST_TURNS),
        }
    }
}

impl Turns {
    pub fn next(&mut self, now: Instant, turns: u32) -> Reading {
        let before = self.before.replace(now).unwrap_or(now);
        let seconds = now.duration_since(before).as_secs_f64();
        self.peak = self.peak.after(turns.into(), seconds, LEAST_TURNS);
        let reading = reading(self.peak.share(turns.into()), format!("{turns} rpm"));
        self.peak.full(reading)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn counters(all: &[(&str, u64, u64)]) -> Counters {
        let named = |&(name, into, out): &(&str, u64, u64)| (name.to_owned(), (into, out));
        all.iter().map(named).collect()
    }

    #[test]
    fn a_speed_is_what_was_added_since_the_last_time() {
        let start = Instant::now();
        let mut rates = Rates::default();
        let mut read = |seconds, all: &[(&str, u64, u64)]| {
            let now = start + Duration::from_secs(seconds);
            rates.next(
                now,
                counters(all),
                Direction::Both(NETWORK),
                SpeedUnit::Bytes,
            )
        };
        assert_eq!(read(0, &[("a", 1_000_000, 0)]), None);
        let busy = read(2, &[("a", 21_000_000, 5_000_000)]).unwrap();
        assert_eq!(busy.text, "↓ 10.0 | ↑ 2.5 MB/s");
        assert_eq!((busy.fill, busy.second), (1.0, Some(0.25)));
        let new = read(4, &[("a", 21_000_000, 5_000_000), ("b", 9_000_000, 0)]);
        assert_eq!(
            new.unwrap().text,
            "↓ 0.0 | ↑ 0.0 MB/s",
            "one that was plugged in"
        );
        let anew = read(6, &[("a", 0, 0)]).unwrap();
        assert_eq!(anew.text, "↓ 0.0 | ↑ 0.0 MB/s", "one that counts anew");
    }

    #[test]
    fn a_bar_is_full_at_the_recent_peak() {
        let start = Instant::now();
        let mut rates = Rates::default();
        let mut read = |seconds, sent| {
            let now = start + Duration::from_secs(seconds);
            let counters = counters(&[("a", 0, sent)]);
            rates.next(now, counters, Direction::Out, SpeedUnit::Bytes)
        };
        read(0, 0);
        assert!(read(1, 1_000).unwrap().fill < 0.01, "next to nothing");
        assert!((read(2, 40_001_000).unwrap().fill - 1.0).abs() < f32::EPSILON);
        let later = read(62, 640_001_000).unwrap();
        assert_eq!(later.text, "10.0 MB/s");
        assert!((later.fill - 0.5).abs() < 0.01, "{}", later.fill);
        let speed = later.fill * later.full.unwrap();
        assert!((speed - 10e6).abs() < 1e4, "{speed}, for a graph");
    }

    #[test]
    fn speeds_have_the_unit_that_fits() {
        assert_eq!(speed(0.0, SpeedUnit::Bytes), "0 kB/s");
        assert_eq!(speed(850_400.0, SpeedUnit::Bytes), "850 kB/s");
        assert_eq!(speed(12_440_000.0, SpeedUnit::Bytes), "12.4 MB/s");
        assert_eq!(speed(1_250_000_000.0, SpeedUnit::Bytes), "1250 MB/s");
        assert_eq!(speed(1_250.0, SpeedUnit::Bits), "10 kbit/s");
        assert_eq!(speed(11_750_000.0, SpeedUnit::Bits), "94.0 Mbit/s");
    }

    #[test]
    fn a_fan_fills_the_bar_at_its_fastest() {
        let start = Instant::now();
        let mut turns = Turns::default();
        let slow = turns.next(start, 750);
        assert_eq!((slow.fill, &*slow.text), (0.5, "750 rpm"));
        let fast = turns.next(start + Duration::from_secs(2), 3000);
        assert!((fast.fill - 1.0).abs() < f32::EPSILON);
    }
}
