//! Starting programs that outlive Temoto.

mod look;
mod said;

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use temoto_deck::{Shell, Website};
use tokio::process::Command;
use tokio::time::timeout;

use crate::activation;
use crate::apps::in_a_terminal;
pub use look::{Found, look};

/// A program that fails sooner did not start.
const STARTS_WITHIN: Duration = Duration::from_millis(800);

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("cannot start it: {0}")]
    Spawn(#[from] io::Error),
    #[error("it ended at once with {0}")]
    Failed(ExitStatus),
    /// With the last that it wrote to its standard error.
    #[error("it ended with {0}{sep}{1}", sep = if .1.is_empty() { "" } else { "\n" })]
    Ended(ExitStatus, String),
    #[error("there is no app {0:?}")]
    NoSuchApp(String),
    #[error("the app's desktop file is broken: {0}")]
    BadEntry(String),
    #[error("no terminal was found to run it in")]
    NoTerminal,
    #[error("that is not the address of a website")]
    NoWebsite,
}

/// Keeps a terminal open, so that one can read what the command said.
const HOLD: &str =
    r#""$@"; code=$?; printf '\n[Ended with %s. Press Enter to close.]' "$code"; read -r _"#;

/// Runs a command to its end, or until its terminal is open.
pub async fn run(script: &str, shell: Shell) -> Result<(), LaunchError> {
    let own = || own_shell(std::env::var("SHELL").ok());
    let words = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect();
    let program: Vec<String> = match shell {
        Shell::Plain => words(&["sh", "-c", script]),
        // Shells only read their settings when they are interactive. Such a shell stops when it
        // finds itself in the background of a terminal, so it gets a session without one.
        Shell::Own => words(&["setsid", "--wait", &own(), "-i", "-c", script]),
        Shell::Terminal => {
            let held = words(&["sh", "-c", HOLD, "sh", &own(), "-i", "-c", script]);
            return start("command", in_a_terminal(held)?, None).await;
        }
    };
    let (errors, input) = std::io::pipe()?;
    let token = activation::token().await;
    let mut command = command("command", said::keeping(program), None, token.as_deref())?;
    let mut child = command
        .stdin(errors)
        .stdout(Stdio::piped())
        .stderr(input)
        .spawn()?;
    // It holds on to the pipe, which would then never end.
    drop(command);
    let status = child.wait().await?;
    if status.success() {
        return Ok(());
    }
    Err(LaunchError::Ended(status, said::last(child.stdout).await))
}

/// Opens a website in the browser.
pub async fn browse(address: &str) -> Result<(), LaunchError> {
    start("browser", in_a_browser(address)?, None).await
}

fn in_a_browser(address: &str) -> Result<[String; 2], LaunchError> {
    let website = Website::read(address).ok_or(LaunchError::NoWebsite)?;
    Ok(["xdg-open".to_owned(), website.url])
}

fn own_shell(named: Option<String>) -> String {
    named
        .filter(|shell| find_program(shell).is_some())
        .unwrap_or_else(|| "bash".to_owned())
}

/// Starts a program and returns once it seems to run.
pub async fn start<A: AsRef<OsStr>>(
    name: &str,
    program: impl IntoIterator<Item = A>,
    folder: Option<PathBuf>,
) -> Result<(), LaunchError> {
    let token = activation::token().await;
    let mut child = command(name, program, folder, token.as_deref())?.spawn()?;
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

fn command<A: AsRef<OsStr>>(
    name: &str,
    program: impl IntoIterator<Item = A>,
    folder: Option<PathBuf>,
    token: Option<&str>,
) -> io::Result<Command> {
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
    activation::pass_on(&mut command, token);
    to_home(&mut command, folder);
    Ok(command)
}

/// Starts it in the user's home folder, unless there is a better one.
fn to_home(command: &mut Command, folder: Option<PathBuf>) {
    if let Some(folder) = folder.or_else(|| std::env::var_os("HOME").map(PathBuf::from)) {
        command.current_dir(folder);
    }
}

/// A scope of its own keeps a program running when Temoto's service is stopped, and lets the
/// system account for it by itself. Desktops read the app from the unit's name, which may only have
/// letters and digits after the last dash.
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
        "--unit=app-temoto-{name}-{}x{count}.scope",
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
        for shell in [Shell::Plain, Shell::Own] {
            assert!(run("exit 0", shell).await.is_ok(), "{shell:?}");
            let failed = run("exit 3", shell).await;
            assert!(
                matches!(&failed, Err(LaunchError::Ended(status, _)) if status.code() == Some(3)),
                "{shell:?}: {failed:?}"
            );
        }
    }

    #[tokio::test]
    async fn a_command_that_fails_tells_why() {
        let failed = run("echo fine; echo 'no such lamp' >&2; exit 3", Shell::Plain).await;
        let told = failed.unwrap_err().to_string();
        assert!(told.ends_with("3\nno such lamp"), "{told}");
        let much = "yes error | head -c 300000 >&2; echo 'the end' >&2; exit 1";
        let told = run(much, Shell::Plain).await.unwrap_err().to_string();
        assert!(
            told.len() < 2200 && told.ends_with("the end"),
            "{}",
            told.len()
        );
    }

    #[tokio::test]
    async fn what_a_command_leaves_running_neither_holds_it_up_nor_dies() {
        let folder = tempfile::tempdir().unwrap();
        let proof = folder.path().join("proof");
        let script = format!(
            "(sleep 1; echo late >&2; echo late >&2; touch {}) & exit 1",
            proof.display()
        );
        let began = std::time::Instant::now();
        assert!(run(&script, Shell::Plain).await.is_err());
        assert!(began.elapsed() < Duration::from_millis(900));
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(proof.exists());
    }

    #[tokio::test]
    async fn the_shell_gets_a_command_as_it_was_written() {
        for script in [
            r#"x=1; test "${x}" = 1"#,
            r#"test "$$" -gt 1"#,
            r#"test '${HOME}' != "$HOME""#,
            r#"test "100%" = 100%"#,
        ] {
            assert!(run(script, Shell::Plain).await.is_ok(), "{script}");
        }
    }

    #[tokio::test]
    async fn only_the_users_own_shell_reads_its_settings() {
        let is_interactive = r#"case "$-" in *i*) exit 0;; *) exit 1;; esac"#;
        assert!(run(is_interactive, Shell::Own).await.is_ok());
        assert!(run(is_interactive, Shell::Plain).await.is_err());
    }

    #[test]
    fn an_unknown_shell_is_not_used() {
        assert_eq!(own_shell(Some("sh".into())), "sh");
        assert_eq!(own_shell(Some("/nonexistent/shell".into())), "bash");
        assert_eq!(own_shell(None), "bash");
    }

    #[test]
    fn a_terminal_stays_open_until_it_was_read() {
        let mut held = std::process::Command::new("sh")
            .args(["-c", HOLD, "sh", "sh", "-c", "echo '$x'; exit 3"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(held.try_wait().unwrap(), None);
        drop(held.stdin.take());
        let said = held.wait_with_output().unwrap().stdout;
        let said = String::from_utf8(said).unwrap();
        assert!(said.starts_with("$x\n"), "{said}");
        assert!(said.contains("Ended with 3"), "{said}");
    }

    #[test]
    fn only_websites_reach_the_browser() {
        for address in ["", "file:///etc/passwd", "--help"] {
            let program = in_a_browser(address);
            assert!(matches!(program, Err(LaunchError::NoWebsite)), "{address}");
        }
        let program = in_a_browser("example.com").unwrap();
        assert_eq!(program, ["xdg-open", "https://example.com"]);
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
        let end = unit.strip_prefix("--unit=app-temoto-a_b_c__-").unwrap();
        let end = end.strip_suffix(".scope").unwrap();
        assert!(end.chars().all(char::is_alphanumeric), "{unit}");
    }
}
