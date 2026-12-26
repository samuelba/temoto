//! Starting Temoto itself.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Lets the window that a click opens come to the front.
pub const ACTIVATION_TOKEN: &str = "XDG_ACTIVATION_TOKEN";

/// This program's file, also after an update replaced it.
pub fn program() -> io::Result<PathBuf> {
    if let Some(image) = std::env::var_os("APPIMAGE") {
        return Ok(image.into());
    }
    std::env::current_exe().map(|path| without_deleted(&path))
}

fn without_deleted(path: &Path) -> PathBuf {
    path.to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"))
        .map_or_else(|| path.to_owned(), PathBuf::from)
}

/// Opens Temoto's window.
pub fn open(options: &[&str], token: Option<String>) -> io::Result<()> {
    let mut command = Command::new(program()?);
    command
        .args(options)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .env_remove(ACTIVATION_TOKEN);
    if let Some(token) = token {
        command.env(ACTIVATION_TOKEN, token);
    }
    let mut child = command.spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_updated_program_is_still_found() {
        let found = |path: &str| without_deleted(Path::new(path));
        assert_eq!(found("/bin/temoto (deleted)"), Path::new("/bin/temoto"));
        assert_eq!(found("/bin/temoto"), Path::new("/bin/temoto"));
    }
}
