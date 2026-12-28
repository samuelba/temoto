//! Graphics cards: NVIDIA's through its library, AMD's through files of the kernel.

use std::path::{Path, PathBuf};

use nvml_wrapper::Nvml;
use nvml_wrapper::enum_wrappers::device::TemperatureSensor;

use super::{Reading, millidegrees};

#[derive(Debug)]
pub(super) enum Gpu {
    Nvidia(Box<Nvml>),
    Amd {
        card: PathBuf,
        sensor: Option<PathBuf>,
    },
}

impl Gpu {
    pub(super) fn find(cards: &Path) -> Option<Self> {
        Self::nvidia().or_else(|| Self::amd(cards))
    }

    fn nvidia() -> Option<Self> {
        let library = Nvml::init()
            .inspect_err(|error| tracing::debug!(%error, "no NVIDIA graphics"))
            .ok()?;
        (library.device_count().ok()? > 0).then(|| Self::Nvidia(Box::new(library)))
    }

    /// The card with the most memory, as many processors have small graphics of their own.
    pub(super) fn amd(cards: &Path) -> Option<Self> {
        std::fs::read_dir(cards)
            .ok()?
            .flatten()
            .map(|card| card.path().join("device"))
            .filter(|card| card.join("gpu_busy_percent").exists())
            .max_by_key(|card| number(&card.join("mem_info_vram_total")))
            .map(|card| {
                let sensor = std::fs::read_dir(card.join("hwmon"))
                    .ok()
                    .and_then(|mut chips| chips.next()?.ok())
                    .map(|chip| chip.path().join("temp1_input"));
                Self::Amd { card, sensor }
            })
    }

    #[expect(clippy::cast_precision_loss, reason = "a percentage")]
    pub(super) fn load(&self) -> Option<f32> {
        let percent = match self {
            Self::Nvidia(library) => {
                let device = library.device_by_index(0).ok()?;
                device.utilization_rates().ok()?.gpu.into()
            }
            Self::Amd { card, .. } => number(&card.join("gpu_busy_percent"))?,
        };
        Some(percent as f32 / 100.0)
    }

    /// Bytes in use and in total.
    pub(super) fn memory(&self) -> Option<(u64, u64)> {
        match self {
            Self::Nvidia(library) => {
                let memory = library.device_by_index(0).ok()?.memory_info().ok()?;
                Some((memory.used, memory.total))
            }
            Self::Amd { card, .. } => Some((
                number(&card.join("mem_info_vram_used"))?,
                number(&card.join("mem_info_vram_total"))?,
            )),
        }
    }

    #[expect(clippy::cast_precision_loss, reason = "temperatures are small")]
    pub(super) fn temperature(&self) -> Option<f32> {
        match self {
            Self::Nvidia(library) => {
                let device = library.device_by_index(0).ok()?;
                let celsius = device.temperature(TemperatureSensor::Gpu).ok()?;
                Some(celsius as f32)
            }
            Self::Amd { sensor, .. } => millidegrees(sensor.as_ref()?),
        }
    }

    /// How fast the fan turns, of all that it could. AMD's is among the fans of the kernel.
    #[expect(clippy::cast_precision_loss, reason = "a percentage")]
    pub(super) fn fan(&self) -> Option<Reading> {
        let Self::Nvidia(library) = self else {
            return None;
        };
        let device = library.device_by_index(0).ok()?;
        let fans = 0..device.num_fans().ok()?;
        let share = fans
            .clone()
            .filter_map(|fan| device.fan_speed(fan).ok())
            .max()?;
        let turns = fans.filter_map(|fan| device.fan_speed_rpm(fan).ok()).max();
        let reading = Reading::percent(share as f32 / 100.0);
        Some(match turns {
            Some(turns) => Reading {
                text: format!("{turns} rpm"),
                ..reading
            },
            None => reading,
        })
    }
}

fn number(file: &Path) -> Option<u64> {
    std::fs::read_to_string(file).ok()?.trim().parse().ok()
}
