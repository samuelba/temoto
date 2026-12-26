//! Starting the service when the user logs in, through an XDG autostart entry.

use std::io;
use std::path::{Path, PathBuf};

use super::{APP_ID, launch};

pub fn is_on() -> bool {
    folder().is_some_and(|folder| is_on_in(&folder))
}

pub fn set(on: bool) -> io::Result<()> {
    let folder = folder().ok_or_else(|| io::Error::other("there is no home folder"))?;
    set_in(&folder, &launch::program()?, on)
}

fn folder() -> Option<PathBuf> {
    directories::BaseDirs::new().map(|folders| folders.config_dir().join("autostart"))
}

fn file_in(folder: &Path) -> PathBuf {
    folder.join(format!("{APP_ID}.desktop"))
}

/// Desktops switch an entry off with `Hidden=true` instead of removing it.
fn is_on_in(folder: &Path) -> bool {
    std::fs::read_to_string(file_in(folder)).is_ok_and(|text| {
        !text
            .lines()
            .any(|line| line.replace(' ', "") == "Hidden=true")
    })
}

fn set_in(folder: &Path, program: &Path, on: bool) -> io::Result<()> {
    let file = file_in(folder);
    if on {
        std::fs::create_dir_all(folder)?;
        return std::fs::write(file, entry(program));
    }
    match std::fs::remove_file(file) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        removed => removed,
    }
}

fn entry(program: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Temoto\n\
         Comment=Lets your phone control this computer\n\
         Exec={} serve\n\
         Icon={APP_ID}\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n",
        quoted(program)
    )
}

/// One argument of an `Exec` line. Inside quotes, some characters need a backslash, and the
/// file's own escapes double every backslash again.
fn quoted(path: &Path) -> String {
    let text = path.to_string_lossy().replace('%', "%%");
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "/._+-%".contains(letter);
    if text.chars().all(is_plain) {
        return text;
    }
    let escaped: String = text
        .chars()
        .map(|letter| match letter {
            '"' | '`' | '$' => format!("\\\\{letter}"),
            '\\' => "\\\\\\\\".to_owned(),
            _ => letter.to_string(),
        })
        .collect();
    format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_can_be_turned_on_and_off() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path().join("autostart");
        let program = Path::new("/home/me/.local/bin/temoto");
        assert!(!is_on_in(&folder));
        set_in(&folder, program, true).unwrap();
        assert!(is_on_in(&folder));
        let text = std::fs::read_to_string(file_in(&folder)).unwrap();
        assert!(text.contains("\nExec=/home/me/.local/bin/temoto serve\n"));
        std::fs::write(file_in(&folder), format!("{text}Hidden=true\n")).unwrap();
        assert!(!is_on_in(&folder), "the desktop turned it off");
        set_in(&folder, program, false).unwrap();
        set_in(&folder, program, false).unwrap();
        assert!(!file_in(&folder).exists());
    }

    #[test]
    fn odd_paths_are_quoted() {
        let quoted = |path: &str| quoted(Path::new(path));
        assert_eq!(quoted("/opt/my apps/temoto"), "\"/opt/my apps/temoto\"");
        assert_eq!(quoted("/a/100%/temoto"), "/a/100%%/temoto");
        assert_eq!(quoted("/a b/$x\""), r#""/a b/\\$x\\"""#);
        assert_eq!(quoted("/a b/c\\d"), r#""/a b/c\\\\d""#);
    }
}
