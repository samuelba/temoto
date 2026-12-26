//! Starting programs that outlive Temoto.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tokio::process::{Child, Command};
use tokio::time::timeout;

/// A program that fails sooner did not start.
const STARTS_WITHIN: Duration = Duration::from_millis(800);

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("cannot start it: {0}")]
    Spawn(#[from] io::Error),
    #[error("it ended at once with {0}")]
    Failed(ExitStatus),
    #[error("there is no app {0:?}")]
    NoSuchApp(String),
    #[error("the app's desktop file is broken: {0}")]
    BadEntry(String),
    #[error("no terminal was found to run it in")]
    NoTerminal,
}

/// Runs a shell command to its end.
pub async fn run(script: &str) -> Result<(), LaunchError> {
    let status = spawn("command", ["sh", "-c", script], None)?.wait().await?;
    if status.success() {
        Ok(())
    } else {
        Err(LaunchError::Failed(status))
    }
}

/// Starts a program and returns once it seems to run.
pub(crate) async fn start<A: AsRef<OsStr>>(
    name: &str,
    program: impl IntoIterator<Item = A>,
    folder: Option<PathBuf>,
) -> Result<(), LaunchError> {
    let mut child = spawn(name, program, folder)?;
    let Ok(ended) = timeout(STARTS_WITHIN, child.wait()).await else {
        tokio::spawn(async move { child.wait().await });
        return Ok(());
    };
    // Many apps hand over to an instance that runs already, and end.
    match ended? {
        status if status.success() => Ok(()),
        status => Err(LaunchError::Failed(status)),
    }
}

fn spawn<A: AsRef<OsStr>>(
    name: &str,
    program: impl IntoIterator<Item = A>,
    folder: Option<PathBuf>,
) -> io::Result<Child> {
    let program = program.into_iter().map(|part| part.as_ref().to_owned());
    let whole: Vec<OsString> = match *SCOPES {
        Scopes::Missing => program.collect(),
        found => scope(name, found).into_iter().chain(program).collect(),
    };
    let (first, rest) = whole
        .split_first()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let mut command = Command::new(first);
    command
        .args(rest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    if let Some(folder) = folder.or_else(|| std::env::var_os("HOME").map(PathBuf::from)) {
        command.current_dir(folder);
    }
    command.spawn()
}

/// A scope of its own keeps a program running when Temoto's service is stopped, and lets the
/// system account for it by itself.
fn scope(name: &str, scopes: Scopes) -> Vec<OsString> {
    static STARTED: AtomicU32 = AtomicU32::new(0);
    let count = STARTED.fetch_add(1, Ordering::Relaxed);
    let name: String = name
        .chars()
        .map(|letter| match letter {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '_' => letter,
            _ => '_',
        })
        .take(100)
        .collect();
    let unit = format!(
        "--unit=app-temoto-{name}-{}-{count}.scope",
        std::process::id()
    );
    let options = [
        "systemd-run",
        "--user",
        "--scope",
        "--quiet",
        "--collect",
        "--slice=app.slice",
    ];
    options
        .into_iter()
        .chain((scopes == Scopes::Expanding).then_some(KEEP_VARIABLES))
        .map(OsString::from)
        .chain([unit.into(), "--".into()])
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scopes {
    Missing,
    Plain,
    /// Replaces variables in the program's arguments, unless told not to.
    Expanding,
}

/// Without it, `rm -r "${folder}/cache"` would reach the shell as `rm -r "/cache"`.
const KEEP_VARIABLES: &str = "--expand-environment=no";

static SCOPES: LazyLock<Scopes> = LazyLock::new(|| {
    let manager = std::env::var_os("XDG_RUNTIME_DIR")
        .is_some_and(|folder| PathBuf::from(folder).join("systemd/private").exists());
    if !manager || find_program("systemd-run").is_none() {
        return Scopes::Missing;
    }
    // Versions before 254 neither know the option nor replace anything.
    let knows_option = std::process::Command::new("systemd-run")
        .args([KEEP_VARIABLES, "--version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if knows_option {
        Scopes::Expanding
    } else {
        Scopes::Plain
    }
});

/// Looks a program up as a shell would.
pub(crate) fn find_program(name: &str) -> Option<PathBuf> {
    if name.contains('/') {
        return Some(PathBuf::from(name)).filter(|path| path.is_file());
    }
    let folders = std::env::var_os("PATH")?;
    std::env::split_paths(&folders)
        .map(|folder| folder.join(name))
        .find(|path| path.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_command_tells_how_it_went() {
        assert!(run("exit 0").await.is_ok());
        let failed = run("exit 3").await;
        assert!(
            matches!(failed, Err(LaunchError::Failed(status)) if status.code() == Some(3)),
            "{failed:?}"
        );
    }

    #[tokio::test]
    async fn the_shell_gets_a_command_as_it_was_written() {
        for script in [
            r#"x=1; test "${x}" = 1"#,
            r#"test "$$" -gt 1"#,
            r#"test '${HOME}' != "$HOME""#,
            r#"test "100%" = 100%"#,
        ] {
            assert!(run(script).await.is_ok(), "{script}");
        }
    }

    #[tokio::test]
    async fn a_program_that_goes_on_has_started() {
        assert!(start("test", ["sleep", "2"], None).await.is_ok());
        assert!(start("test", ["false"], None).await.is_err());
        assert!(
            start("test", ["temoto-does-not-exist"], None)
                .await
                .is_err()
        );
    }

    #[test]
    fn odd_names_make_valid_units() {
        let options = scope("a/b c-é", Scopes::Plain);
        let unit = options[6].to_str().unwrap();
        assert!(unit.starts_with("--unit=app-temoto-a_b_c__-"), "{unit}");
    }
}
