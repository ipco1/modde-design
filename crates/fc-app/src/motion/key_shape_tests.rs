//! The key glyphs of the timeline show each side's interpolation, as After Effects' icons do (QA 0.1.5b, H2).

use super::timeline::key_glyph::{KeySide, KeyShape, key_shape, outline};
use eframe::egui::{Pos2, pos2};
use fc_core::motion::composition::{Key, KeyValue};
use fc_core::motion::easing::{Interpolation, Spring, Steps};

const HALF: f32 = 5.0;
const SIDES: [KeySide; 4] = [KeySide::Linear, KeySide::Hold, KeySide::Auto, KeySide::Bezier];

fn key(ease_in: Interpolation, ease_out: Interpolation) -> Key {
    Key { ease_in, ease_out, ..Key::new(0.0, KeyValue::Number(1.0)) }
}

fn shape(in_side: KeySide, out_side: KeySide) -> KeyShape {
    KeyShape { in_side, out_side }
}

#[test]
fn a_key_shows_how_each_side_interpolates() {
    let bezier = Interpolation::Bezier([0.33, 0.0]);
    let spring = Interpolation::Spring(Spring { bounce: 0.3 });
    let steps = Interpolation::Steps(Steps { count: 4, start: false });
    let cases = [
        (Interpolation::Linear, Interpolation::Linear, shape(KeySide::Linear, KeySide::Linear)),
        (Interpolation::Linear, Interpolation::Hold, shape(KeySide::Linear, KeySide::Hold)),
        (Interpolation::Linear, bezier, shape(KeySide::Linear, KeySide::Bezier)),
        (bezier, bezier, shape(KeySide::Bezier, KeySide::Bezier)),
        (bezier, Interpolation::Linear, shape(KeySide::Bezier, KeySide::Linear)),
        (bezier, Interpolation::Hold, shape(KeySide::Bezier, KeySide::Hold)),
        (Interpolation::Hold, Interpolation::Hold, shape(KeySide::Hold, KeySide::Hold)),
        (Interpolation::Linear, spring, shape(KeySide::Linear, KeySide::Auto)),
        (steps, steps, shape(KeySide::Auto, KeySide::Auto)),
    ];
    for (ease_in, ease_out, expected) in cases {
        assert_eq!(key_shape(&key(ease_in, ease_out)), expected, "in {ease_in:?}, out {ease_out:?}");
    }
}

#[test]
fn a_hold_out_with_a_linear_in_is_no_longer_a_whole_square() {
    // It used to turn the whole glyph into a square whatever the way in was.
    let shape = key_shape(&key(Interpolation::Linear, Interpolation::Hold));
    assert_ne!(shape.in_side, shape.out_side);
}

#[test]
fn every_pair_of_sides_draws_a_closed_outline_inside_the_glyph_square_starting_in_the_middle_of_the_left_edge() {
    let center = pos2(100.0, 50.0);
    for in_side in SIDES {
        for out_side in SIDES {
            let points = outline(center, HALF, shape(in_side, out_side));
            let label = format!("{in_side:?} in, {out_side:?} out");
            assert!(points.len() >= 4, "{label}: {points:?}");
            for point in &points {
                assert!((point.x - center.x).abs() <= HALF + 0.001 && (point.y - center.y).abs() <= HALF + 0.001, "{label}: {point:?}");
            }
            assert_eq!(points[0].y, center.y, "{label}: starts at the left edge's middle");
            assert!(points[0].x < center.x, "{label}: the start is on the left half");
            assert!(has_no_repeated_neighbour(&points), "{label}: {points:?}");
            assert!(is_clockwise(&points), "{label}");
        }
    }
}

#[test]
fn two_linear_sides_make_a_diamond_and_two_bezier_sides_an_hourglass() {
    let center = Pos2::ZERO;
    let diamond = outline(center, HALF, shape(KeySide::Linear, KeySide::Linear));
    assert_eq!(diamond.len(), 4);
    for corner in [pos2(-HALF, 0.0), pos2(0.0, -HALF), pos2(HALF, 0.0), pos2(0.0, HALF)] {
        assert!(diamond.contains(&corner), "{corner:?} in {diamond:?}");
    }
    let hourglass = outline(center, HALF, shape(KeySide::Bezier, KeySide::Bezier));
    // The corners are full width, the middle of each side dips in.
    assert!(hourglass.contains(&pos2(HALF, -HALF)) && hourglass.contains(&pos2(-HALF, HALF)));
    let waist = hourglass.iter().filter(|point| point.y == 0.0).map(|point| point.x.abs()).fold(f32::INFINITY, f32::min);
    assert!(waist < HALF * 0.8, "the waist is {waist} from the middle");
    let widest = hourglass.iter().map(|point| point.x.abs()).fold(0.0, f32::max);
    assert_eq!(widest, HALF);
}

#[test]
fn linear_in_with_hold_out_has_a_point_on_the_left_and_a_flat_right() {
    let points = outline(Pos2::ZERO, HALF, shape(KeySide::Linear, KeySide::Hold));
    assert_eq!(points[0], pos2(-HALF, 0.0), "the point is at the left");
    assert!(points.contains(&pos2(HALF, -HALF)) && points.contains(&pos2(HALF, HALF)), "the right is a flat edge");
    assert!(!points.contains(&pos2(-HALF, -HALF)), "the left has no square corner");
}

fn has_no_repeated_neighbour(points: &[Pos2]) -> bool {
    points.iter().zip(points.iter().cycle().skip(1)).all(|(a, b)| a != b)
}

/// In screen coordinates (y down) a clockwise outline has a positive signed area.
fn is_clockwise(points: &[Pos2]) -> bool {
    let area: f32 = points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum();
    area > 0.0
}
