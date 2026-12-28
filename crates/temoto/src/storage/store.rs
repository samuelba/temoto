//! Small files Temoto keeps between runs, always written whole and readable only by the user.

use std::io::{self, Write as _};
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use serde::Serialize;
use serde::de::DeserializeOwned;

const PRIVATE: u32 = 0o600;

/// What the RON file at `path` holds, or `None` when there is none or it makes no sense. What it
/// held is then kept in `<file>.bak`, so the next save does not lose it. A file that cannot be
/// read at all is an error, as saving over it could destroy it.
pub fn read<T: DeserializeOwned>(
    path: &Path,
    check: impl FnOnce(&T) -> Result<(), String>,
) -> io::Result<Option<T>> {
    let Some(bytes) = bytes(path)? else {
        return Ok(None);
    };
    match parse(&bytes, check) {
        Ok(value) => Ok(Some(value)),
        Err(error) => {
            keep_aside(path, &bytes, &error)?;
            Ok(None)
        }
    }
}

pub fn parse<T: DeserializeOwned>(
    bytes: &[u8],
    check: impl FnOnce(&T) -> Result<(), String>,
) -> Result<T, String> {
    std::str::from_utf8(bytes)
        .map_err(|error| error.to_string())
        .and_then(|text| ron::from_str(text).map_err(|error| error.to_string()))
        .and_then(|value| check(&value).map(|()| value))
}

pub fn bytes(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(in_file(path, &error)),
    }
}

pub fn keep_aside(path: &Path, bytes: &[u8], error: &str) -> io::Result<()> {
    let mut backup = path.as_os_str().to_owned();
    backup.push(".bak");
    let backup = PathBuf::from(backup);
    tracing::warn!(?path, ?backup, ?error, "starting afresh and keeping a copy");
    write(&backup, bytes)
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    let text = ron::ser::to_string_pretty(value, ron::ser::PrettyConfig::default())
        .map_err(io::Error::other)?;
    write(path, text)
}

/// Writes a new file beside the old one and then replaces it, so a crash never leaves half a file.
pub fn write(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| in_file(folder, &error))?;
    }
    replace(path, content.as_ref()).map_err(|error| in_file(path, &error))
}

fn replace(path: &Path, content: &[u8]) -> io::Result<()> {
    static WRITES: AtomicU32 = AtomicU32::new(0);
    let name = path
        .file_name()
        .ok_or(io::ErrorKind::InvalidInput)?
        .to_string_lossy();
    let write = WRITES.fetch_add(1, Ordering::Relaxed);
    let partial = path.with_file_name(format!(".{name}.{}-{write}", std::process::id()));
    // Left over from a crashed Temoto with the same process ID.
    let _ = std::fs::remove_file(&partial);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE)
        .open(&partial)
        .and_then(|mut file| {
            file.write_all(content)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&partial, path));
    written.inspect_err(|_| {
        let _ = std::fs::remove_file(&partial);
    })
}

fn in_file(path: &Path, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;

    fn read_numbers(path: &Path) -> io::Result<Option<Vec<u32>>> {
        read(path, |numbers: &Vec<u32>| {
            if numbers.is_empty() {
                Err("empty".into())
            } else {
                Ok(())
            }
        })
    }

    #[test]
    fn values_come_back_and_only_the_user_can_read_them() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("nested/numbers.ron");
        assert_eq!(read_numbers(&path).unwrap(), None);
        save(&path, &vec![1]).unwrap();
        save(&path, &vec![1, 2]).unwrap();
        assert_eq!(read_numbers(&path).unwrap(), Some(vec![1, 2]));
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, PRIVATE);
        let files = std::fs::read_dir(path.parent().unwrap()).unwrap();
        assert_eq!(files.count(), 1);
    }

    #[test]
    fn nonsense_is_kept_aside() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("numbers.ron");
        for nonsense in [b"[1, oops".as_slice(), b"[]", b"\xff\xfe"] {
            std::fs::write(&path, nonsense).unwrap();
            assert_eq!(read_numbers(&path).unwrap(), None);
            let kept = std::fs::read(folder.path().join("numbers.ron.bak")).unwrap();
            assert_eq!(kept, nonsense);
        }
    }

    #[test]
    fn what_cannot_be_read_is_an_error() {
        let folder = tempfile::tempdir().unwrap();
        assert!(read_numbers(folder.path()).is_err());
    }
}
