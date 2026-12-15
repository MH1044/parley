//! Photo preparation (docs/modules/12-photo-vocabulary-and-your-media.md; docs/PUBLIK-INTEGRATION.md
//! §7): the learner's photo is decoded, turned upright by its EXIF orientation, shrunk so its long
//! side is at most 1568 px (Lanczos3) and written again as a baseline JPEG from the raw pixels. A
//! fresh encoder writes no EXIF, XMP, IPTC or ICC block, so none of the original's metadata (where
//! the photo was taken, with what) survives into the request (invariant I13). The quality starts at
//! 85 and steps down by 10, to 45 at the lowest, until the file is under the limit, so its base64
//! form fits in a request of under 4,000,000 bytes (I10). The original file is only read.

use std::fmt;
use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader};

use crate::ai::sha256_hex;
use crate::error::{AppError, ErrorCode};

/// The longest side of a prepared photo, in pixels.
pub const PHOTO_LONG_SIDE: u32 = 1568;
/// The size a prepared photo must stay under: 2.9 MB, so 4 ÷ 3 of it in base64 is under 4 MB.
pub const PHOTO_LIMIT_BYTES: usize = 2_900_000;
/// The first JPEG quality tried, the step between tries and the lowest.
const QUALITY_FIRST: u8 = 85;
const QUALITY_STEP: u8 = 10;
const QUALITY_LOWEST: u8 = 45;

/// "This photo is too large to send."
pub const PHOTO_TOO_LARGE: &str = "This photo is too large to send.";
/// "Parley can't read this photo. It reads JPEG, PNG and WebP files."
pub const PHOTO_UNREADABLE: &str =
    "Parley can't read this photo. It reads JPEG, PNG and WebP files.";

/// A photo ready to send: the JPEG, its size in pixels and the SHA-256 (lowercase hex) of its
/// bytes, which is the cache key's input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreparedJpeg {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub sha256: String,
}

/// Why a photo could not be prepared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageError {
    /// The bytes are not a JPEG, PNG or WebP picture.
    Unreadable,
    /// Even the lowest quality does not fit the limit.
    TooLarge,
}

impl ImageError {
    pub fn message(self) -> &'static str {
        match self {
            ImageError::Unreadable => PHOTO_UNREADABLE,
            ImageError::TooLarge => PHOTO_TOO_LARGE,
        }
    }
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for ImageError {}

impl From<ImageError> for AppError {
    fn from(e: ImageError) -> Self {
        let code = match e {
            ImageError::Unreadable => ErrorCode::UnsupportedMedia,
            ImageError::TooLarge => ErrorCode::FileTooLarge,
        };
        AppError::new(code, e.message())
    }
}

/// Decodes `bytes`, applies the EXIF orientation, resizes so the long side is at most
/// [`PHOTO_LONG_SIDE`] (never enlarging) and encodes baseline JPEG from the raw pixels, from
/// quality 85 down by 10 (not below 45) until the result is under `limit_bytes`.
pub fn prepare_photo(bytes: &[u8], limit_bytes: usize) -> Result<PreparedJpeg, ImageError> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| ImageError::Unreadable)?;
    let mut decoder = reader.into_decoder().map_err(|_| ImageError::Unreadable)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| ImageError::Unreadable)?;
    picture.apply_orientation(orientation);
    if picture.width().max(picture.height()) > PHOTO_LONG_SIDE {
        picture = picture.resize(PHOTO_LONG_SIDE, PHOTO_LONG_SIDE, FilterType::Lanczos3);
    }
    // Raw RGB pixels: nothing of the original file but the picture itself goes into the encoder
    // (a transparent area becomes black, which a photograph does not have).
    let rgb = picture.to_rgb8();
    let (width, height) = (rgb.width(), rgb.height());
    let mut quality = QUALITY_FIRST;
    loop {
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, quality)
            .encode_image(&rgb)
            .map_err(|_| ImageError::Unreadable)?;
        if jpeg.len() < limit_bytes {
            let sha256 = sha256_hex(&jpeg);
            return Ok(PreparedJpeg {
                jpeg,
                width,
                height,
                sha256,
            });
        }
        if quality < QUALITY_LOWEST + QUALITY_STEP {
            return Err(ImageError::TooLarge);
        }
        quality -= QUALITY_STEP;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbImage::from_fn(width, height, |x, y| {
            image::Rgb([(x * 255 / width) as u8, (y * 255 / height) as u8, 128])
        });
        let mut png = Vec::new();
        DynamicImage::ImageRgb8(image)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png
    }

    #[test]
    fn a_big_picture_is_shrunk_to_the_long_side_and_a_small_one_is_kept() {
        let big = prepare_photo(&gradient(3200, 1600), PHOTO_LIMIT_BYTES).unwrap();
        assert_eq!((big.width, big.height), (1568, 784));
        assert_eq!(&big.jpeg[..2], &[0xff, 0xd8]);
        assert_eq!(big.sha256.len(), 64);
        let small = prepare_photo(&gradient(200, 100), PHOTO_LIMIT_BYTES).unwrap();
        assert_eq!((small.width, small.height), (200, 100));
    }

    #[test]
    fn bytes_that_are_not_a_picture_are_unreadable() {
        assert_eq!(
            prepare_photo(b"not a picture at all", PHOTO_LIMIT_BYTES).unwrap_err(),
            ImageError::Unreadable
        );
        assert_eq!(
            prepare_photo(&[], PHOTO_LIMIT_BYTES).unwrap_err(),
            ImageError::Unreadable
        );
    }

    #[test]
    fn a_limit_nothing_fits_under_is_too_large() {
        assert_eq!(
            prepare_photo(&gradient(400, 300), 100).unwrap_err(),
            ImageError::TooLarge
        );
        assert_eq!(
            ImageError::TooLarge.to_string(),
            "This photo is too large to send."
        );
    }
}
