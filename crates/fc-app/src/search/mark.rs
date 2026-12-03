//! Where a result is on the canvas (DR12.1.4, DR12.2): moving the camera to an item, and the accent ring that marks
//! it. A result opened from the search box gets a ring that fades out; while the find bar is open, every match on
//! the board gets a thin ring and the current one a strong one.
//!
//! The matching words inside the card are marked by highlight.rs, with the same fade.

use crate::app::FrankApp;
use crate::canvas::Camera;
use crate::theme;
use eframe::egui::{self, Color32, Painter, Rect, Stroke, StrokeKind};
use fc_core::{Aabb, BoardId, Id, V2, v2};
use std::time::Duration;

/// How long the ring of an opened result stays (seconds). Long enough to find it after the camera moved.
const MARK_SECS: f64 = 2.4;
/// Gap between the card's edge and the ring (points on screen).
const RING_GAP: f32 = 6.0;
const RING_WIDTH: f32 = 3.0;
const MATCH_RING_WIDTH: f32 = 1.5;
const RING_RADIUS: f32 = 10.0;
/// Below this zoom, text on cards gets hard to read; a result is brought up to it.
const READABLE_ZOOM: f32 = 0.6;
/// Share of the view the focused item may fill, at most.
const FOCUS_COVERAGE: f32 = 0.6;
/// Closest zoom a result is brought to (a small note isn't blown up).
const MAX_FOCUS_ZOOM: f32 = 1.5;
/// The canvas camera's zoom limits.
const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 8.0;

/// The ring of an opened result.
pub struct Mark {
    board: BoardId,
    pub(super) item: Id,
    /// Where the item was in `doc.items` when it was marked (checked before use).
    at: usize,
    /// `egui` input time when it appeared (seconds).
    started_at: Option<f64>,
    /// The query's words (folded), marked inside the card while the ring shows. Empty for a result opened without a
    /// query (a recent).
    pub(super) terms: Vec<String>,
}

/// Opens `board` (if it isn't open), selects `item` and moves the camera so it is in the middle and readable, then
/// marks it with a ring that fades, and its text with the words in `terms`.
pub fn show_item(app: &mut FrankApp, board: BoardId, item: Id, terms: Vec<String>) {
    app.open_board(board);
    let Some(at) = app.doc.items.iter().position(|found| found.id == item) else { return };
    let bounds = app.doc.transform_at(&app.doc.items[at], app.time).aabb();
    app.sel.set(item);
    focus_camera(&mut app.canvas.cam, app.canvas.rect, bounds);
    // Opening a board for the first time asks for a fit; the item wins.
    app.canvas.fit_requested = false;
    app.search_ui.mark = Some(Mark { board, item, at, started_at: None, terms });
}

/// Moves the camera to `bounds` (world units): centred, keeping the zoom if it is readable and the item fits.
pub(super) fn focus_camera(cam: &mut Camera, rect: Rect, bounds: Aabb) {
    let size = (bounds.max - bounds.min).max(v2(1.0, 1.0));
    let fit_zoom = (rect.width() * FOCUS_COVERAGE / size.x).min(rect.height() * FOCUS_COVERAGE / size.y);
    let fit_zoom = fit_zoom.clamp(MIN_ZOOM, MAX_FOCUS_ZOOM);
    cam.zoom = cam.zoom.clamp(READABLE_ZOOM.min(fit_zoom), fit_zoom).clamp(MIN_ZOOM, MAX_ZOOM);
    cam.center_on(rect, center(bounds));
}

fn center(bounds: Aabb) -> V2 {
    (bounds.min + bounds.max) * 0.5
}

/// The rings on the open board: the opened result's (fading) and the find bar's matches. Called from the canvas
/// overlays.
pub fn paint(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    let now = ui.input(|input| input.time);
    let prefers_reduced_motion = theme::prefers_reduced_motion(ui.ctx());
    if let Some(find) = &app.search_ui.find {
        let current = find.current_item();
        for &(item, at) in find.matches() {
            let is_current = Some(item) == current;
            let width = if is_current { RING_WIDTH } else { MATCH_RING_WIDTH };
            ring(app, painter, rect, (item, at), Stroke::new(width, theme::accent()));
        }
    }
    let Some(mark) = &app.search_ui.mark else { return };
    let Some(opacity) = opacity(app, now, prefers_reduced_motion) else { return };
    let stroke = Stroke::new(RING_WIDTH, theme::accent().gamma_multiply(opacity));
    ring(app, painter, rect, (mark.item, mark.at), stroke);
    let remaining = Duration::from_secs_f64(MARK_SECS - (now - mark.started_at.unwrap_or(now)));
    if prefers_reduced_motion {
        ui.ctx().request_repaint_after(remaining);
    } else {
        ui.ctx().request_repaint();
    }
}

/// How visible the opened result's mark is at `now` (input time, seconds): fading out over [`MARK_SECS`], solid
/// until it goes under reduced motion. `None` when there is no mark on the open board or it is over.
pub(super) fn opacity(app: &FrankApp, now: f64, prefers_reduced_motion: bool) -> Option<f32> {
    let mark = app.search_ui.mark.as_ref().filter(|mark| mark.board == app.current)?;
    let age = now - mark.started_at.unwrap_or(now);
    if age >= MARK_SECS {
        return None;
    }
    // Fading explains that the mark is temporary.
    Some(if prefers_reduced_motion { 1.0 } else { (1.0 - age / MARK_SECS) as f32 })
}

/// Starts the fade clock of a new mark on the frame it is first painted, and drops a mark that is over. Called
/// once per frame from the search UI.
pub(super) fn tick(app: &mut FrankApp, now: f64) {
    let Some(mark) = &mut app.search_ui.mark else { return };
    let started_at = *mark.started_at.get_or_insert(now);
    if now - started_at >= MARK_SECS {
        app.search_ui.mark = None;
    }
}

/// A ring around `item`, found at index `at` of `doc.items` when that is still right.
fn ring(app: &FrankApp, painter: &Painter, rect: Rect, (item, at): (Id, usize), stroke: Stroke) {
    let Some(bounds) = bounds_of(app, item, at) else { return };
    let cam = app.canvas.cam;
    let screen = Rect::from_min_max(cam.to_screen(rect, bounds.min), cam.to_screen(rect, bounds.max));
    if !screen.intersects(rect) || stroke.color == Color32::TRANSPARENT {
        return;
    }
    painter.rect_stroke(screen.expand(RING_GAP), RING_RADIUS, stroke, StrokeKind::Outside);
}

/// The item's world bounds: from the board index when `at` still points at it, else from the document.
fn bounds_of(app: &FrankApp, item: Id, at: usize) -> Option<Aabb> {
    let index = &app.canvas.view.index;
    let is_at = app.doc.items.get(at).is_some_and(|found| found.id == item);
    if is_at && index.is_fresh(&app.doc, app.current, app.doc_revision, app.time) {
        return index.item_bounds().get(at).copied();
    }
    let found = if is_at { app.doc.items.get(at) } else { app.doc.item(item) }?;
    Some(app.doc.transform_at(found, app.time).aabb())
}
