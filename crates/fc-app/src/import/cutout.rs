//! "Remove background" in the app (DR5.5.6): the image menu's entry on an image card.
//!
//! The picture is cut on a worker (`fc_render::cutout::cut_out_asset` decodes it, makes its plain background
//! transparent and stores the PNG in `assets/`), and [`poll`] gives the card the new file with
//! `ImageCommand::RemoveBackground` (MCP `image_remove_background`). The card keeps its crop, adjustments, credit
//! and size, and undo brings the original picture back. A picture that can't be cut (busy edges, a GIF, a file it
//! can't read) says why on the status line, and nothing changes.

use crate::app::FrankApp;
use crate::i18n::{tr, trf};
use eframe::egui;
use fc_core::kinds::ImageCommand;
use fc_core::kinds::image::ImageRemoveBackground;
use fc_core::{AssetId, BoardId, Command, Id, ItemKind, MediaKind, project};
use fc_render::cutout::CutAsset;
use std::thread::JoinHandle;
use std::time::Duration;

/// Cuts running at once. A cut decodes a whole picture, so a third is refused until one ends.
const MAX_CUTS: usize = 2;
/// How often the frame loop wakes up while a picture is being cut.
const CUT_REPAINT: Duration = Duration::from_millis(100);

/// The cuts running on workers, oldest first.
#[derive(Default)]
pub struct CutoutState {
    pending: Vec<PendingCut>,
}

struct PendingCut {
    board: BoardId,
    item: Id,
    /// The picture being cut, to tell a card that still shows it from one that changed meanwhile.
    original: AssetId,
    worker: JoinHandle<Result<CutAsset, String>>,
}

/// Starts removing the plain background of the image card `item` on the board on screen. The result lands on a later
/// frame ([`poll`]).
pub fn start(app: &mut FrankApp, item: Id) {
    if let Some(error) = crate::present::local_edit_refusal(app, None) {
        app.status = error.to_string();
        return;
    }
    let Some(ItemKind::Media { asset, media: MediaKind::Image }) = app.doc.item(item).map(|found| &found.kind) else {
        app.status = tr("Only an image can have its background removed").to_owned();
        return;
    };
    let board = app.current;
    let cuts = &app.import_ui.cutouts.pending;
    if cuts.iter().any(|cut| (cut.board, cut.item) == (board, item)) {
        return;
    }
    if cuts.len() >= MAX_CUTS {
        app.status = tr("Two backgrounds are being removed already; try again in a moment").to_owned();
        return;
    }
    let original = asset.clone();
    let assets_dir = project::assets_dir(&app.root);
    let worker_asset = original.clone();
    let spawned = std::thread::Builder::new().name("fc-cutout".to_owned()).spawn(move || {
        fc_render::cutout::cut_out_asset(&assets_dir, &worker_asset, fc_core::cutout::DEFAULT_TOLERANCE)
    });
    match spawned {
        Ok(worker) => {
            app.import_ui.cutouts.pending.push(PendingCut { board, item, original, worker });
            app.status = tr("Removing the background…").to_owned();
        }
        Err(error) => app.status = trf("Could not start removing the background: {}", &[&error]),
    }
}

/// Gives the cards whose cut finished their new picture. A card that was deleted or changed its picture meanwhile is
/// left as it is. While cuts run, the frame loop keeps waking up to pick them up.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    if app.import_ui.cutouts.pending.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut app.import_ui.cutouts.pending);
    let (finished, cutting): (Vec<PendingCut>, Vec<PendingCut>) =
        pending.into_iter().partition(|cut| cut.worker.is_finished());
    app.import_ui.cutouts.pending = cutting;
    for cut in finished {
        place(app, cut);
    }
    if !app.import_ui.cutouts.pending.is_empty() {
        ctx.request_repaint_after(CUT_REPAINT);
    }
}

fn place(app: &mut FrankApp, cut: PendingCut) {
    let cut_asset = match cut.worker.join() {
        Ok(Ok(cut_asset)) => cut_asset,
        Ok(Err(reason)) => {
            app.status = trf("Couldn't remove the background: {}", &[&reason]);
            return;
        }
        Err(_) => {
            app.status = tr("Couldn't remove the background: the worker crashed").to_owned();
            return;
        }
    };
    let doc = if cut.board == app.current { Some(&app.doc) } else { app.ws.board(cut.board).map(|found| &found.doc) };
    let still_shows_it = doc.and_then(|doc| doc.item(cut.item)).is_some_and(|found| {
        matches!(&found.kind, ItemKind::Media { asset, media: MediaKind::Image } if *asset == cut.original)
    });
    if !still_shows_it {
        return;
    }
    let share = (cut_asset.cut.removed_share() * 100.0).round();
    let cut_out = ImageRemoveBackground { board: cut.board, item: cut.item, asset: cut_asset.asset.id };
    if app.dispatch(Command::Image(ImageCommand::RemoveBackground(cut_out))).is_ok() {
        app.status = trf("Removed the background ({}% of the picture)", &[&share]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Context;
    use fc_core::v2;

    /// An app on a throwaway project with one image card showing a disc on a `background`.
    fn app_with_a_picture(tag: &str, background: [u8; 4]) -> (FrankApp, Id, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("fc-cutout-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.join("project")));
        app.doc = fc_core::Document::default();
        let picture = image::RgbaImage::from_fn(48, 48, |x, y| {
            let is_disc = (x as f32 - 23.5).hypot(y as f32 - 23.5) <= 10.0;
            image::Rgba(if is_disc { [200, 30, 30, 255] } else { background })
        });
        let mut png = Vec::new();
        picture.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let stored = fc_core::assets::import_bytes(&project::assets_dir(&app.root), &png, "png", "disc.png").unwrap();
        let kind = ItemKind::Media { asset: stored.id, media: MediaKind::Image };
        let create = fc_core::command::ItemCreate {
            board: app.current,
            kind,
            pos: Some(v2(0.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let item = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        (app, item, dir)
    }

    fn wait_for_cuts(app: &mut FrankApp) {
        let ctx = Context::default();
        for _ in 0..500 {
            poll(app, &ctx);
            if app.import_ui.cutouts.pending.is_empty() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the cut never finished");
    }

    fn asset_of(app: &FrankApp, item: Id) -> AssetId {
        match &app.doc.item(item).unwrap().kind {
            ItemKind::Media { asset, .. } => asset.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn removing_the_background_cuts_on_a_worker_and_the_card_takes_the_new_file_in_one_undo_step() {
        let (mut app, item, dir) = app_with_a_picture("cut", [255; 4]);
        app.commit_history();
        let original = asset_of(&app, item);
        start(&mut app, item);
        assert_eq!(asset_of(&app, item), original, "the menu returns before the picture is cut");
        assert_eq!(app.status, "Removing the background…");
        wait_for_cuts(&mut app);
        let cut_out = asset_of(&app, item);
        assert_ne!(cut_out, original);
        assert!(app.status.starts_with("Removed the background ("), "{}", app.status);
        let stored = image::open(fc_core::assets::asset_path(&project::assets_dir(&app.root), &cut_out)).unwrap();
        assert_eq!(stored.to_rgba8().get_pixel(0, 0).0[3], 0);
        app.commit_history();
        app.undo();
        assert_eq!(asset_of(&app, item), original, "undo brings the picture back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_busy_picture_says_why_on_the_status_line_and_the_card_keeps_its_picture() {
        let dir = std::env::temp_dir().join(format!("fc-cutout-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.join("project")));
        app.doc = fc_core::Document::default();
        let noise = |x: u32, y: u32| image::Rgba([(x * 8) as u8, (y * 8) as u8, (x * y) as u8, 255]);
        let busy = image::RgbaImage::from_fn(32, 32, noise);
        let mut png = Vec::new();
        busy.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let stored = fc_core::assets::import_bytes(&project::assets_dir(&app.root), &png, "png", "busy.png").unwrap();
        let kind = ItemKind::Media { asset: stored.id.clone(), media: MediaKind::Image };
        let create = fc_core::command::ItemCreate {
            board: app.current,
            kind,
            pos: Some(v2(0.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let item = app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        start(&mut app, item);
        wait_for_cuts(&mut app);
        assert!(app.status.starts_with("Couldn't remove the background: "), "{}", app.status);
        assert!(app.status.contains("not one plain colour"), "{}", app.status);
        assert_eq!(asset_of(&app, item), stored.id);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_an_image_card_starts_a_cut_and_a_second_start_on_the_same_card_waits_for_the_first() {
        let (mut app, item, dir) = app_with_a_picture("only-images", [255; 4]);
        let note = app
            .dispatch(Command::ItemCreate(fc_core::command::ItemCreate {
                board: app.current,
                kind: ItemKind::Note { text: "Fog".into() },
                pos: Some(v2(400.0, 0.0)),
                size: None,
                name: None,
                wall: None,
                index: None,
            }))
            .unwrap()
            .items[0];
        start(&mut app, note);
        assert_eq!(app.status, "Only an image can have its background removed");
        assert!(app.import_ui.cutouts.pending.is_empty());
        start(&mut app, item);
        start(&mut app, item);
        assert_eq!(app.import_ui.cutouts.pending.len(), 1, "one cut per card at a time");
        wait_for_cuts(&mut app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_card_that_was_deleted_while_its_picture_was_cut_is_left_alone() {
        let (mut app, item, dir) = app_with_a_picture("deleted", [255; 4]);
        start(&mut app, item);
        let delete = fc_core::command::ItemsDelete { board: app.current, items: vec![item] };
        app.dispatch(Command::ItemsDelete(delete)).unwrap();
        wait_for_cuts(&mut app);
        assert!(app.doc.item(item).is_none());
        assert_eq!(app.status, "Removing the background…", "nothing to report for a card that is gone");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
