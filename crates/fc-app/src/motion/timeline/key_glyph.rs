//! The glyph of a key in the timeline (After Effects' keyframe icons, QA 0.1.5b H2): each half of the glyph shows
//! how one side of the key interpolates. The left half is the way in, the right half the way out.
//!
//! | Side | Half |
//! |:--|:--|
//! | Linear | half a diamond (a point on the outside) |
//! | Hold | half a square (a flat outside) |
//! | Auto (spring, steps) | half a circle |
//! | Bezier (any handle, Easy Ease) | half an hourglass (the outside dips towards the middle) |
//!
//! So two linear sides make a diamond, Linear in + Hold out is a pentagon with its point to the left, two Bezier sides
//! are After Effects' hourglass, and so on for every pair.

use eframe::egui::{self, Color32, Pos2, Shape, Stroke, pos2};
use fc_core::motion::composition::Key;
use fc_core::motion::easing::Interpolation;

/// How far the hourglass half dips towards the middle, as a share of the glyph's half size.
const WAIST_DEPTH: f32 = 0.45;
/// Points along the circle's half: enough that a 10-point glyph looks round.
const ARC_STEPS: usize = 8;

/// How one side of a key interpolates, as far as its glyph tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySide {
    Linear,
    Hold,
    /// A spring or a staircase: it shapes the whole segment by itself, with no handle to show (After Effects' auto
    /// bezier circle). // ponytail: the model has no "auto bezier" side, so these two stand in for the circle.
    Auto,
    Bezier,
}

/// A key's glyph: the way in and the way out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyShape {
    pub in_side: KeySide,
    pub out_side: KeySide,
}

fn side_of(interpolation: Interpolation) -> KeySide {
    match interpolation {
        Interpolation::Linear => KeySide::Linear,
        Interpolation::Hold => KeySide::Hold,
        Interpolation::Bezier(_) => KeySide::Bezier,
        Interpolation::Spring(_) | Interpolation::Steps(_) => KeySide::Auto,
    }
}

pub fn key_shape(key: &Key) -> KeyShape {
    KeyShape { in_side: side_of(key.ease_in), out_side: side_of(key.ease_out) }
}

/// The right half of a glyph of half size `half`, from its top centre `(0, -half)` clockwise to its bottom centre,
/// with the point in the middle of its outer edge at the sequence's middle.
fn right_half(side: KeySide, half: f32) -> Vec<Pos2> {
    match side {
        KeySide::Linear => vec![pos2(0.0, -half), pos2(half, 0.0), pos2(0.0, half)],
        KeySide::Hold => vec![pos2(0.0, -half), pos2(half, -half), pos2(half, 0.0), pos2(half, half), pos2(0.0, half)],
        KeySide::Auto => (0..=2 * ARC_STEPS)
            .map(|step| {
                let angle = std::f32::consts::FRAC_PI_2 * (step as f32 / ARC_STEPS as f32 - 1.0);
                pos2(half * angle.cos(), half * angle.sin())
            })
            .collect(),
        KeySide::Bezier => {
            let depth = half * WAIST_DEPTH;
            // The outer edge is a parabola: full width at the top and bottom, `depth` narrower at the middle.
            let edge = |share: f32| pos2(half - depth * (1.0 - share * share), share * half);
            vec![pos2(0.0, -half), edge(-1.0), edge(-0.5), edge(0.0), edge(0.5), edge(1.0), pos2(0.0, half)]
        }
    }
}

/// The closed outline of a key's glyph around `center`, clockwise, starting at the middle of its left edge. The fill
/// fans out from the first point, and that point sees every other one, so the hourglass dips fill right.
pub fn outline(center: Pos2, half: f32, shape: KeyShape) -> Vec<Pos2> {
    let right = right_half(shape.out_side, half);
    // The way in, mirrored and turned to run bottom to top: bottom centre, left middle, top centre.
    let left: Vec<Pos2> = right_half(shape.in_side, half).iter().rev().map(|point| pos2(-point.x, point.y)).collect();
    let left_middle = left.len() / 2;
    let mut points: Vec<Pos2> = left[left_middle..].to_vec();
    points.extend_from_slice(&right[1..]);
    points.extend_from_slice(&left[1..left_middle]);
    points.into_iter().map(|point| center + point.to_vec2()).collect()
}

pub fn paint_key_shape(painter: &egui::Painter, center: Pos2, half: f32, shape: KeyShape, color: Color32) {
    painter.add(Shape::convex_polygon(outline(center, half, shape), color, Stroke::NONE));
}
