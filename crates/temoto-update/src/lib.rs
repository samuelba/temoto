//! Looks up the latest release on GitHub, and updates an install made by `install.sh`.

mod error;
mod install;
mod verify;

use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime};

pub use semver::Version;
use serde::Deserialize;

pub use error::UpdateError;
pub use install::install;

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const GITHUB: &str = "https://github.com/";
const USER_AGENT: &str = concat!("temoto/", env!("CARGO_PKG_VERSION"));
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const NOT_FOUND: u16 = 404;
/// What `install.sh` writes, in the data folder: `method=script` and `version=<installed>`.
const MARKER: &str = "temoto/install-method";
const LOOK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// One agent for all requests, so that the downloads of an update share their connections.
static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(REQUEST_TIMEOUT))
        .https_only(true)
        .user_agent(USER_AGENT)
        .build()
        .into()
});

/// The version of this build.
pub fn current() -> Version {
    Version::parse(env!("CARGO_PKG_VERSION")).expect("Cargo only takes valid versions")
}

/// Where a release tells what is new.
pub fn page(version: &Version) -> String {
    format!("{REPOSITORY}/releases/tag/v{version}")
}

/// Whether it is time to look again, by the wall clock: a timer stands still while the computer
/// sleeps.
pub fn is_due(last: Option<SystemTime>, now: SystemTime) -> bool {
    last.is_none_or(|last| {
        // A clock that was set back must not stop the looking.
        now.duration_since(last)
            .map_or(true, |passed| passed >= LOOK_EVERY)
    })
}

/// Asks GitHub for a release that is newer than this build.
pub async fn look() -> Result<Option<Version>, UpdateError> {
    off_the_runtime(|| match latest()? {
        Some(latest) => newer_than(&current(), &latest),
        None => Ok(None),
    })
    .await
}

/// What matters here of GitHub's answer.
#[derive(Debug, Deserialize)]
struct Latest {
    tag_name: String,
}

/// Nothing if there is no release yet.
fn latest() -> Result<Option<Latest>, UpdateError> {
    let url = api(REPOSITORY).ok_or_else(|| {
        UpdateError::NotARelease(format!("the repository {REPOSITORY} is not on GitHub"))
    })?;
    let answer = AGENT
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut response| response.body_mut().read_json());
    match answer {
        Ok(latest) => Ok(Some(latest)),
        Err(ureq::Error::StatusCode(NOT_FOUND)) => Ok(None),
        Err(ureq::Error::Json(error)) => Err(UpdateError::NotARelease(format!(
            "GitHub's answer is not a release: {error}"
        ))),
        Err(error) => Err(UpdateError::Network {
            what: "the latest release".to_owned(),
            reason: error.to_string(),
        }),
    }
}

/// Where GitHub tells the latest release of `https://github.com/OWNER/REPO`.
fn api(repository: &str) -> Option<String> {
    let path = repository.strip_prefix(GITHUB)?.trim_end_matches('/');
    let (owner, repo) = path.split_once('/')?;
    let is_name = |part: &str| {
        let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
        !part.is_empty() && part.chars().all(is_plain)
    };
    (is_name(owner) && is_name(repo))
        .then(|| format!("https://api.github.com/repos/{owner}/{repo}/releases/latest"))
}

fn newer_than(current: &Version, latest: &Latest) -> Result<Option<Version>, UpdateError> {
    let tag = &latest.tag_name;
    let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).map_err(|_| {
        UpdateError::NotARelease(format!("the release's tag {tag:?} is not a version"))
    })?;
    Ok((version > *current).then_some(version))
}

/// Runs network work where it may block.
async fn off_the_runtime<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, UpdateError> + Send + 'static,
) -> Result<T, UpdateError> {
    tokio::task::spawn_blocking(work)
        .await
        .unwrap_or_else(|error| {
            tracing::error!(%error, "the update work broke off");
            Err(UpdateError::Interrupted)
        })
}

/// Whether `install.sh` put this program in place, so that it can also update it. Anything else
/// came from a package or was built by hand.
pub fn is_by_script(program: &Path) -> bool {
    let Some(folders) = directories::BaseDirs::new() else {
        return false;
    };
    let Some(programs) = folders.executable_dir() else {
        return false;
    };
    marked("method").as_deref() == Some("script")
        && resolved(&programs.join("temoto")) == resolved(program)
}

/// What `install.sh` installed last, which may be newer than this running build.
fn installed() -> Option<Version> {
    marked("version")?.parse().ok()
}

fn marked(key: &str) -> Option<String> {
    let folders = directories::BaseDirs::new()?;
    let marker = std::fs::read_to_string(folders.data_dir().join(MARKER)).ok()?;
    value(&marker, key).map(str::to_owned)
}

fn value<'a>(marker: &'a str, key: &str) -> Option<&'a str> {
    marker
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .map(str::trim)
}

/// With links followed, as the path of a running program is.
fn resolved(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn newer(current: &str, tag: &str) -> Result<Option<Version>, UpdateError> {
        let latest = Latest {
            tag_name: tag.to_owned(),
        };
        newer_than(&Version::parse(current).unwrap(), &latest)
    }

    #[test]
    fn only_a_newer_release_counts() {
        assert_eq!(newer("0.2.0", "v0.3.0"), Ok(Some(Version::new(0, 3, 0))));
        assert_eq!(newer("0.9.0", "0.10.0"), Ok(Some(Version::new(0, 10, 0))));
        assert_eq!(newer("0.3.0", "v0.3.0"), Ok(None));
        assert_eq!(newer("0.3.0", "v0.2.9"), Ok(None));
        assert!(matches!(
            newer("0.3.0", "nightly"),
            Err(UpdateError::NotARelease(_))
        ));
    }

    #[test]
    fn the_addresses_come_from_the_repository() {
        assert_eq!(
            api("https://github.com/owner/repo/").as_deref(),
            Some("https://api.github.com/repos/owner/repo/releases/latest")
        );
        assert!(api(REPOSITORY).is_some());
        for odd in [
            "https://gitlab.com/owner/repo",
            "https://github.com/owner",
            "https://github.com/owner/re?po",
        ] {
            assert_eq!(api(odd), None);
        }
        let page = page(&Version::new(1, 2, 3));
        assert_eq!(page, format!("{REPOSITORY}/releases/tag/v1.2.3"));
    }

    #[test]
    fn it_looks_once_a_day() {
        let now = SystemTime::now();
        assert!(is_due(None, now));
        assert!(!is_due(Some(now), now));
        assert!(!is_due(Some(now - LOOK_EVERY / 2), now));
        assert!(is_due(Some(now - LOOK_EVERY), now));
        assert!(is_due(Some(now + LOOK_EVERY), now), "the clock was wrong");
    }

    #[test]
    fn the_marker_is_read() {
        let marker = "method=script\nversion=0.2.0\n";
        assert_eq!(value(marker, "method"), Some("script"));
        assert_eq!(value(marker, "version"), Some("0.2.0"));
        assert_eq!(value(marker, "vers"), None);
    }

    #[test]
    fn links_are_followed() {
        let folder = tempfile::tempdir().unwrap();
        let program = folder.path().join("temoto");
        std::fs::write(&program, "").unwrap();
        let link = folder.path().join("link");
        std::os::unix::fs::symlink(&program, &link).unwrap();
        assert_eq!(resolved(&link), resolved(&program));
        let missing = folder.path().join("missing");
        assert_eq!(resolved(&missing), missing);
        assert!(!is_by_script(&program));
    }

    #[tokio::test]
    async fn a_bug_in_the_work_is_an_error() {
        let broken = off_the_runtime::<()>(|| panic!("boom")).await;
        assert_eq!(broken, Err(UpdateError::Interrupted));
    }
}
