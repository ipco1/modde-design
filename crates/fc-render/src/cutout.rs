//! "Remove background" for an image card (DR5.5.6), the part that reads and writes files: the picture of an asset is
//! decoded, [`fc_core::cutout`] makes its plain background transparent, and the result is stored in `assets/` as a
//! PNG. The app's worker (`import/cutout.rs`) and the MCP tool `image_remove_background` both call
//! [`cut_out_asset`]; the card takes the new file with `ImageCommand::RemoveBackground`.

use fc_core::assets::{self, ImportedAsset};
use fc_core::cutout::{self, Cutout};
use std::io::Cursor;
use std::path::Path;

/// A finished cut.
pub struct CutAsset {
    /// The cut-out file, stored in the project's `assets/`.
    pub asset: ImportedAsset,
    /// What the cut did.
    pub cut: Cutout,
    /// The cut-out as PNG bytes (the file's content), for a look at it.
    pub png: Vec<u8>,
}

/// File extensions of the pictures this reads (the formats the app decodes with the `image` crate).
const READABLE_EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// Makes the plain background of the picture `asset` (a file name in `assets_dir`) transparent and stores the result
/// as a new asset. `tolerance` is how far each colour channel may be from the background colour (see
/// [`fc_core::cutout`]). Blocking: runs on a worker. The original file is not touched. The error says why the picture
/// can't be cut, in words for the user or the agent.
pub fn cut_out_asset(assets_dir: &Path, asset: &str, tolerance: u8) -> Result<CutAsset, String> {
    let extension = asset.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    if !READABLE_EXTENSIONS.contains(&extension.as_str()) {
        return Err(format!("only PNG, JPEG and WebP pictures can be cut out, not {asset}"));
    }
    let path = assets::asset_path(assets_dir, asset);
    // The header gives the size, so a picture too big to cut is refused before it is decoded into memory.
    let (width, height) = image::image_dimensions(&path).map_err(|error| format!("can't read {asset}: {error}"))?;
    let pixels = u64::from(width) * u64::from(height);
    if pixels > cutout::MAX_PIXELS as u64 {
        return Err(cutout::CutoutError::TooLarge.to_string());
    }
    let mut rgba = image::open(&path).map_err(|error| format!("can't read {asset}: {error}"))?.into_rgba8();
    let cut = cutout::remove_plain_background(&mut rgba, width as usize, height as usize, tolerance)
        .map_err(|error| error.to_string())?;
    let mut png = Vec::new();
    rgba.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|error| format!("can't write the cut-out: {error}"))?;
    let stored = assets::import_bytes(assets_dir, &png, "png", "cut-out.png").map_err(|error| error.to_string())?;
    Ok(CutAsset { asset: stored, cut, png })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::MediaKind;

    /// A project's assets folder with a `size` × `size` picture of `colour` and, in the middle, a disc of `disc`.
    fn assets_with_a_disc(colour: [u8; 4], disc: [u8; 4], size: u32) -> (tempfile::TempDir, String) {
        let folder = tempfile::tempdir().unwrap();
        let middle = (size as f32 - 1.0) / 2.0;
        let picture = image::RgbaImage::from_fn(size, size, |x, y| {
            let distance = ((x as f32 - middle).powi(2) + (y as f32 - middle).powi(2)).sqrt();
            image::Rgba(if distance <= size as f32 / 4.0 { disc } else { colour })
        });
        let mut png = Vec::new();
        picture.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let stored = assets::import_bytes(folder.path(), &png, "png", "disc.png").unwrap();
        (folder, stored.id)
    }

    #[test]
    fn a_cut_out_is_stored_as_a_new_png_asset_with_a_transparent_background_and_the_original_stays() {
        let (folder, original) = assets_with_a_disc([255; 4], [200, 30, 30, 255], 64);
        let cut = cut_out_asset(folder.path(), &original, cutout::DEFAULT_TOLERANCE).unwrap();
        assert_ne!(cut.asset.id, original);
        assert_eq!(cut.asset.kind, MediaKind::Image);
        assert!(assets::asset_path(folder.path(), &original).exists(), "the original file stays");
        let stored = image::open(assets::asset_path(folder.path(), &cut.asset.id)).unwrap().to_rgba8();
        assert_eq!(stored.dimensions(), (64, 64), "the same size, so the card's crop still fits");
        assert_eq!(stored.get_pixel(0, 0).0[3], 0);
        assert_eq!(stored.get_pixel(32, 32).0, [200, 30, 30, 255]);
        assert!(cut.cut.removed_share() > 0.5);
        assert_eq!(image::load_from_memory(&cut.png).unwrap().to_rgba8(), stored, "the bytes are the file's");
    }

    #[test]
    fn a_busy_picture_a_missing_file_and_a_picture_that_is_not_a_photo_format_say_why_they_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let noise = |x: u32, y: u32| image::Rgba([(x * 8) as u8, (y * 8) as u8, (x * y) as u8, 255]);
        let noisy = image::RgbaImage::from_fn(32, 32, noise);
        let mut png = Vec::new();
        noisy.write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let busy = assets::import_bytes(folder.path(), &png, "png", "busy.png").unwrap();
        let error = cut_out_asset(folder.path(), &busy.id, cutout::DEFAULT_TOLERANCE).err().unwrap();
        assert!(error.contains("not one plain colour"), "{error}");
        let missing = cut_out_asset(folder.path(), "0000.png", 32).err().unwrap();
        assert!(missing.contains("can't read"), "{missing}");
        let gif = cut_out_asset(folder.path(), "anything.gif", 32).err().unwrap();
        assert!(gif.contains("only PNG, JPEG and WebP"), "{gif}");
        let svg = cut_out_asset(folder.path(), "drawing.svg", 32).err().unwrap();
        assert!(svg.contains("only PNG, JPEG and WebP"), "{svg}");
        let count = std::fs::read_dir(folder.path()).unwrap().count();
        assert_eq!(count, 1, "a refused cut stores nothing");
    }

    #[test]
    fn a_jpeg_is_cut_too() {
        let folder = tempfile::tempdir().unwrap();
        let picture = image::RgbImage::from_fn(48, 48, |x, y| {
            let is_disc = (x as f32 - 23.5).hypot(y as f32 - 23.5) <= 10.0;
            image::Rgb(if is_disc { [200, 30, 30] } else { [250, 250, 250] })
        });
        let mut jpeg = Vec::new();
        picture.write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg).unwrap();
        let stored = assets::import_bytes(folder.path(), &jpeg, "jpg", "photo.jpg").unwrap();
        let cut = cut_out_asset(folder.path(), &stored.id, cutout::DEFAULT_TOLERANCE).unwrap();
        assert!(cut.cut.removed_share() > 0.7, "{}", cut.cut.removed_share());
    }
}
