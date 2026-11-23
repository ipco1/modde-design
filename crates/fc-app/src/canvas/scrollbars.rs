//! Scrollbars (DR3.2): thin bars along the canvas's right and bottom edges, shown on an axis when the board's
//! content reaches past the view on that axis. Dragging a thumb pans; clicking the track centres the view there.
//!
//! The scrolled range is the content plus the visible area, so the view can always be dragged back to the
//! content. While a thumb is dragged that range stays frozen, so the thumb follows the pointer exactly.

use super::camera::visible_world;
use super::index::union;
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Rect, Sense, pos2};
use fc_core::{Aabb, v2};

/// Thickness of a bar (screen points), and while hovered or dragged.
const THICKNESS: f32 = 6.0;
const THICKNESS_HOVERED: f32 = 8.0;
/// Gap between a bar and the canvas edge.
const EDGE: f32 = 2.0;
/// Space kept free at both ends of a track, so the two bars don't meet in the corner.
const TRACK_INSET: f32 = 12.0;
/// Shortest thumb (screen points), so a huge board still has something to grab.
const MIN_THUMB: f32 = 24.0;
/// Thumb colour: the secondary grey, see-through so the board shows behind it.
const THUMB_ALPHA: f32 = 0.35;
const THUMB_ALPHA_HOVERED: f32 = 0.6;

#[derive(Default)]
pub struct ScrollbarState {
    /// The world range frozen at the start of a thumb drag.
    drag_range: Option<Aabb>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bar {
    Horizontal,
    Vertical,
}

/// Paints both bars and pans the camera when one is dragged or clicked.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, canvas: Rect) {
    let Some(content) = app.canvas.view.index.content_bounds() else { return };
    let visible = visible_world(&app.canvas.cam, canvas);
    let range = app.canvas.view.scrollbars.drag_range.unwrap_or_else(|| union(content, visible));
    for bar in [Bar::Horizontal, Bar::Vertical] {
        bar_ui(app, ui, canvas, bar, range, visible);
    }
}

fn bar_ui(app: &mut FrankApp, ui: &egui::Ui, canvas: Rect, bar: Bar, range: Aabb, visible: Aabb) {
    let (range_min, range_max, view_min, view_max) = match bar {
        Bar::Horizontal => (range.min.x, range.max.x, visible.min.x, visible.max.x),
        Bar::Vertical => (range.min.y, range.max.y, visible.min.y, visible.max.y),
    };
    let range_len = range_max - range_min;
    let is_scrollable = view_min > range_min + 0.5 || view_max < range_max - 0.5;
    let is_dragging = app.canvas.view.scrollbars.drag_range.is_some();
    if !is_scrollable && !is_dragging {
        return;
    }
    let track = track_rect(canvas, bar, THICKNESS_HOVERED);
    let (track_start, track_end) = along(track, bar);
    let track_len = track_end - track_start;
    let geometry = Thumb::new(range_len, view_min - range_min, view_max - view_min, track_len);
    let id = ui.scope_id().with(("fc-scrollbar", bar == Bar::Vertical));
    let response = ui.interact(track, id, Sense::click_and_drag());
    let is_active = response.hovered() || response.dragged();
    let thickness = if is_active { THICKNESS_HOVERED } else { THICKNESS };
    let thumb = thumb_rect(track_rect(canvas, bar, thickness), bar, track_start + geometry.start, geometry.len);
    let alpha = if is_active { THUMB_ALPHA_HOVERED } else { THUMB_ALPHA };
    ui.painter().rect_filled(thumb, thickness * 0.5, theme::text_secondary().gamma_multiply(alpha));
    let world_per_point = geometry.world_per_point;

    if response.drag_started() {
        app.canvas.view.scrollbars.drag_range = Some(range);
    }
    if response.dragged() {
        let delta = response.drag_delta();
        let moved = match bar {
            Bar::Horizontal => v2(delta.x, 0.0),
            Bar::Vertical => v2(0.0, delta.y),
        };
        let zoom = app.canvas.cam.zoom;
        app.canvas.cam.offset -= crate::theme::vec(moved * world_per_point * zoom);
    }
    if response.drag_stopped() {
        app.canvas.view.scrollbars.drag_range = None;
    }
    if response.clicked()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let along_track = match bar {
            Bar::Horizontal => pointer.x,
            Bar::Vertical => pointer.y,
        };
        let share = ((along_track - track_start) / track_len).clamp(0.0, 1.0);
        let target = range_min + share * range_len;
        let center = (visible.min + visible.max) * 0.5;
        let new_center = match bar {
            Bar::Horizontal => v2(target, center.y),
            Bar::Vertical => v2(center.x, target),
        };
        app.canvas.cam.center_on(canvas, new_center);
    }
}

/// Where the thumb sits on its track, all along the bar's direction.
#[derive(Debug, PartialEq)]
struct Thumb {
    /// From the track's start (screen points).
    start: f32,
    len: f32,
    /// World units the view moves per point of thumb travel.
    world_per_point: f32,
}

impl Thumb {
    /// For a scrolled range of `range_len` world units, a view `view_len` long starting `view_offset` into it, and
    /// a track `track_len` points long.
    fn new(range_len: f32, view_offset: f32, view_len: f32, track_len: f32) -> Thumb {
        let range_len = range_len.max(view_len).max(1e-3);
        let len = (view_len / range_len * track_len).clamp(MIN_THUMB.min(track_len), track_len);
        let world_travel = range_len - view_len;
        let point_travel = track_len - len;
        if world_travel <= 0.0 || point_travel <= 0.0 {
            return Thumb { start: 0.0, len, world_per_point: 0.0 };
        }
        let share = (view_offset / world_travel).clamp(0.0, 1.0);
        Thumb { start: share * point_travel, len, world_per_point: world_travel / point_travel }
    }
}

/// The strip along the canvas edge a bar lives in.
fn track_rect(canvas: Rect, bar: Bar, thickness: f32) -> Rect {
    match bar {
        Bar::Horizontal => Rect::from_min_max(
            pos2(canvas.left() + TRACK_INSET, canvas.bottom() - EDGE - thickness),
            pos2(canvas.right() - TRACK_INSET, canvas.bottom() - EDGE),
        ),
        Bar::Vertical => Rect::from_min_max(
            pos2(canvas.right() - EDGE - thickness, canvas.top() + TRACK_INSET),
            pos2(canvas.right() - EDGE, canvas.bottom() - TRACK_INSET),
        ),
    }
}

/// Start and end of `rect` along the bar's direction.
fn along(rect: Rect, bar: Bar) -> (f32, f32) {
    match bar {
        Bar::Horizontal => (rect.left(), rect.right()),
        Bar::Vertical => (rect.top(), rect.bottom()),
    }
}

fn thumb_rect(track: Rect, bar: Bar, start: f32, len: f32) -> Rect {
    match bar {
        Bar::Horizontal => Rect::from_min_max(pos2(start, track.top()), pos2(start + len, track.bottom())),
        Bar::Vertical => Rect::from_min_max(pos2(track.left(), start), pos2(track.right(), start + len)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thumb_shows_the_visible_share_and_where_it_is() {
        // A view half the range, a quarter of the way in, on a 400-point track.
        let thumb = Thumb::new(2000.0, 500.0, 1000.0, 400.0);
        assert_eq!(thumb, Thumb { start: 100.0, len: 200.0, world_per_point: 5.0 });
    }

    #[test]
    fn a_huge_range_keeps_a_grabbable_thumb_and_the_ends_line_up() {
        let at_end = Thumb::new(1_000_000.0, 999_000.0, 1000.0, 400.0);
        assert_eq!(at_end.len, MIN_THUMB);
        assert!((at_end.start + at_end.len - 400.0).abs() < 1e-3);
        assert_eq!(Thumb::new(1000.0, 0.0, 1000.0, 400.0).world_per_point, 0.0, "nothing to scroll");
    }
}
