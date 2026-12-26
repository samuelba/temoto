//! The udev rule that lets the user's session use their phones over USB.

use std::io::{self, Write as _};
use std::process::{Command, ExitStatus, Stdio};

pub const PATH: &str = "/etc/udev/rules.d/70-temoto.rules";
/// Reads the rule from its input, so that nothing of it is ever part of a command.
const INSTALL: &str = "umask 022 && cat > /etc/udev/rules.d/70-temoto.rules \
     && udevadm control --reload && udevadm trigger --subsystem-match=usb --action=change";

#[derive(Debug, thiserror::Error)]
pub enum RuleError {
    #[error("{0:?} is no serial number of a phone")]
    BadSerial(String),
    #[error("cannot ask for permission: {0}")]
    Ask(#[from] io::Error),
    #[error("the rule was not installed ({0})")]
    Refused(ExitStatus),
}

/// The rule for these phones, by serial number: some change their vendor with the USB mode.
pub fn text<'a>(serials: impl IntoIterator<Item = &'a str>) -> Result<String, RuleError> {
    let start = "# Lets the user at the screen use their phones with Temoto over USB.\n\
         SUBSYSTEM==\"usb\", ATTR{idVendor}==\"18d1\", \
         ATTR{idProduct}==\"2d00|2d01|2d04|2d05\", TAG+=\"uaccess\"\n";
    serials
        .into_iter()
        .try_fold(start.to_owned(), |text, serial| {
            let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "._:-".contains(letter);
            if serial.is_empty() || serial.len() > 128 || !serial.chars().all(is_plain) {
                return Err(RuleError::BadSerial(serial.to_owned()));
            }
            Ok(format!(
                "{text}SUBSYSTEM==\"usb\", ATTR{{serial}}==\"{serial}\", TAG+=\"uaccess\"\n"
            ))
        })
}

/// Asks for the administrator's password and installs the rule. Blocks until answered.
pub fn install(rule: &str) -> Result<(), RuleError> {
    let mut child = Command::new("pkexec")
        .args(["/bin/sh", "-c", INSTALL])
        .stdin(Stdio::piped())
        .spawn()?;
    if let Some(mut input) = child.stdin.take() {
        // When the user declines, nobody reads it; the exit status tells.
        let _ = input.write_all(rule.as_bytes());
    }
    let status = child.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(RuleError::Refused(status))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_phone_gets_a_line() {
        let rule = text(["N0AA003", "emulator-5554"]).unwrap();
        assert_eq!(rule.lines().count(), 4);
        assert!(rule.contains("ATTR{serial}==\"N0AA003\", TAG+=\"uaccess\"\n"));
        assert!(INSTALL.contains(PATH));
    }

    #[test]
    fn a_serial_number_cannot_add_rules() {
        for odd in ["", "a\"b", "a\nRUN+=\"x\"", "*", "a b"] {
            assert!(matches!(text([odd]), Err(RuleError::BadSerial(_))), "{odd}");
        }
    }
}
