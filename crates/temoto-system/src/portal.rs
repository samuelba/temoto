//! Asking the desktop's portal, which asks the user and answers later.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

use futures_util::StreamExt as _;
use zbus::{Connection, OwnedVariant, Proxy, Variant};

pub(crate) const DESTINATION: &str = "org.freedesktop.portal.Desktop";
pub(crate) const PATH: &str = "/org/freedesktop/portal/desktop";
const ALLOWED: u32 = 0;
const CANCELED: u32 = 1;

pub type Options<'a> = HashMap<&'a str, Variant<'a>>;
pub type Results = HashMap<String, OwnedVariant>;

/// A name that no other request or session of this program has.
pub(crate) fn token() -> String {
    static TOKENS: AtomicU32 = AtomicU32::new(0);
    let number = TOKENS.fetch_add(1, Ordering::Relaxed);
    format!("temoto_{}_{number}", std::process::id())
}

/// Tells the portal which app this is. Otherwise it guesses from the systemd unit, and what the user
/// allowed is lost when the program starts in another one. Once per connection is enough, until
/// the portal restarts.
pub async fn register(bus: &Connection, app: &str) -> zbus::Result<()> {
    let options: Options<'_> = HashMap::new();
    Proxy::new(
        bus,
        DESTINATION,
        PATH,
        "org.freedesktop.host.portal.Registry",
    )
    .await?
    .call_method("Register", &(app, options))
    .await?;
    Ok(())
}

/// Calls a method of a portal, such as `FileChooser`, and waits for what the user says. `None`
/// when that is no. What the method takes is made from the options.
pub async fn ask<'a, B>(
    bus: &Connection,
    portal: &str,
    method: &str,
    mut options: Options<'a>,
    body: impl FnOnce(Options<'a>) -> B,
) -> zbus::Result<Option<Results>>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let sender = bus
        .unique_name()
        .map(|name| name.trim_start_matches(':').replace('.', "_"))
        .ok_or_else(|| zbus::Error::Failure("the bus gave no name".to_owned()))?;
    let token = token();
    let request = Proxy::new(
        bus,
        DESTINATION,
        format!("{PATH}/request/{sender}/{token}"),
        "org.freedesktop.portal.Request",
    )
    .await?;
    let mut responses = request.receive_signal("Response").await?;
    options.insert("handle_token", Variant::from(token));
    let portal = format!("org.freedesktop.portal.{portal}");
    Proxy::new(bus, DESTINATION, PATH, portal)
        .await?
        .call_method(method, &body(options))
        .await?;
    let answer = responses
        .next()
        .await
        .ok_or_else(|| zbus::Error::Failure("the desktop did not answer".to_owned()))?;
    let (response, results): (u32, Results) = answer.body().deserialize()?;
    match response {
        ALLOWED => Ok(Some(results)),
        CANCELED => Ok(None),
        _ => Err(zbus::Error::Failure("the desktop has none".to_owned())),
    }
}
