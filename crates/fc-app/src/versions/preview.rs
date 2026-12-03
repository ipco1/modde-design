//! Viewing an earlier version of the open board on the canvas (I5.4), read only. The version's canvas takes the
//! place of the board's in `app.doc` and the real one waits in [`Preview::live`]. A bar over the canvas says what is
//! shown and offers "Restore" and "Back".
//!
//! The board itself is never touched while a version is shown:
//! - the user's edits are refused (`FrankApp::dispatch`), and so are undo and redo;
//! - a save or version written meanwhile reads the live canvas ([`VersionsState::live_doc`]), never the old one;
//! - an agent's read sees the live board and its edit ends the view first (`FrankApp::put_doc` calls
//!   [`leave_for_change`]), because everything that changes the workspace puts the open canvas back into it first.
//!
//! MCP: `view_set` `view_version` and `leave_version` (live), and `app_status` reports `viewing_version`.

use super::{Author, Stamp, VersionReason, VersionsState};
use crate::app::FrankApp;
use crate::canvas::Camera;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align2, Key, Margin, pos2};
use fc_core::author::unix_ms_now;
use fc_core::ids::VersionId;
use fc_core::versions::{self, VersionRestore};
use fc_core::{BoardId, Document, TransactionKey, Workspace};
use std::sync::Arc;

/// Distance of the bar from the canvas's top edge (screen points).
const BAR_TOP: f32 = 12.0;
/// Space between the bar's parts.
const BAR_GAP: f32 = 12.0;

/// A version on screen in place of the board's canvas.
pub struct Preview {
    pub(super) version: VersionId,
    title: String,
    saved_ms: u64,
    board: BoardId,
    /// The whole version, to restore or duplicate from while looking at it.
    workspace: Arc<Workspace>,
    /// The board's real canvas, put back when the view ends.
    live: Document,
    /// The camera the person had, put back with the canvas: "look around" never moves where they were.
    camera: Camera,
}

impl VersionsState {
    /// A version is on the canvas instead of the board.
    pub fn is_previewing(&self) -> bool {
        self.preview.is_some()
    }

    /// The version being viewed, if any.
    pub fn previewing(&self) -> Option<VersionId> {
        self.preview.as_ref().map(|preview| preview.version)
    }

    /// The board's real canvas while a version is shown in its place; `None` when nothing is.
    pub fn live_doc(&self) -> Option<&Document> {
        self.preview.as_ref().map(|preview| &preview.live)
    }

    /// Takes the real canvas out for a moment, so a read of the workspace sees the board; [`Self::hold_live_doc`]
    /// puts it back.
    pub fn take_live_doc(&mut self) -> Option<Document> {
        self.preview.as_mut().map(|preview| std::mem::take(&mut preview.live))
    }

    pub fn hold_live_doc(&mut self, doc: Document) {
        if let Some(preview) = self.preview.as_mut() {
            preview.live = doc;
        }
    }
}

/// Shows `version`'s state of the open board (`workspace` is the whole version) instead of the board. Refuses a
/// board the version doesn't hold.
pub fn start(
    app: &mut FrankApp,
    version: VersionId,
    title: String,
    saved_ms: u64,
    workspace: Arc<Workspace>,
) -> Result<(), String> {
    leave(app);
    let board = app.current;
    let Some(held) = workspace.board(board) else {
        return Err("this board didn't exist in that version".to_owned());
    };
    let shown = held.doc.clone();
    // Closes the open gesture first, so nothing waits to be committed while the version is on screen.
    app.commit_history();
    crate::canvas::stop_editing(app);
    let live = std::mem::replace(&mut app.doc, shown);
    app.doc_revision = app.doc_revision.wrapping_add(1);
    app.sel.clear();
    let camera = app.canvas.cam;
    // The old canvas may be anywhere: show all of it.
    app.canvas.fit_requested = true;
    app.versions_ui.preview = Some(Preview { version, title, saved_ms, board, workspace, live, camera });
    Ok(())
}

/// Ends the view: the board's canvas and the camera come back. Nothing happens when no version is shown.
pub fn leave(app: &mut FrankApp) {
    let Some(preview) = app.versions_ui.preview.take() else { return };
    app.doc = preview.live;
    app.doc_revision = app.doc_revision.wrapping_add(1);
    app.sel.clear();
    app.canvas.cam = preview.camera;
    app.canvas.fit_requested = false;
    crate::canvas::stop_editing(app);
}

/// Ends the view because something else is about to change the workspace (an agent's edit, an open board, a
/// restore). Called by `FrankApp::put_doc`.
pub fn leave_for_change(app: &mut FrankApp) {
    if app.versions_ui.is_previewing() {
        leave(app);
        app.status = "Back to the current board".to_owned();
    }
}

/// `view_set` `view_version`: reads the version from the folder and shows it. Blocks the frame for the read.
// ponytail: the read is on the UI thread (a few ms per MB of JSON); agents ask rarely, the window's button reads on
// a worker like every other version read.
pub fn view_saved_version(app: &mut FrankApp, version: VersionId) -> Result<(), String> {
    let info = versions::list(&app.root)?
        .into_iter()
        .find(|known| known.id == version)
        .ok_or_else(|| format!("version {version} does not exist"))?;
    let workspace = versions::load(&app.root, version)?;
    start(app, version, info.title(), info.saved.at_ms, Arc::new(workspace))
}

/// The bar over the canvas while a version is shown, and Esc for "Back".
pub fn bar(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(preview) = app.versions_ui.preview.as_ref() else { return };
    if ctx.input(|input| input.key_pressed(Key::Escape)) && !ctx.egui_wants_keyboard_input() {
        leave(app);
        return;
    }
    let saved = super::ago(preview.saved_ms, unix_ms_now());
    let message = format!("Viewing \u{201c}{}\u{201d}, saved {saved}. Read only.", preview.title);
    let frame = egui::Frame::new()
        .fill(theme::bg_elevated())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(theme::RADIUS_XL)
        .shadow(theme::shadow_lg())
        .inner_margin(Margin::symmetric(16, 8));
    let canvas = app.canvas.rect;
    let mut action = None;
    egui::Area::new(egui::Id::unique("fc-version-preview-bar"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_TOP)
        .fixed_pos(pos2(canvas.center().x, canvas.top() + BAR_TOP))
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = BAR_GAP;
                    ui.label(egui::RichText::new(message).color(theme::text_primary()));
                    let restore = widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, "Restore");
                    if restore.clicked() {
                        action = Some(BarAction::Restore);
                    }
                    let copy =
                        widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::Copy), "Duplicate");
                    if copy.clicked() {
                        action = Some(BarAction::Duplicate);
                    }
                    let back = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Back");
                    if back.clicked() {
                        action = Some(BarAction::Back);
                    }
                });
            });
        });
    match action {
        Some(BarAction::Restore) => restore_viewed(app),
        Some(BarAction::Duplicate) => duplicate_viewed(app),
        Some(BarAction::Back) => leave(app),
        None => {}
    }
}

enum BarAction {
    Restore,
    Duplicate,
    Back,
}

/// "Restore" on the bar: the board's canvas and settings become the viewed version's, after saving the board as it
/// is as an automatic version. It undoes like any change.
pub fn restore_viewed(app: &mut FrankApp) {
    let Some((version, board, workspace)) = viewed(app) else { return };
    let request = VersionRestore { version, board: Some(board), ..Default::default() };
    if let Some(error) = crate::present::local_edit_refusal(app, Some(board)) {
        app.status = error.to_string();
        return;
    }
    // The snapshot reads the live canvas while the version is still shown.
    let before = app.snapshot();
    let stamp = Stamp::now(Author::User);
    app.versions_ui.workers.save(&app.root, before, None, String::new(), VersionReason::BeforeRestore, stamp);
    app.status = match super::restore_into(app, &workspace, &request, Author::User, TransactionKey::Gesture) {
        Ok(_) => "Restored from the version".to_owned(),
        Err(error) => error,
    };
}

/// "Duplicate" on the bar: the viewed version as a new board next to this one.
pub fn duplicate_viewed(app: &mut FrankApp) {
    let Some((version, board, workspace)) = viewed(app) else { return };
    let name = app.versions_ui.preview.as_ref().map(|preview| preview.title.clone()).unwrap_or_default();
    let board_name = workspace.board(board).map(|held| held.name.clone()).unwrap_or_default();
    super::duplicate_as_board(app, &workspace, version, board, &format!("{board_name} · {name}"));
}

/// The viewed version, its board and the whole version.
fn viewed(app: &FrankApp) -> Option<(VersionId, BoardId, Arc<Workspace>)> {
    let preview = app.versions_ui.preview.as_ref()?;
    Some((preview.version, preview.board, Arc::clone(&preview.workspace)))
}

#[cfg(test)]
mod tests;
