//! What Temoto keeps between runs: the deck, the devices, and the certificate phones know it by.

mod backups;
mod geometry;
pub(crate) mod store;

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Context as _;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use temoto_deck::{Deck, ProfileId};
use temoto_link::identity::{Fingerprint, Identity, IdentityPem};
use temoto_protocol::Hex;
use temoto_system::keys;
use temoto_update::Version;

pub use backups::{Backup, Backups};
pub use geometry::Geometry;

use crate::website_icons::WebsiteIcons;

#[derive(Debug, Clone)]
pub struct Storage {
    settings: PathBuf,
    data: PathBuf,
    /// For what can be fetched again.
    cache: PathBuf,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StoredDeck {
    Missing,
    Read(Deck),
    /// It makes no sense, and is kept in this file.
    Unreadable(PathBuf),
}

/// What opens the keyboard, and maybe the pointer, without asking the user again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyToken {
    pub token: String,
    /// It is worth nothing for others.
    pub devices: keys::Devices,
}

/// The phones that may connect, and those to use over USB.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Devices {
    pub phones: Vec<PairedPhone>,
    pub usb: Vec<UsbDevice>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairedPhone {
    /// In hexadecimal.
    pub fingerprint: String,
    pub name: String,
    /// The first profile unless set, or when it was deleted.
    #[serde(default)]
    pub profile: Option<ProfileId>,
    /// The screen in density-independent pixels, as last seen.
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsbDevice {
    pub serial: String,
    pub name: String,
}

/// What is known about newer releases.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct KeptUpdates {
    /// Only look when asked to.
    pub is_off: bool,
    pub looked: Option<SystemTime>,
    pub found: Option<Version>,
    pub skipped: Option<Version>,
    /// The user got a message about this one.
    pub told: Option<Version>,
}

impl Devices {
    pub fn paired(&self) -> BTreeSet<Fingerprint> {
        let phones = self.phones.iter();
        phones
            .filter_map(|phone| phone.fingerprint.parse().ok())
            .collect()
    }

    pub fn serials(&self) -> BTreeSet<String> {
        self.usb.iter().map(|usb| usb.serial.clone()).collect()
    }

    pub fn phone(&self, fingerprint: Fingerprint) -> Option<&PairedPhone> {
        let fingerprint = fingerprint.to_string();
        self.phones
            .iter()
            .find(|phone| phone.fingerprint == fingerprint)
    }

    /// Adds a phone, or replaces what was known about it.
    #[must_use]
    pub fn with_phone(&self, phone: PairedPhone) -> Self {
        let mut devices = self.without_phone(&phone.fingerprint);
        devices.phones.push(phone);
        devices
            .phones
            .sort_by_key(|phone| phone.name.to_lowercase());
        devices
    }

    #[must_use]
    pub fn without_phone(&self, fingerprint: &str) -> Self {
        let mut devices = self.clone();
        devices
            .phones
            .retain(|phone| phone.fingerprint != fingerprint);
        devices
    }
}

impl Storage {
    pub fn of_user() -> anyhow::Result<Self> {
        let folders = directories::ProjectDirs::from("dev", "samuelba", "temoto")
            .context("there is no home folder")?;
        Ok(Self {
            settings: folders.config_dir().to_owned(),
            data: folders.data_dir().to_owned(),
            cache: folders.cache_dir().to_owned(),
        })
    }

    /// Keeps everything in one folder.
    pub fn at(folder: &Path) -> Self {
        Self {
            settings: folder.join("config"),
            data: folder.join("data"),
            cache: folder.join("cache"),
        }
    }

    /// A deck that cannot be read at all is an error, as saving over it could destroy it.
    pub fn deck(&self) -> io::Result<StoredDeck> {
        let Some(bytes) = store::bytes(&self.deck_file())? else {
            return Ok(StoredDeck::Missing);
        };
        match backups::parse(&bytes) {
            Ok(deck) => Ok(StoredDeck::Read(deck)),
            Err(error) => {
                let kept = self.backups().keep_unreadable(&bytes, SystemTime::now())?;
                tracing::warn!(error, ?kept, "the deck makes no sense");
                Ok(StoredDeck::Unreadable(kept))
            }
        }
    }

    pub fn backups(&self) -> Backups {
        Backups::at(self.settings.join("backups"))
    }

    pub fn save_deck(&self, deck: &Deck) -> io::Result<()> {
        if let Err(error) = self.backups().keep(&self.deck_file(), SystemTime::now()) {
            tracing::warn!(%error, "the deck is saved without a backup");
        }
        store::save(&self.deck_file(), deck)
    }

    pub fn devices(&self) -> io::Result<Devices> {
        store::read(&self.devices_file(), |_| Ok(())).map(Option::unwrap_or_default)
    }

    pub fn save_devices(&self, devices: &Devices) -> io::Result<()> {
        store::save(&self.devices_file(), devices)
    }

    /// How large the editor's window was last.
    pub fn window(&self) -> Geometry {
        or_default(&self.window_file())
    }

    pub fn save_window(&self, geometry: &Geometry) -> io::Result<()> {
        store::save(&self.window_file(), geometry)
    }

    pub fn website_icons(&self) -> WebsiteIcons {
        WebsiteIcons::at(self.cache.join("websites"))
    }

    /// Keeps a picture that came with a profile, once however often it comes.
    pub fn keep_picture(&self, png: &[u8]) -> io::Result<PathBuf> {
        let name = Hex(Sha256::digest(png).into());
        let path = self.data.join("pictures").join(format!("{name}.png"));
        if !path.exists() {
            store::write(&path, png)?;
        }
        Ok(path)
    }

    pub fn updates(&self) -> KeptUpdates {
        or_default(&self.updates_file())
    }

    pub fn save_updates(&self, updates: &KeptUpdates) -> io::Result<()> {
        store::save(&self.updates_file(), updates)
    }

    /// Before there were touchpads, it was only the text of a token for the keyboard.
    pub fn key_token(&self) -> Option<KeyToken> {
        let file = self.key_token_file();
        let bytes = store::bytes(&file).ok().flatten()?;
        match store::parse::<Option<String>>(&bytes, |_| Ok(())) {
            Ok(token) => token.map(|token| KeyToken {
                token,
                devices: keys::Devices::Keyboard,
            }),
            Err(_) => or_default(&file),
        }
    }

    /// Stays as it was for the keyboard alone, so that an earlier Temoto can read it.
    pub fn save_key_token(&self, token: Option<&KeyToken>) -> io::Result<()> {
        let file = self.key_token_file();
        match token {
            Some(both) if both.devices != keys::Devices::Keyboard => store::save(&file, &token),
            _ => store::save(&file, &token.map(|token| &token.token)),
        }
    }

    /// The certificate phones know this desktop by. A new one means that all must pair again.
    pub fn identity(&self) -> anyhow::Result<Identity> {
        let path = self.data.join("identity.pem");
        if let Some(bytes) = store::bytes(&path)? {
            let text = String::from_utf8_lossy(&bytes).into_owned();
            let saved = IdentityPem {
                certificate: text.clone(),
                key: text,
            };
            match Identity::from_pem(&saved) {
                Ok(identity) => return Ok(identity),
                Err(error) => store::keep_aside(&path, &bytes, &error.to_string())?,
            }
        }
        let (identity, pem) = Identity::generate()?;
        store::write(&path, format!("{}{}", pem.certificate, pem.key))?;
        Ok(identity)
    }

    fn deck_file(&self) -> PathBuf {
        self.settings.join("deck.ron")
    }

    fn window_file(&self) -> PathBuf {
        self.data.join("window.ron")
    }

    fn key_token_file(&self) -> PathBuf {
        self.data.join("keyboard.ron")
    }

    fn updates_file(&self) -> PathBuf {
        self.data.join("updates.ron")
    }

    fn devices_file(&self) -> PathBuf {
        self.settings.join("devices.ron")
    }
}

/// For what Temoto can do without.
fn or_default<T: Default + DeserializeOwned>(file: &Path) -> T {
    store::read(file, |_| Ok(()))
        .inspect_err(|error| tracing::warn!(%error, ?file, "starts anew"))
        .ok()
        .flatten()
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use temoto_deck::{FollowedApp, Grid, Orientation};

    use super::*;

    fn phone(fingerprint: &str, name: &str) -> PairedPhone {
        PairedPhone {
            fingerprint: fingerprint.repeat(32),
            name: name.into(),
            profile: None,
            width: 400,
            height: 800,
        }
    }

    #[test]
    fn the_certificate_stays_the_same() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::at(folder.path());
        let first = storage.identity().unwrap().fingerprint();
        assert_eq!(storage.identity().unwrap().fingerprint(), first);
        std::fs::write(folder.path().join("data/identity.pem"), "broken").unwrap();
        assert_ne!(storage.identity().unwrap().fingerprint(), first);
    }

    #[test]
    fn the_permission_for_keys_is_kept_until_it_is_taken_back() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::at(folder.path());
        assert_eq!(storage.key_token(), None);
        for devices in [keys::Devices::Keyboard, keys::Devices::KeyboardAndPointer] {
            let token = KeyToken {
                token: "a token".into(),
                devices,
            };
            storage.save_key_token(Some(&token)).unwrap();
            assert_eq!(storage.key_token(), Some(token));
        }
        storage.save_key_token(None).unwrap();
        assert_eq!(storage.key_token(), None);
    }

    #[test]
    fn a_permission_from_before_touchpads_is_for_the_keyboard() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::at(folder.path());
        let file = folder.path().join("data/keyboard.ron");
        store::write(&file, "Some(\"a token\")").unwrap();
        let token = storage.key_token().unwrap();
        assert_eq!(token.token, "a token");
        assert_eq!(token.devices, keys::Devices::Keyboard);
        storage.save_key_token(Some(&token)).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "Some(\"a token\")");
    }

    #[test]
    fn the_deck_comes_back_unless_it_breaks_the_rules() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::at(folder.path());
        assert_eq!(storage.deck().unwrap(), StoredDeck::Missing);
        let grid = Grid::new(4, 6).unwrap();
        let (deck, _) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        storage.save_deck(&deck).unwrap();
        assert_eq!(storage.deck().unwrap(), StoredDeck::Read(deck.clone()));
        let mut broken = deck;
        broken.profiles.clear();
        storage.save_deck(&broken).unwrap();
        let StoredDeck::Unreadable(kept) = storage.deck().unwrap() else {
            panic!("it breaks the rules");
        };
        let file = folder.path().join("config/deck.ron");
        assert_eq!(std::fs::read(kept).unwrap(), std::fs::read(file).unwrap());
        let backups = storage.backups().all();
        assert_eq!(backups.len(), 1, "from before it was broken");
        assert!(Backups::read(&backups[0]).is_ok());
    }

    #[test]
    fn followed_apps_are_kept_with_and_without_a_title() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::at(folder.path());
        let grid = Grid::new(4, 6).unwrap();
        let (deck, profile) = Deck::new("Phone", grid, Orientation::Portrait).unwrap();
        let page = deck.profiles[0].pages[0].id;
        let any = FollowedApp::from("chrome".to_owned());
        let video = any.clone().with_title("YouTube".to_owned());
        let deck = deck.set_page_apps(profile, page, &[any, video]).unwrap();
        storage.save_deck(&deck).unwrap();
        assert_eq!(storage.deck().unwrap(), StoredDeck::Read(deck.clone()));
        let sent = serde_json::to_string(&deck).unwrap();
        assert!(sent.contains(r#""apps":["chrome",{"#), "{sent}");
        assert_eq!(serde_json::from_str::<Deck>(&sent).unwrap(), deck);
    }

    #[test]
    fn a_phone_is_listed_once() {
        let folder = tempfile::tempdir().unwrap();
        let storage = Storage::at(folder.path());
        let devices = Devices::default()
            .with_phone(phone("a1", "Tablet"))
            .with_phone(phone("b2", "old name"))
            .with_phone(phone("b2", "Phone"));
        storage.save_devices(&devices).unwrap();
        let devices = storage.devices().unwrap();
        let names: Vec<_> = devices.phones.iter().map(|phone| &*phone.name).collect();
        assert_eq!(names, ["Phone", "Tablet"]);
        let fingerprint = "b2".repeat(32).parse().unwrap();
        assert_eq!(devices.phone(fingerprint).unwrap().name, "Phone");
        assert_eq!(devices.paired().len(), 2);
        assert_eq!(devices.without_phone(&"b2".repeat(32)).paired().len(), 1);
    }
}
