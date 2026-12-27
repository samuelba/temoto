//! Reads and shrinks pictures that may come from anywhere.

use std::fs::File;
use std::io::{self, Cursor, Read as _};
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use image::{ImageError, ImageFormat, ImageReader, Limits, RgbaImage};

pub const MAX_FILE: u64 = 10 * 1024 * 1024;
const MAX_SIDE: u32 = 4096;
const MAX_MEMORY: u64 = 64 * 1024 * 1024;

/// A small file can take a lot of memory once decoded, so only one is at a time.
static DECODING: Mutex<()> = Mutex::new(());

/// The content of a file of at most [`MAX_FILE`] bytes.
pub fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    // Before opening it, as that would wait forever for a pipe.
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a file"));
    }
    let mut bytes = Vec::new();
    // Not every file tells its true length.
    File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(bytes)
}

/// A PNG file of the picture, no larger than `side` either way.
pub fn shrink(bytes: &[u8], side: u32) -> Result<Vec<u8>, ImageError> {
    png(&open(bytes, side)?)
}

/// The picture, no larger than `side` either way.
pub fn open(bytes: &[u8], side: u32) -> Result<RgbaImage, ImageError> {
    let _one = DECODING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_MEMORY);
    reader.limits(limits);
    let picture = reader.decode()?;
    let picture = if picture.width().max(picture.height()) > side {
        picture.thumbnail(side, side)
    } else {
        picture
    };
    Ok(picture.into_rgba8())
}

pub fn png(picture: &RgbaImage) -> Result<Vec<u8>, ImageError> {
    let mut png = Cursor::new(Vec::new());
    picture.write_to(&mut png, ImageFormat::Png)?;
    Ok(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encoded(picture: impl Into<image::DynamicImage>) -> Vec<u8> {
        let mut png = Cursor::new(Vec::new());
        picture.into().write_to(&mut png, ImageFormat::Png).unwrap();
        png.into_inner()
    }

    #[test]
    fn pictures_that_would_fill_the_memory_are_refused() {
        let long = encoded(image::GrayImage::new(MAX_SIDE + 1, 1));
        assert!(matches!(shrink(&long, 8), Err(ImageError::Limits(_))));
        let deep = encoded(image::ImageBuffer::<image::Rgb<u16>, _>::new(4000, 4000));
        assert!((deep.len() as u64) < MAX_FILE);
        assert!(matches!(shrink(&deep, 8), Err(ImageError::Limits(_))));
        let length = u32::try_from(long.len()).unwrap().to_le_bytes();
        let entry = [0, 0, 1, 0, 1, 0, 0, 1, 0, 0, 1, 0, 32, 0];
        let hidden = [&entry[..], &length, &22_u32.to_le_bytes(), &long].concat();
        assert!(matches!(shrink(&hidden, 8), Err(ImageError::Limits(_))));
    }

    #[test]
    fn only_files_of_a_sensible_size_are_read() {
        let folder = tempfile::tempdir().unwrap();
        let large = folder.path().join("large");
        File::create(&large).unwrap().set_len(MAX_FILE + 1).unwrap();
        let kind = |path: &Path| read_file(path).unwrap_err().kind();
        assert_eq!(kind(&large), io::ErrorKind::FileTooLarge);
        assert_eq!(kind(folder.path()), io::ErrorKind::InvalidInput);
        assert_eq!(kind(Path::new("/dev/zero")), io::ErrorKind::InvalidInput);
    }
}
