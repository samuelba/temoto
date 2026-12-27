//! Updates by running the new release's own `install.sh`. The script, and the archive that it
//! downloads, are checked against the release's signed checksums.

use std::io::{Read, Write as _};
use std::process::{Command, ExitStatus, Stdio};

use semver::Version;

use crate::verify::{RELEASE_KEY, Sums};
use crate::{AGENT, REPOSITORY, UpdateError, installed, off_the_runtime};

const LARGEST: u64 = 4 * 1024 * 1024;
const INSTALLER: &str = "install.sh";
const SUMS: &str = "SHA256SUMS";
const SIGNATURE: &str = "SHA256SUMS.minisig";

/// Installs a release, which also restarts the service. With `is_shown`, the installer talks to
/// the terminal.
pub async fn install(version: Version, is_shown: bool) -> Result<(), UpdateError> {
    off_the_runtime(move || {
        is_newer(&version, installed())?;
        let folder = format!("{REPOSITORY}/releases/download/v{version}");
        let download = |name: &str| fetch(&format!("{folder}/{name}"), name);
        let (script, archive) = verified(RELEASE_KEY, &version, download)?;
        run(&script, &version, &archive, is_shown)
    })
    .await
}

/// Another window or a terminal may have installed a later one meanwhile.
fn is_newer(version: &Version, installed: Option<Version>) -> Result<(), UpdateError> {
    match installed {
        Some(installed) if installed >= *version => {
            Err(UpdateError::NotNewer(installed.to_string()))
        }
        _ => Ok(()),
    }
}

/// The release's installer, and the checksum of the archive for this computer.
fn verified(
    key: &str,
    version: &Version,
    download: impl Fn(&str) -> Result<Vec<u8>, UpdateError>,
) -> Result<(Vec<u8>, String), UpdateError> {
    let archive = archive(version, std::env::consts::ARCH)?;
    let text = |name: &str| {
        String::from_utf8(download(name)?)
            .map_err(|_| UpdateError::Unsigned(format!("{name} is not text")))
    };
    let sums = Sums::verified(key, &text(SUMS)?, &text(SIGNATURE)?, version)?;
    let script = download(INSTALLER)?;
    sums.check(INSTALLER, &script)?;
    Ok((script, sums.of(&archive)?.to_owned()))
}

fn archive(version: &Version, arch: &str) -> Result<String, UpdateError> {
    match arch {
        "x86_64" | "aarch64" => Ok(format!("temoto-{version}-{arch}-linux.tar.gz")),
        other => Err(UpdateError::NoBuild(other.to_owned())),
    }
}

/// The script comes in through a pipe, so that it never lies in a folder that others can write to.
fn run(script: &[u8], version: &Version, archive: &str, is_shown: bool) -> Result<(), UpdateError> {
    let failed = |error: std::io::Error| {
        UpdateError::Installer(format!("the installer does not run: {error}"))
    };
    let output = || {
        if is_shown {
            Stdio::inherit()
        } else {
            Stdio::piped()
        }
    };
    let mut child = installer(version, archive)
        .stdin(Stdio::piped())
        .stdout(output())
        .stderr(output())
        .spawn()
        .map_err(failed)?;
    // If the script ends early, how it ended says more than the broken pipe.
    let written = child.stdin.take().map(|mut stdin| stdin.write_all(script));
    let output = child.wait_with_output().map_err(failed)?;
    let said = String::from_utf8_lossy(&output.stderr);
    tracing::info!(status = %output.status, %said, "ran the installer");
    if !output.status.success() {
        return Err(UpdateError::Installer(reason(&said, output.status)));
    }
    written.transpose().map_err(failed)?;
    Ok(())
}

/// Without the variables that would let the script skip the download and its check, or uninstall.
fn installer(version: &Version, archive: &str) -> Command {
    let mut command = Command::new("sh");
    command
        .args(["-s", "--", "--force"])
        .env("TEMOTO_VERSION", version.to_string())
        .env("TEMOTO_SHA256", archive)
        .env_remove("TEMOTO_FROM")
        .env_remove("TEMOTO_UNINSTALL");
    command
}

/// The last thing the installer said, or else how it ended.
fn reason(said: &str, status: ExitStatus) -> String {
    let last = said.lines().rev().map(str::trim).find(|l| !l.is_empty());
    match last {
        Some(line) => line
            .strip_prefix("temoto install: ")
            .unwrap_or(line)
            .to_owned(),
        None => format!("the installer stopped ({status})"),
    }
}

fn fetch(url: &str, name: &str) -> Result<Vec<u8>, UpdateError> {
    let response = AGENT
        .get(url)
        .call()
        .map_err(|error| network(name, &error))?;
    read(response.into_body().into_reader(), name)
}

fn read(from: impl Read, name: &str) -> Result<Vec<u8>, UpdateError> {
    let mut content = Vec::new();
    from.take(LARGEST + 1)
        .read_to_end(&mut content)
        .map_err(|error| network(name, &error))?;
    if content.len() as u64 > LARGEST {
        return Err(UpdateError::TooLarge(name.to_owned()));
    }
    Ok(content)
}

fn network(name: &str, error: &dyn std::fmt::Display) -> UpdateError {
    UpdateError::Network {
        what: name.to_owned(),
        reason: error.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::ffi::OsStr;
    use std::os::unix::process::ExitStatusExt as _;

    use super::*;
    use crate::verify::tests::{TEST_KEY, TEST_SIGNATURE, TEST_SUMS};

    /// Only content when it is run the way the updater should.
    const SCRIPT: &str = r#"[ "$TEMOTO_VERSION $TEMOTO_SHA256 $*" = "1.2.3 bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb --force" ] && exit 0
echo "temoto install: called wrongly" >&2
exit 1
"#;
    const VERSION: Version = Version::new(1, 2, 3);

    fn release(name: &str) -> Result<Vec<u8>, UpdateError> {
        match name {
            SUMS => Ok(TEST_SUMS.into()),
            SIGNATURE => Ok(TEST_SIGNATURE.into()),
            INSTALLER => Ok(SCRIPT.into()),
            other => Err(UpdateError::Unlisted(other.to_owned())),
        }
    }

    #[test]
    fn a_signed_release_installs() {
        let (script, archive) = verified(TEST_KEY, &VERSION, release).unwrap();
        assert_eq!(archive, "b".repeat(64));
        assert_eq!(run(&script, &VERSION, &archive, false), Ok(()));
        assert_eq!(
            run(&script, &VERSION, "another", false),
            Err(UpdateError::Installer("called wrongly".to_owned()))
        );
    }

    #[test]
    fn a_changed_installer_is_never_run() {
        let changed = |name: &str| match name {
            INSTALLER => Ok(b"exit 0".to_vec()),
            other => release(other),
        };
        assert_eq!(
            verified(TEST_KEY, &VERSION, changed),
            Err(UpdateError::Checksum(INSTALLER.to_owned()))
        );
        let replayed = verified(TEST_KEY, &Version::new(1, 3, 0), release);
        assert!(matches!(replayed, Err(UpdateError::WrongVersion { .. })));
        let foreign = verified(RELEASE_KEY, &VERSION, release);
        assert!(matches!(foreign, Err(UpdateError::Unsigned(_))));
    }

    #[test]
    fn it_never_goes_back() {
        assert_eq!(is_newer(&VERSION, None), Ok(()));
        assert_eq!(is_newer(&VERSION, Some(Version::new(1, 2, 2))), Ok(()));
        for installed in [VERSION, Version::new(1, 10, 0)] {
            let refused = is_newer(&VERSION, Some(installed.clone()));
            assert_eq!(refused, Err(UpdateError::NotNewer(installed.to_string())));
        }
    }

    #[test]
    fn nothing_leads_around_the_check() {
        let command = installer(&VERSION, "abc");
        let variables: BTreeMap<_, _> = command.get_envs().collect();
        for removed in ["TEMOTO_FROM", "TEMOTO_UNINSTALL"] {
            assert_eq!(variables[OsStr::new(removed)], None);
        }
    }

    #[test]
    fn a_failure_is_told_in_the_installers_words() {
        let failed = ExitStatus::from_raw(256);
        assert_eq!(
            reason("a\ntemoto install: no space\n\n", failed),
            "no space"
        );
        assert!(reason("", failed).starts_with("the installer stopped"));
    }

    #[test]
    fn large_downloads_are_refused_not_cut() {
        let zeros = |length| std::io::repeat(0).take(length);
        assert_eq!(read(zeros(LARGEST), "a").unwrap().len() as u64, LARGEST);
        let refused = read(zeros(LARGEST + 1), "a");
        assert_eq!(refused, Err(UpdateError::TooLarge("a".to_owned())));
    }

    #[test]
    fn the_archive_is_for_this_computer() {
        assert_eq!(
            archive(&VERSION, "aarch64").unwrap(),
            "temoto-1.2.3-aarch64-linux.tar.gz"
        );
        assert!(matches!(
            archive(&VERSION, "riscv64"),
            Err(UpdateError::NoBuild(_))
        ));
    }
}
