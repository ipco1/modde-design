//! A frame's export presets (K1.4) as files: each preset of `Frame::exports` is a PNG at its scale, or the frame's
//! SVG. The app's Export section ("Export Home") and the `frame_export_files` tool both call [`render`], so they write the
//! same bytes. Reads the board; writing the files is the caller's.

use fc_core::export::assets_list::ExportAsset;
use fc_core::export::preset::{ExportFormat, ExportPreset};
use fc_core::export::svg::SkippedItem;
use fc_core::kinds::frame::Frame;
use fc_core::{Document, Id, ItemKind};
use std::path::Path;

/// One file a preset makes.
pub struct PresetFile {
    pub file_name: String,
    pub bytes: Vec<u8>,
    /// Pixels for a PNG; the frame's size in world units for an SVG.
    pub width: u32,
    pub height: u32,
}

/// What [`render`] made.
pub struct PresetFiles {
    pub files: Vec<PresetFile>,
    /// Layers that have no picture form, from every file (once each).
    pub skipped: Vec<SkippedItem>,
}

/// The presets of the frame `frame`, rendered. Fails when the item isn't a frame or has no presets.
pub fn render(doc: &Document, frame: Id, assets_dir: &Path) -> Result<PresetFiles, String> {
    let item = doc.item(frame).ok_or_else(|| format!("item {frame} does not exist on this board"))?;
    let ItemKind::Frame(Frame { exports, .. }) = &item.kind else {
        return Err(format!("item {frame} is not a frame, section or slice"));
    };
    if exports.is_empty() {
        return Err(format!("{} has no export presets; add some with frame_exports", item.name));
    }
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(assets_dir, id)).ok();
    let mut made = PresetFiles { files: Vec::new(), skipped: Vec::new() };
    for preset in exports {
        let file_name = preset.file_name(&item.name);
        let (bytes, width, height, skipped) = one(doc, frame, preset, assets_dir, &read_asset)?;
        for skip in skipped {
            if !made.skipped.contains(&skip) {
                made.skipped.push(skip);
            }
        }
        made.files.push(PresetFile { file_name, bytes, width, height });
    }
    Ok(made)
}

/// The files of a frame's "export assets" list (K1.4): each layer of `assets` rendered by every preset in `presets`
/// that applies to it (`ExportAsset::presets`), named after the layer's `file_stem`. A layer that can't be drawn is
/// reported in `skipped` and the others still come out.
pub fn render_assets(
    doc: &Document,
    assets: &[ExportAsset],
    presets: &[ExportPreset],
    assets_dir: &Path,
) -> Result<PresetFiles, String> {
    fc_core::export::preset::check(presets).map_err(|error| error.0)?;
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(assets_dir, id)).ok();
    let mut made = PresetFiles { files: Vec::new(), skipped: Vec::new() };
    for asset in assets {
        for preset in asset.presets(presets) {
            match one(doc, asset.item, preset, assets_dir, &read_asset) {
                Ok((bytes, width, height, skipped)) => {
                    for skip in skipped {
                        if !made.skipped.contains(&skip) {
                            made.skipped.push(skip);
                        }
                    }
                    made.files.push(PresetFile { file_name: preset.file_name(&asset.file_stem), bytes, width, height });
                }
                Err(reason) => {
                    let skip = SkippedItem { item: asset.item, kind: asset.kind.label().to_owned(), reason };
                    if !made.skipped.contains(&skip) {
                        made.skipped.push(skip);
                    }
                }
            }
        }
    }
    Ok(made)
}

fn one(
    doc: &Document,
    frame: Id,
    preset: &ExportPreset,
    assets_dir: &Path,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<(Vec<u8>, u32, u32, Vec<SkippedItem>), String> {
    match preset.format {
        ExportFormat::Png => {
            let (png, skipped) = crate::raster::design_png(doc, &[frame], assets_dir, preset.scale)?;
            Ok((png.bytes, png.width, png.height, skipped))
        }
        ExportFormat::Svg => {
            let export = fc_core::export::svg::export(doc, &[frame], read_asset).map_err(|error| error.0)?;
            let (width, height) = (export.size.x.round() as u32, export.size.y.round() as u32);
            Ok((export.svg.into_bytes(), width, height, export.skipped))
        }
    }
}
