//! Zooming and scrolling the time with the pointer (MO7.4): Alt+wheel zooms around the pointer, Shift+wheel scrolls
//! along the time, and dragging with the middle or right button, or the left button with Space held, pans it.
//! (`=`, `-`, `;` and the footer slider are in `keys.rs` and `mod.rs`.)
//!
//! The wheel is read before the rows are drawn and taken out of the input when it is used, so the rows' own vertical
//! scroll doesn't also move. Space-pan puts a drag area over the rows while Space is held, so the bars and keys
//! underneath don't start their own drags.

use super::TimelineState;
use crate::app::FrankApp;
use eframe::egui::{self, PointerButton, Rect, Sense, Ui, Vec2};

// ponytail: 0.004 per point is about 22 % per wheel notch; tune by hand.
/// How much one point of wheel zooms (the zoom factor is `exp` of points times this).
const ZOOM_PER_POINT: f32 = 0.004;

/// The zoom that fits `duration_ms` in the time area (points per ms), as `fit` sets it.
pub fn fitted_px_per_ms(timeline: &TimelineState, duration_ms: f32) -> f32 {
    (timeline.area.0.width() - 24.0).max(40.0) / duration_ms.max(1.0)
}

/// Zooms the time by `factor`, keeping the instant under screen x `anchor_x` where it is.
pub fn zoom_around(timeline: &mut TimelineState, duration_ms: f32, factor: f32, anchor_x: f32) {
    let fitted = fitted_px_per_ms(timeline, duration_ms);
    let anchor_ms = timeline.time_at(anchor_x);
    timeline.px_per_ms = (timeline.px_per_ms * factor).clamp(fitted * 0.5, fitted * super::MAX_ZOOM_IN);
    timeline.scroll_ms = anchor_ms - (anchor_x - timeline.area.0.left() - super::TIME_ORIGIN) / timeline.px_per_ms;
}

/// Moves the view along the time by `delta_ms` (positive: later), staying inside the composition.
pub fn scroll_by(timeline: &mut TimelineState, duration_ms: f32, delta_ms: f32) {
    let visible_ms = timeline.area.0.width() / timeline.px_per_ms.max(f32::EPSILON);
    let last_scroll_ms = (duration_ms - visible_ms * 0.25).max(0.0);
    timeline.scroll_ms = (timeline.scroll_ms + delta_ms).clamp(0.0, last_scroll_ms);
}

/// The wheel and the middle or right button over the time area `area`, before the rows are drawn.
pub fn handle(app: &mut FrankApp, ui: &Ui, area: Rect, duration_ms: f32) {
    let ctx = ui.ctx();
    let timeline = &mut app.motion_ui.timeline;
    let (scroll, modifiers, pointer) =
        ctx.input(|input| (input.smooth_scroll_delta, input.modifiers, input.pointer.hover_pos()));
    let wheel = scroll.x + scroll.y;
    if let Some(pointer) = pointer.filter(|pointer| area.contains(*pointer))
        && wheel != 0.0
        && (modifiers.alt || modifiers.shift)
    {
        if modifiers.alt {
            zoom_around(timeline, duration_ms, (wheel * ZOOM_PER_POINT).exp(), pointer.x);
        } else {
            scroll_by(timeline, duration_ms, -wheel / timeline.px_per_ms.max(f32::EPSILON));
        }
        ctx.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
    }
    let (is_button_down, origin, delta) = ctx.input(|input| {
        let pointer = &input.pointer;
        let is_down = pointer.button_down(PointerButton::Middle) || pointer.button_down(PointerButton::Secondary);
        (is_down, pointer.press_origin(), pointer.delta())
    });
    if is_button_down && origin.is_some_and(|origin| area.contains(origin)) {
        scroll_by(timeline, duration_ms, -delta.x / timeline.px_per_ms.max(f32::EPSILON));
    }
}

/// With the Hand's key held (Space by default, `motion.hand_hold`: the user's keys when rebound), a drag over the
/// rows pans the time (MO7.4). Drawn after the rows so it takes the drag.
pub fn space_pan(app: &mut FrankApp, ui: &mut Ui, rows: Rect, duration_ms: f32) {
    if !ui.input(|input| crate::shortcuts::is_held(input, "motion.hand_hold")) {
        return;
    }
    let response = ui.interact(rows, ui.scope_id().with("motion-space-pan"), Sense::drag());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
    if response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        let timeline = &mut app.motion_ui.timeline;
        scroll_by(timeline, duration_ms, -response.drag_delta().x / timeline.px_per_ms.max(f32::EPSILON));
    }
}
