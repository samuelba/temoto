//! Phones on a cable: switches the wanted ones to accessory mode and serves them.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt as _;
use nusb::hotplug::HotplugEvent;
use nusb::{DeviceId, DeviceInfo};
use tokio::sync::watch;
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;
use tokio_util::task::AbortOnDropHandle;

use super::reception::{self, Ended};
use super::shared::Shared;
use super::{Event, Transport};
use crate::aoa::{self, AoaError, AoaStream};

/// After nonsense, the rest of it passes within this time. Phones wait longer than this before
/// they try again.
const QUIET: Duration = Duration::from_millis(150);
/// How long a phone may take to try again after nonsense, before its USB is restarted.
const TRIES_AGAIN: Duration = Duration::from_secs(5);
const OPEN_ATTEMPTS: u32 = 5;
const OPEN_AGAIN: Duration = Duration::from_millis(200);
/// Together longer than the ten seconds in which Android does not leave accessory mode.
const RESET_ATTEMPTS: u32 = 7;
const RESET_AGAIN: Duration = Duration::from_millis(1_500);
const CONNECT_AGAIN: Duration = Duration::from_secs(3);

const STILL_IMAGE: u8 = 0x06;
const VENDOR_SPECIFIC: u8 = 0xff;
const DEBUGGING: (u8, u8) = (0x42, 0x01);

/// A plugged-in device that looks like a phone. Only its serial number is reliable: a phone may
/// change its vendor and product with every USB mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsbPhone {
    pub serial: String,
    pub name: String,
}

/// The phones that could be used over USB.
pub async fn phones() -> Result<Vec<UsbPhone>, AoaError> {
    Ok(nusb::list_devices()
        .await?
        .filter(looks_like_phone)
        .filter_map(|device| {
            Some(UsbPhone {
                serial: device.serial_number()?.to_owned(),
                name: reception::clean(device.product_string().unwrap_or_default()),
            })
        })
        .collect())
}

fn looks_like_phone(device: &DeviceInfo) -> bool {
    is_accessory(device)
        || device.interfaces().any(|interface| {
            interface.class() == STILL_IMAGE
                || interface.interface_string() == Some("MTP")
                || (interface.class() == VENDOR_SPECIFIC
                    && (interface.subclass(), interface.protocol()) == DEBUGGING)
        })
}

fn is_accessory(device: &DeviceInfo) -> bool {
    aoa::is_accessory(device.vendor_id(), device.product_id())
}

struct Attended {
    device: DeviceInfo,
    serial: String,
    _task: AbortOnDropHandle<()>,
}

pub(super) async fn serve(
    shared: Arc<Shared>,
    mut wanted: watch::Receiver<BTreeSet<String>>,
    ended: CancellationToken,
) {
    let mut changes = match nusb::watch_devices() {
        Ok(changes) => changes,
        Err(error) => {
            tracing::warn!(%error, "phones cannot connect over USB");
            return;
        }
    };
    let mut attended = HashMap::new();
    loop {
        let serials = wanted.borrow_and_update().clone();
        release(&mut attended, &serials, RESET_ATTEMPTS).await;
        match nusb::list_devices().await {
            Ok(devices) => {
                devices.for_each(|device| attend(&shared, &mut attended, &serials, device));
            }
            Err(error) => tracing::warn!(%error, "cannot list USB devices"),
        }
        loop {
            tokio::select! {
                () = ended.cancelled() => {
                    // Quitting does not wait for a phone that stays.
                    release(&mut attended, &BTreeSet::new(), 1).await;
                    return;
                }
                Ok(()) = wanted.changed() => break,
                Some(change) = changes.next() => match change {
                    HotplugEvent::Connected(device) => {
                        attend(&shared, &mut attended, &serials, device);
                    }
                    HotplugEvent::Disconnected(id) => {
                        attended.remove(&id);
                    }
                },
            }
        }
    }
}

/// Gives phones that are not wanted any more back to file transfer.
async fn release(
    attended: &mut HashMap<DeviceId, Attended>,
    serials: &BTreeSet<String>,
    attempts: u32,
) {
    let unwanted: Vec<_> = attended
        .extract_if(|_, phone| !serials.contains(&phone.serial))
        .map(|(_, phone)| phone.device)
        .filter(is_accessory)
        .collect();
    for device in unwanted {
        if let Err(error) = reset(&device, attempts).await {
            tracing::warn!(%error, "a phone stays in accessory mode");
        }
    }
}

fn attend(
    shared: &Arc<Shared>,
    attended: &mut HashMap<DeviceId, Attended>,
    serials: &BTreeSet<String>,
    device: DeviceInfo,
) {
    let Some(serial) = device
        .serial_number()
        .filter(|serial| serials.contains(*serial))
        .map(str::to_owned)
    else {
        return;
    };
    attended.entry(device.id()).or_insert_with(|| {
        let task = tokio::spawn(connect(Arc::clone(shared), device.clone(), serial.clone()));
        Attended {
            device,
            serial,
            _task: AbortOnDropHandle::new(task),
        }
    });
}

/// Goes on until the phone is unplugged, which aborts this.
async fn connect(shared: Arc<Shared>, device: DeviceInfo, serial: String) {
    let mut told = false;
    loop {
        let outcome = if is_accessory(&device) {
            accompany(&shared, &device, &serial).await
        } else {
            aoa::switch(&device).await
        };
        match outcome {
            Ok(()) | Err(AoaError::Gone) => return,
            Err(AoaError::Unsupported) => {
                tracing::warn!("this phone cannot be used over USB");
                return;
            }
            // Works as soon as the user installed the udev rule.
            Err(AoaError::NotAllowed) => {
                if !told {
                    let serial = serial.clone();
                    shared.tell(Event::UsbNotAllowed { serial }).await;
                    told = true;
                }
            }
            Err(error) => tracing::warn!(%error, "cannot use a phone over USB"),
        }
        sleep(CONNECT_AGAIN).await;
    }
}

/// Serves a phone in accessory mode, one connection after the other, until it is unplugged.
async fn accompany(shared: &Shared, device: &DeviceInfo, serial: &str) -> Result<(), AoaError> {
    let mut nonsense = false;
    loop {
        let mut stream = open(device).await?;
        let serial = serial.to_owned();
        shared.tell(Event::UsbReady { serial }).await;
        if nonsense {
            // The app was restarted in the middle of a connection. It is waiting for an answer
            // to something we could not read, and tries again once it sees that.
            stream.drain(QUIET).await?;
            let Ok(arrived) = timeout(TRIES_AGAIN, stream.arrival()).await else {
                drop(stream);
                return reset(device, RESET_ATTEMPTS).await;
            };
            arrived?;
        } else {
            // The app may not be running for hours.
            stream.arrival().await?;
        }
        let ended = reception::receive(shared, stream, Transport::Usb, None).await;
        tracing::debug!(?ended, "a USB connection ended");
        nonsense = ended == Ended::Broken;
    }
}

/// The connection before may still hold on to the phone for a moment.
async fn open(device: &DeviceInfo) -> Result<AoaStream, AoaError> {
    let mut attempt = 1;
    loop {
        match aoa::open(device).await {
            Err(AoaError::Usb(error)) if attempt < OPEN_ATTEMPTS => {
                tracing::debug!(%error, attempt, "cannot open USB yet");
                attempt += 1;
                sleep(OPEN_AGAIN).await;
            }
            opened => return opened,
        }
    }
}

/// Makes a phone leave accessory mode.
async fn reset(device: &DeviceInfo, attempts: u32) -> Result<(), AoaError> {
    for attempt in 1..=attempts {
        let outcome = aoa::reset(device).await;
        tracing::debug!(?outcome, attempt, "asked a phone to leave accessory mode");
        match outcome {
            Ok(()) if attempt < attempts => sleep(RESET_AGAIN).await,
            Ok(()) => {}
            Err(AoaError::Gone) => return Ok(()),
            Err(error) => return Err(error),
        }
    }
    Err(AoaError::Usb(
        "the phone does not leave accessory mode".to_owned(),
    ))
}
