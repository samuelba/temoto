//! The icons that websites showed when they were last asked.

use std::io;
use std::path::PathBuf;
use std::time::Duration;

use sha2::{Digest as _, Sha256};
use temoto_deck::IconSource;
use temoto_protocol::Hex;
use temoto_system::icons::{Icon, IconError, Icons};

use crate::storage::store;

/// One PNG file for every website, which the service writes and the editor reads too.
#[derive(Debug, Clone)]
pub struct WebsiteIcons {
    folder: PathBuf,
}

impl WebsiteIcons {
    pub fn at(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn read(&self, origin: &str) -> Option<Vec<u8>> {
        store::bytes(&self.file(origin))
            .inspect_err(|error| tracing::warn!(%error, "cannot read an icon"))
            .ok()?
    }

    pub fn save(&self, origin: &str, png: &[u8]) -> io::Result<()> {
        store::write(&self.file(origin), png)
    }

    /// How long ago the icon was saved.
    pub fn age(&self, origin: &str) -> Option<Duration> {
        let saved = std::fs::metadata(self.file(origin)).ok()?.modified().ok()?;
        // A clock that was set back makes it new.
        Some(saved.elapsed().unwrap_or_default())
    }

    /// Draws any icon. A website without its own gets the one for all.
    pub fn draw(&self, icons: &Icons, source: &IconSource) -> Result<Icon, IconError> {
        let own = match source {
            IconSource::Website(origin) => self.read(origin),
            _ => None,
        };
        match own {
            Some(png) => Ok(Icon { png, tint: false }),
            None => icons.draw(source),
        }
    }

    fn file(&self, origin: &str) -> PathBuf {
        let name = Hex(Sha256::digest(origin).into());
        self.folder.join(format!("{name}.png"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_website_has_a_globe_until_it_has_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let websites = WebsiteIcons::at(folder.path().join("websites"));
        let origin = "https://example.com/../a";
        let icons = Icons::of_desktop();
        let draw = || {
            let source = IconSource::Website(origin.to_owned());
            websites.draw(&icons, &source).unwrap()
        };
        assert!(draw().tint);
        assert_eq!(websites.age(origin), None);
        websites.save(origin, b"png").unwrap();
        let own = Icon {
            png: b"png".to_vec(),
            tint: false,
        };
        assert_eq!(draw(), own);
        assert!(websites.age(origin).unwrap() < Duration::from_secs(60));
        assert_eq!(websites.read("https://example.com"), None);
        let files = std::fs::read_dir(folder.path().join("websites")).unwrap();
        assert_eq!(files.count(), 1);
    }
}
