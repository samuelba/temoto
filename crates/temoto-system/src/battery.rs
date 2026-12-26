//! The batteries `UPower` knows: the computer's own and those of connected devices.

use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use tokio::time::timeout;
use zbus::fdo::PropertiesProxy;
use zbus::names::InterfaceName;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Variant, proxy};

const DEVICE: &str = "org.freedesktop.UPower.Device";
const ANSWERS_WITHIN: Duration = Duration::from_secs(5);
const LINE_POWER: u32 = 1;
const BATTERY: u32 = 2;
const CHARGING: u32 = 1;
const FULL: u32 = 4;

#[proxy(
    interface = "org.freedesktop.UPower",
    default_service = "org.freedesktop.UPower",
    default_path = "/org/freedesktop/UPower"
)]
trait UPower {
    fn enumerate_devices(&self) -> zbus::Result<Vec<OwnedObjectPath>>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    /// The serial number, or the `UPower` path of a device without one: that can change when it
    /// connects again.
    pub id: String,
    pub name: String,
    /// From 0 to 1.
    pub charge: f32,
    pub charging: bool,
    /// Whether it powers this computer.
    pub is_own: bool,
}

/// `bus` is the system bus.
pub async fn all(bus: &Connection) -> zbus::Result<Vec<Battery>> {
    timeout(ANSWERS_WITHIN, ask(bus)).await.unwrap_or_else(|_| {
        let late = io::Error::from(io::ErrorKind::TimedOut);
        Err(zbus::Error::InputOutput(Arc::new(late)))
    })
}

async fn ask(bus: &Connection) -> zbus::Result<Vec<Battery>> {
    let paths = UPowerProxy::new(bus).await?.enumerate_devices().await?;
    let mut batteries = Vec::new();
    for path in paths {
        let device = PropertiesProxy::builder(bus)
            .destination("org.freedesktop.UPower")
            .path(&path)
            .build()
            .await?;
        let interface = InterfaceName::from_static_str(DEVICE)?;
        match device.get_all(interface).await {
            Ok(properties) => batteries.extend(read(path.as_str(), &properties)),
            // Disconnected in the meantime.
            Err(error) => tracing::debug!(%path, %error, "a battery is gone"),
        }
    }
    Ok(batteries)
}

fn read(path: &str, properties: &HashMap<String, OwnedVariant>) -> Option<Battery> {
    let value = |name: &str| properties.get(name).map(|value| &**value);
    let is = |name| matches!(value(name), Some(Variant::Bool(true)));
    let number = |name| match value(name) {
        Some(Variant::U32(number)) => *number,
        _ => 0,
    };
    let kind = number("Type");
    if kind == LINE_POWER || !is("IsPresent") {
        return None;
    }
    let Some(Variant::F64(percentage)) = value("Percentage") else {
        return None;
    };
    let text = |name, otherwise: &str| match value(name) {
        Some(Variant::Str(text)) if !text.trim().is_empty() => text.trim().to_owned(),
        _ => otherwise.to_owned(),
    };
    #[expect(clippy::cast_possible_truncation, reason = "a percentage")]
    let charge = (percentage / 100.0) as f32;
    Some(Battery {
        id: text("Serial", path),
        name: text("Model", "Battery"),
        charge: charge.clamp(0.0, 1.0),
        charging: [CHARGING, FULL].contains(&number("State")),
        is_own: kind == BATTERY && is("PowerSupply"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn properties(kind: u32, supply: bool, present: bool) -> HashMap<String, OwnedVariant> {
        let value = |value: Variant<'_>| OwnedVariant::try_from(value).unwrap();
        HashMap::from([
            ("Type".into(), value(kind.into())),
            ("PowerSupply".into(), value(supply.into())),
            ("IsPresent".into(), value(present.into())),
            ("Percentage".into(), value(42.0_f64.into())),
            ("State".into(), value(CHARGING.into())),
            ("Model".into(), value("Mouse".into())),
        ])
    }

    #[test]
    fn devices_and_the_computer_are_told_apart() {
        let own = read("/a", &properties(BATTERY, true, true)).unwrap();
        assert!(own.is_own && own.charging);
        assert_eq!(own.id, "/a");
        let mut mouse = properties(5, false, true);
        let serial = OwnedVariant::try_from(Variant::from("4e-1f")).unwrap();
        mouse.insert("Serial".into(), serial);
        let mouse = read("/b", &mouse).unwrap();
        assert_eq!(mouse.id, "4e-1f");
        assert!(!mouse.is_own);
        assert_eq!((mouse.name.as_str(), mouse.charge), ("Mouse", 0.42));
    }

    #[test]
    fn chargers_and_missing_batteries_are_left_out() {
        assert_eq!(read("/a", &properties(LINE_POWER, true, true)), None);
        assert_eq!(read("/a", &properties(BATTERY, true, false)), None);
        assert_eq!(read("/a", &HashMap::new()), None);
    }
}
