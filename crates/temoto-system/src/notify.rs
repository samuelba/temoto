//! Messages to the user, through the desktop's notifications.

use std::collections::HashMap;
use std::time::Duration;

use tokio::time::timeout;
use zbus::{Connection, Variant};

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const APP: &str = "dev.samuelba.Temoto";
const ANSWERS_WITHIN: Duration = Duration::from_secs(5);
/// In milliseconds. Long enough to look up; the sound is there for those who are away.
const SHOWN_FOR: i32 = 15_000;

#[derive(Debug, thiserror::Error)]
pub enum NotifyError {
    #[error(transparent)]
    Bus(#[from] zbus::Error),
    #[error("the desktop does not answer")]
    Silent,
}

/// Shows a message that goes away by itself.
pub async fn show(bus: &Connection, title: &str, text: &str) -> Result<(), NotifyError> {
    let text = plain(text);
    let message = message(title, &text);
    let shown = bus.call_method(
        Some(NOTIFICATIONS),
        PATH,
        Some(NOTIFICATIONS),
        "Notify",
        &message,
    );
    timeout(ANSWERS_WITHIN, shown)
        .await
        .map_err(|_| NotifyError::Silent)??;
    Ok(())
}

/// Who shows it, what it replaces, the icon, title, text, buttons, hints, and for how long.
type Message<'a> = (
    &'a str,
    u32,
    &'a str,
    &'a str,
    &'a str,
    Vec<&'a str>,
    HashMap<&'a str, Variant<'a>>,
    i32,
);

fn message<'a>(title: &'a str, text: &'a str) -> Message<'a> {
    let hints = HashMap::from([("desktop-entry", Variant::from(APP))]);
    ("Temoto", 0, APP, title, text, Vec::new(), hints, SHOWN_FOR)
}

/// Desktops read the text, but not the title, as markup.
fn plain(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use zbus::zvariant::DynamicType;

    use super::*;

    #[test]
    fn a_message_is_what_desktops_expect() {
        let signature = message("Tea", "Time is up").signature().to_string();
        assert_eq!(signature, "(susssasa{sv}i)");
    }

    #[test]
    fn names_are_no_markup() {
        assert_eq!(
            plain("<b>Tea & cake</b>"),
            "&lt;b&gt;Tea &amp; cake&lt;/b&gt;"
        );
    }
}
