//! File actions on a picture (DR5.5.7): replace it with another file, save a copy of the original, copy its path.
//! Saving a picture that has drawings stuck to its card bakes them in (DR5.17.6).
//!
//! The file dialogs block the frame while they are open, like the import's picker. Copying the file (and hashing
//! it, for Replace) runs on a thread; [`poll`] picks the result up on a later frame and sends the command.

use super::Target;
use crate::app::FrankApp;
use fc_core::assets::{self, ImportedAsset};
use fc_core::kinds::image::ImageReplace;
use fc_core::kinds::ImageCommand;
use fc_core::{AssetId, Command, ItemKind, MediaKind, project};
use std::path::PathBuf;
use std::thread::JoinHandle;
use crate::i18n::trf;

/// Image types the Replace picker offers for an image or GIF card.
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif", "svg"];
/// Video types the Replace picker offers for a video card.
const VIDEO_EXTENSIONS: &[&str] = &["mp4", "m4v", "mov", "webm", "mkv", "avi"];

/// A copy running on a thread.
pub struct FileJob {
    handle: JoinHandle<Finished>,
}

enum Finished {
    Replaced { target: Target, imported: Result<ImportedAsset, String> },
    Saved(Result<PathBuf, String>),
}

/// The file a target shows: a media card's asset, or one image of a stack.
pub fn asset_of(app: &FrankApp, target: Target) -> Option<(AssetId, MediaKind, String)> {
    let item = app.doc.item(target.item)?;
    match &item.kind {
        ItemKind::Media { asset, media } => Some((asset.clone(), *media, item.name.clone())),
        ItemKind::ImageStack(stack) => {
            let image = stack.images.get(target.index)?;
            Some((image.asset.clone(), image.media, image.name.clone()))
        }
        _ => None,
    }
}

/// Asks for a file and puts it in the card on a later frame.
pub fn replace(app: &mut FrankApp, target: Target) {
    let Some(item) = app.doc.item(target.item) else { return };
    let ItemKind::Media { media, .. } = &item.kind else {
        app.status = "Take the image out of the stack to replace it".into();
        return;
    };
    let (label, extensions) = match media {
        MediaKind::Video => ("Videos", VIDEO_EXTENSIONS),
        MediaKind::Image | MediaKind::Gif => ("Images", IMAGE_EXTENSIONS),
    };
    let Some(path) = rfd::FileDialog::new().add_filter(label, extensions).pick_file() else { return };
    let assets_dir = project::assets_dir(&app.root);
    let spawned = std::thread::Builder::new().name("fc-image-replace".into()).spawn(move || {
        let imported = assets::import_file(&assets_dir, &path).map_err(|e| e.to_string());
        Finished::Replaced { target, imported }
    });
    start(app, spawned);
}

/// Asks where to save a copy of the original file and copies it there on a thread. An image with drawings stuck to
/// its card (DR5.17.6) is saved as a PNG of the whole picture with the strokes baked in (`fc_render::drawn_image`,
/// the agent's `image_export`); GIFs, SVGs and videos are copied as they are.
pub fn download(app: &mut FrankApp, target: Target) {
    let Some((asset, _, name)) = asset_of(app, target) else { return };
    let drawn = drawn_copy(app, target, &asset);
    let file_name = match &drawn {
        Some(_) => drawn_name(&name, &asset),
        None => suggested_name(&name, &asset),
    };
    let dialog = rfd::FileDialog::new().set_file_name(file_name);
    let Some(destination) = dialog.save_file() else { return };
    let assets_dir = project::assets_dir(&app.root);
    let source = assets::asset_path(&assets_dir, &asset);
    let spawned = std::thread::Builder::new().name("fc-image-save".into()).spawn(move || {
        let saved = match drawn {
            Some(doc) => save_drawn(&doc, target.item, &assets_dir, &asset, &destination),
            None => std::fs::copy(&source, &destination).map(|_| ()).map_err(|e| e.to_string()),
        };
        Finished::Saved(saved.map(|()| destination))
    });
    start(app, spawned);
}

/// The image card and the drawings stuck to it, alone in a board, for the save thread; `None` when there is
/// nothing to bake (a stack image, no drawing, a file kind kept as it is).
fn drawn_copy(app: &FrankApp, target: Target, asset: &str) -> Option<fc_core::Document> {
    let card = app.doc.item(target.item)?;
    if !matches!(card.kind, ItemKind::Media { media: MediaKind::Image, .. }) {
        return None;
    }
    // A file the bake can't draw on (SVG, BMP) downloads as it is.
    fc_core::kinds::image::drawings::picture_mime(asset)?;
    let drawings = fc_core::kinds::image::drawings::drawings_on(&app.doc, target.item);
    if drawings.is_empty() {
        return None;
    }
    let mut items = vec![card.clone()];
    items.extend(drawings.into_iter().cloned());
    Some(fc_core::Document { items, ..Default::default() })
}

/// Renders the picture with its drawings and writes it as a PNG (on the save thread).
fn save_drawn(
    doc: &fc_core::Document,
    image: fc_core::Id,
    assets_dir: &std::path::Path,
    asset: &str,
    destination: &std::path::Path,
) -> Result<(), String> {
    let source_size = fc_core::gallery::source_size(assets_dir, asset).ok_or("the picture's size can't be read")?;
    let bytes = std::fs::read(assets::asset_path(assets_dir, asset)).map_err(|e| e.to_string())?;
    let png = fc_render::drawn_image::render(doc, image, asset, &bytes, source_size)?
        .ok_or("there is nothing to draw on this picture")?;
    std::fs::write(destination, &png.bytes).map_err(|e| e.to_string())
}

/// The file name of a picture saved with its drawings: the card's name and "with drawing", as a PNG.
fn drawn_name(name: &str, asset: &str) -> String {
    let plain = suggested_name(name, asset);
    let stem = plain.rsplit_once('.').map_or(plain.as_str(), |(stem, _)| stem);
    format!("{stem} with drawing.png")
}

/// The file name a saved copy starts with: the card's name with the file's extension.
fn suggested_name(name: &str, asset: &str) -> String {
    let extension = asset.rsplit('.').next().unwrap_or_default();
    let stem = name.trim().trim_end_matches(&format!(".{extension}"));
    if stem.is_empty() {
        return asset.to_owned();
    }
    format!("{stem}.{extension}")
}

/// Copies the original file's absolute path to the clipboard.
pub fn copy_path(app: &mut FrankApp, ctx: &eframe::egui::Context, target: Target) {
    let Some((asset, _, _)) = asset_of(app, target) else { return };
    let path = assets::asset_path(&project::assets_dir(&app.root), &asset);
    ctx.copy_text(path.display().to_string());
    app.status = trf("Copied {}", &[&path.display()]);
}

fn start(app: &mut FrankApp, spawned: std::io::Result<JoinHandle<Finished>>) {
    match spawned {
        Ok(handle) => app.image_viewer_ui.jobs.push(FileJob { handle }),
        Err(e) => app.status = trf("Could not start the copy: {}", &[&e]),
    }
}

/// Picks up finished copies: a replaced file becomes an `image_replace` command, a saved copy a status line.
pub fn poll(app: &mut FrankApp) {
    let (finished, running): (Vec<FileJob>, Vec<FileJob>) =
        std::mem::take(&mut app.image_viewer_ui.jobs).into_iter().partition(|job| job.handle.is_finished());
    app.image_viewer_ui.jobs = running;
    for job in finished {
        match job.handle.join() {
            Ok(Finished::Replaced { target, imported: Ok(imported) }) => send_replace(app, target, imported),
            Ok(Finished::Replaced { imported: Err(e), .. }) => app.status = trf("Could not replace: {}", &[&e]),
            Ok(Finished::Saved(Ok(path))) => app.status = trf("Saved {}", &[&path.display()]),
            Ok(Finished::Saved(Err(e))) => app.status = trf("Could not save: {}", &[&e]),
            Err(_) => app.status = "The copy thread crashed".into(),
        }
    }
}

fn send_replace(app: &mut FrankApp, target: Target, imported: ImportedAsset) {
    if target.board != app.current {
        app.status = "The board changed before the file was ready; open it and replace again".into();
        return;
    }
    let source_size = imported.size.map(|(width, height)| [width, height]);
    let (board, item) = (target.board, target.item);
    // An uploaded file has no origin; the old file's origin goes with it.
    let replace = ImageReplace { board, item, asset: imported.id, media: imported.kind, source_size, origin: None };
    // A refusal (a video for an image card) reaches the status line through `dispatch`.
    let _ = app.dispatch(Command::Image(ImageCommand::Replace(replace)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_copy_is_named_after_the_card_with_the_file_extension() {
        assert_eq!(suggested_name("Ravenhurst gate", "ab12.jpg"), "Ravenhurst gate.jpg");
        assert_eq!(suggested_name("gate.jpg", "ab12.jpg"), "gate.jpg");
        assert_eq!(suggested_name("  ", "ab12.png"), "ab12.png");
    }

    #[test]
    fn a_picture_saved_with_its_drawing_is_a_png_named_after_the_card() {
        assert_eq!(drawn_name("Ravenhurst gate", "ab12.jpg"), "Ravenhurst gate with drawing.png");
        assert_eq!(drawn_name("", "ab12.webp"), "ab12 with drawing.png");
    }
}
