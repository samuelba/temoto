//! Earlier versions of the deck, so that nothing that happens to it is final.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use temoto_deck::Deck;

use super::store;

const KEPT: usize = 7;
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);
const ENDING: &str = ".ron";
const EARLIER: &str = "deck-";
const UNREADABLE: &str = "unreadable-";

/// The deck as it was before something changed it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    path: PathBuf,
    pub made: SystemTime,
}

#[derive(Debug, Clone)]
pub struct Backups(PathBuf);

impl Backups {
    pub fn at(folder: PathBuf) -> Self {
        Self(folder)
    }

    /// The latest first.
    pub fn all(&self) -> Vec<Backup> {
        self.named(EARLIER)
    }

    pub fn read(backup: &Backup) -> io::Result<Deck> {
        let bytes = store::bytes(&backup.path)?.ok_or(io::ErrorKind::NotFound)?;
        parse(&bytes).map_err(io::Error::other)
    }

    /// Keeps the deck in `file` before it is saved over: once a day if it makes sense, and always
    /// if it does not.
    pub fn keep(&self, file: &Path, now: SystemTime) -> io::Result<()> {
        let Some(bytes) = store::bytes(file)? else {
            return Ok(());
        };
        if parse(&bytes).is_err() {
            return self.keep_unreadable(&bytes, now).map(drop);
        }
        let earlier = self.all();
        let is_due = earlier.first().is_none_or(|last| {
            now.duration_since(last.made)
                .map_or(true, |age| age >= EVERY)
        });
        if !is_due {
            return Ok(());
        }
        store::write(&self.name(EARLIER, now), bytes)?;
        for surplus in earlier.iter().skip(KEPT - 1) {
            std::fs::remove_file(&surplus.path)?;
        }
        Ok(())
    }

    /// Keeps what makes no sense, once however often it is read, and says where.
    pub fn keep_unreadable(&self, bytes: &[u8], now: SystemTime) -> io::Result<PathBuf> {
        let kept = self.named(UNREADABLE).into_iter().find(|backup| {
            let kept = store::bytes(&backup.path);
            kept.is_ok_and(|kept| kept.as_deref() == Some(bytes))
        });
        if let Some(kept) = kept {
            return Ok(kept.path);
        }
        let path = self.name(UNREADABLE, now);
        store::write(&path, bytes)?;
        Ok(path)
    }

    fn named(&self, start: &str) -> Vec<Backup> {
        let files = std::fs::read_dir(&self.0).into_iter().flatten().flatten();
        let mut all: Vec<_> = files
            .filter_map(|file| {
                let name = file.file_name();
                let seconds = name.to_str()?.strip_prefix(start)?.strip_suffix(ENDING)?;
                let made = Duration::from_secs(seconds.parse().ok()?);
                Some(Backup {
                    path: file.path(),
                    made: SystemTime::UNIX_EPOCH.checked_add(made)?,
                })
            })
            .collect();
        all.sort_by_key(|backup| std::cmp::Reverse(backup.made));
        all
    }

    fn name(&self, start: &str, now: SystemTime) -> PathBuf {
        let seconds = now
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let named = |seconds| self.0.join(format!("{start}{seconds}{ENDING}"));
        let mut free = seconds;
        while named(free).exists() {
            free += 1;
        }
        named(free)
    }
}

pub fn parse(bytes: &[u8]) -> Result<Deck, String> {
    store::parse(bytes, |deck: &Deck| {
        deck.validate().map_err(|error| error.to_string())
    })
}

#[cfg(test)]
mod tests {
    use temoto_deck::{Grid, Orientation};

    use super::*;

    const DAY: u64 = 24 * 60 * 60;

    fn deck(name: &str) -> Deck {
        let grid = Grid::new(4, 6).unwrap();
        Deck::new(name, grid, Orientation::Portrait).unwrap().0
    }

    fn day(day: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(100 * DAY + day * DAY)
    }

    #[test]
    fn the_deck_is_kept_once_a_day_for_a_week() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("deck.ron");
        let backups = Backups::at(folder.path().join("backups"));
        backups.keep(&file, day(0)).unwrap();
        assert_eq!(backups.all(), [], "there was none before");
        for number in 0..10 {
            store::save(&file, &deck(&format!("Day {number}"))).unwrap();
            backups.keep(&file, day(number)).unwrap();
            store::save(&file, &deck("later that day")).unwrap();
            let later = day(number) + Duration::from_secs(60);
            backups.keep(&file, later).unwrap();
        }
        let all = backups.all();
        assert_eq!(all.len(), KEPT);
        assert_eq!((all[0].made, all[6].made), (day(9), day(3)));
        let latest = Backups::read(&all[0]).unwrap();
        assert_eq!(latest.profiles[0].name, "Day 9");
    }

    #[test]
    fn what_makes_no_sense_is_kept_once_and_is_no_earlier_version() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("deck.ron");
        let backups = Backups::at(folder.path().join("backups"));
        store::save(&file, &deck("Phone")).unwrap();
        backups.keep(&file, day(0)).unwrap();
        std::fs::write(&file, "(oops").unwrap();
        backups.keep(&file, day(0)).unwrap();
        let kept = backups.keep_unreadable(b"(oops", day(1)).unwrap();
        assert_eq!(std::fs::read(&kept).unwrap(), b"(oops");
        let other = backups.keep_unreadable(b"(again", day(0)).unwrap();
        assert_ne!(kept, other, "both at the same time");
        assert_eq!(std::fs::read(&kept).unwrap(), b"(oops");
        assert_eq!(backups.all().len(), 1);
    }
}
