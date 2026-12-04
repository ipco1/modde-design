//! Text on the canvas while the zoom changes: smooth while it moves, sharp once it stops.
//!
//! Every text keeps the rows of its reference layout at every scale (`rows.rs`), so what changes with the zoom is
//! only the size glyphs are rasterized at and where they land. Two ways to draw that, picked per scale:
//!
//! - **Settled** (a scale that has been drawn for [`SETTLE`]): the text is laid out at exactly that scale and drawn
//!   as egui draws any text, glyphs on whole pixels. Sharp, and nothing is laid out again while it stays.
//! - **Moving** (a scale first drawn less than [`SETTLE`] ago: a zoom, a pinch, a scale animation): the text is laid
//!   out at the nearest zoom step (1/16 octave, `cache.rs`) and drawn scaled by the few percent between that step
//!   and the exact scale ([`Shown::factor`]), its origin left between pixels. Glyphs then move in proportion to the
//!   zoom, a new layout is needed only every few frames, and any other layout of the text can stand in while the
//!   frame's layout time is spent, at the right size.
//!
//! Why not one of them alone: laying out at every exact scale while zooming costs a layout per card per frame,
//! hundreds of them on a heavy board, and drawing a step's layout at its own size (as before) made the text jump
//! 4 % in size against its card every few frames. Scaling a layout only between steps keeps the bitmaps within 2 %
//! of their size, too little to see while moving, and the rest is sharp.
//!
//! The scaled copy costs a copy of the galley's rows each frame, for the texts on screen while zooming only. That is
//! the same order of work as egui's own tessellation of the text, which happens every frame anyway, and far less
//! than laying the text out.

use super::layout::RichLayout;
use super::rows;
use eframe::egui::emath::TSTransform;
use eframe::egui::text::Galley;
use eframe::egui::{self, Painter, Pos2, Shape, epaint::TextShape};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// How long a scale has to be drawn before text is laid out at it exactly. Long enough to see through the gaps
/// between wheel notches and pinch updates (about 16 to 50 ms), short enough that text sharpens right after a zoom.
// ponytail: 150 ms is a guess from those gaps; tune it with a person zooming on a heavy board.
pub const SETTLE: Duration = Duration::from_millis(150);
/// Scales closer than this to 1 apart are the same scale for painting (an f32 rounding, not a zoom).
const SAME_SCALE: f32 = 1e-4;

/// When each scale was first drawn, over the last two frames drawn. Kept per scale, not per text, so a card that
/// comes on screen at a zoom that hasn't changed is sharp from its first frame, while a card whose own scale is
/// animated stays on its zoom steps.
#[derive(Default)]
pub struct SettleClock {
    frame: u64,
    current: HashMap<u32, f64>,
    previous: HashMap<u32, f64>,
}

impl SettleClock {
    /// How long until `scale` has been drawn for [`SETTLE`] at `now` (seconds, egui's input time), counting this
    /// frame; zero once it has. Only the last frame drawn is remembered: a scale drawn then and now keeps its time.
    pub fn remaining(&mut self, frame: u64, now: f64, scale: f32) -> Duration {
        if frame != self.frame {
            std::mem::swap(&mut self.current, &mut self.previous);
            self.current.clear();
            self.frame = frame;
        }
        let key = scale.to_bits();
        let first_seen = match self.current.get(&key) {
            Some(&first_seen) => first_seen,
            None => {
                let first_seen = self.previous.get(&key).copied().unwrap_or(now);
                self.current.insert(key, first_seen);
                first_seen
            }
        };
        let waited = (now - first_seen).max(0.0);
        SETTLE.saturating_sub(Duration::from_secs_f64(waited))
    }
}

/// A layout chosen for a scale, and how to draw it there.
#[derive(Clone)]
pub struct Shown {
    pub layout: Arc<RichLayout>,
    /// Screen points per layout point: the exact scale over the scale the layout was made at.
    pub factor: f32,
    /// The scale is settled and the layout was made at it: drawn as it is, on whole pixels.
    pub is_settled: bool,
}

/// A galley ready to paint at a place: the layout's galley as it is, or a scaled copy whose origin is on a whole
/// pixel with the rest of the offset inside its rows (egui rounds a text's origin to the pixel, which made moving
/// text step against its card).
pub struct Placed {
    pub galley: Arc<Galley>,
    /// Where to paint `galley` (screen points).
    pub origin: Pos2,
    /// Where the layout's origin really is: `origin` plus the offset inside the rows.
    exact_origin: Pos2,
    factor: f32,
}

impl Shown {
    /// Whether the layout is drawn as it was laid out.
    fn is_as_laid_out(&self) -> bool {
        self.is_settled && (self.factor - 1.0).abs() < SAME_SCALE
    }

    /// The galley to paint with its top-left corner at `origin` (screen points). `rotation` (radians) turns it
    /// around `origin`: a rotated text is scaled but keeps egui's rounding of its origin.
    pub fn place(&self, ctx: &egui::Context, origin: Pos2, rotation: f32) -> Placed {
        if self.is_as_laid_out() {
            let galley = self.layout.galley.clone();
            return Placed { galley, origin, exact_origin: origin, factor: 1.0 };
        }
        let on_pixel = if rotation == 0.0 { round_to_pixel(origin, ctx.pixels_per_point()) } else { origin };
        let galley = Arc::new(rows::scaled(&self.layout.galley, self.factor, origin - on_pixel));
        Placed { galley, origin: on_pixel, exact_origin: origin, factor: self.factor }
    }

    /// Paints the text and its decorations (bullets, boxes, rules) where `placed` says, faded by `opacity`.
    pub fn paint(&self, painter: &Painter, placed: &Placed, opacity: f32) {
        painter.add(self.behind_shape(placed, opacity));
        let text = TextShape::new(placed.origin, placed.galley.clone(), crate::theme::text_primary());
        painter.add(text.with_opacity_factor(opacity));
        self.paint_in_front(painter, placed, opacity);
    }

    /// The decorations under the text, as one shape.
    pub fn behind_shape(&self, placed: &Placed, opacity: f32) -> Shape {
        let shape = self.layout.behind_shape(Pos2::ZERO, opacity);
        to_screen(shape, placed)
    }

    /// Paints the decorations over the text (bullets, numbers, checkboxes).
    pub fn paint_in_front(&self, painter: &Painter, placed: &Placed, opacity: f32) {
        painter.add(to_screen(self.layout.front_shape(Pos2::ZERO, opacity), placed));
    }
}

/// A shape laid out from (0, 0) in layout points, moved and scaled to where `placed` draws the layout.
fn to_screen(mut shape: Shape, placed: &Placed) -> Shape {
    shape.transform(TSTransform::new(placed.exact_origin.to_vec2(), placed.factor));
    shape
}

fn round_to_pixel(point: Pos2, pixels_per_point: f32) -> Pos2 {
    let round = |value: f32| (value * pixels_per_point).round() / pixels_per_point;
    Pos2::new(round(point.x), round(point.y))
}
