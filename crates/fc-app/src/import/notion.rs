//! A Notion export on the board (DR14.3.4): the canvas menu's "Import Notion export…" and a zip file card's "Import as
//! Notion export" read a Notion Markdown & CSV zip on a worker, then [`poll`] places what it made with the commands
//! every other action uses (`ItemCreate`, `BoardCreate`, the table's CSV import).
//!
//! The reading and the placing are fc-core's (`items::paste_text::notion`), the same code MCP `notion_import` runs.
//! Placing goes through `app.dispatch` on the frame that finds the worker done: a few hundred cards at most (the
//! reader caps the export), each a small command.
// ponytail: the entries and the finished toast are my UI; the Pencil kit has no import designs. Move them if the
// owner designs one.

use super::PROGRESS_REPAINT;
use crate::app::FrankApp;
use crate::toast::{self, Toast};
use eframe::egui;
use fc_core::command::{self, Command};
use fc_core::items::paste_text::notion::{self, NotionImport};
use fc_core::{AssetId, BoardId, ItemKind, assets, project};
use std::path::PathBuf;
use std::thread::JoinHandle;

/// Notion exports being read.
#[derive(Default)]
pub struct NotionState {
    pending: Vec<PendingNotion>,
}

/// An export being read on a worker; what it makes lands on `board`.
struct PendingNotion {
    board: BoardId,
    file_name: String,
    worker: JoinHandle<Result<NotionImport, String>>,
}

/// Whether a file card's file can be a Notion export (a zip).
pub fn is_export_name(file_name: &str) -> bool {
    file_name.to_lowercase().ends_with(".zip")
}

/// The canvas menu's "Import Notion export…": asks for the zip and reads it.
pub fn pick_and_start(app: &mut FrankApp) {
    let dialog = rfd::FileDialog::new().set_title("Import Notion export").add_filter("Notion export (zip)", &["zip"]);
    let Some(path) = dialog.pick_file() else { return };
    let file_name = path.file_name().map_or_else(|| "export".to_owned(), |name| name.to_string_lossy().into_owned());
    start(app, path, file_name);
}

/// A zip file card's "Import as Notion export": reads the card's file.
pub fn start_from_card(app: &mut FrankApp, card: fc_core::Id) {
    let Some(ItemKind::File(attachment)) = app.doc.item(card).map(|found| &found.kind) else { return };
    let Some(asset) = attachment.asset.clone() else { return };
    let file_name = attachment.file_name.clone();
    start(app, asset_path(app, &asset), file_name);
}

fn asset_path(app: &FrankApp, asset: &AssetId) -> PathBuf {
    assets::asset_path(&project::assets_dir(&app.root), asset)
}

fn start(app: &mut FrankApp, path: PathBuf, file_name: String) {
    let assets_dir = project::assets_dir(&app.root);
    let spawned = std::thread::Builder::new().name("fc-notion".to_owned()).spawn(move || notion::read(&path, &assets_dir));
    match spawned {
        Ok(worker) => {
            app.status = format!("Reading {file_name}…");
            app.import_ui.notion.pending.push(PendingNotion { board: app.current, file_name, worker });
        }
        Err(error) => app.status = format!("Could not read {file_name}: {error}"),
    }
}

/// Places the exports whose worker finished. Call once per frame.
pub(super) fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    if app.import_ui.notion.pending.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut app.import_ui.notion.pending);
    let (finished, reading): (Vec<PendingNotion>, Vec<PendingNotion>) =
        pending.into_iter().partition(|export| export.worker.is_finished());
    app.import_ui.notion.pending = reading;
    for export in finished {
        place(app, ctx, export);
    }
    if !app.import_ui.notion.pending.is_empty() {
        ctx.request_repaint_after(PROGRESS_REPAINT);
    }
}

fn place(app: &mut FrankApp, ctx: &egui::Context, export: PendingNotion) {
    let name = export.file_name;
    let import = match export.worker.join() {
        Ok(Ok(import)) => import,
        Ok(Err(reason)) => {
            app.status = format!("Could not import {name}: {reason}");
            toast::push(ctx, Toast::error(format!("Could not import {name}")));
            return;
        }
        Err(_) => {
            app.status = format!("Could not import {name}: the worker crashed");
            return;
        }
    };
    // The board may have been deleted while the zip was read.
    let Some(origin) = super::doc_of(app, export.board).map(command::free_spot) else {
        app.status = format!("Could not import {name}: the board is gone");
        return;
    };
    let placed = notion::place(&import, export.board, origin, &mut |command: Command| {
        app.dispatch(command).map_err(|error| error.to_string())
    });
    if export.board == app.current && !placed.items.is_empty() {
        app.sel.items = placed.items.clone();
        app.sel.link = None;
    }
    let left_out = import.skipped.len() + placed.failed.len();
    let mut message = format!(
        "Imported {name}: {} pages, {} tables, {} files, {} boards",
        placed.pages,
        placed.tables,
        placed.files,
        placed.boards.len()
    );
    if left_out > 0 {
        let first = placed.failed.first().or(import.skipped.first()).cloned().unwrap_or_default();
        message.push_str(&format!(" ({left_out} left out, first: {first})"));
    }
    app.status = message.clone();
    toast::push(ctx, if left_out > 0 { Toast::info(message) } else { Toast::success(message) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_zip_files_offer_the_notion_import() {
        assert!(is_export_name("Export-1234.ZIP"));
        assert!(!is_export_name("notes.md"));
    }
}
