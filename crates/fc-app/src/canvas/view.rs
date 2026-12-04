//! The canvas view around the camera (DR3): the open board's index, the view preferences (minimap,
//! double-click-to-note), pending fits, and the keys held this frame that change how the pointer works
//! (Space pans, the snap toggle).
//!
//! [`begin_frame`] runs once at the top of every canvas frame. Live mode's `view_set` reaches the fields here
//! through [`apply_view_set`].
//!
//! The view preferences start as the user's Settings › Canvas preferences (`prefs.rs`: `shows_minimap`,
//! `double_click_adds_note`, `snaps_to_items`, `avoids_overlaps`) and follow them whenever they change (the Settings
//! window, the app menu, the View menu's rows, the toolbar's minimap button, Arrange › Avoid overlaps, MCP
//! `prefs_set`). Only `view_set` changes them for this session alone.

use super::grid::DotCache;
use super::index::BoardIndex;
use super::minimap::MinimapState;
use super::scrollbars::ScrollbarState;
use crate::app::FrankApp;
use crate::media::{HeardVideo, PlaybackPrefs};
use eframe::egui::{self, Key};
use fc_core::{ItemKind, MediaKind};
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
    pub snaps_to_pixels: bool,
    pub hides_pixel_grid: bool,
    pub shows_pixel_preview: bool,
    pub(crate) pixel_preview: crate::design::pixel_preview::Preview,
    pub shows_design_outlines: bool,
    pub hides_design_highlight: bool,
    pub opens_context_menu_on_ctrl_click: bool,
    /// Comment threads and the marks on items that have one aren't drawn or clicked (DR10.5.6, canvas menu
    /// "Hide comments", `view_set comments_hidden`). Session only; the threads stay on the board.
    pub are_comments_hidden: bool,
    /// `C` in a design space asked for the comment tool; the toolbar arms it on its next frame (`toolbar.rs`), which
    /// is where the egui context lives.
    pub wants_comment_tool: bool,
    /// The open-comment count of each item, for the pins (comment_pins.rs).
    pub pin_counts: super::comment_pins::PinCounts,
    /// The comments panel (I3.7): open or closed, its tab and the thread it shows.
    pub comments_panel: super::comments_panel::PanelState,
    /// The open threads of the board: counts, quoted words and places, for the pins and the marks inside cards
    /// (comment_marks.rs).
    pub thread_marks: super::comment_marks::ThreadMarks,
    pub dots: DotCache,
    pub minimap: MinimapState,
    pub scrollbars: ScrollbarState,
    /// The saved preferences copied into `prefs` last; `None` before the first frame.
    synced: Option<SavedViewPrefs>,
}

/// The user's view preferences in this window.
pub struct ViewPrefs {
    pub is_minimap_shown: bool,
    /// Double-clicking empty canvas adds a note (DR3.7).
    pub double_click_creates_note: bool,
    /// Moved items snap to the edges and centres of the items around them (DR3.5.3, `snap.rs`).
    pub snaps_to_items: bool,
    /// Growing cards push their neighbours and dropped walls open their row (DR4.13, `arrange_menu`).
    pub avoids_overlaps: bool,
}

impl Default for ViewPrefs {
    fn default() -> Self {
        ViewPrefs {
            is_minimap_shown: true,
            double_click_creates_note: true,
            snaps_to_items: true,
            avoids_overlaps: true,
        }
    }
}

/// The saved preferences the view follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SavedViewPrefs {
    shows_minimap: bool,
    double_click_adds_note: bool,
    snaps_to_items: bool,
    avoids_overlaps: bool,
}

impl SavedViewPrefs {
    fn from_prefs(prefs: &crate::prefs::Prefs) -> Self {
        SavedViewPrefs {
            shows_minimap: prefs.shows_minimap,
            double_click_adds_note: prefs.double_click_adds_note,
            snaps_to_items: prefs.snaps_to_items,
            avoids_overlaps: prefs.avoids_overlaps,
        }
    }
}

/// Start of a canvas frame: refresh the board index and read the keys that change the pointer.
pub fn begin_frame(app: &mut FrankApp, ui: &egui::Ui, is_tool_dragging: bool) {
    refresh_index(app);
    let prefs = crate::prefs::get();
    follow_saved_prefs(&mut app.canvas.view, SavedViewPrefs::from_prefs(&prefs));
    let playback = PlaybackPrefs {
        max_playing: usize::try_from(prefs.max_playing_videos).unwrap_or(usize::MAX),
        gif_playback: prefs.gif_playback,
        video_sound: prefs.video_sound,
    };
    app.media.set_playback(playback);
    let heard = heard_video(app);
    app.media.set_heard_video(heard);
    let is_typing = ui.ctx().egui_wants_keyboard_input();
    let (is_space_down, is_command_down) = ui.input(|input| (input.key_down(Key::Space), input.modifiers.command));
    let view = &mut app.canvas.view;
    view.snaps_to_pixels = prefs.snaps_to_pixels;
    view.hides_pixel_grid = !prefs.shows_pixel_grid;
    view.shows_pixel_preview = prefs.shows_pixel_preview;
    view.shows_design_outlines = prefs.shows_design_outlines;
    view.hides_design_highlight = !prefs.highlights_design_layers;
    view.opens_context_menu_on_ctrl_click = prefs.opens_context_menu_on_ctrl_click;
    view.is_snap_toggled = is_command_down;
    view.is_space_panning = is_space_down && !is_typing && !is_tool_dragging;
}

/// The video whose sound plays while it plays: the one video card selected alone (Settings › Media › Video sound,
/// "Muted until clicked").
fn heard_video(app: &FrankApp) -> Option<HeardVideo> {
    let item = app.doc.item(app.sel.single()?)?;
    let ItemKind::Media { asset, media: MediaKind::Video } = &item.kind else { return None };
    Some(HeardVideo { card: (app.current, item.id), asset: asset.as_str().to_owned() })
}

/// Copies each saved preference into the view when it changed since the last copy, so a change in Settings (or
/// over MCP) shows at once, while a session-only toggle of the same preference stays until then.
fn follow_saved_prefs(view: &mut ViewState, saved: SavedViewPrefs) {
    let last = view.synced;
    if last == Some(saved) {
        return;
    }
    let prefs = &mut view.prefs;
    if last.is_none_or(|last| last.shows_minimap != saved.shows_minimap) {
        prefs.is_minimap_shown = saved.shows_minimap;
    }
    if last.is_none_or(|last| last.double_click_adds_note != saved.double_click_adds_note) {
        prefs.double_click_creates_note = saved.double_click_adds_note;
    }
    if last.is_none_or(|last| last.snaps_to_items != saved.snaps_to_items) {
        prefs.snaps_to_items = saved.snaps_to_items;
    }
    if last.is_none_or(|last| last.avoids_overlaps != saved.avoids_overlaps) {
        prefs.avoids_overlaps = saved.avoids_overlaps;
    }
    view.synced = Some(saved);
}

/// Shows or hides the minimap and saves the choice (Settings › Canvas › Show the minimap, `prefs_set`
/// `shows_minimap`). The toolbar's button, the zoom menu, the View menu and the board inspector all call it, so
/// every way to switch the minimap is remembered.
pub fn set_minimap_shown(app: &mut FrankApp, is_shown: bool) {
    app.canvas.view.prefs.is_minimap_shown = is_shown;
    let set = fc_core::remote::PrefsSet { shows_minimap: Some(is_shown), ..Default::default() };
    crate::settings::apply(app, &set);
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
    if let Some(are_hidden) = view_set.comments_hidden {
        view.are_comments_hidden = are_hidden;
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

    #[test]
    fn view_set_hides_and_shows_comments_without_touching_the_board() {
        let dir = std::env::temp_dir().join(format!("fc-view-comments-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        assert!(!app.canvas.view.are_comments_hidden);
        apply_view_set(&mut app, &ViewSet { comments_hidden: Some(true), ..Default::default() });
        assert!(app.canvas.view.are_comments_hidden);
        apply_view_set(&mut app, &ViewSet { minimap: Some(false), ..Default::default() });
        assert!(app.canvas.view.are_comments_hidden, "another field leaves it");
        apply_view_set(&mut app, &ViewSet { comments_hidden: Some(false), ..Default::default() });
        assert!(!app.canvas.view.are_comments_hidden);
    }

    #[test]
    fn the_view_follows_each_changed_preference_and_keeps_a_session_toggle_until_then() {
        let mut view = ViewState::default();
        let saved = SavedViewPrefs {
            shows_minimap: true,
            double_click_adds_note: true,
            snaps_to_items: true,
            avoids_overlaps: true,
        };
        follow_saved_prefs(&mut view, saved);
        view.prefs.is_minimap_shown = false;
        follow_saved_prefs(&mut view, saved);
        assert!(!view.prefs.is_minimap_shown, "the toolbar's toggle holds while the preference stays");
        let changed =
            SavedViewPrefs { double_click_adds_note: false, snaps_to_items: false, avoids_overlaps: false, ..saved };
        follow_saved_prefs(&mut view, changed);
        assert!(!view.prefs.avoids_overlaps, "avoid overlaps follows its saved preference");
        assert!(!view.prefs.is_minimap_shown, "another preference changing leaves the minimap's toggle");
        assert!(!view.prefs.double_click_creates_note);
        assert!(!view.prefs.snaps_to_items);
        follow_saved_prefs(&mut view, SavedViewPrefs { shows_minimap: false, ..changed });
        follow_saved_prefs(&mut view, changed);
        assert!(view.prefs.is_minimap_shown, "the minimap preference turned back on shows it");
    }

    #[test]
    fn switching_the_minimap_anywhere_saves_the_preference_and_view_set_alone_does_not() {
        let _turn = crate::settings::tests::shared_preferences_turn();
        let dir = std::env::temp_dir().join(format!("fc-view-minimap-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        set_minimap_shown(&mut app, false);
        assert!(!app.canvas.view.prefs.is_minimap_shown);
        assert!(!crate::prefs::get().shows_minimap, "the toolbar's button, the menus and the inspector are saved");
        set_minimap_shown(&mut app, true);
        assert!(app.canvas.view.prefs.is_minimap_shown);
        assert!(crate::prefs::get().shows_minimap);
        apply_view_set(&mut app, &ViewSet { minimap: Some(false), ..Default::default() });
        assert!(!app.canvas.view.prefs.is_minimap_shown);
        assert!(crate::prefs::get().shows_minimap, "`view_set` changes this window only");
    }
}
