//! Sketch and Figma files on a Design board (I7.2, I7.1): a `.sketch` or `.fig` dropped on the canvas or chosen in
//! the upload picker becomes Design pages instead of a file card.
//!
//! The file is read on a worker (`fc_core::design_import::read`: unzip, parse, copy the pictures into `assets/`),
//! because a big design file takes seconds. [`poll`] then applies the one command it made, `PagesCommand::Import`,
//! through `app.dispatch`, which is also what the MCP tool `design_import_file` sends. On a Draft board these files
//! stay file cards. What the importer left out is listed in the status line and counted in the toast.
// ponytail: the toast and the status line are my UI; the Pencil kit has no import-result design. Move them if the
// owner designs one. There is no page picker (the tool's `pages` argument has one): a drop imports every page.

use super::{PROGRESS_REPAINT, Source};
use crate::app::FrankApp;
use crate::toast::{self, Toast};
use eframe::egui;
use fc_core::design_import::{self, DesignImport, ImportError};
use fc_core::design_pages::PagesCommand;
use fc_core::{BoardId, BoardKind, Command, project};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

/// Extensions of the files this module reads (lower case; the picker adds upper case).
pub const EXTENSIONS: [&str; 2] = ["fig", "sketch"];

/// Design files being read, oldest first.
#[derive(Default)]
pub struct DesignFilesState {
    pending: Vec<PendingFile>,
}

/// A design file being read on a worker; its pages go to `board` when it is done.
struct PendingFile {
    board: BoardId,
    file_name: String,
    worker: JoinHandle<Result<DesignImport, ImportError>>,
}

/// Starts reading the design files among `sources` when the board on screen is a Design board, and returns the
/// sources that are left for the ordinary import.
pub(super) fn take(app: &mut FrankApp, sources: Vec<Source>) -> Vec<Source> {
    let is_design_board = app.ws.board(app.current).is_some_and(|board| board.kind == BoardKind::Design);
    if !is_design_board {
        return sources;
    }
    let (design_files, rest): (Vec<Source>, Vec<Source>) = sources.into_iter().partition(is_design_file);
    for source in design_files {
        if let Source::Path(path) = source {
            start(app, path);
        }
    }
    rest
}

/// Whether `source` is a file on disk with a design file's extension.
fn is_design_file(source: &Source) -> bool {
    let Source::Path(path) = source else { return false };
    let extension = path.extension().map(|extension| extension.to_string_lossy().to_lowercase());
    extension.is_some_and(|extension| EXTENSIONS.contains(&extension.as_str()))
}

fn start(app: &mut FrankApp, path: PathBuf) {
    let board = app.current;
    if let Some(error) = crate::present::local_edit_refusal(app, Some(board)) {
        app.status = error.to_string();
        return;
    }
    let file_name = file_name_of(&path);
    let assets_dir = project::assets_dir(&app.root);
    let spawned = std::thread::Builder::new()
        .name("fc-design-import".to_owned())
        .spawn(move || design_import::read(board, &path, &assets_dir, &[]));
    match spawned {
        Ok(worker) => {
            app.status = format!("Reading {file_name}…");
            app.import_ui.design_files.pending.push(PendingFile { board, file_name, worker });
        }
        Err(error) => app.status = format!("Could not read {file_name}: {error}"),
    }
}

fn file_name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

/// Applies the files whose worker finished. While others are still being read it keeps the frame loop waking up.
pub(super) fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    if app.import_ui.design_files.pending.is_empty() {
        return;
    }
    let pending = std::mem::take(&mut app.import_ui.design_files.pending);
    let (finished, reading): (Vec<PendingFile>, Vec<PendingFile>) =
        pending.into_iter().partition(|file| file.worker.is_finished());
    app.import_ui.design_files.pending = reading;
    for file in finished {
        place(app, ctx, file);
    }
    if !app.import_ui.design_files.pending.is_empty() {
        ctx.request_repaint_after(PROGRESS_REPAINT);
    }
}

fn place(app: &mut FrankApp, ctx: &egui::Context, file: PendingFile) {
    let name = file.file_name;
    let import = match file.worker.join() {
        Ok(Ok(import)) => import,
        Ok(Err(error)) => {
            app.status = format!("Could not import {name}: {error}");
            toast::push(ctx, Toast::error(format!("Could not import {name}")));
            return;
        }
        Err(_) => {
            app.status = format!("Could not import {name}: the reader crashed");
            toast::push(ctx, Toast::error(format!("Could not import {name}")));
            return;
        }
    };
    // `dispatch` puts a refusal in the status line itself.
    let Ok(outcome) = app.dispatch(Command::DesignPages(PagesCommand::Import(import))) else {
        toast::push(ctx, Toast::error(format!("Could not import {name}")));
        return;
    };
    // The first note is the summary; the rest is what was left out.
    app.status = outcome.notes.join("; ");
    let summary = outcome.notes.first().cloned().unwrap_or_else(|| format!("Imported {name}"));
    let left_out = outcome.notes.len().saturating_sub(1);
    let message = match left_out {
        0 => summary,
        count => format!("{summary}; {count} kinds of layers were left out (see the status line)"),
    };
    toast::push(ctx, Toast::success(message));
}
