//! Snapping in time: the time grid (MO13.4) and the targets a key, bar or playhead sticks to (MO13.3).
//!
//! **The time grid** says which instants the app puts a key, a bar or the playhead on when the user places it with
//! the pointer or nudges it: every `step` frames (the default is every frame, as Rive's "Snap Keys"), or anywhere
//! (`off`, to put keys between frames). The grid is a property of the composition, but commands never round to it:
//! `keys_set` and `keys_move` take the exact time they are given, so an agent can always place a key between
//! frames. `keys_quantize` is the explicit "put them on the frame grid".
//!
//! **Snap targets** are the instants a dragged thing is pulled to when it comes near: the playhead, other keys,
//! layer in and out points, markers, the work area's ends and the composition's start and end. [`SnapTargets`]
//! holds them sorted, so asking for the nearest one is a binary search, whatever the number of keys.

use super::composition::{Composition, Property};
use crate::model::Id;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most frames one grid step may span (a second at the highest frame rate).
pub const MAX_GRID_STEP: u32 = 240;

/// Where keys, bars and the playhead land when placed by the pointer or the nudge keys (MO13.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TimeGrid {
    /// Every this many frames of the composition's fps: `{"frames": 1}` is every frame (the default),
    /// `{"frames": 5}` every fifth.
    Frames(u32),
    /// Anywhere: keys can sit between frames.
    Off,
}

impl Default for TimeGrid {
    fn default() -> Self {
        TimeGrid::Frames(1)
    }
}

impl TimeGrid {
    pub fn is_default(&self) -> bool {
        *self == TimeGrid::default()
    }

    /// The grid if its step is usable (1 to [`MAX_GRID_STEP`] frames).
    pub fn check(self) -> Result<TimeGrid, String> {
        match self {
            TimeGrid::Frames(step) if !(1..=MAX_GRID_STEP).contains(&step) => {
                Err(format!("a grid step is 1 to {MAX_GRID_STEP} frames, not {step}"))
            }
            grid => Ok(grid),
        }
    }
}

impl Composition {
    /// How long one grid step lasts; `None` when the grid is off.
    pub fn grid_step_ms(&self) -> Option<f32> {
        match self.time_grid {
            TimeGrid::Off => None,
            TimeGrid::Frames(step) => Some(step.max(1) as f32 * 1_000.0 / self.fps),
        }
    }

    /// `time_ms` on the nearest grid line (every `step` frames from 0), or as it is when the grid is off.
    /// [`Composition::snap`] is the frame grid whatever the grid says; this one follows it.
    pub fn grid_snap(&self, time_ms: f32) -> f32 {
        match self.time_grid {
            TimeGrid::Off => time_ms,
            TimeGrid::Frames(step) => {
                let step = step.max(1) as f32;
                (time_ms * self.fps / (1_000.0 * step)).round() * step * 1_000.0 / self.fps
            }
        }
    }

    /// A move of `delta_ms` as whole grid steps, so a key that was on the grid stays on it and one between lines
    /// keeps its distance to them. Computed from the fps, so that 30 frames at 60 fps is exactly 500 ms.
    pub fn grid_snap_delta(&self, delta_ms: f32) -> f32 {
        self.grid_snap(delta_ms)
    }
}

/// What a snap target is, so a drag can leave out the things that move with it (a dragged bar's own keys).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapSource {
    Playhead,
    /// The composition's start and end.
    Edge,
    Key {
        node: Id,
        property: Property,
    },
    LayerIn(Id),
    LayerOut(Id),
    /// A composition marker.
    Marker,
    /// A marker on a layer's bar, which moves with the bar.
    LayerMarker(Id),
    WorkAreaStart,
    WorkAreaEnd,
}

/// The instants a drag is pulled to, sorted and without repeats.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnapTargets {
    times_ms: Vec<f32>,
}

/// Targets closer than this are one (a key and a marker on the same frame).
const SAME_TARGET_MS: f32 = 0.01;

impl SnapTargets {
    /// Every target of `composition` and the playhead for which `keeps(source, time_ms)` is true.
    pub fn collect(composition: &Composition, playhead_ms: f32, keeps: impl Fn(SnapSource, f32) -> bool) -> Self {
        let mut times_ms = Vec::new();
        let mut add = |source: SnapSource, time_ms: f32| {
            if time_ms.is_finite() && keeps(source, time_ms) {
                times_ms.push(time_ms);
            }
        };
        add(SnapSource::Playhead, playhead_ms);
        add(SnapSource::Edge, 0.0);
        add(SnapSource::Edge, composition.duration_ms);
        for layer in &composition.layers {
            add(SnapSource::LayerIn(layer.node), layer.in_ms.unwrap_or(0.0));
            add(SnapSource::LayerOut(layer.node), layer.out_ms.unwrap_or(composition.duration_ms));
            for track in &layer.tracks {
                let source = SnapSource::Key { node: layer.node, property: track.property };
                for key in &track.keys {
                    add(source, key.time_ms + layer.offset_ms);
                }
            }
        }
        for marker in &composition.markers {
            let source = marker.layer.map_or(SnapSource::Marker, SnapSource::LayerMarker);
            add(source, composition.marker_time_ms(marker));
        }
        if composition.work_area.is_some() {
            let span = composition.play_span();
            add(SnapSource::WorkAreaStart, span.start_ms);
            add(SnapSource::WorkAreaEnd, span.end_ms);
        }
        times_ms.sort_by(f32::total_cmp);
        times_ms.dedup_by(|later, earlier| (*later - *earlier).abs() < SAME_TARGET_MS);
        SnapTargets { times_ms }
    }

    pub fn is_empty(&self) -> bool {
        self.times_ms.is_empty()
    }

    /// The target nearest to `time_ms` when it is within `tolerance_ms`.
    pub fn nearest(&self, time_ms: f32, tolerance_ms: f32) -> Option<f32> {
        let after = self.times_ms.partition_point(|target| *target < time_ms);
        let before = after.checked_sub(1).map(|index| self.times_ms[index]);
        let after = self.times_ms.get(after).copied();
        let nearest = match (before, after) {
            (Some(before), Some(after)) => {
                if time_ms - before <= after - time_ms {
                    before
                } else {
                    after
                }
            }
            (Some(only), None) | (None, Some(only)) => only,
            (None, None) => return None,
        };
        ((nearest - time_ms).abs() <= tolerance_ms).then_some(nearest)
    }

    /// `time_ms` pulled to the nearest target within `tolerance_ms`, else unchanged.
    pub fn snap(&self, time_ms: f32, tolerance_ms: f32) -> f32 {
        self.nearest(time_ms, tolerance_ms).unwrap_or(time_ms)
    }

    /// A move of `delta_ms` of things at `moving_ms`, adjusted so the one that would land nearest to a target
    /// within `tolerance_ms` lands on it; `None` when none lands near one.
    pub fn snap_move(&self, moving_ms: impl Iterator<Item = f32>, delta_ms: f32, tolerance_ms: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        for time_ms in moving_ms {
            let landing_ms = time_ms + delta_ms;
            let Some(target_ms) = self.nearest(landing_ms, tolerance_ms) else { continue };
            let adjustment_ms = target_ms - landing_ms;
            if best.is_none_or(|best| adjustment_ms.abs() < best.abs()) {
                best = Some(adjustment_ms);
            }
        }
        best.map(|adjustment_ms| delta_ms + adjustment_ms)
    }
}
