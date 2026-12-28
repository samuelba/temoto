//! Commands that only look at something, and what they found.

use std::io;
use std::process::Stdio;
use std::time::Duration;

use temoto_deck::Shell;
use tokio::io::{AsyncReadExt as _, copy, sink};
use tokio::process::Command;
use tokio::time::timeout;

use super::said::{TOLD_WITHIN, without_controls};
use super::{own_shell, to_home};

/// How `timeout` ends when it had to stop the command, the second if it had to kill it.
const TOO_SLOW: [i32; 2] = [124, 137];
const LIMIT: Duration = Duration::from_secs(10);
/// Far more than the one line that counts.
const READ: u64 = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Whether the command ended with 0.
    pub is_ok: bool,
    /// The first line that says something.
    pub line: String,
}

/// Runs a command that has to be quick, never in a terminal. Nothing if it was too slow or was
/// killed.
pub async fn look(script: &str, shell: Shell) -> io::Result<Option<Found>> {
    look_within(LIMIT, script, shell).await
}

async fn look_within(limit: Duration, script: &str, shell: Shell) -> io::Result<Option<Found>> {
    let own = own_shell(std::env::var("SHELL").ok());
    let limit = limit.as_secs_f32().to_string();
    // It ends what the command started too, as it puts them in one group. In one already, `setsid`
    // would start another program, and not tell when that was killed.
    let limited = ["timeout", "--kill-after=1", &limit];
    let (before, shell): (&[&str], &[&str]) = match shell {
        Shell::Plain => (&[], &["sh"]),
        Shell::Own | Shell::Terminal => (&["setsid", "--wait"], &[&own, "-i"]),
    };
    let words: Vec<&str> = [before, &limited, shell, &["-c", script]].concat();
    let mut command = Command::new(words[0]);
    to_home(&mut command, None);
    let mut child = command
        .args(&words[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut bytes = Vec::new();
    let status = if let Some(mut said) = child.stdout.take() {
        let reading = async {
            (&mut said).take(READ).read_to_end(&mut bytes).await?;
            copy(&mut said, &mut sink()).await
        };
        tokio::pin!(reading);
        tokio::select! {
            _ = &mut reading => child.wait().await?,
            status = child.wait() => {
                // Something that it left running may keep the output open.
                let _ = timeout(TOLD_WITHIN, reading).await;
                status?
            }
        }
    } else {
        child.wait().await?
    };
    let code = status.code().filter(|code| !TOO_SLOW.contains(code));
    Ok(code.map(|code| Found {
        is_ok: code == 0,
        line: first_line(&bytes),
    }))
}

fn first_line(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text
        .lines()
        .map(|line| without_controls(line).trim().to_owned());
    lines.find(|line| !line.is_empty()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    async fn found(script: &str) -> Found {
        look(script, Shell::Plain).await.unwrap().unwrap()
    }

    #[tokio::test]
    async fn it_tells_the_first_line_and_whether_it_went_well() {
        let on = found("echo; printf '\\033[1m 21 °C \\033[0m\\nmore'").await;
        assert_eq!((on.is_ok, on.line.as_str()), (true, "21 °C"));
        let off = found("exit 3").await;
        assert_eq!((off.is_ok, off.line.as_str()), (false, ""));
        assert_eq!(found("yes | head -c 300000").await.line, "y");
    }

    #[tokio::test]
    async fn the_users_own_shell_reads_its_settings() {
        let is_interactive = r#"case "$-" in *i*) exit 0;; *) exit 1;; esac"#;
        for (shell, reads) in [(Shell::Own, true), (Shell::Plain, false)] {
            let found = look(is_interactive, shell).await.unwrap().unwrap();
            assert_eq!(found.is_ok, reads, "{shell:?}");
        }
    }

    #[tokio::test]
    async fn what_takes_too_long_is_ended_with_all_it_started() {
        let folder = tempfile::tempdir().unwrap();
        let proof = folder.path().join("proof");
        let script = format!("(sleep 1; touch {}) & sleep 5", proof.display());
        let began = Instant::now();
        for shell in [Shell::Plain, Shell::Own] {
            let found = look_within(Duration::from_millis(300), &script, shell).await;
            assert_eq!(found.unwrap(), None);
        }
        assert!(began.elapsed() < Duration::from_secs(4));
        tokio::time::sleep(Duration::from_millis(1200)).await;
        assert!(!proof.exists());
    }

    #[tokio::test]
    async fn what_must_be_killed_found_nothing() {
        let stubborn = "trap '' TERM; sleep 3; sleep 3";
        for shell in [Shell::Plain, Shell::Own] {
            let found = look_within(Duration::from_millis(500), stubborn, shell).await;
            assert_eq!(found.unwrap(), None, "{shell:?}");
        }
    }

    #[tokio::test]
    async fn what_it_leaves_running_does_not_hold_it_up() {
        let began = Instant::now();
        assert_eq!(found("sleep 3 & echo ready").await.line, "ready");
        assert!(began.elapsed() < Duration::from_secs(2));
    }
}
