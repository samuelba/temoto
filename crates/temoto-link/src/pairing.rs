//! How a phone and a desktop that never met come to trust each other's certificates.
//!
//! With the QR code, the phone learns the desktop's fingerprint from the screen, and proves with
//! a one-time secret that it saw that screen.
//!
//! Without it, both show six digits made from both fingerprints and a nonce of each side.
//! Somebody in between has a different certificate on either connection, so the digits differ
//! unless they get to choose a nonce that makes them equal. They cannot: the phone commits to its
//! nonce before the desktop shows its own, which leaves one guess in a million. The desktop allows
//! one such guess each time the user opens pairing.

use std::fmt;
use std::net::IpAddr;

use rustls::crypto::aws_lc_rs;
use sha2::{Digest as _, Sha256};
use temoto_protocol::{Hex, Secret};

use crate::identity::Fingerprint;

/// The version of the QR code's content.
const OFFER: u8 = 1;

/// The six digits both screens show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Digits(u32);

impl fmt::Display for Digits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:06}", self.0)
    }
}

/// What the phone sends before it learns the desktop's nonce.
pub fn commitment(phone: Fingerprint, desktop: Fingerprint, phone_nonce: &Hex<32>) -> Hex<32> {
    hash(
        b"temoto pairing commitment 1",
        phone,
        desktop,
        &[phone_nonce],
    )
}

pub fn digits(
    phone: Fingerprint,
    desktop: Fingerprint,
    phone_nonce: &Hex<32>,
    desktop_nonce: &Hex<32>,
) -> Digits {
    let hash = hash(
        b"temoto pairing digits 1",
        phone,
        desktop,
        &[phone_nonce, desktop_nonce],
    );
    let (head, _) = hash.0.split_at(8);
    let number = head
        .iter()
        .fold(0_u64, |number, byte| number << 8 | u64::from(*byte));
    Digits(u32::try_from(number % 1_000_000).unwrap_or_default())
}

fn hash(purpose: &[u8], phone: Fingerprint, desktop: Fingerprint, nonces: &[&Hex<32>]) -> Hex<32> {
    let start = Sha256::new()
        .chain_update(purpose)
        .chain_update(phone.as_bytes())
        .chain_update(desktop.as_bytes());
    let whole = nonces
        .iter()
        .fold(start, |hash, nonce| hash.chain_update(nonce.0));
    Hex(whole.finalize().into())
}

#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("the system has no random numbers")]
pub struct NoRandomness;

pub(crate) fn random<const N: usize>() -> Result<Hex<N>, NoRandomness> {
    let mut bytes = [0; N];
    aws_lc_rs::default_provider()
        .secure_random
        .fill(&mut bytes)
        .map_err(|_| NoRandomness)?;
    Ok(Hex(bytes))
}

/// What the QR code says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub desktop: Fingerprint,
    pub secret: Secret,
    pub port: u16,
    pub addresses: Vec<IpAddr>,
}

impl Offer {
    /// The QR code's text. Contains the secret, so it belongs on the screen and nowhere else.
    pub fn to_uri(&self) -> String {
        let start = format!(
            "temoto://pair?v={OFFER}&desktop={}&secret={}&port={}",
            self.desktop, self.secret.0, self.port
        );
        self.addresses
            .iter()
            .fold(start, |uri, address| format!("{uri}&at={address}"))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn fingerprint(byte: &str) -> Fingerprint {
        byte.repeat(32).parse().unwrap()
    }

    /// The Android app's tests compute the same from the same fixture.
    #[test]
    fn pairing_matches_the_fixture() {
        let (phone, desktop) = (fingerprint("a1"), fingerprint("b2"));
        let (phone_nonce, desktop_nonce) = (Hex([3; 32]), Hex([4; 32]));
        let offer = Offer {
            desktop,
            secret: Secret(Hex([5; 16])),
            port: 47810,
            addresses: vec!["192.168.1.20".parse().unwrap(), "fd00::20".parse().unwrap()],
        };
        let computed = json!({
            "phone": phone.to_string(),
            "desktop": desktop.to_string(),
            "phone_nonce": phone_nonce,
            "desktop_nonce": desktop_nonce,
            "commitment": commitment(phone, desktop, &phone_nonce),
            "digits": digits(phone, desktop, &phone_nonce, &desktop_nonce).to_string(),
            "offer": offer.to_uri(),
        });
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../protocol/fixtures/pairing.json"
        );
        if std::env::var_os("UPDATE_FIXTURES").is_some() {
            let text = serde_json::to_string_pretty(&computed).unwrap() + "\n";
            std::fs::write(path, text).unwrap();
        }
        let saved: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(saved, computed);
    }

    #[test]
    fn every_input_changes_the_digits() {
        let (phone, desktop) = (fingerprint("a1"), fingerprint("b2"));
        let (one, two) = (Hex([1; 32]), Hex([2; 32]));
        let expected = digits(phone, desktop, &one, &two);
        for other in [
            digits(desktop, phone, &one, &two),
            digits(fingerprint("a3"), desktop, &one, &two),
            digits(phone, fingerprint("b3"), &one, &two),
            digits(phone, desktop, &two, &two),
            digits(phone, desktop, &one, &one),
        ] {
            assert_ne!(other, expected);
        }
    }

    #[test]
    fn digits_keep_their_leading_zeros() {
        assert_eq!(Digits(42).to_string(), "000042");
    }

    #[test]
    fn random_bytes_differ() {
        assert_ne!(random::<32>().unwrap(), random::<32>().unwrap());
    }

    #[test]
    fn an_offer_hides_its_secret_in_debug_output() {
        let offer = Offer {
            desktop: fingerprint("a1"),
            secret: Secret(Hex([0xcd; 16])),
            port: 1,
            addresses: vec![],
        };
        assert!(!format!("{offer:?}").contains("cdcd"));
    }
}
