//! The last that a program wrote to its standard error, which it may go on writing to after
//! Temoto stopped listening.

use std::time::Duration;

use tokio::io::AsyncReadExt as _;
use tokio::process::ChildStdout;
use tokio::time::timeout;

/// Another program that it left running may keep its standard error open.
pub const TOLD_WITHIN: Duration = Duration::from_millis(200);

/// Reads standard error, which comes in as standard input, beside the program itself. It lives as
/// long as anything writes there, so nothing that Temoto left behind dies of a closed pipe.
const KEEP: &str = r#"exec 3<&0
(tail -c 2048 <&3 3<&- 2>/dev/null &)
exec "$@" </dev/null >/dev/null 3<&-"#;

/// Interactive shells say these whenever they have no terminal.
const USUAL: [&str; 2] = [
    "cannot set terminal process group",
    "no job control in this shell",
];

pub fn keeping(program: Vec<String>) -> impl Iterator<Item = String> {
    let words = ["sh", "-c", KEEP, "sh"].map(str::to_owned);
    words.into_iter().chain(program)
}

pub async fn last(said: Option<ChildStdout>) -> String {
    let mut bytes = Vec::new();
    if let Some(mut said) = said {
        let _ = timeout(TOLD_WITHIN, said.read_to_end(&mut bytes)).await;
    }
    readable(&bytes)
}

fn readable(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let lines = text
        .lines()
        .map(|line| without_controls(line).trim_end().to_owned())
        .filter(|line| !line.is_empty() && !USUAL.iter().any(|usual| line.contains(usual)));
    lines.collect::<Vec<_>>().join("\n")
}

/// Also without the colors that some programs write for a terminal.
pub fn without_controls(line: &str) -> String {
    let mut letters = line.chars();
    let mut text = String::new();
    while let Some(letter) = letters.next() {
        if letter == '\u{1b}' {
            if letters.next() == Some('[') {
                letters.find(char::is_ascii_alphabetic);
            }
        } else if letter == '\t' || !letter.is_control() {
            text.push(letter);
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_helps_is_told() {
        let said = b"bash: cannot set terminal process group (-1): Inappropriate ioctl\n\
            bash: no job control in this shell\n\n\x1b[1;31merror\x1b[0m: no\tlamp \r\nbad \xff\n";
        assert_eq!(readable(said), "error: no\tlamp\nbad \u{fffd}");
    }
}
