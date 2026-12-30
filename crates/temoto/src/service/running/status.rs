//! What the editor and the command line see of the service.

use temoto_link::hub::{Phone, Transport};
use temoto_system::focused::Focused;

use super::{Service, chosen};
use crate::service::request::{Comparing, PhoneStatus, Status, Way};
use crate::storage::PairedPhone;

impl Service {
    pub(super) fn status(&self) -> Status {
        let connected = |phone: &PairedPhone| {
            self.phones
                .values()
                .map(|connected| &connected.phone)
                .find(|connected| connected.fingerprint.to_string() == phone.fingerprint)
        };
        let way = |phone: &Phone| match phone.transport {
            Transport::Network(_) => Way::Network,
            Transport::Usb => Way::Usb,
        };
        let access = *self.keyboard.access().borrow();
        Status {
            phones: self
                .devices
                .phones
                .iter()
                .map(|phone| PhoneStatus {
                    fingerprint: phone.fingerprint.clone(),
                    name: phone.name.clone(),
                    profile: chosen(&self.deck, phone.profile).id,
                    width: phone.width,
                    height: phone.height,
                    connected: connected(phone).map(way),
                    knows: connected(phone)
                        .map(|phone| phone.knows.clone())
                        .unwrap_or_default(),
                })
                .collect(),
            usb: self.devices.usb.clone(),
            usb_blocked: self.usb_blocked.iter().cloned().collect(),
            pairing: self.pairing_until.is_some(),
            comparing: self.comparing.as_ref().map(|(name, digits)| Comparing {
                name: name.clone(),
                digits: digits.to_string(),
            }),
            version: Some(temoto_update::current()),
            updates: self.updates.status().borrow().clone(),
            deck_lost: self.deck_lost.clone(),
            failures: self.programs.failures().clone(),
            outputs: self.world.sound.outputs.clone(),
            playing: self.world.sound.apps.keys().cloned().collect(),
            keys: access.keys,
            pointer: access.pointer,
            knows_front: self.world.front != Focused::Unknown,
            website_icons: *self.websites.changes().borrow(),
        }
    }

    pub(super) fn publish(&self) {
        let status = self.status();
        self.changes.send_if_modified(|published| {
            let changed = *published != status;
            *published = status;
            changed
        });
    }
}
