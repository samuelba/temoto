//! The disks of this computer: where they are mounted, and which drives there are.

use std::path::Path;

use temoto_deck::SpaceShown;

use super::rates::Counters;
use super::{Choice, Pair, Reading};

/// How many of the places of one disk are named.
const NAMED: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Mount {
    /// The same for all parts of a disk that share their space.
    source: String,
    point: String,
}

/// Leaves out images such as those of snaps, and disks of other computers, which may keep whoever
/// asks waiting for ever.
fn mounts(root: &Path) -> Vec<Mount> {
    let info = std::fs::read_to_string(root.join("proc/self/mountinfo")).unwrap_or_default();
    info.lines().filter_map(mount).collect()
}

fn mount(line: &str) -> Option<Mount> {
    let (place, disk) = line.split_once(" - ")?;
    let mut disk = disk.split(' ');
    let (kind, source) = (disk.next()?, disk.next()?);
    let is_disk = source.starts_with("/dev/") && !source.starts_with("/dev/loop");
    if !(is_disk || kind == "zfs") || matches!(kind, "squashfs" | "iso9660") {
        return None;
    }
    Some(Mount {
        source: source.to_owned(),
        point: unescaped(place.split(' ').nth(4)?),
    })
}

/// The kernel writes spaces and the like as `\\040`.
fn unescaped(text: &str) -> String {
    let mut parts = text.split('\\');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |text, part| {
        let code = part
            .get(..3)
            .and_then(|code| u8::from_str_radix(code, 8).ok());
        match code {
            Some(code) => text + &char::from(code).to_string() + &part[3..],
            None => text + "\\" + part,
        }
    })
}

/// Every mounted disk once, however often it is mounted.
pub fn mounted(root: &Path) -> Vec<Choice> {
    let mut mounts = mounts(root);
    mounts.sort_by_key(|mount| (mount.point.len(), mount.point.clone()));
    let mut disks: Vec<(String, Vec<String>)> = Vec::new();
    for mount in mounts {
        match disks.iter_mut().find(|(source, _)| *source == mount.source) {
            Some((_, points)) => points.push(mount.point),
            None => disks.push((mount.source, vec![mount.point])),
        }
    }
    let named = disks.into_iter().filter_map(|(_, points)| {
        let (_, total) = room(Path::new(points.first()?))?;
        let names = points[..points.len().min(NAMED)].join(", ");
        Some(Choice {
            id: points.into_iter().next()?,
            name: format!("{names} ({})", super::size(total)),
        })
    });
    named.collect()
}

/// How full the disk is that is mounted there. Nothing once it is not, as the folder then belongs
/// to another disk.
pub fn space(root: &Path, point: &str, shown: SpaceShown) -> Option<Reading> {
    let is_mounted = mounts(root).iter().any(|mount| mount.point == point);
    is_mounted.then(|| space_of(Path::new(point), shown))?
}

/// How full the disk is that a folder is on.
pub fn space_of(folder: &Path, shown: SpaceShown) -> Option<Reading> {
    let (used, total) = room(folder)?;
    Some(told(used, total, shown))
}

/// The bytes in use and in total, without what only the administrator may use, as `df` does.
fn room(folder: &Path) -> Option<(u64, u64)> {
    let disk = rustix::fs::statvfs(folder).ok()?;
    let used = disk.f_blocks.checked_sub(disk.f_bfree)?;
    Some((used * disk.f_frsize, (used + disk.f_bavail) * disk.f_frsize))
}

fn told(used: u64, total: u64, shown: SpaceShown) -> Reading {
    let free = total.saturating_sub(used);
    match shown {
        SpaceShown::Used => Reading::space(used, total),
        SpaceShown::Free => Reading::space(free, total),
        SpaceShown::Both => {
            let pair = Pair {
                first: format!("{} used", super::size(used)),
                second: format!("{} free", super::size(free)),
                unit: String::new(),
            };
            Reading::pair(Reading::space(used, total).fill, None, pair)
        }
    }
}

/// The drives by their model, as their other names can change from start to start.
pub fn drives(root: &Path) -> Vec<Choice> {
    let mut drives: Vec<Choice> = named(root)
        .into_iter()
        .filter(|(name, _)| {
            let size = std::fs::read_to_string(root.join("sys/block").join(name).join("size"));
            // An empty card reader.
            size.is_ok_and(|size| size.trim() != "0")
        })
        .map(|(name, id)| Choice {
            name: if id == name {
                name
            } else {
                format!("{id} ({name})")
            },
            id,
        })
        .collect();
    drives.sort_by(|one, other| one.name.cmp(&other.name));
    drives
}

/// Only what one drive has counted, or nothing if it is gone.
pub fn of_drive(root: &Path, counters: &Counters, drive: &str) -> Option<Counters> {
    let name = named(root).into_iter().find(|(_, id)| id == drive)?.0;
    let counted = counters.get(&name).copied()?;
    Some([(name, counted)].into())
}

/// What the kernel calls the drives, and their model unless several have the same.
fn named(root: &Path) -> Vec<(String, String)> {
    let Ok(folder) = std::fs::read_dir(root.join("sys/block")) else {
        return Vec::new();
    };
    let drives: Vec<(String, Option<String>)> = folder
        .flatten()
        .filter(|entry| entry.path().join("device").exists())
        .map(|entry| {
            let model = std::fs::read_to_string(entry.path().join("device/model"));
            let model = model.ok().map(|model| model.trim().to_owned());
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, model.filter(|model| !model.is_empty()))
        })
        .collect();
    let is_only = |model: &String| {
        let same = drives
            .iter()
            .filter(|(_, other)| other.as_ref() == Some(model));
        same.count() == 1
    };
    drives
        .iter()
        .map(|(name, model)| {
            let id = model.clone().filter(is_only);
            (name.clone(), id.unwrap_or_else(|| name.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::tests::write;
    use super::*;

    const MOUNTS: &str = "\
68 2 0:36 /root / rw shared:1 - btrfs /dev/mapper/luks-1 rw,subvol=/root
70 68 0:36 /home /home rw shared:2 - btrfs /dev/mapper/luks-1 rw,subvol=/home
71 68 0:30 / /proc rw - proc proc rw
72 68 259:2 / /boot rw - ext4 /dev/nvme0n1p2 rw
73 68 7:0 / /var/lib/snapd/snap/core24/1 ro - squashfs /dev/loop0 ro
74 68 0:50 / /mnt/nas rw - nfs4 server:/data rw
75 68 8:1 / /run/media/My\\040Disk rw - ext4 /dev/sda1 rw
";

    #[test]
    fn disks_are_told_from_what_else_is_mounted() {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), &[("proc/self/mountinfo", MOUNTS)]);
        let points: Vec<String> = mounts(folder.path())
            .into_iter()
            .map(|mount| mount.point)
            .collect();
        assert_eq!(points, ["/", "/home", "/boot", "/run/media/My Disk"]);
        let first = mounted(folder.path()).swap_remove(0);
        assert_eq!(first.id, "/");
        assert!(first.name.starts_with("/, /home ("), "{}", first.name);
        assert!(!mounted(folder.path()).iter().any(|disk| disk.id == "/home"));
    }

    #[test]
    fn a_disk_that_was_taken_out_has_no_space() {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), &[("proc/self/mountinfo", MOUNTS)]);
        let read = |point| space(folder.path(), point, SpaceShown::Used);
        assert!(read("/").is_some());
        assert_eq!(read("/proc"), None, "no disk");
        assert_eq!(read("/tmp"), None, "a folder of another disk");
    }

    #[test]
    fn space_is_told_as_used_or_free_or_both() {
        let gib = |count: u64| count << 30;
        let read = |shown| told(gib(1536), gib(2048), shown);
        let used = read(SpaceShown::Used);
        assert_eq!((used.fill, &*used.text), (0.75, "1.5 TB"));
        let free = read(SpaceShown::Free);
        assert_eq!((free.fill, &*free.text), (0.25, "512 GB"));
        let both = read(SpaceShown::Both);
        assert_eq!((both.fill, both.second), (0.75, None));
        assert_eq!(both.text, "1.5 TB used | 512 GB free");
    }

    #[test]
    fn drives_go_by_their_model_unless_two_have_the_same() {
        let folder = tempfile::tempdir().unwrap();
        for (name, model) in [("nvme0n1", "Fast 1 "), ("sda", "Old"), ("sdb", "Old")] {
            write(
                folder.path(),
                &[
                    (&format!("sys/block/{name}/device/model"), model),
                    (&format!("sys/block/{name}/size"), "100\n"),
                    (
                        &format!("sys/block/{name}/stat"),
                        "1 0 2 5 20 0 4 7 0 0 0\n",
                    ),
                ],
            );
        }
        write(folder.path(), &[("sys/block/sdc/device/model", "Reader")]);
        write(folder.path(), &[("sys/block/sdc/size", "0\n")]);
        let drives = drives(folder.path());
        let ids: Vec<_> = drives.iter().map(|drive| &*drive.id).collect();
        assert_eq!(ids, ["Fast 1", "sda", "sdb"]);
        assert_eq!(drives[0].name, "Fast 1 (nvme0n1)");
        let counted = || super::super::rates::disks(folder.path()).unwrap();
        let one = of_drive(folder.path(), &counted(), "Fast 1").unwrap();
        assert_eq!(one, [("nvme0n1".to_owned(), (1024, 2048))].into());
        assert_eq!(of_drive(folder.path(), &counted(), "Gone"), None);
    }
}
