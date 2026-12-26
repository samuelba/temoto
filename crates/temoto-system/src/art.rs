//! Covers, small enough to send.

use std::path::PathBuf;
use std::time::Duration;

use tokio::sync::Semaphore;

use crate::picture::{self, MAX_FILE};

const FETCHED_WITHIN: Duration = Duration::from_secs(8);
/// Enough for a tile on a tablet.
const SIDE: u32 = 384;

/// A web page can change its cover all the time, and what was begun cannot be stopped.
static LOADING: Semaphore = Semaphore::const_new(2);

#[derive(Debug, thiserror::Error)]
pub enum ArtError {
    #[error("covers come from files and over https, not from {0:?}")]
    Unsupported(String),
    #[error("cannot read the cover: {0}")]
    Read(#[from] std::io::Error),
    #[error("cannot fetch the cover: {0}")]
    Fetch(Box<ureq::Error>),
    #[error("the cover is no picture: {0}")]
    Decode(#[from] image::ImageError),
    #[error("loading the cover was interrupted")]
    Interrupted,
}

/// Loads the cover a player named and returns it as a PNG file.
pub async fn load(url: String) -> Result<Vec<u8>, ArtError> {
    let turn = LOADING.acquire().await.map_err(|_| ArtError::Interrupted)?;
    tokio::task::spawn_blocking(move || {
        let _turn = turn;
        Ok(picture::shrink(&read(&url)?, SIDE)?)
    })
    .await
    .map_err(|_| ArtError::Interrupted)?
}

fn read(url: &str) -> Result<Vec<u8>, ArtError> {
    if url.starts_with("https://") {
        return fetch(url);
    }
    let path = file(url).ok_or_else(|| ArtError::Unsupported(url.chars().take(40).collect()))?;
    Ok(picture::read_file(&path)?)
}

fn fetch(url: &str) -> Result<Vec<u8>, ArtError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(FETCHED_WITHIN))
        .build()
        .into();
    agent
        .get(url)
        .call()
        .and_then(|mut response| {
            response
                .body_mut()
                .with_config()
                .limit(MAX_FILE)
                .read_to_vec()
        })
        .map_err(|error| ArtError::Fetch(Box::new(error)))
}

fn file(url: &str) -> Option<PathBuf> {
    let path = url.strip_prefix("file://")?;
    let path = path.strip_prefix("localhost").unwrap_or(path);
    let mut bytes = path.bytes();
    let mut decoded = Vec::with_capacity(path.len());
    while let Some(byte) = bytes.next() {
        decoded.push(if byte == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
        } else {
            byte
        });
    }
    let path = PathBuf::from(String::from_utf8(decoded).ok()?);
    path.is_absolute().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_large_cover_shrinks_and_keeps_its_shape() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("my cover.png");
        image::RgbImage::new(1000, 500).save(&path).unwrap();
        let url = format!("file://{}", path.display()).replace(' ', "%20");
        let cover = image::load_from_memory(&load(url).await.unwrap()).unwrap();
        assert_eq!((cover.width(), cover.height()), (SIDE, SIDE / 2));
    }

    #[tokio::test]
    async fn other_places_are_refused() {
        for url in ["http://example.com/a.png", "", "ftp://x", "file://relative"] {
            let refused = load(url.into()).await;
            assert!(matches!(refused, Err(ArtError::Unsupported(_))), "{url}");
        }
        let folder = load("file:///tmp".into()).await;
        assert!(matches!(folder, Err(ArtError::Read(_))));
    }

    #[test]
    fn escapes_are_understood() {
        assert_eq!(file("file:///a%20b"), Some("/a b".into()));
        assert_eq!(file("file://localhost/a"), Some("/a".into()));
        assert_eq!(file("file:///a%2"), None);
        assert_eq!(file("file:///a%zz"), None);
    }
}
