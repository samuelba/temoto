//! The fans that the kernel knows. NVIDIA's graphics cards tell theirs through their library.

use std::path::{Path, PathBuf};

use super::Choice;

/// The fan of NVIDIA's graphics card.
pub const GRAPHICS: &str = "gpu";

/// Chips on graphics cards.
const CARDS: [&str; 3] = ["amdgpu", "nouveau", "xe"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fan {
    pub known: Choice,
    file: PathBuf,
}

/// All that answer, as some chips list fans that are not there.
pub fn find(chips: &Path) -> Option<Vec<Fan>> {
    let mut chips: Vec<PathBuf> = std::fs::read_dir(chips)
        .ok()?
        .flatten()
        .map(|chip| chip.path())
        .collect();
    chips.sort();
    let mut fans: Vec<Fan> = Vec::new();
    for chip in chips {
        let name = std::fs::read_to_string(chip.join("name")).unwrap_or_default();
        for fan in on_chip(&chip, name.trim()) {
            let is_new = !fans.iter().any(|other| other.known.id == fan.known.id);
            // Two of the same chip.
            let place = chip.file_name().unwrap_or_default().to_string_lossy();
            fans.push(if is_new { fan } else { fan.at(&place) });
        }
    }
    (!fans.is_empty()).then_some(fans)
}

fn on_chip(chip: &Path, name: &str) -> Vec<Fan> {
    let files = std::fs::read_dir(chip).into_iter().flatten().flatten();
    let mut numbers: Vec<u32> = files
        .filter_map(|file| {
            let file = file.file_name().into_string().ok()?;
            file.strip_prefix("fan")?
                .strip_suffix("_input")?
                .parse()
                .ok()
        })
        .collect();
    numbers.sort_unstable();
    let fan = |number: u32| {
        let file = chip.join(format!("fan{number}_input"));
        turns(&file)?;
        let label = std::fs::read_to_string(chip.join(format!("fan{number}_label")));
        let label = label.ok().map(|label| label.trim().to_owned());
        let label = label.filter(|label| !label.is_empty());
        let known = if CARDS.contains(&name) {
            Choice {
                id: format!("{GRAPHICS}/{name}/fan{number}"),
                name: "Graphics card".to_owned(),
            }
        } else {
            let label = label.unwrap_or_else(|| format!("Fan {number}"));
            Choice {
                id: format!("{name}/fan{number}"),
                name: format!("{label} ({name})"),
            }
        };
        Some(Fan { known, file })
    };
    numbers.into_iter().filter_map(fan).collect()
}

impl Fan {
    fn at(self, place: &str) -> Self {
        Self {
            known: Choice {
                id: format!("{}@{place}", self.known.id),
                name: format!("{}, {place}", self.known.name),
            },
            ..self
        }
    }
}

/// The turns per minute of one fan, or of the fastest.
pub fn read(fans: &[Fan], wanted: Option<&str>) -> Option<u32> {
    fans.iter()
        .filter(|fan| wanted.is_none_or(|wanted| fan.known.id == wanted))
        .filter_map(|fan| turns(&fan.file))
        .max()
}

fn turns(fan: &Path) -> Option<u32> {
    std::fs::read_to_string(fan).ok()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::super::tests::write;
    use super::*;

    #[test]
    fn fans_are_named_and_only_those_that_answer() {
        let folder = tempfile::tempdir().unwrap();
        write(
            folder.path(),
            &[
                ("hwmon0/name", "acpi_fan\n"),
                ("hwmon0/fan1_input", ""),
                ("hwmon1/name", "dell_smm\n"),
                ("hwmon1/fan1_input", "900\n"),
                ("hwmon1/fan1_label", "CPU Fan\n"),
                ("hwmon1/fan2_input", "1200\n"),
                ("hwmon1/fan2_max", "5000\n"),
                ("hwmon2/name", "amdgpu\n"),
                ("hwmon2/fan1_input", "0\n"),
                ("hwmon3/name", "amdgpu\n"),
                ("hwmon3/fan1_input", "700\n"),
            ],
        );
        let fans = find(folder.path()).unwrap();
        let known: Vec<_> = fans
            .iter()
            .map(|fan| (&*fan.known.id, &*fan.known.name))
            .collect();
        assert_eq!(
            known,
            [
                ("dell_smm/fan1", "CPU Fan (dell_smm)"),
                ("dell_smm/fan2", "Fan 2 (dell_smm)"),
                ("gpu/amdgpu/fan1", "Graphics card"),
                ("gpu/amdgpu/fan1@hwmon3", "Graphics card, hwmon3"),
            ]
        );
        assert_eq!(read(&fans, None), Some(1200), "the fastest");
        assert_eq!(read(&fans, Some("dell_smm/fan1")), Some(900));
        assert_eq!(read(&fans, Some("gone")), None);
    }

    #[test]
    fn a_computer_may_tell_of_no_fan() {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), &[("hwmon0/fan1_input", "")]);
        assert_eq!(find(folder.path()), None);
    }
}
