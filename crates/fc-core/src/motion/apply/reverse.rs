//! `keys_reverse`: plays the picked keys backwards in time (MO10.5.2).

use super::keys::{no_keys, take};
use super::{KeysReverse, Result, Run, check_time};
use crate::motion::composition::{Key, SAME_INSTANT_MS};
use crate::motion::easing::Interpolation;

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

fn mirrored_side(side: Interpolation) -> Interpolation {
    match side {
        Interpolation::Bezier([x, y]) => Interpolation::Bezier([1.0 - x, 1.0 - y]),
        Interpolation::Linear | Interpolation::Hold | Interpolation::Spring(_) => side,
    }
}
