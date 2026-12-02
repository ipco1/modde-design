//! A layer's motion path in two dimensions (MO14.2, MO14.3): where the node is along the curve its `x` and `y`
//! keys draw, at an even speed, and which way the path heads there.
//!
//! **Even speed.** Between two instants where the node has both an `x` and a `y` key with the same easing, and
//! at least one bent handle, the two axes are one cubic bezier (`composition.rs`). The easing's progress is then
//! the share of the curve's **length** travelled, not of its parameter, so a linear easing moves the same distance
//! every frame along a bent path, as After Effects does. A straight segment (no handle) is already even, and axes
//! keyed at different instants or with different easings follow their own tracks (`PropertyTrack::sample`).
//!
//! **Heading.** [`heading_degrees`] is the direction the position moves at an instant, read from the positions
//! around it (a chord that grows until the node has moved [`MIN_CHORD`]), so it holds for any keys: before the
//! first key and after the last the path's end directions, at a pause the direction it last moved or will move.
//! `orient_along_path` adds it to the node's rotation (`evaluate.rs`).
//!
//! Nothing here is saved: the evaluation recomputes it from the keys on every replica.

use super::composition::{Key, KeyValue, Property, PropertyTrack, SAME_INSTANT_MS, TimeLayer};
use super::easing;
use crate::math::{V2, cubic_bezier, v2};

/// Straight pieces the curve's length is measured with. 64 keep a half-turn curve's speed within 0.1 %.
const ARC_SAMPLES: usize = 64;
/// How far the node must move between the two instants a heading is read from (world units): far enough that
/// float rounding can't turn it (0.5 px at 1 000 px from the design is ~0.003°), close enough to be the tangent.
pub const MIN_CHORD: f32 = 0.5;
/// Half the window of the first heading read, then doubled until the node has moved (milliseconds).
const FIRST_HALF_WINDOW_MS: f32 = 0.25;
/// Doublings before giving up on a node that never moves (0.25 ms × 2^30 is past any composition).
const MAX_DOUBLINGS: usize = 30;

/// The node's offset from its design (`x`, `y`) at layer time `layer_time_ms`.
pub fn position(layer: &TimeLayer, layer_time_ms: f32) -> V2 {
    let x_track = layer.track(Property::X);
    let y_track = layer.track(Property::Y);
    if let (Some(x_track), Some(y_track)) = (x_track, y_track)
        && let Some(on_curve) = along_curve(x_track, y_track, layer_time_ms)
    {
        return on_curve;
    }
    v2(axis(x_track, layer_time_ms), axis(y_track, layer_time_ms))
}

fn axis(track: Option<&PropertyTrack>, layer_time_ms: f32) -> f32 {
    match track.and_then(|track| track.sample(layer_time_ms)) {
        Some(KeyValue::Number(number)) => number,
        Some(KeyValue::Color(_)) | None => 0.0,
    }
}

/// The direction the node's position heads at layer time `layer_time_ms`, in degrees clockwise from the right
/// (screen axes, y down); `None` when its position never changes.
pub fn heading_degrees(layer: &TimeLayer, layer_time_ms: f32) -> Option<f32> {
    let times = [Property::X, Property::Y]
        .into_iter()
        .filter_map(|property| layer.track(property))
        .flat_map(|track| track.keys.iter().map(|key| key.time_ms));
    let first = times.clone().fold(f32::INFINITY, f32::min);
    let last = times.fold(f32::NEG_INFINITY, f32::max);
    if first >= last {
        return None;
    }
    let center = layer_time_ms.clamp(first, last);
    let mut half = FIRST_HALF_WINDOW_MS;
    for _ in 0..MAX_DOUBLINGS {
        let start = (center - half).max(first);
        let end = (center + half).min(last);
        let chord = position(layer, end) - position(layer, start);
        if chord.length() >= MIN_CHORD {
            return Some(chord.y.atan2(chord.x).to_degrees());
        }
        if start <= first && end >= last {
            return None;
        }
        half *= 2.0;
    }
    None
}

/// The position on the 2D curve of the segment holding `layer_time_ms`, when both axes make one (see the module
/// doc); `None` otherwise.
fn along_curve(x_track: &PropertyTrack, y_track: &PropertyTrack, layer_time_ms: f32) -> Option<V2> {
    let (x_from, x_to) = segment(x_track, layer_time_ms)?;
    let (y_from, y_to) = segment(y_track, layer_time_ms)?;
    let is_same_span = (x_from.time_ms - y_from.time_ms).abs() < SAME_INSTANT_MS
        && (x_to.time_ms - y_to.time_ms).abs() < SAME_INSTANT_MS;
    let is_same_easing = x_from.ease_out == y_from.ease_out && x_to.ease_in == y_to.ease_in;
    let is_bent = [x_from.path_out, y_from.path_out, x_to.path_in, y_to.path_in].iter().any(Option::is_some);
    if !is_same_span || !is_same_easing || !is_bent {
        return None;
    }
    let curve = Curve::of(x_from, x_to, y_from, y_to)?;
    let span = x_to.time_ms - x_from.time_ms;
    let fraction = if span > 0.0 { (layer_time_ms - x_from.time_ms) / span } else { 1.0 };
    let progress = easing::progress(x_from.ease_out, x_to.ease_in, fraction);
    Some(curve.at_share(progress))
}

/// The two keys around `layer_time_ms` (the one at or before it and the one after).
fn segment(track: &PropertyTrack, layer_time_ms: f32) -> Option<(&Key, &Key)> {
    let after = track.keys.partition_point(|key| key.time_ms <= layer_time_ms);
    let from = track.keys.get(after.checked_sub(1)?)?;
    let to = track.keys.get(after)?;
    Some((from, to))
}

/// One segment's cubic bezier, with its length measured once.
struct Curve {
    points: [V2; 4],
    /// The length from the start to each of `ARC_SAMPLES + 1` evenly spaced parameters.
    lengths: [f32; ARC_SAMPLES + 1],
}

impl Curve {
    fn of(x_from: &Key, x_to: &Key, y_from: &Key, y_to: &Key) -> Option<Curve> {
        let number = |key: &Key| match key.value {
            KeyValue::Number(number) => Some(number),
            KeyValue::Color(_) => None,
        };
        let start = v2(number(x_from)?, number(y_from)?);
        let end = v2(number(x_to)?, number(y_to)?);
        let third = (end - start) / 3.0;
        let leave = start + v2(x_from.path_out.unwrap_or(third.x), y_from.path_out.unwrap_or(third.y));
        let arrive = end + v2(x_to.path_in.unwrap_or(-third.x), y_to.path_in.unwrap_or(-third.y));
        let points = [start, leave, arrive, end];
        let mut lengths = [0.0; ARC_SAMPLES + 1];
        let mut previous = start;
        for (index, length) in lengths.iter_mut().enumerate().skip(1) {
            let point = cubic_bezier(start, leave, arrive, end, index as f32 / ARC_SAMPLES as f32);
            *length = (point - previous).length();
            previous = point;
        }
        for index in 1..=ARC_SAMPLES {
            lengths[index] += lengths[index - 1];
        }
        Some(Curve { points, lengths })
    }

    fn total(&self) -> f32 {
        self.lengths[ARC_SAMPLES]
    }

    fn point(&self, parameter: f32) -> V2 {
        let [start, leave, arrive, end] = self.points;
        cubic_bezier(start, leave, arrive, end, parameter)
    }

    /// The point `share` of the way along the curve's length. Outside 0–1 (an overshooting easing) it goes on in
    /// a straight line along the end's direction, at the same speed.
    fn at_share(&self, share: f32) -> V2 {
        let [start, _, _, end] = self.points;
        let total = self.total();
        if total <= 0.0 {
            return start;
        }
        if share > 1.0 {
            return end + self.end_direction() * (share - 1.0) * total;
        }
        if share < 0.0 {
            return start + self.start_direction() * share * total;
        }
        let distance = share * total;
        let after = self.lengths.partition_point(|length| *length < distance).clamp(1, ARC_SAMPLES);
        let (below, above) = (self.lengths[after - 1], self.lengths[after]);
        let within = if above > below { (distance - below) / (above - below) } else { 0.0 };
        self.point((after as f32 - 1.0 + within) / ARC_SAMPLES as f32)
    }

    /// The unit direction the curve arrives along: from its last measured piece.
    fn end_direction(&self) -> V2 {
        unit(self.points[3] - self.point(1.0 - 1.0 / ARC_SAMPLES as f32))
    }

    fn start_direction(&self) -> V2 {
        unit(self.point(1.0 / ARC_SAMPLES as f32) - self.points[0])
    }
}

fn unit(vector: V2) -> V2 {
    let length = vector.length();
    if length > 0.0 { vector / length } else { V2::ZERO }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::composition::Key;

    /// A layer that runs from (-300, 150) to (300, -150) in 2 s along an S curve, linear.
    fn s_curve() -> TimeLayer {
        let mut layer = TimeLayer::new(1);
        let mut key = |property, time_ms, value, path_in, path_out| {
            let mut key = Key::new(time_ms, KeyValue::Number(value));
            key.path_in = path_in;
            key.path_out = path_out;
            layer.track_mut(property).insert(key);
        };
        key(Property::X, 0.0, -300.0, None, Some(300.0));
        key(Property::X, 2_000.0, 300.0, Some(-300.0), None);
        key(Property::Y, 0.0, 150.0, None, Some(-260.0));
        key(Property::Y, 2_000.0, -150.0, Some(260.0), None);
        layer
    }

    #[test]
    fn a_linear_easing_moves_the_same_distance_every_frame_along_a_bent_path() {
        let layer = s_curve();
        let steps: Vec<f32> = (0..60)
            .map(|frame| {
                let at = |frame: usize| position(&layer, frame as f32 * 2_000.0 / 60.0);
                (at(frame + 1) - at(frame)).length()
            })
            .collect();
        let mean = steps.iter().sum::<f32>() / steps.len() as f32;
        for step in steps {
            assert!((step - mean).abs() / mean < 0.01, "{step} against a mean of {mean}");
        }
    }

    #[test]
    fn the_path_still_starts_and_ends_on_its_keys() {
        let layer = s_curve();
        assert_eq!(position(&layer, 0.0), v2(-300.0, 150.0));
        assert!((position(&layer, 2_000.0) - v2(300.0, -150.0)).length() < 0.01);
        assert_eq!(position(&layer, 5_000.0), v2(300.0, -150.0));
    }

    #[test]
    fn the_heading_is_the_curves_tangent_even_at_its_ends() {
        let layer = s_curve();
        let leave = heading_degrees(&layer, 0.0).unwrap();
        assert!((leave - (-260.0f32).atan2(300.0).to_degrees()).abs() < 0.5, "{leave}");
        let before = heading_degrees(&layer, -100.0).unwrap();
        assert!((before - leave).abs() < 1e-3, "before the first key it faces the start direction");
        let arrive = heading_degrees(&layer, 2_000.0).unwrap();
        assert!((arrive - (-260.0f32).atan2(300.0).to_degrees()).abs() < 0.5, "{arrive}");
    }

    #[test]
    fn a_node_that_never_moves_has_no_heading() {
        let mut layer = TimeLayer::new(1);
        layer.track_mut(Property::X).insert(Key::new(0.0, KeyValue::Number(10.0)));
        layer.track_mut(Property::X).insert(Key::new(500.0, KeyValue::Number(10.0)));
        assert_eq!(heading_degrees(&layer, 200.0), None);
        assert_eq!(heading_degrees(&TimeLayer::new(2), 0.0), None);
    }

    #[test]
    fn axes_keyed_with_different_easings_follow_their_own_tracks() {
        let mut layer = s_curve();
        let x_track = layer.track_mut(Property::X);
        x_track.keys[0].ease_out = crate::motion::easing::Interpolation::Hold;
        assert_eq!(position(&layer, 1_000.0).x, -300.0, "x holds while y moves");
    }
}
