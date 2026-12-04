//! `keys_reverse`: plays the picked keys backwards in time (MO10.5.2).

use super::keys::{no_keys, take};
use super::{CopiedTrack, KeyInput, KeysReverse, Result, Run, check_time};
use crate::motion::composition::{Key, SAME_INSTANT_MS};
use crate::motion::easing::{Easing, Interpolation};
use crate::motion::timing::{self, EasingValue};

impl Run<'_> {
    pub(super) fn keys_reverse(&mut self, reverse: &KeysReverse) -> Result<()> {
        // The span of every picked key in composition time, so keys of several properties and layers mirror
        // around the same middle and stay in step.
        let mut span: Option<(f32, f32)> = None;
        self.each_track(&reverse.pick, |layer, track, picked| {
            for index in picked {
                let time_ms = track.keys[index].time_ms + layer.offset_ms;
                span = Some(match span {
                    Some((first, last)) => (first.min(time_ms), last.max(time_ms)),
                    None => (time_ms, time_ms),
                });
            }
            Ok(())
        })?;
        let Some((first_ms, last_ms)) = span else { return Err(no_keys(&reverse.pick)) };
        let middle_ms = match reverse.around_ms {
            Some(around_ms) => check_time(around_ms, "around_ms")?,
            None if last_ms - first_ms < SAME_INSTANT_MS => {
                return Err("the picked keys sit at one instant, so there is no time to reverse; pick keys apart".into());
            }
            None => (first_ms + last_ms) * 0.5,
        };
        self.each_track(&reverse.pick, |layer, track, picked| {
            // All picked keys come out first, so a mirrored key never lands on one that hasn't moved yet.
            for key in take(track, picked) {
                let mirrored_ms = 2.0 * middle_ms - (key.time_ms + layer.offset_ms);
                let time_ms = check_time(mirrored_ms - layer.offset_ms, "a reversed key's time")?;
                track.insert(mirrored(key, time_ms));
            }
            Ok(())
        })?;
        Ok(())
    }
}

/// `key` at `time_ms` with its two sides swapped, each mirrored (a handle `[x, y]` becomes `[1 − x, 1 − y]`: the
/// same curve read backwards) and its motion path handles swapped. A hold or a spring shapes its whole segment
/// whichever side it sits on, so it stays.
fn mirrored(key: Key, time_ms: f32) -> Key {
    Key {
        time_ms,
        ease_in: mirrored_side(key.ease_out),
        ease_out: mirrored_side(key.ease_in),
        path_in: key.path_out,
        path_out: key.path_in,
        // These bind a segment to the key that starts it, which reversing changes.
        easing_variable: None,
        length_variable: None,
        ..key
    }
}

pub(super) fn mirrored_side(side: Interpolation) -> Interpolation {
    match side {
        Interpolation::Bezier([x, y]) => Interpolation::Bezier([1.0 - x, 1.0 - y]),
        // A staircase read backwards jumps at the other end of each step.
        Interpolation::Steps(steps) => Interpolation::Steps(crate::motion::easing::Steps { start: !steps.start, ..steps }),
        Interpolation::Linear | Interpolation::Hold | Interpolation::Spring(_) => side,
    }
}

impl Run<'_> {
    /// The keys of a copy (`keys_paste` `reversed`, MO10.6.3) played backwards: every key goes to its mirror image
    /// inside the copied span (times run from the first copied key, so the last key comes first), and the easing
    /// of each segment is mirrored with it. Easing variables become the curve they stand for here: a mirrored curve
    /// is not the variable's. Length variables and path handles follow `keys_reverse`'s rules.
    pub(super) fn reversed_tracks(&self, index: usize, tracks: &[CopiedTrack]) -> Result<Vec<CopiedTrack>> {
        let chain = crate::variables::mode_chain(&self.doc, self.palette, self.compositions[index].frame);
        let times = || tracks.iter().flat_map(|track| track.keys.iter().map(|key| key.time_ms));
        let first_ms = times().fold(f32::INFINITY, f32::min);
        let last_ms = times().fold(f32::NEG_INFINITY, f32::max);
        tracks
            .iter()
            .map(|track| {
                let mut keys = track.keys.clone();
                keys.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
                let mut easings: Vec<Option<Easing>> = Vec::new();
                for key in &keys {
                    let easing = match &key.easing {
                        Some(value) => Some(timing::easing_of(self.palette, &chain, value)?.0),
                        None => None,
                    };
                    easings.push(easing);
                }
                let mut reversed: Vec<KeyInput> = Vec::new();
                for (position, key) in keys.iter().enumerate() {
                    // The segment that ended at this key now starts here, running the other way.
                    let easing = match position.checked_sub(1).and_then(|before| easings[before]) {
                        Some(easing) => Some(EasingValue::Easing(mirrored_easing(easing)?)),
                        None => None,
                    };
                    reversed.push(KeyInput {
                        time_ms: check_time(first_ms + last_ms - key.time_ms, "a reversed key's time")?,
                        value: key.value.clone(),
                        easing,
                        length_ms: None,
                        path_in: key.path_out,
                        path_out: key.path_in,
                    });
                }
                reversed.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
                Ok(CopiedTrack { property: track.property, keys: reversed })
            })
            .collect()
    }
}

/// `easing` read backwards: its two sides swapped, each mirrored (as `keys_reverse` does with a key's sides).
fn mirrored_easing(easing: Easing) -> Result<Easing> {
    let (out, into) = easing.sides()?;
    Ok(Easing::of_sides(mirrored_side(into), mirrored_side(out)))
}
