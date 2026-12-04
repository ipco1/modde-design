//! Motion mode (spec `docs/motion-funciones.md`, MO1–MO28): a mode over the frames of a design space. The design
//! space stays the open board; Motion is on while `MotionState::board` is that board, so leaving the board (or
//! picking Design or Draft in the mode switcher) leaves Motion, and there is nothing to keep in step with
//! navigation.
//!
//! The screen follows the owner's layout (AGENTS.md, 2026-11-30; pen M-01 to M-09): the Motion toolbar over the
//! viewer, a DaVinci-style browser of pages and frames on the left (`browser.rs`), the viewer with the transport
//! right below it (`viewer.rs`, `bars.rs`), Design's properties with the Output section at the top on the right
//! (`properties.rs`), and a full-width After Effects panel at the bottom (`timeline/`): composition tabs, the layer
//! list and time area, the graph editor that replaces the layer area, and the render queue tab (`render.rs`).
//!
//! **MCP parity.** Every edit is a `Command::Motion` built in `edit.rs` and sent with `app.dispatch`; the same
//! operations are the `motion_apply` tools. The playhead, playback, time zoom, open tabs, solo and the recording
//! switch are view state (spec 0.4.6) and live here, not in the board.
//!
//! **Cost per frame.** The viewer draws the board posed at the playhead from one posed copy that only re-poses the
//! animated nodes (`fc_core::motion::pose_cache::PosedBoard`); the timeline rows are rebuilt only when the board
//! revision, the composition or the expanded rows change, and drawn through a virtualised scroll area.

pub mod anchor_tool;
pub mod bars;
pub mod blur_preview;
pub mod blur_section;
pub mod component;
pub mod create_tools;
pub mod browser;
pub mod comments;
pub mod curve_editor;
pub mod design_base;
pub mod velocity_dialog;
pub mod edit;
pub mod handles;
pub mod held_tool;
pub mod focus;
pub mod keys;
pub mod layer_columns;
pub mod layer_edit;
pub mod layer_section;
pub mod lightbox;
pub mod matte_preview;
pub mod motion_pen;
pub mod output_ui;
pub mod new_composition;
pub mod onion;
pub mod path;
pub mod playhead;
pub mod precompose;
pub mod properties;
pub mod render;
pub mod saved_style_ui;
pub mod style_menu;
pub mod switch_chips;
pub mod timeline;
pub mod timing;
pub mod transition;
pub mod viewer;
pub mod view_aids;
pub mod view_set;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod looks_tests;
#[cfg(test)]
mod anchor_viewer_tests;
#[cfg(test)]
mod pen_tests;
#[cfg(test)]
mod component_tests;
#[cfg(test)]
mod path_tests;
#[cfg(test)]
mod viewer_aids_tests;
#[cfg(test)]
mod layer_columns_tests;
#[cfg(test)]
mod switches_tests;
#[cfg(test)]
mod nest_tests;
#[cfg(test)]
mod compositions_tests;
#[cfg(test)]
mod markers_tests;
#[cfg(test)]
mod transition_tests;
#[cfg(test)]
mod timing_tests;
#[cfg(test)]
mod timeline_tests;
#[cfg(test)]
mod timeline_clip_tests;
#[cfg(test)]
mod key_shape_tests;
#[cfg(test)]
mod viewer_menu_tests;
#[cfg(test)]
mod child_layers_tests;
#[cfg(test)]
mod keys_layers_tests;
#[cfg(test)]
mod curves_tests;
#[cfg(test)]
mod timeline_p1_tests;
#[cfg(test)]
mod timeline_values_tests;
#[cfg(test)]
mod keys_tests;
#[cfg(test)]
mod browser_tests;

use crate::app::FrankApp;
use crate::{theme, topbar, widgets};
use eframe::egui;
use fc_core::motion::composition::{Composition, Repeat};
use fc_core::motion::pose_cache::PosedBoard;
use fc_core::{BoardId, Id};
use std::time::Instant;

/// Height of the bottom panel when Motion opens (points); the user drags its edge.
const TIMELINE_HEIGHT: f32 = 320.0;
const TIMELINE_MIN_HEIGHT: f32 = 160.0;
// ponytail: 160 points of viewer stay visible; the spec only says "the viewer reduced".
/// What is left of the viewer while the timeline is maximized (points).
const MAXIMIZED_VIEWER_HEIGHT: f32 = 160.0;
/// Width of the frames browser and of the properties panel (points), as in the pen.
const BROWSER_WIDTH: f32 = 304.0;
const PROPERTIES_WIDTH: f32 = 240.0;

/// The tools of the Motion toolbar (MO2), After Effects' keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MotionTool {
    /// V: select and move in the viewer; with recording on (or an animated position) a move writes keys.
    #[default]
    Select,
    /// H: pan the viewer.
    Hand,
    /// Z: click zooms in, Alt+click out.
    Zoom,
    /// W: drag turns the selection around its centre.
    Rotate,
    /// Y: drag moves the anchor point the selection scales and turns around, without moving the layer on screen.
    Anchor,
}

/// The bottom panel's tab: a composition's timeline or the render queue (MO7.1.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BottomTab {
    #[default]
    Timeline,
    RenderQueue,
}

/// A screen rect remembered from the last frame (zero before the first one).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LastRect(pub egui::Rect);

impl Default for LastRect {
    fn default() -> Self {
        LastRect(egui::Rect::ZERO)
    }
}

/// Playback in progress: the playhead follows the clock from where it started.
#[derive(Clone, Copy, Debug)]
pub struct Playback {
    started_at: Instant,
    from_ms: f32,
}

/// Motion's UI state (`FrankApp::motion_ui`). All of it is view state.
#[derive(Default)]
pub struct MotionState {
    /// The design space Motion is open on; `None`: Motion is off.
    pub board: Option<BoardId>,
    /// Open composition tabs, in order, and the one shown: composition ids (`Composition::id`; a frame's default
    /// made first has its frame's id).
    pub tabs: Vec<Id>,
    /// The tab a single click in the browser opened (MO7.1.1): drawn in italics, and replaced by the next single
    /// click. A double-click, an edit of its composition or opening it again with `open_tab` keeps it.
    pub provisional_tab: Option<Id>,
    pub active: Option<Id>,
    pub bottom_tab: BottomTab,
    /// Composition time shown, in milliseconds.
    pub playhead_ms: f32,
    pub playback: Option<Playback>,
    /// Auto-key (MO2.3.1): any change in the viewer or the panel writes a key at the playhead.
    pub is_recording: bool,
    pub tool: MotionTool,
    pub viewer: viewer::ViewerState,
    pub timeline: timeline::TimelineState,
    /// The board posed at the playhead, reused between frames.
    pub posed: PosedBoard,
    /// Keys copied with Ctrl+C, ready for Ctrl+V at the playhead.
    pub key_clipboard: Option<fc_core::motion::read::CopiedKeys>,
    pub queue: render::QueueState,
    /// How long the last viewer frame took to pose and draw (the timeline footer, MO7.5.1).
    pub frame_render_ms: f32,
    pub lightbox: lightbox::LightboxState,
    pub custom_easing: Option<edit::CustomEasing>,
    /// The quick animation menu's choices and its options and stagger windows (MO15, MO8.5.2).
    pub style_ui: style_menu::StyleUi,
    /// Layer management: the copied layers and the name being edited (MO8.11).
    pub layer_ui: layer_edit::LayerUi,
    /// The output section's compatibility notes (MO22.4.1).
    pub output_notes: properties::NotesCache,
    /// The browser's composition row being renamed in place, with the text typed so far (MO1.3).
    pub renaming: Option<browser::Renaming>,
    /// The Precompose dialog (Ctrl+Shift+C, MO8.12.2), while it is open.
    pub precompose: Option<precompose::PrecomposeDialog>,
    /// The *Variant transition* section's steps (MO16.2).
    pub transition: transition::TransitionDraft,
    /// The viewer's picture of the matted layers (MO8.9).
    pub matte_preview: matte_preview::MattePreview,
    /// The open composition's mattes, for the board revision and frame they were read at.
    pub matted: Option<(u64, Id, matte_preview::Matted)>,
    /// The viewer's picture of the layers with motion blur on (MO18.1).
    pub blur_preview: blur_preview::BlurPreview,
    /// The open composition's blurred layers, for the board revision and frame they were read at.
    pub blurred: Option<(u64, Id, blur_preview::Blurred)>,
    /// The panel that has the keyboard, and where the panels are (MO27.1.3).
    pub focus: focus::PanelFocus,
    /// The time code's typed-time field (MO5.3).
    pub time_entry: bars::TimeEntry,
    /// The browser's frames view, sort and page counts (MO3.1, MO3.2).
    pub browser: browser::BrowserState,
    /// Comments at an instant: the open popover, its draft and the pins (MO24).
    pub comments: comments::CommentUi,
    /// Saved animation styles and the property link form (MO15.3, MO15.4, MO19.1).
    pub looks_ui: saved_style_ui::LooksUi,
}

/// Whether Motion is on: the open board is the design space Motion was opened on.
pub fn is_active(app: &FrankApp) -> bool {
    app.motion_ui.board == Some(app.current) && crate::design::is_design_board(app)
}

/// The composition shown in the viewer and the timeline.
pub fn composition(app: &FrankApp) -> Option<&Composition> {
    let composition = app.motion_ui.active?;
    app.doc.timeline.composition_by_id(composition)
}

/// The frame of the composition shown.
pub fn active_frame(app: &FrankApp) -> Option<Id> {
    composition(app).map(|composition| composition.frame)
}

/// The mode switcher's Motion (MO1.1). From Draft it opens the board's design space first (making one with a
/// Desktop frame when there is none, as Design does). Then it opens the selected frame's composition, else the
/// last one shown, else the first composition, else the first frame, making its composition with
/// `composition_create`.
pub fn enter(app: &mut FrankApp) {
    if !crate::design::is_design_board(app) {
        crate::design::open_or_create_design_space(app);
        if !crate::design::is_design_board(app) {
            // The switcher asked which space to open: the pick ends in Motion.
            crate::design::space_list::enter_motion_after_pick(app);
            return;
        }
    }
    app.motion_ui.board = Some(app.current);
    app.motion_ui.playback = None;
    // The properties panel is part of this screen: opening Motion shows it, whatever Draft left (the panel's header
    // button and the top bar's toggle hide and show it, the same `show_inspector` as in the other modes).
    app.show_inspector = true;
    let selected = app.sel.items.iter().find_map(|id| top_frame_of(app, *id));
    let remembered = composition(app).map(Composition::id);
    match (selected, remembered) {
        (Some(frame), _) if active_frame(app) != Some(frame) => open_composition(app, frame),
        (_, Some(remembered)) => open_tab(app, remembered),
        _ => match frame_to_open(app) {
            Some(frame) => open_composition(app, frame),
            None => app.motion_ui.active = None,
        },
    }
}

/// Leaves Motion for Design on the same board (the mode switcher's Design).
pub fn leave(app: &mut FrankApp) {
    app.motion_ui.board = None;
    app.motion_ui.playback = None;
}

/// The frame [`enter`] opens when nothing is selected and no composition was open: the first animated one, else
/// the first frame.
fn frame_to_open(app: &FrankApp) -> Option<Id> {
    let first_composition = app.doc.timeline.compositions.iter().map(|composition| composition.frame).next();
    first_composition.or_else(|| top_frames(&app.doc).first().copied())
}

/// The top-level frame `id` is (or is inside).
pub fn top_frame_of(app: &FrankApp, id: Id) -> Option<Id> {
    let mut current = app.doc.item(id)?;
    for _ in 0..=fc_core::kinds::frame::MAX_DEPTH {
        if fc_core::kinds::frame::is_top_artboard(&app.doc, current) {
            return Some(current.id);
        }
        match fc_core::design_tree::tree_parent(current).and_then(|parent| app.doc.item(parent)) {
            Some(parent) => current = parent,
            None => break,
        }
    }
    None
}

/// The top-level frames of a board, in layer order: what can be a composition (MO1.2.1).
pub fn top_frames(doc: &fc_core::Document) -> Vec<Id> {
    doc.items
        .iter()
        .filter(|item| fc_core::kinds::frame::is_top_artboard(doc, item))
        .map(|item| item.id)
        .collect()
}

/// Opens `frame`'s default composition in a tab and shows it, making it with `composition_create` when the frame
/// has none ("Animate" in the browser, MO3.4).
pub fn open_composition(app: &mut FrankApp, frame: Id) {
    if app.doc.timeline.composition(frame).is_none() && !edit::create_composition(app, frame) {
        return;
    }
    let Some(default) = app.doc.timeline.composition(frame).map(Composition::id) else { return };
    open_tab(app, default);
}

/// Opens composition `composition` (`Composition::id`) in a tab and shows it (a row of the browser, a tab, a
/// nested layer's "Open composition").
pub fn open_tab(app: &mut FrankApp, composition: Id) {
    if app.doc.timeline.composition_by_id(composition).is_none() {
        return;
    }
    let motion = &mut app.motion_ui;
    if !motion.tabs.contains(&composition) {
        motion.tabs.push(composition);
    }
    // Opening a tab for real keeps it, even when a single click opened it first (MO7.1.1).
    if motion.provisional_tab == Some(composition) {
        motion.provisional_tab = None;
    }
    show_tab(app, composition);
}

/// A single click on a composition in the browser (MO7.1.1): shows it in the provisional tab, which the next single
/// click replaces where it is. A composition that already has a tab of its own just shows it; the provisional tab
/// stays provisional until it is opened for real.
pub fn preview_tab(app: &mut FrankApp, composition: Id) {
    if app.doc.timeline.composition_by_id(composition).is_none() {
        return;
    }
    let motion = &mut app.motion_ui;
    if !motion.tabs.contains(&composition) {
        let replaced = motion.provisional_tab.and_then(|old| motion.tabs.iter().position(|tab| *tab == old));
        match replaced {
            Some(position) => motion.tabs[position] = composition,
            None => motion.tabs.push(composition),
        }
        motion.provisional_tab = Some(composition);
    }
    show_tab(app, composition);
}

/// Makes `composition` (it has a tab) the one the viewer and the timeline show.
fn show_tab(app: &mut FrankApp, composition: Id) {
    let motion = &mut app.motion_ui;
    if motion.active != Some(composition) {
        motion.active = Some(composition);
        motion.playhead_ms = 0.0;
        motion.playback = None;
        motion.timeline.selected_keys.clear();
        motion.timeline.markers.selected = None;
        motion.viewer.fit_requested = true;
    }
}

/// Closes a composition tab (Ctrl+W); the composition stays.
pub fn close_tab(app: &mut FrankApp, composition: Id) {
    let motion = &mut app.motion_ui;
    motion.tabs.retain(|tab| *tab != composition);
    if motion.provisional_tab == Some(composition) {
        motion.provisional_tab = None;
    }
    if motion.active == Some(composition) {
        motion.active = motion.tabs.last().copied();
        motion.playback = None;
        motion.viewer.fit_requested = true;
    }
}

/// Space: plays from the playhead, or pauses where it is (MO5.1). Play stays inside the work area when there is
/// one (MO5.1.1): from a playhead outside it, or at its end, play starts at its start.
pub fn toggle_playback(app: &mut FrankApp) {
    let motion = &mut app.motion_ui;
    if motion.playback.take().is_some() {
        return;
    }
    let Some(span) = composition(app).map(Composition::play_span) else { return };
    let motion = &mut app.motion_ui;
    let from_ms = if span.contains(motion.playhead_ms) { motion.playhead_ms } else { span.start_ms };
    motion.playback = Some(Playback { started_at: Instant::now(), from_ms });
}

/// Moves the playhead to `time_ms` (clamped to the composition) and stops playback.
pub fn seek(app: &mut FrankApp, time_ms: f32) {
    let duration_ms = composition(app).map_or(0.0, |composition| composition.duration_ms);
    app.motion_ui.playback = None;
    app.motion_ui.playhead_ms = time_ms.clamp(0.0, duration_ms.max(0.0));
}

/// Steps the playhead by whole frames (Page Up / Page Down, MO5.2), landing on the frame grid.
pub fn step_frames(app: &mut FrankApp, frames: f32) {
    let Some(composition) = composition(app) else { return };
    let frame_ms = composition.frame_ms();
    let current = (app.motion_ui.playhead_ms / frame_ms).round();
    seek(app, (current + frames) * frame_ms);
}

/// Moves the playhead while playing, after the repeat mode, inside the work area (or the whole composition); a
/// composition that plays once stops at the end.
fn advance_playback(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(playback) = app.motion_ui.playback else { return };
    let Some(composition) = composition(app) else {
        app.motion_ui.playback = None;
        return;
    };
    let elapsed_ms = playback.started_at.elapsed().as_secs_f32() * 1_000.0;
    let (time_ms, has_ended) = playback_time(composition, playback.from_ms, elapsed_ms);
    app.motion_ui.playhead_ms = time_ms;
    if has_ended {
        app.motion_ui.playback = None;
        return;
    }
    // Playback is what the user asked for, so it runs under reduced motion too; it stops with Space.
    ctx.request_repaint();
}

/// The playhead `elapsed_ms` after play started at `from_ms`, and whether a single play has ended: it moves
/// through the work area (or the whole composition) after the repeat mode, at the composition's preview speed
/// (MO5.5). A negative speed plays backwards: the span is walked from its end, and a play that starts at the
/// span's start begins at its end.
pub fn playback_time(composition: &Composition, from_ms: f32, elapsed_ms: f32) -> (f32, bool) {
    let span = composition.play_span();
    let advanced_ms = elapsed_ms * composition.speed.abs();
    let is_backwards = composition.speed < 0.0;
    // Backwards is forwards through the span mirrored around its middle.
    let mirror = |time_ms: f32| span.start_ms + span.end_ms - time_ms;
    let mut start_from_ms = if is_backwards { mirror(from_ms) } else { from_ms };
    if is_backwards && start_from_ms >= span.end_ms {
        start_from_ms = span.start_ms;
    }
    let since_start_ms = (start_from_ms - span.start_ms).max(0.0) + advanced_ms;
    let has_ended = composition.repeat == Repeat::Once && since_start_ms >= span.length_ms();
    let time_ms = span.time_at(composition.repeat, since_start_ms);
    (if is_backwards { mirror(time_ms) } else { time_ms }, has_ended)
}

/// Poses the board at the playhead (`MotionState::posed`), timing it for the footer.
pub fn pose(app: &mut FrankApp) {
    let Some(active) = app.motion_ui.active else { return };
    let Some(composition) = app.doc.timeline.composition_by_id(active) else { return };
    let started = Instant::now();
    let playhead_ms = app.motion_ui.playhead_ms;
    app.motion_ui.posed.pose_at(&app.doc, app.doc_revision, composition, playhead_ms);
    app.motion_ui.frame_render_ms = started.elapsed().as_secs_f32() * 1_000.0;
}

/// The Motion screen: top bar, timeline across the bottom, browser and properties at the sides, viewer in the
/// middle. Returns the viewer's rect, where the toasts go.
pub fn shell(app: &mut FrankApp, ui: &mut egui::Ui) -> egui::Rect {
    let ctx = ui.ctx().clone();
    // A composition that was deleted (undo, an agent) closes its tab.
    let gone: Vec<Id> =
        app.motion_ui.tabs.iter().copied().filter(|tab| app.doc.timeline.composition_by_id(*tab).is_none()).collect();
    for tab in gone {
        close_tab(app, tab);
    }
    advance_playback(app, &ctx);
    render::poll(app, &ctx);
    egui::Panel::top("topbar")
        .exact_size(theme::TOPBAR_HEIGHT)
        .resizable(false)
        .frame(widgets::docked_frame())
        .show(ui, |ui| topbar::show(app, ui));
    let bottom_panel = if app.motion_ui.timeline.is_maximized {
        // The panel takes all but a strip of viewer (MO7.6). A panel id of its own keeps the height the user
        // dragged the normal one to.
        let height = (ui.available_height() - MAXIMIZED_VIEWER_HEIGHT).max(TIMELINE_MIN_HEIGHT);
        egui::Panel::bottom("motion-timeline-maximized")
            .exact_size(height)
            .resizable(false)
            .frame(widgets::docked_frame())
            .show(ui, |ui| timeline::show(app, ui))
    } else {
        egui::Panel::bottom("motion-timeline")
            .default_size(TIMELINE_HEIGHT)
            .min_size(TIMELINE_MIN_HEIGHT)
            .resizable(true)
            .frame(widgets::docked_frame())
            .show(ui, |ui| timeline::show(app, ui))
    };
    app.motion_ui.focus.note_rect(focus::MotionPanel::Timeline, bottom_panel.response.rect);
    let left = egui::Panel::left("motion-browser")
        .exact_size(BROWSER_WIDTH)
        .resizable(false)
        .frame(widgets::docked_frame())
        .show(ui, |ui| browser::show(app, ui));
    app.motion_ui.focus.note_rect(focus::MotionPanel::Browser, left.response.rect);
    if app.show_inspector {
        egui::Panel::right("motion-properties")
            .exact_size(PROPERTIES_WIDTH)
            .resizable(false)
            .frame(widgets::docked_frame())
            .show(ui, |ui| properties::show(app, ui));
    }
    let mut viewer_rect = ui.max_rect();
    egui::CentralPanel::no_frame().show(ui, |ui| {
        viewer_rect = viewer::show(app, ui);
    });
    // The viewer panel is the viewer and the transport strip under it.
    let viewer_panel = egui::Rect::from_min_max(viewer_rect.min, viewer_rect.max + egui::vec2(0.0, viewer::TRANSPORT_HEIGHT));
    app.motion_ui.focus.note_rect(focus::MotionPanel::Viewer, viewer_panel);
    edit::show_custom_easing(app, &ctx);
    velocity_dialog::show(app, &ctx);
    precompose::show(app, &ctx);
    style_menu::show(app, &ctx);
    viewer_rect
}
