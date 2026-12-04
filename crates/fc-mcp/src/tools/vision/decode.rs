//! Small copies of one file for the agent's eyes: a raster file decoded once, turned upright by its EXIF orientation,
//! shrunk and encoded (JPEG, or PNG when it has transparency); an SVG rasterized at the size; a video's poster, one
//! frame scaled by ffmpeg (`fc_render::poster`). A GIF or an animated WebP gives its first frame.
//!
//! A file is outside data: reads are capped, a decode has a memory limit, and a picture is never made bigger than
//! the file.

use crate::McpImage;
use fc_core::assets;
use fc_core::kinds::Crop;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageFormat};
use std::io::Cursor;
use std::path::Path;

/// The biggest side of a copy (pixels).
pub(super) const MAX_SIDE: u32 = 4096;

/// Biggest file a copy is made from (bytes). A bigger one is said to be too big, not read.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Memory one decode may use, and the biggest picture it may have in each direction (pixels).
const MAX_DECODE_BYTES: u64 = 192 * 1024 * 1024;

const MAX_DECODE_SIDE: u32 = 20_000;

/// A picture covering a box of `side` pixels is at most this many times `side` long: a panorama is not kept at
/// panorama length.
const MAX_LONG_SIDE_FACTOR: u32 = 4;

/// JPEG quality of pictures without transparency.
const JPEG_QUALITY: u8 = 85;

/// Whether shrinking a picture by this much or more can use the fast averaging `thumbnail`.
const FAST_SHRINK_FACTOR: u32 = 2;

/// A small copy of a file, encoded.
pub(super) struct SmallCopy {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    /// Its size in pixels.
    pub size: [u32; 2],
}

impl SmallCopy {
    pub fn into_image(self) -> McpImage {
        McpImage {
            data: crate::base64::encode(&self.bytes),
            mime_type: self.mime.to_owned(),
        }
    }

    pub(super) fn data_uri(&self) -> String {
        format!("data:{};base64,{}", self.mime, crate::base64::encode(&self.bytes))
    }
}

/// How a copy fits the side it is made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// Its longest side is the side: a picture looked at whole.
    Inside,
    /// Its shorter side is the side (its longest at most [`MAX_LONG_SIDE_FACTOR`] times that): a picture that fills
    /// a card, whatever the card's shape, without being drawn bigger than it was made.
    Covering,
}

// ------------------------------------------------------------------------------------------------- one file

/// A copy of the raster or SVG `bytes` of the file `asset`, `crop` (shares of its width and height) of it, shrunk to
/// `side`. A picture is never made bigger than the file.
pub(super) fn still_copy(
    bytes: &[u8],
    asset: &str,
    side: u32,
    shape: Shape,
    crop: Option<Crop>,
) -> Result<SmallCopy, String> {
    if asset.ends_with(".svg") {
        return svg_copy(bytes, side);
    }
    let decoded = decode(bytes)?;
    let cropped = match crop {
        Some(crop) => cropped(decoded, crop),
        None => decoded,
    };
    encode(&shrink(cropped, side, shape))
}

/// An SVG file drawn at `side` pixels on its longest side, as a PNG (an SVG has transparency).
fn svg_copy(bytes: &[u8], side: u32) -> Result<SmallCopy, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "the SVG is not UTF-8 text".to_owned())?;
    let [width, height] = fc_core::svg::size(text).ok_or("the SVG has no size")?;
    let size = fc_core::v2(width, height);
    let png = fc_render::png(text, size, side as f32 / width.max(height).max(1.0))?;
    Ok(SmallCopy {
        mime: "image/png",
        bytes: png.bytes,
        size: [png.width, png.height],
    })
}

/// Decodes a raster picture (a GIF or animated WebP gives its first frame), upright by its EXIF orientation, within
/// the memory and size limits.
fn decode(bytes: &[u8]) -> Result<DynamicImage, String> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| format!("can't read the image: {error}"))?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    limits.max_image_width = Some(MAX_DECODE_SIDE);
    limits.max_image_height = Some(MAX_DECODE_SIDE);
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|error| format!("can't decode the image: {error}"))?;
    let orientation = decoder.orientation().ok();
    let mut decoded =
        DynamicImage::from_decoder(decoder).map_err(|error| format!("can't decode the image: {error}"))?;
    if let Some(orientation) = orientation {
        decoded.apply_orientation(orientation);
    }
    Ok(decoded)
}

/// The part of `image` that `crop` (shares of its sides) keeps.
fn cropped(image: DynamicImage, crop: Crop) -> DynamicImage {
    let values = [crop.x, crop.y, crop.width, crop.height];
    if values.iter().any(|value| !value.is_finite()) {
        return image;
    }
    let (width, height) = (image.width() as f32, image.height() as f32);
    let left = (crop.x.clamp(0.0, 1.0) * width) as u32;
    let top = (crop.y.clamp(0.0, 1.0) * height) as u32;
    let kept_width = ((crop.width.clamp(0.0, 1.0) * width) as u32).clamp(1, image.width().saturating_sub(left).max(1));
    let kept_height =
        ((crop.height.clamp(0.0, 1.0) * height) as u32).clamp(1, image.height().saturating_sub(top).max(1));
    image.crop_imm(
        left.min(image.width().saturating_sub(1)),
        top.min(image.height().saturating_sub(1)),
        kept_width,
        kept_height,
    )
}

/// `image` made smaller to fit `side` as `shape` says; never made bigger.
fn shrink(image: DynamicImage, side: u32, shape: Shape) -> DynamicImage {
    let (width, height) = (image.width(), image.height());
    let side = side.clamp(1, MAX_SIDE);
    let (target_width, target_height) = match shape {
        Shape::Inside => fit_inside(width, height, side),
        Shape::Covering => fit_covering(width, height, side),
    };
    if target_width >= width && target_height >= height {
        return image;
    }
    if width.max(height) >= target_width.max(target_height).saturating_mul(FAST_SHRINK_FACTOR) {
        // The fast path averages the source pixels in one pass; a smaller reduction would alias, so it takes the
        // slower filter.
        return image.thumbnail_exact(target_width, target_height);
    }
    image.resize_exact(target_width, target_height, image::imageops::FilterType::Triangle)
}

/// The size of a `width` × `height` picture whose longest side is `side`.
fn fit_inside(width: u32, height: u32, side: u32) -> (u32, u32) {
    let longest = width.max(height).max(1);
    if longest <= side {
        return (width, height);
    }
    scaled(width, height, side as f64 / f64::from(longest))
}

/// The size of a `width` × `height` picture whose shorter side is `side`, its longest held to
/// [`MAX_LONG_SIDE_FACTOR`] times that.
fn fit_covering(width: u32, height: u32, side: u32) -> (u32, u32) {
    let shortest = width.min(height).max(1);
    let longest = width.max(height).max(1);
    let by_short_side = f64::from(side) / f64::from(shortest);
    let by_long_side = f64::from(side.saturating_mul(MAX_LONG_SIDE_FACTOR)) / f64::from(longest);
    let factor = by_short_side.min(by_long_side).min(1.0);
    scaled(width, height, factor)
}

fn scaled(width: u32, height: u32, factor: f64) -> (u32, u32) {
    let scale = |value: u32| ((f64::from(value) * factor).round() as u32).max(1);
    (scale(width), scale(height))
}

/// `image` as a JPEG, or as a PNG when some pixel isn't opaque (a JPEG would turn transparency black).
fn encode(image: &DynamicImage) -> Result<SmallCopy, String> {
    let size = [image.width(), image.height()];
    let mut bytes = Vec::new();
    let has_transparency = image.color().has_alpha() && image.to_rgba8().pixels().any(|pixel| pixel.0[3] != u8::MAX);
    if has_transparency {
        image
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .map_err(|error| error.to_string())?;
        return Ok(SmallCopy {
            mime: "image/png",
            bytes,
            size,
        });
    }
    let encoder = JpegEncoder::new_with_quality(&mut bytes, JPEG_QUALITY);
    image
        .to_rgb8()
        .write_with_encoder(encoder)
        .map_err(|error| error.to_string())?;
    Ok(SmallCopy {
        mime: "image/jpeg",
        bytes,
        size,
    })
}

/// A copy of encoded `bytes` no bigger than `side` on its longest side, as an MCP image.
pub(crate) fn small_copy(bytes: &[u8], side: u32) -> Result<(McpImage, [u32; 2]), String> {
    let copy = encode(&shrink(decode(bytes)?, side, Shape::Inside))?;
    let size = copy.size;
    Ok((copy.into_image(), size))
}

/// The poster of the video at `path`, or its frame at `at_ms`, no bigger than `side`.
pub(super) fn poster_copy(path: &Path, at_ms: Option<u64>, side: u32) -> Result<SmallCopy, String> {
    let bytes = fc_render::poster::video_frame(path, at_ms, side.clamp(1, MAX_SIDE))?;
    let size = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .map_or([0, 0], |(width, height)| [width, height]);
    Ok(SmallCopy {
        mime: "image/jpeg",
        bytes,
        size,
    })
}

/// Reads the file of `asset` in `assets_dir`, unless it is missing or over [`MAX_FILE_BYTES`].
pub(super) fn read_asset(assets_dir: &Path, asset: &str) -> Result<Vec<u8>, String> {
    fc_core::kinds::image::check_asset_id(asset).map_err(|error| error.to_string())?;
    let path = assets::asset_path(assets_dir, asset);
    let length = std::fs::metadata(&path)
        .map_err(|error| format!("can't read the file of {asset}: {error}"))?
        .len();
    if length > MAX_FILE_BYTES {
        return Err(format!(
            "the file of {asset} is {} MB, over the {} MB limit",
            length >> 20,
            MAX_FILE_BYTES >> 20
        ));
    }
    std::fs::read(&path).map_err(|error| format!("can't read the file of {asset}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_that_covers_a_card_keeps_its_shorter_side_and_a_whole_one_its_longer() {
        assert_eq!(fit_covering(2000, 1000, 100), (200, 100));
        assert_eq!(fit_covering(1000, 4000, 100), (100, 400));
        assert_eq!(fit_covering(10_000, 500, 100), (400, 20), "a panorama is held to four times the side");
        assert_eq!(fit_covering(50, 40, 100), (50, 40), "never bigger than the file");
        assert_eq!(fit_inside(2000, 1000, 100), (100, 50));
        assert_eq!(fit_inside(60, 30, 100), (60, 30));
    }

    #[test]
    fn a_picture_with_transparency_stays_a_png() {
        let mut image = image::RgbaImage::from_pixel(8, 8, image::Rgba([10, 20, 30, 255]));
        image.put_pixel(3, 3, image::Rgba([0, 0, 0, 0]));
        let copy = encode(&DynamicImage::ImageRgba8(image)).unwrap();
        assert_eq!(copy.mime, "image/png");
        let opaque = image::RgbaImage::from_pixel(8, 8, image::Rgba([10, 20, 30, 255]));
        let encoded = encode(&DynamicImage::ImageRgba8(opaque)).unwrap();
        assert_eq!(encoded.mime, "image/jpeg", "an opaque PNG photo is smaller as a JPEG");
    }
}
