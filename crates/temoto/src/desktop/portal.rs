//! The desktop's own file dialog, through the `FileChooser` portal.

use std::collections::HashMap;
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use futures_util::StreamExt as _;
use zbus::{Connection, OwnedVariant, Proxy, Variant};

use crate::profile_file::ENDING;

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const CHOSEN: u32 = 0;
const CANCELED: u32 = 1;
const BY_GLOB: u32 = 0;
const PICTURES: [&str; 6] = ["*.svg", "*.svgz", "*.png", "*.jpg", "*.jpeg", "*.webp"];

static REQUESTS: AtomicU32 = AtomicU32::new(0);

type Options<'a> = HashMap<&'a str, Variant<'a>>;

/// Asks for a picture; `None` when the dialog was canceled.
pub async fn open_picture() -> Result<Option<PathBuf>, String> {
    let filters = vec![filter("Pictures", &PICTURES)];
    let options = HashMap::from([("filters", Variant::from(filters))]);
    choose("OpenFile", "Choose an icon", options).await
}

/// Asks for the file of a profile; `None` when the dialog was canceled.
pub async fn open_profile() -> Result<Option<PathBuf>, String> {
    let options = HashMap::from([("filters", profiles())]);
    choose("OpenFile", "Import a profile", options).await
}

/// Asks where to save a profile; `None` when the dialog was canceled.
pub async fn save_profile(name: &str) -> Result<Option<PathBuf>, String> {
    let options = HashMap::from([
        ("current_name", Variant::from(name)),
        ("filters", profiles()),
    ]);
    choose("SaveFile", "Export the profile", options).await
}

/// The user may have saved a file under any name.
fn profiles() -> Variant<'static> {
    let own = format!("*.{ENDING}");
    Variant::from(vec![
        filter("Temoto profiles", &[&own]),
        filter("All files", &["*"]),
    ])
}

fn filter(name: &str, globs: &[&str]) -> (String, Vec<(u32, String)>) {
    let globs = globs.iter().map(|glob| (BY_GLOB, (*glob).to_owned()));
    (name.to_owned(), globs.collect())
}

async fn choose(
    method: &str,
    title: &str,
    options: Options<'_>,
) -> Result<Option<PathBuf>, String> {
    ask(method, title, options)
        .await
        .map_err(|error| format!("The file dialog did not open: {error}"))
}

async fn ask(method: &str, title: &str, mut options: Options<'_>) -> zbus::Result<Option<PathBuf>> {
    let bus = Connection::session().await?;
    let sender = bus
        .unique_name()
        .map(|name| name.trim_start_matches(':').replace('.', "_"))
        .ok_or_else(|| zbus::Error::Failure("the bus gave no name".to_owned()))?;
    let number = REQUESTS.fetch_add(1, Ordering::Relaxed);
    let token = format!("temoto_{}_{number}", std::process::id());
    let request = Proxy::new(
        &bus,
        DESTINATION,
        format!("{PATH}/request/{sender}/{token}"),
        "org.freedesktop.portal.Request",
    )
    .await?;
    let mut responses = request.receive_signal("Response").await?;
    options.insert("handle_token", Variant::from(token));
    options.insert("modal", Variant::from(true));
    Proxy::new(
        &bus,
        DESTINATION,
        PATH,
        "org.freedesktop.portal.FileChooser",
    )
    .await?
    .call_method(method, &("", title, options))
    .await?;
    let answer = responses
        .next()
        .await
        .ok_or_else(|| zbus::Error::Failure("the desktop did not answer".to_owned()))?;
    let (response, results): (u32, HashMap<String, OwnedVariant>) = answer.body().deserialize()?;
    match response {
        CHOSEN => {}
        CANCELED => return Ok(None),
        _ => return Err(zbus::Error::Failure("the desktop has none".to_owned())),
    }
    let uris = results
        .get("uris")
        .and_then(|uris| Vec::<String>::try_from(uris.clone()).ok());
    Ok(uris.and_then(|uris| file_path(uris.first()?)))
}

/// The path of a `file://` URI, percent-decoded.
fn file_path(uri: &str) -> Option<PathBuf> {
    let bytes = uri.strip_prefix("file://")?.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            let digits = std::str::from_utf8(bytes.get(index + 1..index + 3)?).ok()?;
            decoded.push(u8::from_str_radix(digits, 16).ok()?);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    Some(OsString::from_vec(decoded).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_are_decoded() {
        assert_eq!(
            file_path("file:///home/me/my%20icon.svg"),
            Some(PathBuf::from("/home/me/my icon.svg"))
        );
        assert_eq!(file_path("https://example.com"), None);
        assert_eq!(file_path("file:///bad%zz"), None);
    }
}
