//! The long-lived certificate a side shows, and the fingerprint the other side remembers.

use std::fmt;
use std::str::FromStr;

use rcgen::{CertificateParams, DnType, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::pki_types::pem::PemObject as _;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use sha2::{Digest as _, Sha256};

#[derive(Debug, thiserror::Error)]
pub enum IdentityError {
    #[error("cannot create a certificate: {0}")]
    Generate(#[from] rcgen::Error),
    #[error("cannot read the saved certificate: {0}")]
    Parse(#[from] rustls::pki_types::pem::Error),
}

/// SHA-256 of a certificate, by which a paired device is known.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Fingerprint([u8; 32]);

impl Fingerprint {
    pub fn of(certificate: &CertificateDer<'_>) -> Self {
        Self(Sha256::digest(certificate.as_ref()).into())
    }

    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint({self})")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("a fingerprint is 64 hexadecimal digits")]
pub struct BadFingerprint;

impl FromStr for Fingerprint {
    type Err = BadFingerprint;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        if text.len() != 64 || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(BadFingerprint);
        }
        let mut bytes = [0; 32];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .map_err(|_| BadFingerprint)?;
        }
        Ok(Self(bytes))
    }
}

/// A certificate with its private key.
pub struct Identity {
    certificate: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
}

impl fmt::Debug for Identity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Identity")
            .field("fingerprint", &self.fingerprint())
            .finish_non_exhaustive()
    }
}

/// An identity as text, to save. `key` is secret.
pub struct IdentityPem {
    pub certificate: String,
    pub key: String,
}

impl fmt::Debug for IdentityPem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IdentityPem").finish_non_exhaustive()
    }
}

impl Identity {
    /// A new self-signed identity. Nobody checks its dates or names, only its fingerprint. The
    /// key is P-256, which Android's keystore can hold too.
    pub fn generate() -> Result<(Self, IdentityPem), IdentityError> {
        let key = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)?;
        let mut params = CertificateParams::new(vec!["temoto".to_owned()])?;
        params.distinguished_name.push(DnType::CommonName, "Temoto");
        let pem = IdentityPem {
            certificate: params.self_signed(&key)?.pem(),
            key: key.serialize_pem(),
        };
        Ok((Self::from_pem(&pem)?, pem))
    }

    pub fn from_pem(pem: &IdentityPem) -> Result<Self, IdentityError> {
        Ok(Self {
            certificate: CertificateDer::from_pem_slice(pem.certificate.as_bytes())?,
            key: PrivateKeyDer::from_pem_slice(pem.key.as_bytes())?,
        })
    }

    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint::of(&self.certificate)
    }

    pub(crate) fn chain(&self) -> Vec<CertificateDer<'static>> {
        vec![self.certificate.clone()]
    }

    pub(crate) fn key(&self) -> PrivateKeyDer<'static> {
        self.key.clone_key()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_survives_being_saved() {
        let (identity, pem) = Identity::generate().unwrap();
        let loaded = Identity::from_pem(&pem).unwrap();
        assert_eq!(identity.fingerprint(), loaded.fingerprint());
        let (other, _) = Identity::generate().unwrap();
        assert_ne!(identity.fingerprint(), other.fingerprint());
    }

    #[test]
    fn fingerprints_read_back_and_odd_ones_are_refused() {
        let (identity, _) = Identity::generate().unwrap();
        let fingerprint = identity.fingerprint();
        assert_eq!(fingerprint.to_string().parse(), Ok(fingerprint));
        for odd in ["", "ab", &"g".repeat(64), &"é".repeat(32)] {
            assert_eq!(odd.parse::<Fingerprint>(), Err(BadFingerprint), "{odd}");
        }
    }

    #[test]
    fn secrets_stay_out_of_debug_output() {
        let (identity, pem) = Identity::generate().unwrap();
        for shown in [format!("{identity:?}"), format!("{pem:?}")] {
            assert!(!shown.contains("PRIVATE"), "{shown}");
        }
    }
}
