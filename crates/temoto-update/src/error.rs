//! Why there is no update.

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UpdateError {
    #[error("cannot reach GitHub for {what}: {reason}")]
    Network { what: String, reason: String },
    #[error("{0}")]
    NotARelease(String),
    #[error("the release is not signed by Temoto's key: {0}")]
    Unsigned(String),
    /// Maybe an older release passed off as this one.
    #[error("the release's signature is for {signed:?}, not {expected:?}")]
    WrongVersion { signed: String, expected: String },
    #[error("{0} is missing from the release's checksums")]
    Unlisted(String),
    #[error("{0} does not match its checksum")]
    Checksum(String),
    #[error("{0} is too large")]
    TooLarge(String),
    #[error("there is no Temoto for {0} computers")]
    NoBuild(String),
    #[error("Temoto {0} is installed already")]
    NotNewer(String),
    /// In the installer's own words.
    #[error("{0}")]
    Installer(String),
    #[error("the update broke off")]
    Interrupted,
}
