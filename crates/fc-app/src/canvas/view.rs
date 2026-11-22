//! The canvas view around the camera (DR3): the open board's index, the view preferences (minimap,
//! double-click-to-note), pending fits, and the keys held this frame that change how the pointer works
//! (Space pans, the snap toggle).
//!
//! [`begin_frame`] runs once at the top of every canvas frame. Live mode's `view_set` reaches the fields here
//! through [`apply_view_set`].

use super::grid::DotCache;
use super::index::BoardIndex;
use super::minimap::MinimapState;
use super::scrollbars::ScrollbarState;
use crate::app::FrankApp;
use eframe::egui::{self, Key};
use fc_core::remote::ViewSet;

/// View state that only this window has (never saved in the project).
#[derive(Default)]
pub struct ViewState {
    pub index: BoardIndex,
    pub prefs: ViewPrefs,
    /// Shift+2 or `view_set fit_selection`: fit the selection on the next frame.
    pub fit_selection_requested: bool,
    /// The snap modifier (Ctrl, ⌘ on a Mac) is held: grid snapping is inverted for this drag (DR3.5.2).
    pub is_snap_toggled: bool,
    /// Space is held over the canvas and no drag of a tool is running: the primary button pans (DR3.2).
    pub is_space_panning: bool,
    pub dots: DotCache,
    pub minimap: MinimapState,
    pub scrollbars: ScrollbarState,
}

/// The user's view preferences.
// ponytail: kept for the session only; they move to the app preferences file with DR18.
pub struct ViewPrefs {
    pub is_minimap_shown: bool,
    /// Double-clicking empty canvas adds a note (DR3.7).
    pub double_click_creates_note: bool,
    /// Growing cards push their neighbours and dropped walls open their row (DR4.13, `arrange_menu`).
    pub avoids_overlaps: bool,
}

impl Default for ViewPrefs {
    fn default() -> Self {
        // ponytail: the minimap is on by default (my call): a mood board grows past the screen quickly.
        ViewPrefs { is_minimap_shown: true, double_click_creates_note: true, avoids_overlaps: true }
    }
}

/// Start of a canvas frame: refresh the board index and read the keys that change the pointer.
pub fn begin_frame(app: &mut FrankApp, ui: &egui::Ui, is_tool_dragging: bool) {
    refresh_index(app);
    let is_typing = ui.ctx().egui_wants_keyboard_input();
    let (is_space_down, is_command_down) = ui.input(|input| (input.key_down(Key::Space), input.modifiers.command));
    let view = &mut app.canvas.view;
    view.is_snap_toggled = is_command_down;
    view.is_space_panning = is_space_down && !is_typing && !is_tool_dragging;
}

/// Rebuilds the board index if a command changed the board since the last refresh. The canvas calls it at the
/// start of the frame and again after pointer input, before painting.
pub fn refresh_index(app: &mut FrankApp) {
    app.canvas.view.index.refresh(&app.doc, app.current, app.doc_revision, app.time);
}

/// The canvas fields of a live-mode `view_set` (fit selection, minimap, double-click). Zoom, center, fit and the
/// panels are applied by `remote.rs` itself.
pub fn apply_view_set(app: &mut FrankApp, view_set: &ViewSet) {
    let view = &mut app.canvas.view;
    if view_set.fit_selection {
        view.fit_selection_requested = true;
    }
    if let Some(is_shown) = view_set.minimap {
        view.prefs.is_minimap_shown = is_shown;
    }
    if let Some(creates_note) = view_set.double_click_creates_note {
        view.prefs.double_click_creates_note = creates_note;
    }
    if let Some(avoids_overlaps) = view_set.avoids_overlaps {
        view.prefs.avoids_overlaps = avoids_overlaps;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn view_set_changes_only_the_fields_it_names() {
        let dir = std::env::temp_dir().join(format!("fc-view-test-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        apply_view_set(&mut app, &ViewSet { minimap: Some(false), ..Default::default() });
        assert!(!app.canvas.view.prefs.is_minimap_shown);
        assert!(app.canvas.view.prefs.double_click_creates_note);
        assert!(!app.canvas.view.fit_selection_requested);
        let view_set = ViewSet { fit_selection: true, double_click_creates_note: Some(false), ..Default::default() };
        apply_view_set(&mut app, &view_set);
        assert!(app.canvas.view.fit_selection_requested);
        assert!(!app.canvas.view.prefs.double_click_creates_note);
        assert!(!app.canvas.view.prefs.is_minimap_shown);
    }
}
