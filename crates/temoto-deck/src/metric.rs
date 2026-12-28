//! What a component can measure, and of what.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Metric {
    Cpu,
    CpuTemperature,
    Memory,
    Swap,
    MemoryAndSwap,
    Gpu,
    GpuMemory,
    GpuTemperature,
    /// What is received and what is sent, side by side.
    Network,
    Download,
    Upload,
    /// How full a disk is, usually the one with the home folder.
    DiskSpace,
    /// What is read and what is written, side by side.
    DiskActivity,
    /// Usually the fastest one.
    Fan,
    /// The computer's own battery.
    Battery,
    /// The battery of a device connected to the computer, by its serial number, or by
    /// its `UPower` path when it has none.
    DeviceBattery(String),
    /// The battery of the phone that shows the deck.
    PhoneBattery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MetricView {
    Value,
    #[default]
    Bar,
    Graph,
}

/// What belongs to some metrics only.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct MetricOptions {
    /// The disk by where it is mounted for its space, or by its model for its activity, or the fan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    pub unit: SpeedUnit,
    pub space: SpaceShown,
}

/// Of the network. Disks are always told in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SpeedUnit {
    #[default]
    Bytes,
    Bits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SpaceShown {
    #[default]
    Used,
    Free,
    Both,
}

impl Metric {
    pub const fn is_network(&self) -> bool {
        matches!(self, Self::Network | Self::Download | Self::Upload)
    }

    /// Whether there may be several to choose from.
    pub const fn has_devices(&self) -> bool {
        matches!(self, Self::DiskSpace | Self::DiskActivity | Self::Fan)
    }
}

impl MetricOptions {
    pub fn is_usual(&self) -> bool {
        *self == Self::default()
    }

    /// What still applies once `metric` is measured instead.
    #[must_use]
    pub fn kept_for(&self, metric: &Metric) -> Self {
        Self {
            unit: if metric.is_network() {
                self.unit
            } else {
                SpeedUnit::default()
            },
            ..Self::default()
        }
    }
}

/// One thing to measure. Components that show the same share it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Measure {
    pub metric: Metric,
    pub options: MetricOptions,
}

impl From<Metric> for Measure {
    fn from(metric: Metric) -> Self {
        Self {
            metric,
            options: MetricOptions::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::Kind;

    use super::*;

    #[test]
    fn decks_from_before_the_options_load_and_stay_as_they_are() {
        let before = "System(metric:DiskSpace,view:Bar)";
        let kind: Kind = ron::from_str(before).unwrap();
        assert_eq!(kind, Kind::gauge(Metric::DiskSpace, MetricView::Bar));
        assert_eq!(ron::to_string(&kind).unwrap(), before);
    }

    #[test]
    fn options_are_kept_in_the_deck() {
        let options = MetricOptions {
            device: Some("/data".into()),
            space: SpaceShown::Both,
            ..MetricOptions::default()
        };
        let kind = Kind::System {
            metric: Metric::DiskSpace,
            view: MetricView::Bar,
            options,
        };
        let text = ron::to_string(&kind).unwrap();
        assert_eq!(ron::from_str::<Kind>(&text).unwrap(), kind);
    }

    #[test]
    fn only_the_unit_goes_along_to_another_metric() {
        let options = MetricOptions {
            device: Some("fan".into()),
            unit: SpeedUnit::Bits,
            space: SpaceShown::Free,
        };
        let kept = options.kept_for(&Metric::Upload);
        assert_eq!((kept.unit, kept.device), (SpeedUnit::Bits, None));
        assert!(options.kept_for(&Metric::Fan).is_usual());
    }
}
