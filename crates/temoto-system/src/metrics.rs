//! How busy and how warm the computer is.

mod gpu;
mod rates;

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use temoto_deck::{Metric, TemperatureUnit};

use gpu::Gpu;
use rates::{Counters, Direction, Rates, Turns};

/// The chips that measure the processor, the best first.
const CPU_SENSORS: [&str; 5] = ["coretemp", "k10temp", "zenpower", "cpu_thermal", "acpitz"];
/// When to look again for a sensor that was missing or stopped answering.
const LOOK_AGAIN: Duration = Duration::from_secs(30);
const HOT: f32 = 100.0;
const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// Two values side by side, the first one of which is what comes first in bars and graphs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    pub first: String,
    pub second: String,
    /// Of both, or empty.
    pub unit: String,
}

impl fmt::Display for Pair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} | {}", self.first, self.second)?;
        if self.unit.is_empty() {
            return Ok(());
        }
        write!(f, " {}", self.unit)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Reading {
    /// From 0 to 1, for a bar or a graph.
    pub fill: f32,
    /// Such as "42 %" or "61 °C".
    pub text: String,
    /// The fill of a second bar or line.
    pub second: Option<f32>,
    /// What `text` consists of when it tells two values.
    pub pair: Option<Pair>,
    /// What a temperature is, to show it in another unit than `text` does.
    pub celsius: Option<f32>,
}

impl Reading {
    pub fn percent(fill: f32) -> Self {
        let fill = if fill.is_finite() {
            fill.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            fill,
            text: format!("{:.0} %", fill * 100.0),
            ..Self::default()
        }
    }

    fn temperature(celsius: f32) -> Self {
        Self {
            fill: (celsius / HOT).clamp(0.0, 1.0),
            text: TemperatureUnit::Celsius.text(celsius),
            celsius: Some(celsius),
            ..Self::default()
        }
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        reason = "shown with one decimal"
    )]
    fn memory(used: u64, total: u64) -> Self {
        let share = if total == 0 {
            0.0
        } else {
            used as f64 / total as f64
        };
        Self {
            fill: share.clamp(0.0, 1.0) as f32,
            text: format!("{:.1} GB", used as f64 / GIB),
            ..Self::default()
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "shown with two or three digits")]
    fn space(used: u64, total: u64) -> Self {
        let gib = used as f64 / GIB;
        let text = if gib >= 1000.0 {
            format!("{:.1} TB", gib / 1024.0)
        } else if gib >= 100.0 {
            format!("{gib:.0} GB")
        } else {
            format!("{gib:.1} GB")
        };
        Self {
            text,
            ..Self::memory(used, total)
        }
    }

    pub fn pair(fill: f32, second: Option<f32>, pair: Pair) -> Self {
        Self {
            fill,
            text: pair.to_string(),
            second,
            pair: Some(pair),
            celsius: None,
        }
    }

    /// Shows both, which are in the same unit.
    fn and(&self, other: &Self) -> Self {
        let number = |reading: &Self| reading.text.trim_end_matches(" GB").to_owned();
        let pair = Pair {
            first: number(self),
            second: number(other),
            unit: "GB".to_owned(),
        };
        Self::pair(self.fill, Some(other.fill), pair)
    }
}

/// Jiffies since the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CpuTimes {
    busy: u64,
    total: u64,
}

/// Measures. Looks for sensors only once they are asked for, so that a laptop's graphics card
/// can sleep when nobody watches it.
#[derive(Debug)]
pub struct Meter {
    root: PathBuf,
    /// The folder whose disk counts.
    home: PathBuf,
    cpu: Option<CpuTimes>,
    rates: HashMap<Metric, Rates>,
    turns: Turns,
    cpu_sensor: Sensor<PathBuf>,
    gpu: Sensor<Gpu>,
    fans: Sensor<Vec<PathBuf>>,
}

/// Found when it is first asked for. A driver can start late, or start anew.
#[derive(Debug)]
struct Sensor<T> {
    found: Option<T>,
    looked: Option<Instant>,
}

impl<T> Sensor<T> {
    const UNKNOWN: Self = Self {
        found: None,
        looked: None,
    };

    fn read<R>(
        &mut self,
        find: impl FnOnce() -> Option<T>,
        read: impl Fn(&T) -> Option<R>,
    ) -> Option<R> {
        if let Some(reading) = self.found.as_ref().and_then(&read) {
            return Some(reading);
        }
        if self.looked.is_some_and(|at| at.elapsed() < LOOK_AGAIN) {
            return None;
        }
        self.looked = Some(Instant::now());
        self.found = find();
        self.found.as_ref().and_then(read)
    }
}

impl Default for Meter {
    fn default() -> Self {
        let home = std::env::home_dir().unwrap_or_else(|| "/".into());
        Self {
            home,
            ..Self::at("/")
        }
    }
}

impl Meter {
    fn at(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            home: root.clone(),
            root,
            cpu: None,
            rates: HashMap::new(),
            turns: Turns::default(),
            cpu_sensor: Sensor::UNKNOWN,
            gpu: Sensor::UNKNOWN,
            fans: Sensor::UNKNOWN,
        }
    }

    /// Only goes on with these. The others are measured anew once they are asked for again, not
    /// from their last time.
    pub fn keep(&mut self, wanted: &HashSet<Metric>) {
        self.rates.retain(|metric, _| wanted.contains(metric));
        if !wanted.contains(&Metric::Cpu) {
            self.cpu = None;
        }
        if !wanted.contains(&Metric::Fan) {
            self.turns = Turns::default();
        }
    }

    /// Reads one metric; blocks for a moment. Nothing when this computer cannot measure it, and
    /// the first time for what [`takes_two`] readings. Batteries are read elsewhere.
    pub fn read(&mut self, metric: &Metric) -> Option<Reading> {
        match metric {
            Metric::Cpu => self.load(),
            Metric::CpuTemperature => self.cpu_temperature(),
            Metric::Memory => used(&self.meminfo()?, "MemTotal:", "MemAvailable:"),
            Metric::Swap => used(&self.meminfo()?, "SwapTotal:", "SwapFree:"),
            Metric::MemoryAndSwap => {
                let info = self.meminfo()?;
                let swap = used(&info, "SwapTotal:", "SwapFree:")?;
                Some(used(&info, "MemTotal:", "MemAvailable:")?.and(&swap))
            }
            Metric::Gpu => self.gpu(Gpu::load).map(Reading::percent),
            Metric::GpuMemory => {
                let (used, total) = self.gpu(Gpu::memory)?;
                Some(Reading::memory(used, total))
            }
            Metric::GpuTemperature => self.gpu(Gpu::temperature).map(Reading::temperature),
            Metric::Network | Metric::Download | Metric::Upload => {
                self.rate(metric, rates::network(&self.root)?)
            }
            Metric::DiskActivity => self.rate(metric, rates::disks(&self.root)?),
            Metric::DiskSpace => self.space(),
            Metric::Fan => self.fan(),
            Metric::Battery | Metric::DeviceBattery(_) | Metric::PhoneBattery => None,
        }
    }

    fn rate(&mut self, metric: &Metric, counters: Counters) -> Option<Reading> {
        let direction = match metric {
            Metric::Download => Direction::In,
            Metric::Upload => Direction::Out,
            Metric::DiskActivity => Direction::Both(rates::DISK),
            _ => Direction::Both(rates::NETWORK),
        };
        let rates = self.rates.entry(metric.clone()).or_default();
        rates.next(Instant::now(), counters, direction)
    }

    /// Leaves out what only the administrator may use, as `df` does.
    fn space(&self) -> Option<Reading> {
        let disk = rustix::fs::statvfs(&self.home).ok()?;
        let used = disk.f_blocks.checked_sub(disk.f_bfree)?;
        let total = used + disk.f_bavail;
        Some(Reading::space(used * disk.f_frsize, total * disk.f_frsize))
    }

    fn fan(&mut self) -> Option<Reading> {
        let chips = self.root.join("sys/class/hwmon");
        let fastest = |fans: &Vec<PathBuf>| fans.iter().filter_map(|fan| turns(fan)).max();
        let turns = self.fans.read(|| fans(&chips), fastest)?;
        Some(self.turns.next(Instant::now(), turns))
    }

    fn meminfo(&self) -> Option<String> {
        std::fs::read_to_string(self.root.join("proc/meminfo")).ok()
    }

    fn load(&mut self) -> Option<Reading> {
        let now = cpu_times(&std::fs::read_to_string(self.root.join("proc/stat")).ok()?)?;
        let before = self.cpu.replace(now)?;
        share(before, now).map(Reading::percent)
    }

    fn cpu_temperature(&mut self) -> Option<Reading> {
        let chips = self.root.join("sys/class/hwmon");
        self.cpu_sensor
            .read(|| cpu_sensor(&chips), |sensor| millidegrees(sensor))
            .map(Reading::temperature)
    }

    fn gpu<R>(&mut self, read: impl Fn(&Gpu) -> Option<R>) -> Option<R> {
        let cards = self.root.join("sys/class/drm");
        self.gpu.read(|| Gpu::find(&cards), read)
    }
}

/// Whether it is measured from one reading to the next.
pub const fn takes_two(metric: &Metric) -> bool {
    matches!(
        metric,
        Metric::Cpu | Metric::Network | Metric::Download | Metric::Upload | Metric::DiskActivity
    )
}

fn cpu_times(stat: &str) -> Option<CpuTimes> {
    let numbers: Vec<u64> = stat
        .lines()
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        // Guests are counted among the first ones already.
        .take(8)
        .map_while(|number| number.parse().ok())
        .collect();
    let [_, _, _, idle, waiting, ..] = numbers[..] else {
        return None;
    };
    let total = numbers.iter().sum();
    Some(CpuTimes {
        busy: total - idle - waiting,
        total,
    })
}

#[expect(clippy::cast_precision_loss, reason = "shown as whole percents")]
fn share(before: CpuTimes, now: CpuTimes) -> Option<f32> {
    let total = now.total.checked_sub(before.total)?;
    let busy = now.busy.saturating_sub(before.busy);
    (total > 0).then(|| busy as f32 / total as f32)
}

fn used(meminfo: &str, total: &str, free: &str) -> Option<Reading> {
    let bytes = |name: &str| -> Option<u64> {
        let line = meminfo.lines().find_map(|line| line.strip_prefix(name))?;
        let kib: u64 = line.split_whitespace().next()?.parse().ok()?;
        Some(kib * 1024)
    };
    let total = bytes(total)?;
    Some(Reading::memory(total.saturating_sub(bytes(free)?), total))
}

fn cpu_sensor(chips: &Path) -> Option<PathBuf> {
    let chips: Vec<(String, PathBuf)> = std::fs::read_dir(chips)
        .ok()?
        .flatten()
        .filter_map(|chip| {
            let name = std::fs::read_to_string(chip.path().join("name")).ok()?;
            Some((name.trim().to_owned(), chip.path().join("temp1_input")))
        })
        .collect();
    CPU_SENSORS.iter().find_map(|wanted| {
        chips
            .iter()
            .find(|(name, sensor)| name == wanted && sensor.exists())
            .map(|(_, sensor)| sensor.clone())
    })
}

/// The files of all fans that answer.
fn fans(chips: &Path) -> Option<Vec<PathBuf>> {
    let chips = std::fs::read_dir(chips).ok()?.flatten();
    let files = chips.filter_map(|chip| std::fs::read_dir(chip.path()).ok());
    let fans: Vec<PathBuf> = files
        .flat_map(Iterator::flatten)
        .filter(|file| {
            let name = file.file_name();
            let name = name.to_string_lossy();
            name.starts_with("fan") && name.ends_with("_input")
        })
        .map(|file| file.path())
        .filter(|fan| turns(fan).is_some())
        .collect();
    (!fans.is_empty()).then_some(fans)
}

fn turns(fan: &Path) -> Option<u32> {
    std::fs::read_to_string(fan).ok()?.trim().parse().ok()
}

#[expect(clippy::cast_precision_loss, reason = "temperatures are small")]
fn millidegrees(sensor: &Path) -> Option<f32> {
    let value: i32 = std::fs::read_to_string(sensor).ok()?.trim().parse().ok()?;
    Some(value as f32 / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, files: &[(&str, &str)]) {
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    #[test]
    fn the_load_is_measured_between_two_readings() {
        let folder = tempfile::tempdir().unwrap();
        let mut meter = Meter::at(folder.path());
        write(
            folder.path(),
            &[("proc/stat", "cpu  100 0 100 700 100 0 0 0 50 0\n")],
        );
        assert_eq!(meter.read(&Metric::Cpu), None);
        write(
            folder.path(),
            &[("proc/stat", "cpu  120 0 105 760 115 0 0 0 60 0\n")],
        );
        assert_eq!(meter.read(&Metric::Cpu).unwrap().text, "25 %");
        assert_eq!(meter.read(&Metric::Cpu), None, "no time has passed");
    }

    #[test]
    fn memory_in_use_leaves_out_caches() {
        let folder = tempfile::tempdir().unwrap();
        let info = "MemTotal: 33554432 kB\nMemFree: 1 kB\nMemAvailable: 25165824 kB\n";
        write(folder.path(), &[("proc/meminfo", info)]);
        let reading = Meter::at(folder.path()).read(&Metric::Memory).unwrap();
        assert_eq!(
            reading,
            Reading {
                fill: 0.25,
                text: "8.0 GB".into(),
                ..Reading::default()
            }
        );
    }

    #[test]
    fn swap_is_shown_by_itself_or_with_the_memory() {
        let folder = tempfile::tempdir().unwrap();
        let info = "MemTotal: 33554432 kB\nMemAvailable: 25165824 kB\n\
                    SwapTotal: 8388608 kB\nSwapFree: 4194304 kB\n";
        write(folder.path(), &[("proc/meminfo", info)]);
        let mut meter = Meter::at(folder.path());
        let swap = meter.read(&Metric::Swap).unwrap();
        assert_eq!((swap.fill, &*swap.text), (0.5, "4.0 GB"));
        let both = meter.read(&Metric::MemoryAndSwap).unwrap();
        assert_eq!(&*both.text, "8.0 | 4.0 GB");
        assert_eq!((both.fill, both.second), (0.25, Some(0.5)));
        let none = info.replace("8388608", "0").replace("4194304", "0");
        write(folder.path(), &[("proc/meminfo", &none)]);
        assert_eq!(meter.read(&Metric::Swap).unwrap().text, "0.0 GB");
    }

    #[test]
    fn the_processor_is_told_from_other_sensors() {
        let folder = tempfile::tempdir().unwrap();
        write(
            folder.path(),
            &[
                ("sys/class/hwmon/hwmon0/name", "acpitz\n"),
                ("sys/class/hwmon/hwmon0/temp1_input", "27800\n"),
                ("sys/class/hwmon/hwmon1/name", "nvme\n"),
                ("sys/class/hwmon/hwmon1/temp1_input", "50000\n"),
                ("sys/class/hwmon/hwmon2/name", "k10temp\n"),
                ("sys/class/hwmon/hwmon2/temp1_input", "61250\n"),
            ],
        );
        let reading = Meter::at(folder.path()).read(&Metric::CpuTemperature);
        let reading = reading.unwrap();
        assert_eq!(reading.text, "61 °C");
        assert_eq!(reading.celsius, Some(61.25));
    }

    #[test]
    fn an_amd_card_is_read_from_its_files() {
        let folder = tempfile::tempdir().unwrap();
        let card = "sys/class/drm/card1/device";
        write(
            folder.path(),
            &[
                (&format!("{card}/gpu_busy_percent"), "37\n"),
                (&format!("{card}/mem_info_vram_used"), "2147483648\n"),
                (&format!("{card}/mem_info_vram_total"), "8589934592\n"),
                (&format!("{card}/hwmon/hwmon5/temp1_input"), "55000\n"),
            ],
        );
        let gpu = Gpu::amd(&folder.path().join("sys/class/drm")).unwrap();
        assert_eq!(gpu.load(), Some(0.37));
        assert_eq!(gpu.memory(), Some((2_147_483_648, 8_589_934_592)));
        assert_eq!(gpu.temperature(), Some(55.0));
    }

    #[test]
    fn the_network_counts_real_devices_only() {
        let folder = tempfile::tempdir().unwrap();
        let count = |name: &str, bytes: &str| {
            let device = format!("sys/class/net/{name}/statistics");
            let files = [("rx_bytes", bytes), ("tx_bytes", "0")];
            for (file, bytes) in files {
                write(folder.path(), &[(&format!("{device}/{file}"), bytes)]);
            }
        };
        let mut meter = Meter::at(folder.path());
        count("docker0", "0");
        assert_eq!(rates::network(folder.path()), None, "a bridge");
        count("eth0", "0\n");
        write(folder.path(), &[("sys/class/net/eth0/device", "")]);
        assert_eq!(meter.read(&Metric::Download), None);
        count("docker0", "5000000000");
        count("eth0", "7000000000\n");
        std::thread::sleep(Duration::from_millis(5));
        let reading = meter.read(&Metric::Download).unwrap();
        assert!(reading.text.ends_with(" MB/s"), "{}", reading.text);
        meter.keep(&HashSet::new());
        assert_eq!(meter.read(&Metric::Download), None, "measured anew");
    }

    #[test]
    fn disks_count_in_sectors() {
        let folder = tempfile::tempdir().unwrap();
        write(
            folder.path(),
            &[
                ("sys/block/sda/stat", "  10 0 200 5 20 0 3000 7 0 0 0\n"),
                ("sys/block/sda/device", ""),
                ("sys/block/dm-0/stat", "  10 0 200 5 20 0 3000 7 0 0 0\n"),
            ],
        );
        let counted = rates::disks(folder.path()).unwrap();
        assert_eq!(counted, [("sda".to_owned(), (102_400, 1_536_000))].into());
    }

    #[test]
    fn the_space_of_a_disk_is_measured() {
        let folder = tempfile::tempdir().unwrap();
        let reading = Meter::at(folder.path()).read(&Metric::DiskSpace).unwrap();
        assert!((0.0..=1.0).contains(&reading.fill));
        let text = |gib: u64| Reading::space(gib << 30, 4 << 40).text;
        assert_eq!(text(42), "42.0 GB");
        assert_eq!(text(512), "512 GB");
        assert_eq!(text(1536), "1.5 TB");
    }

    #[test]
    fn the_fastest_fan_counts() {
        let folder = tempfile::tempdir().unwrap();
        let mut meter = Meter::at(folder.path());
        write(
            folder.path(),
            &[
                ("sys/class/hwmon/hwmon0/fan1_input", "900\n"),
                ("sys/class/hwmon/hwmon1/fan2_input", "1200\n"),
                ("sys/class/hwmon/hwmon1/fan3_input", "broken\n"),
                ("sys/class/hwmon/hwmon1/fan2_max", "5000\n"),
            ],
        );
        assert_eq!(meter.read(&Metric::Fan).unwrap().text, "1200 rpm");
    }

    #[test]
    fn a_sensor_that_moved_is_found_again_after_a_while() {
        let mut sensor = Sensor::UNKNOWN;
        let mut read = |place: Option<u32>, answers: bool| {
            sensor.read(|| place, |found| answers.then_some(*found))
        };
        assert_eq!(read(None, true), None);
        assert_eq!(read(Some(1), true), None, "looked a moment ago");
        let Some(before) = Instant::now().checked_sub(LOOK_AGAIN) else {
            return;
        };
        sensor.looked = Some(before);
        let mut read = |place: Option<u32>, answers: bool| {
            sensor.read(|| place, |found| answers.then_some(*found))
        };
        assert_eq!(read(Some(1), true), Some(1));
        assert_eq!(read(Some(2), true), Some(1), "found already");
        assert_eq!(read(Some(2), false), None);
    }

    #[test]
    fn what_cannot_be_measured_is_missing() {
        let folder = tempfile::tempdir().unwrap();
        let mut meter = Meter::at(folder.path());
        for metric in [
            Metric::Cpu,
            Metric::Memory,
            Metric::CpuTemperature,
            Metric::Network,
            Metric::DiskActivity,
            Metric::Fan,
            Metric::Battery,
        ] {
            assert_eq!(meter.read(&metric), None, "{metric:?}");
        }
    }
}
