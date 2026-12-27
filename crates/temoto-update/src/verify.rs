//! The checksums of a release, trusted once their signature is that of the release key.

use std::collections::BTreeMap;

use minisign_verify::{PublicKey, Signature};
use semver::Version;
use sha2::{Digest as _, Sha256};

use crate::UpdateError;

/// The second line of packaging/minisign.pub. CI checks that the two are the same.
pub const RELEASE_KEY: &str = "RWQ7casNJPIgREgg/fKE+wJ9/nCtxx8zeOnf/aJZoMqC/Jc2MfXoEEoS";

/// By file name. The signature also names the version, so the checksums of an older release
/// cannot stand in for those of a newer one.
#[derive(Debug)]
pub struct Sums(BTreeMap<String, String>);

impl Sums {
    pub fn verified(
        key: &str,
        sums: &str,
        signature: &str,
        version: &Version,
    ) -> Result<Self, UpdateError> {
        let unsigned = |error: minisign_verify::Error| UpdateError::Unsigned(error.to_string());
        let key = PublicKey::from_base64(key).map_err(unsigned)?;
        let signature = Signature::decode(signature).map_err(unsigned)?;
        key.verify(sums.as_bytes(), &signature, false)
            .map_err(unsigned)?;
        let expected = format!("temoto {version}");
        if signature.trusted_comment() != expected {
            return Err(UpdateError::WrongVersion {
                signed: signature.trusted_comment().to_owned(),
                expected,
            });
        }
        Ok(Self(parse(sums)))
    }

    pub fn of(&self, name: &str) -> Result<&str, UpdateError> {
        self.0
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| UpdateError::Unlisted(name.to_owned()))
    }

    pub fn check(&self, name: &str, content: &[u8]) -> Result<(), UpdateError> {
        if sha256(content) == self.of(name)? {
            Ok(())
        } else {
            Err(UpdateError::Checksum(name.to_owned()))
        }
    }
}

/// Lines of `sha256sum`: the checksum, a space, a space or `*`, and the name.
fn parse(sums: &str) -> BTreeMap<String, String> {
    let entry = |line: &str| {
        let (sum, name) = line.split_once(' ')?;
        let name = name.strip_prefix([' ', '*'])?;
        let is_sum = sum.len() == 64 && sum.bytes().all(|byte| byte.is_ascii_hexdigit());
        is_sum.then(|| (name.to_owned(), sum.to_ascii_lowercase()))
    };
    sums.lines().filter_map(entry).collect()
}

fn sha256(content: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = Sha256::digest(content);
    digest
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Made for these tests with `minisign -G -E`, and thrown away.
    pub const TEST_KEY: &str = "RWTPX2a7rESoc4KjxcsfY5mj5GZLH5nJQ5yKCijbIkrBLm622f7VAtud";
    pub const TEST_SUMS: &str = "\
698a6c074f934da803c6812ad6c990ae857371bc917938ff10eae4f197362307  install.sh
bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb  temoto-1.2.3-aarch64-linux.tar.gz
bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb  temoto-1.2.3-x86_64-linux.tar.gz
";
    pub const TEST_SIGNATURE: &str = "\
untrusted comment: signature from minisign secret key
RUTPX2a7rESoc76cXBqGwKaKpoDkuUnzHPMvIPJ8CuBUTG2AXNx+BYxv/n7MbZixEbfbsuWSCs2G71rm+xODARlYlFAicH1lDAg=
trusted comment: temoto 1.2.3
7eknmTzMlVbzzV7yb8Waszq+HQepH/O4fvrCxkWwlb2XJcb6LLTymegmSChNcGOF3re+Bkk1HgfuQqzladwmCw==
";

    #[test]
    fn the_release_key_is_that_of_the_repository() {
        let file = include_str!("../../../packaging/minisign.pub");
        assert_eq!(file.lines().nth(1), Some(RELEASE_KEY));
        assert!(PublicKey::from_base64(RELEASE_KEY).is_ok());
    }

    #[test]
    fn signed_checksums_count_for_their_version() {
        let version = Version::new(1, 2, 3);
        let sums = Sums::verified(TEST_KEY, TEST_SUMS, TEST_SIGNATURE, &version).unwrap();
        assert_eq!(
            sums.of("temoto-1.2.3-x86_64-linux.tar.gz").unwrap(),
            "b".repeat(64)
        );
        assert_eq!(
            sums.check("install.sh", b"echo hi"),
            Err(UpdateError::Checksum("install.sh".to_owned()))
        );
        assert_eq!(
            sums.of("missing"),
            Err(UpdateError::Unlisted("missing".to_owned()))
        );
        let newer = Version::new(1, 2, 4);
        assert_eq!(
            Sums::verified(TEST_KEY, TEST_SUMS, TEST_SIGNATURE, &newer).unwrap_err(),
            UpdateError::WrongVersion {
                signed: "temoto 1.2.3".to_owned(),
                expected: "temoto 1.2.4".to_owned(),
            }
        );
    }

    #[test]
    fn anything_else_is_not_signed() {
        let version = Version::new(1, 2, 3);
        let changed = TEST_SUMS.replace("install.sh", "install.sh.evil");
        let renamed = TEST_SIGNATURE.replace("temoto 1.2.3", "temoto 1.2.4");
        for (key, sums, signature) in [
            (RELEASE_KEY, TEST_SUMS, TEST_SIGNATURE),
            (TEST_KEY, &changed, TEST_SIGNATURE),
            (TEST_KEY, TEST_SUMS, &renamed),
            (TEST_KEY, TEST_SUMS, ""),
        ] {
            let refused = Sums::verified(key, sums, signature, &version);
            assert!(matches!(refused, Err(UpdateError::Unsigned(_))));
        }
    }

    #[test]
    fn only_checksum_lines_are_read() {
        let sum = "A".repeat(64);
        let sums = parse(&format!(
            "{sum}  a\n{sum} *b\n{sum}\nnot a line\n{}  c\n",
            "b".repeat(10)
        ));
        let names: Vec<_> = sums.keys().map(String::as_str).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(sums["b"], sum.to_lowercase());
        assert_eq!(
            sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
