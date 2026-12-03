//! "Export as SVG…" and "Copy as SVG" (K1, spec Requirement 5) for the selection or a frame, from the Design
//! properties panel and the canvas context menu (Draft and Design). The SVG comes from
//! `fc_core::export::svg::export`, the same function the `export_svg` MCP tool runs. What can't be drawn in SVG is
//! named in the status toast. The frame part of the menu also sets or removes the space's cover frame (DR5.21.4).
//!
//! Neither export action changes the model.
// ponytail: the export reads the image files and writes the SVG on the UI thread, like the other save dialogs;
// move it to a worker if a selection of many large photos stalls the frame.

use crate::app::FrankApp;
use crate::canvas::menu;
use eframe::egui;
use fc_core::export::svg::{self, SvgExport};
use fc_core::kinds::FrameCommand;
use fc_core::kinds::frame::FrameUpdate;
use fc_core::{Command, Id, assets, project};
use std::ops::ControlFlow;

/// File name of an export with no frame to name it after.
const DEFAULT_FILE_STEM: &str = "export";

/// The context menu's "Copy as ▸ SVG" and "Export as SVG…", for any selection (K1.2).
pub fn menu_section(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    menu::divider(ui);
    // A top-level frame of a design space: Send to Draft (MO28) and Animate in Motion (MO1.2).
    let frame = app.sel.single().filter(|id| {
        super::is_design_board(app) && crate::motion::top_frames(&app.doc).contains(id)
    });
    if let Some(frame) = frame {
        if menu::entry(ui, "Send to Draft", "") {
            ui.close();
            let ctx = ui.ctx().clone();
            crate::motion::edit::send_to_draft(app, &ctx, frame);
        }
        if menu::entry(ui, "Animate in Motion", "") {
            ui.close();
            crate::motion::enter(app);
        }
        cover_entry(app, ui, frame);
    }
    let wants_copy = !super::is_design_board(app)
        && menu::submenu(ui, "Copy as", true, |ui| menu::entry(ui, "SVG", "")).unwrap_or(false);
    if wants_copy {
        ui.close();
        copy_selection(app, ui.ctx());
    }
    if menu::entry(ui, "Export as SVG…", "") {
        ui.close();
        export_selection_to_file(app);
    }
    ControlFlow::Continue(())
}

/// "Set as cover" on a top-level frame, or "Remove as cover" on the cover (DR5.21.4, Figma's "Set as thumbnail"):
/// the space's cards on Draft show the cover, and the first visit opens on it. Sends `frame_update` `is_cover`.
fn cover_entry(app: &mut FrankApp, ui: &mut egui::Ui, frame: Id) {
    let is_cover = fc_core::kinds::frame::cover(&app.doc) == Some(frame);
    let label = if is_cover { "Remove as cover" } else { "Set as cover" };
    if !menu::entry(ui, label, "") {
        return;
    }
    ui.close();
    let update = FrameUpdate { board: app.current, item: frame, is_cover: Some(!is_cover), ..Default::default() };
    // A refusal is on the status line.
    let _ = app.dispatch(Command::Frame(FrameCommand::Update(update)));
}

/// Exports the selection as SVG and asks where to save it.
pub fn export_selection_to_file(app: &mut FrankApp) {
    let items = app.sel.items.clone();
    let Some(export) = export(app, &items) else { return };
    let dialog = rfd::FileDialog::new()
        .set_title("Export as SVG")
        .add_filter("SVG", &["svg"])
        .set_file_name(format!("{}.svg", file_stem(app, &items)));
    let Some(path) = dialog.save_file() else { return };
    app.status = match std::fs::write(&path, export.svg.as_bytes()) {
        Ok(()) => with_skipped(format!("Exported {}", path.display()), &export),
        Err(error) => format!("Could not write {}: {error}", path.display()),
    };
}

/// Puts the selection's SVG on the clipboard.
pub fn copy_selection(app: &mut FrankApp, ctx: &eframe::egui::Context) {
    let items = app.sel.items.clone();
    let Some(export) = export(app, &items) else { return };
    ctx.copy_text(export.svg.clone());
    app.status = with_skipped("Copied as SVG".to_owned(), &export);
}

/// The SVG of `items` on the open board, or `None` with the reason in the status line.
fn export(app: &mut FrankApp, items: &[Id]) -> Option<SvgExport> {
    let assets_dir = project::assets_dir(&app.root);
    let read_asset = |id: &str| std::fs::read(assets::asset_path(&assets_dir, id)).ok();
    match svg::export(&app.doc, items, &read_asset) {
        Ok(export) => Some(export),
        Err(error) => {
            app.status = error.to_string();
            None
        }
    }
}

/// The status line after an export: what was done, then what was left out.
fn with_skipped(done: String, export: &SvgExport) -> String {
    if export.skipped.is_empty() {
        return done;
    }
    let kinds: Vec<&str> = export.skipped.iter().map(|skipped| skipped.kind.as_str()).collect();
    format!("{done}. Left out (SVG can't draw them): {}", kinds.join(", "))
}

/// The suggested file name: the one selected item's name (a frame's title), else "export".
fn file_stem(app: &FrankApp, items: &[Id]) -> String {
    let name = match items {
        [only] => app.doc.item(*only).map(|item| item.name.trim().to_owned()).unwrap_or_default(),
        _ => String::new(),
    };
    let safe: String = name.chars().filter(|c| !matches!(c, '/' | '\\' | ':' | '\0')).collect();
    if safe.is_empty() { DEFAULT_FILE_STEM.to_owned() } else { safe }
}
