//! How the view moves from one slide to the next while presenting (DR13.3).
//!
//! The presentation is the board's camera pointed at each slide in turn, so a transition is a camera animation:
//! `glide` moves the view to the next slide, `fade` dims it, jumps and comes back, `cut` shows the next slide at
//! once. Which one comes from the preference `slide_transition`. Reduced motion always cuts, and so does the first
//! slide of a presentation (nothing explains a change there). The animation is UI state: the board does not change.
//!
//! A glide moves the centre of the view in a straight line and the zoom by a constant ratio per second, so a jump
//! between a small and a large slide doesn't speed up at the end.

use crate::canvas::Camera;
use crate::prefs::SlideTransition;
use crate::theme;
use eframe::egui::{self, Rect, Vec2};
use fc_core::V2;

/// How long a transition takes (seconds). Long enough to follow where the view goes, short enough that the speaker
/// isn't waiting.
pub const DURATION_SECS: f64 = 0.45;
/// Strongest the dim of a fade gets: it covers the board completely at the half-way point.
const FADE_PEAK: f32 = 1.0;

/// A transition in progress.
#[derive(Clone, Copy, Debug)]
pub struct Transition {
    kind: SlideTransition,
    from: Camera,
    to: Camera,
    /// `ctx` time in seconds when it began.
    started_at: f64,
}

/// What a frame of a transition asks the presentation to do.
#[derive(Clone, Copy, Debug)]
pub struct Step {
    /// The camera to show now.
    pub camera: Camera,
    /// How much the dim of a fade covers the board, 0 to 1. 0 for a glide.
    pub dim: f32,
    /// Whether the transition is over, so the caller drops it.
    pub is_done: bool,
}

impl Transition {
    /// Begins a transition of `kind` from the camera `from` to `to`.
    pub fn begin(kind: SlideTransition, from: Camera, to: Camera, now: f64) -> Transition {
        Transition { kind, from, to, started_at: now }
    }

    /// The state at time `now`.
    pub fn step(&self, now: f64, rect: Rect) -> Step {
        let progress = (((now - self.started_at) / DURATION_SECS) as f32).clamp(0.0, 1.0);
        let is_done = progress >= 1.0;
        match self.kind {
            SlideTransition::Glide => {
                Step { camera: interpolate(self.from, self.to, ease(progress), rect), dim: 0.0, is_done }
            }
            SlideTransition::Fade => {
                let camera = if progress < 0.5 { self.from } else { self.to };
                Step { camera, dim: fade_dim(progress), is_done }
            }
            SlideTransition::Cut => Step { camera: self.to, dim: 0.0, is_done: true },
        }
    }
}

/// The transition a slide change really uses: a cut for the first slide and under reduced motion.
pub fn effective_kind(
    wanted: SlideTransition,
    is_first_slide: bool,
    ctx: &egui::Context,
) -> SlideTransition {
    if is_first_slide || theme::prefers_reduced_motion(ctx) { SlideTransition::Cut } else { wanted }
}

/// Smooth start and end (smoothstep), 0 to 1.
fn ease(progress: f32) -> f32 {
    progress * progress * (3.0 - 2.0 * progress)
}

/// 0 at the start, up to [`FADE_PEAK`] at the middle, 0 at the end.
fn fade_dim(progress: f32) -> f32 {
    let distance_from_middle = (progress - 0.5).abs() * 2.0;
    (1.0 - distance_from_middle) * FADE_PEAK
}

/// The camera `amount` (0 to 1) of the way from `from` to `to`, moving the world point at the centre of `rect` in a
/// straight line and the zoom by a constant ratio.
pub fn interpolate(from: Camera, to: Camera, amount: f32, rect: Rect) -> Camera {
    let from_center = from.to_world(rect, rect.center());
    let to_center = to.to_world(rect, rect.center());
    let center: V2 = from_center + (to_center - from_center) * amount;
    let zoom = from.zoom * (to.zoom / from.zoom).powf(amount);
    let mut camera = Camera { offset: Vec2::ZERO, zoom };
    camera.center_on(rect, center);
    camera
}

/// Paints the dim of a fade over the board: the canvas colour at `dim` strength.
pub fn paint_dim(ui: &egui::Ui, rect: Rect, dim: f32) {
    if dim <= 0.0 {
        return;
    }
    ui.painter().rect_filled(rect, 0.0, theme::bg_canvas().gamma_multiply(dim));
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};
    use fc_core::v2;

    fn rect() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 600.0))
    }

    fn looking_at(center: V2, zoom: f32) -> Camera {
        let mut camera = Camera { offset: Vec2::ZERO, zoom };
        camera.center_on(rect(), center);
        camera
    }

    #[test]
    fn a_glide_starts_on_the_old_slide_ends_on_the_new_and_zooms_by_a_constant_ratio() {
        let from = looking_at(v2(0.0, 0.0), 1.0);
        let to = looking_at(v2(2000.0, 500.0), 0.25);
        let start = interpolate(from, to, 0.0, rect());
        let end = interpolate(from, to, 1.0, rect());
        assert!((start.zoom - 1.0).abs() < 1e-4 && (end.zoom - 0.25).abs() < 1e-4);
        let middle = interpolate(from, to, 0.5, rect());
        assert!((middle.zoom - 0.5).abs() < 1e-4, "the geometric mean of 1 and 0.25");
        let center = middle.to_world(rect(), rect().center());
        assert!((center.x - 1000.0).abs() < 0.5 && (center.y - 250.0).abs() < 0.5, "{center:?}");
    }

    #[test]
    fn a_transition_is_over_after_its_duration_and_a_cut_is_over_at_once() {
        let from = looking_at(v2(0.0, 0.0), 1.0);
        let to = looking_at(v2(900.0, 0.0), 1.0);
        let glide = Transition::begin(SlideTransition::Glide, from, to, 10.0);
        assert!(!glide.step(10.1, rect()).is_done);
        let last = glide.step(10.0 + DURATION_SECS + 0.01, rect());
        assert!(last.is_done);
        assert!((last.camera.zoom - to.zoom).abs() < 1e-4);
        let cut = Transition::begin(SlideTransition::Cut, from, to, 10.0);
        assert!(cut.step(10.0, rect()).is_done);
    }

    #[test]
    fn a_fade_dims_to_the_peak_in_the_middle_and_jumps_there_unseen() {
        let from = looking_at(v2(0.0, 0.0), 1.0);
        let to = looking_at(v2(900.0, 0.0), 0.5);
        let fade = Transition::begin(SlideTransition::Fade, from, to, 0.0);
        let before = fade.step(DURATION_SECS * 0.25, rect());
        let at_peak = fade.step(DURATION_SECS * 0.5, rect());
        let after = fade.step(DURATION_SECS * 0.75, rect());
        assert_eq!(before.camera.zoom, from.zoom, "still on the old slide while it dims");
        assert_eq!(after.camera.zoom, to.zoom, "already on the new slide while it clears");
        assert!((at_peak.dim - FADE_PEAK).abs() < 1e-3);
        assert!(before.dim > 0.0 && before.dim < at_peak.dim && after.dim < at_peak.dim);
        assert_eq!(fade.step(0.0, rect()).dim, 0.0);
    }

    #[test]
    fn reduced_motion_and_the_first_slide_always_cut() {
        let ctx = egui::Context::default();
        ctx.global_style_mut(|style| style.animation_time = 0.2);
        assert_eq!(effective_kind(SlideTransition::Glide, true, &ctx), SlideTransition::Cut);
        assert_eq!(effective_kind(SlideTransition::Glide, false, &ctx), SlideTransition::Glide);
        ctx.global_style_mut(|style| style.animation_time = 0.0);
        assert_eq!(effective_kind(SlideTransition::Fade, false, &ctx), SlideTransition::Cut, "reduced motion");
    }
}
