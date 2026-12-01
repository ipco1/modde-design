//! Baking: a value sampled at every frame becomes a Lottie property with as few keys as reproduce it.
//!
//! The exporter never translates easing curves. It samples what the evaluator shows at each frame and writes those
//! values, so any easing (presets, custom curves, springs) and anything else that changes a frame's pose plays the
//! same in the file. Between two kept keys the player draws a straight line, so a key is dropped only when it sits
//! on the line between its neighbours; a jump (a layer appearing at its in point) is a hold key, so players don't
//! fade it in between frames.

use super::format::{self, Bezier, Keyframe, Property, Value};

/// What a sampled value is, for writing it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shape {
    /// One number (`r`, `o`).
    Number,
    /// A list of numbers (`p`, `s`, a colour).
    Numbers,
    /// A bezier path of `count` vertices, flattened as vertices, in tangents and out tangents.
    Path { count: usize, is_closed: bool },
}

/// One value per frame, from frame 0, and after which frames the value jumps instead of moving.
#[derive(Clone, Debug, Default)]
pub(super) struct Samples {
    values: Vec<Vec<f64>>,
    jumps_after: Vec<bool>,
}

impl Samples {
    /// Adds the next frame's value; `jumps` says the value jumps from this frame to the next.
    pub fn push(&mut self, value: Vec<f64>, jumps: bool) {
        self.values.push(value);
        self.jumps_after.push(jumps);
    }

    /// Whether every frame has the same value.
    pub fn is_still(&self, tolerance: f64) -> bool {
        let Some(first) = self.values.first() else { return true };
        self.values.iter().all(|value| is_close(value, first, tolerance))
    }

    /// The property: still when no frame differs from the first by more than `tolerance`, else the fewest keys
    /// whose straight lines pass within `tolerance` of every frame (and both sides of every jump).
    pub fn property(&self, shape: Shape, tolerance: f64) -> Property {
        let Some(first) = self.values.first() else { return Property::number(0.0) };
        if self.is_still(tolerance) {
            return Property::still(value_of(first, shape));
        }
        let last = self.values.len() - 1;
        let keys = self
            .kept_frames(tolerance)
            .into_iter()
            .map(|index| {
                let is_last = index == last;
                let holds = self.jumps_after[index] && !is_last;
                let moves_on = !is_last && !holds;
                Keyframe {
                    t: index as f32,
                    s: key_value_of(&self.values[index], shape),
                    o: if moves_on { Some(format::LEAVE_LINEAR) } else { None },
                    i: if moves_on { Some(format::ARRIVE_LINEAR) } else { None },
                    h: if holds { Some(1) } else { None },
                }
            })
            .collect();
        Property::Animated { a: 1, k: keys }
    }

    /// The frames that become keys: from each kept frame, the line runs to the farthest frame such that every
    /// frame in between is within `tolerance` of it, at most [`MAX_SEGMENT_FRAMES`] on. Every frame is checked
    /// against the line, not only its neighbours, so a slow curve can't drift away from the keys bit by bit.
    fn kept_frames(&self, tolerance: f64) -> Vec<usize> {
        let last = self.values.len() - 1;
        let mut kept = vec![0];
        let mut start = 0;
        while start < last {
            if self.jumps_after[start] {
                start += 1;
                kept.push(start);
                continue;
            }
            let mut end = start + 1;
            while end < last
                && end - start < MAX_SEGMENT_FRAMES
                && !self.jumps_after[end]
                && self.is_line(start, end + 1, tolerance)
            {
                end += 1;
            }
            kept.push(end);
            start = end;
        }
        kept
    }

    /// Whether every frame strictly between `start` and `end` sits within `tolerance` of the straight line
    /// between them.
    fn is_line(&self, start: usize, end: usize, tolerance: f64) -> bool {
        let (from, to) = (&self.values[start], &self.values[end]);
        if from.len() != to.len() {
            return false;
        }
        let span = (end - start) as f64;
        (start + 1..end).all(|index| {
            let progress = (index - start) as f64 / span;
            let value = &self.values[index];
            let is_on_line =
                |(number, (a, b)): (&f64, (&f64, &f64))| (number - (a + (b - a) * progress)).abs() <= tolerance;
            value.len() == from.len() && value.iter().zip(from.iter().zip(to)).all(is_on_line)
        })
    }
}

/// Longest straight stretch between two keys (frames): it bounds the line check, which looks at every frame of
/// the stretch, to a few hundred steps per frame of the file.
const MAX_SEGMENT_FRAMES: usize = 240;

fn is_close(a: &[f64], b: &[f64], tolerance: f64) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tolerance)
}

fn value_of(numbers: &[f64], shape: Shape) -> Value {
    match shape {
        Shape::Number => Value::Number(numbers.first().copied().unwrap_or(0.0)),
        Shape::Numbers => Value::Numbers(numbers.to_vec()),
        Shape::Path { count, is_closed } => Value::Path(unflatten(numbers, count, is_closed)),
    }
}

/// A keyframe's value: a list even for one number or one path.
fn key_value_of(numbers: &[f64], shape: Shape) -> Value {
    match value_of(numbers, shape) {
        Value::Number(number) => Value::Numbers(vec![number]),
        Value::Path(path) => Value::Paths(vec![path]),
        list @ (Value::Numbers(_) | Value::Paths(_)) => list,
    }
}

/// A path as one list of numbers, for sampling: vertices, then in tangents, then out tangents.
pub(super) fn flatten(path: &Bezier) -> Vec<f64> {
    let mut numbers = Vec::with_capacity(path.v.len() * 6);
    for list in [&path.v, &path.i, &path.o] {
        for point in list {
            numbers.extend_from_slice(point);
        }
    }
    numbers
}

fn unflatten(numbers: &[f64], count: usize, is_closed: bool) -> Bezier {
    let point = |list: usize, index: usize| {
        let at = (list * count + index) * 2;
        [numbers.get(at).copied().unwrap_or(0.0), numbers.get(at + 1).copied().unwrap_or(0.0)]
    };
    Bezier {
        c: is_closed,
        v: (0..count).map(|index| point(0, index)).collect(),
        i: (0..count).map(|index| point(1, index)).collect(),
        o: (0..count).map(|index| point(2, index)).collect(),
    }
}

/// `value` rounded to a thousandth: more is noise in a picture and makes the file bigger.
pub(super) fn round(value: f32) -> f64 {
    (f64::from(value) * 1_000.0).round() / 1_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(values: &[f64]) -> Samples {
        let mut samples = Samples::default();
        for value in values {
            samples.push(vec![*value], false);
        }
        samples
    }

    fn key_times(property: &Property) -> Vec<f32> {
        match property {
            Property::Animated { k, .. } => k.iter().map(|key| key.t).collect(),
            Property::Still { .. } => Vec::new(),
        }
    }

    #[test]
    fn a_value_that_never_changes_is_still() {
        let property = samples(&[3.0, 3.0, 3.0]).property(Shape::Number, 0.001);
        assert!(matches!(property, Property::Still { a: 0, k: Value::Number(value) } if value == 3.0));
    }

    #[test]
    fn frames_on_a_straight_line_are_dropped_and_bends_are_kept() {
        // 0 → 40 in four frames, then held: keys at the start, the bend and the end only.
        let property = samples(&[0.0, 10.0, 20.0, 30.0, 40.0, 40.0, 40.0]).property(Shape::Number, 0.001);
        assert_eq!(key_times(&property), vec![0.0, 4.0, 6.0]);
    }

    #[test]
    fn a_curve_keeps_every_frame_and_the_last_key_has_no_timing_curve() {
        let property = samples(&[0.0, 1.0, 4.0, 9.0]).property(Shape::Number, 0.001);
        assert_eq!(key_times(&property), vec![0.0, 1.0, 2.0, 3.0]);
        let Property::Animated { k, .. } = property else { panic!("animated") };
        assert!(k[0].o.is_some() && k[3].o.is_none() && k[3].i.is_none());
    }

    #[test]
    fn a_jump_is_a_hold_key_followed_by_the_new_value() {
        let mut samples = Samples::default();
        samples.push(vec![0.0], false);
        samples.push(vec![0.0], true);
        samples.push(vec![100.0], false);
        samples.push(vec![100.0], false);
        let Property::Animated { k, .. } = samples.property(Shape::Number, 0.001) else { panic!("animated") };
        let held: Vec<(f32, Option<u8>)> = k.iter().map(|key| (key.t, key.h)).collect();
        assert_eq!(held, vec![(0.0, None), (1.0, Some(1)), (2.0, None), (3.0, None)]);
    }

    #[test]
    fn a_slow_curve_keeps_enough_keys_that_no_frame_drifts_off_the_lines() {
        // Each frame sits within the tolerance of its neighbours' midpoint, but the curve as a whole doesn't.
        let values: Vec<f64> = (0..100).map(|frame| 0.000_4 * f64::from(frame * frame)).collect();
        let tolerance = 0.001;
        let property = samples(&values).property(Shape::Number, tolerance);
        let Property::Animated { k, .. } = &property else { panic!("animated") };
        let number = |key: &Keyframe| match &key.s {
            Value::Numbers(numbers) => numbers[0],
            other => panic!("{other:?}"),
        };
        for pair in k.windows(2) {
            let (start, end) = (pair[0].t as usize, pair[1].t as usize);
            for (frame, value) in values.iter().enumerate().take(end + 1).skip(start) {
                let progress = (frame - start) as f64 / (end - start) as f64;
                let on_line = number(&pair[0]) + (number(&pair[1]) - number(&pair[0])) * progress;
                assert!((value - on_line).abs() <= tolerance, "frame {frame} drifts");
            }
        }
        assert!(k.len() < 60, "still fewer keys than frames: {}", k.len());
    }

    #[test]
    fn a_path_flattens_and_comes_back_the_same() {
        let path = Bezier { c: true, v: vec![[0.0, 0.0], [10.0, 0.0]], i: vec![[0.0, 1.0], [2.0, 3.0]],
            o: vec![[4.0, 5.0], [6.0, 7.0]] };
        assert_eq!(unflatten(&flatten(&path), 2, true), path);
    }
}
