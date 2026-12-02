//! A composition written as a Lottie JSON file (spec MO22.4): `fc_core::export::lottie` builds the file from the
//! evaluator's frames, and this module draws the pictures it asks for (texts, icons, images, paint Lottie shapes
//! can't carry) with [`crate::raster`] and writes the file.
//!
//! Pictures are drawn at [`PICTURE_DENSITY`] pixels per world unit × the render's scale, so they stay sharp on a
//! 2× screen. It blocks like the video renders: callers run it on a worker thread.

use crate::raster;
use fc_core::Document;
use fc_core::export::lottie::{self, LottieExport};
use fc_core::export::svg::ItemPicture;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

/// Pixels per world unit of a picture inside a Lottie file at scale 1: sharp on a 2× (retina) screen.
pub const PICTURE_DENSITY: f32 = 2.0;

/// Builds the Lottie file of composition `composition` (`Composition::id`) and writes it to `path`. `assets` is the
/// project's `assets/` folder (images the frame shows); `scale` multiplies the pictures' density.
pub fn write(
    doc: &Document,
    composition: fc_core::Id,
    scale: f32,
    assets: &Path,
    path: &Path,
) -> Result<LottieExport, String> {
    write_range(doc, composition, None, scale, assets, path)
}

/// The same for the stretch `span` of the composition (`None`: all of it); see `lottie::export_range`.
pub fn write_range(
    doc: &Document,
    composition: fc_core::Id,
    span: Option<fc_core::motion::markers::TimeSpan>,
    scale: f32,
    assets: &Path,
    path: &Path,
) -> Result<LottieExport, String> {
    let asset_cache: RefCell<HashMap<String, Option<Vec<u8>>>> = RefCell::new(HashMap::new());
    let read_asset = |id: &str| -> Option<Vec<u8>> {
        let mut cache = asset_cache.borrow_mut();
        let bytes =
            cache.entry(id.to_owned()).or_insert_with(|| std::fs::read(fc_core::assets::asset_path(assets, id)).ok());
        bytes.clone()
    };
    let density = PICTURE_DENSITY * scale;
    let mut draw = |picture: &ItemPicture| draw_picture(picture, density);
    let export =
        lottie::export_range(doc, composition, span, &read_asset, &mut draw).map_err(|error| error.to_string())?;
    std::fs::write(path, &export.json).map_err(|error| format!("can't write {}: {error}", path.display()))?;
    Ok(export)
}

/// The picture as PNG bytes, `density` pixels per world unit (less if it would pass the raster's pixel budget).
fn draw_picture(picture: &ItemPicture, density: f32) -> Result<Vec<u8>, String> {
    let mut density = density;
    let pixels = picture.size.x * picture.size.y * density * density;
    if pixels > raster::MAX_PIXELS {
        density *= (raster::MAX_PIXELS / pixels).sqrt();
    }
    // Rounded down, so a picture scaled to the budget stays inside it.
    let width = (picture.size.x * density).floor().max(1.0) as u32;
    let height = (picture.size.y * density).floor().max(1.0) as u32;
    let pixmap = raster::pixels(&picture.svg, picture.size, width, height)?;
    pixmap.encode_png().map_err(|error| format!("PNG encoding failed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::math::v2;

    #[test]
    fn a_picture_is_drawn_at_twice_its_size_and_a_huge_one_fits_the_pixel_budget() {
        let svg = concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="4" viewBox="-5 -2 10 4">"#,
            r#"<rect x="-5" y="-2" width="10" height="4"/></svg>"#
        );
        let png = draw_picture(&ItemPicture { svg: svg.into(), size: v2(10.0, 4.0) }, 2.0).unwrap();
        // The PNG header's width and height.
        assert_eq!((&png[16..20], &png[20..24]), (&[0, 0, 0, 20][..], &[0, 0, 0, 8][..]));
        let huge = draw_picture(&ItemPicture { svg: svg.into(), size: v2(3_000.0, 3_000.0) }, 2.0);
        assert!(huge.is_ok(), "scaled down to the budget instead of refused");
    }
}
