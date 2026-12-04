//! `motion_apply`'s path drawing operation (MO2.3.4, the Motion pen): the points a person clicks in the viewer.

use super::{Result, Run, check_time};
use crate::design_tree::NodeRef;
use crate::motion::composition::{Key, KeyValue, MAX_KEYS_PER_TRACK, MAX_OFFSET, Property};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Time between two clicks of the Motion pen when the points carry no times (milliseconds).
pub const DEFAULT_PEN_STEP_MS: f32 = 500.0;

/// Draws the motion path of nodes (Motion: the pen in the keyframe tools, MO2.3.4, which makes a position key at
/// each click). Each point is a place the node's centre goes through, in the board's world units: the call writes
/// the `x` and `y` keys that put it there, relative to the design as every key is, so the node ends up on the
/// points whatever its design position. It **replaces** the node's `x` and `y` keys (other properties stay); a
/// node with no layer gets one. Points without a `time_ms` are `step_ms` apart from `start_ms`. `path_out` and
/// `path_in` bend the path at a point as `motion_path_set` does (`[dx, dy]` pixels from the point); left out, the
/// path is straight. Easing stays linear: set it with `keys_interpolation_set`. Nodes inside a group or with a
/// parent link move with it on top of this path.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MotionPathDraw {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    /// The points in the order the node visits them, at least two.
    pub points: Vec<DrawnPoint>,
    /// Composition time of the first point without a `time_ms`. Default 0.
    #[serde(default)]
    pub start_ms: Option<f32>,
    /// Milliseconds between points without a `time_ms`. Default 500.
    #[serde(default)]
    pub step_ms: Option<f32>,
}

/// One point of a drawn path.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DrawnPoint {
    /// World x and y of the node's centre at this point.
    pub x: f32,
    pub y: f32,
    /// Composition time of the point. Default: `start_ms` plus `step_ms` for each point before it. Times must
    /// grow from one point to the next.
    #[serde(default)]
    pub time_ms: Option<f32>,
    /// `[dx, dy]` pixels: the handle towards the previous point. Default: straight.
    #[serde(default)]
    pub path_in: Option<[f32; 2]>,
    /// `[dx, dy]` pixels: the handle towards the next point. Default: straight.
    #[serde(default)]
    pub path_out: Option<[f32; 2]>,
}

impl Run<'_> {
    pub(super) fn motion_path_draw(&mut self, draw: &MotionPathDraw) -> Result<()> {
        if draw.points.len() < 2 {
            return Err("a path needs at least two points".into());
        }
        if draw.points.len() > MAX_KEYS_PER_TRACK {
            return Err(format!("a path has at most {MAX_KEYS_PER_TRACK} points"));
        }
        let times = path_times(draw)?;
        for point in &draw.points {
            for value in [point.x, point.y] {
                if !value.is_finite() || value.abs() > MAX_OFFSET {
                    return Err(format!("a point's x and y are numbers within ±{MAX_OFFSET}"));
                }
            }
            for handle in [point.path_in, point.path_out].into_iter().flatten().flatten() {
                if !handle.is_finite() || handle.abs() > MAX_OFFSET {
                    return Err(format!("a path handle is a number of pixels within ±{MAX_OFFSET}"));
                }
            }
        }
        let (index, nodes) = self.nodes(&draw.composition, &draw.nodes)?;
        for node in nodes {
            let design = self
                .doc
                .item(node)
                .map(|item| item.transform.pos)
                .ok_or_else(|| format!("node {node} is not on this board"))?;
            let layer = self.compositions[index].layer_mut(node);
            layer.tracks.retain(|track| !matches!(track.property, Property::X | Property::Y));
            let last = draw.points.len() - 1;
            let offset_ms = layer.offset_ms;
            for (axis, property) in [(0, Property::X), (1, Property::Y)] {
                let track = layer.track_mut(property);
                for (position, point) in draw.points.iter().enumerate() {
                    let world = if axis == 0 { point.x - design.x } else { point.y - design.y };
                    let mut key = Key::new(times[position] - offset_ms, KeyValue::Number(world));
                    // Ends have no neighbour on their outer side, so only the inner handle means something.
                    key.path_in = point.path_in.filter(|_| position > 0).map(|handle| handle[axis]);
                    key.path_out = point.path_out.filter(|_| position < last).map(|handle| handle[axis]);
                    track.insert(key);
                }
            }
        }
        Ok(())
    }
}

/// The composition time of each point: its own, else `start_ms` plus `step_ms` per point before it; they must grow.
fn path_times(draw: &MotionPathDraw) -> Result<Vec<f32>> {
    let start_ms = check_time(draw.start_ms.unwrap_or(0.0), "start_ms")?;
    let step_ms = check_time(draw.step_ms.unwrap_or(DEFAULT_PEN_STEP_MS), "step_ms")?;
    if step_ms <= 0.0 {
        return Err("step_ms must be more than 0".into());
    }
    let mut times: Vec<f32> = Vec::new();
    for (position, point) in draw.points.iter().enumerate() {
        let time_ms = match point.time_ms {
            Some(time_ms) => check_time(time_ms, "a point's time_ms")?,
            None => start_ms + step_ms * position as f32,
        };
        if let Some(&before) = times.last()
            && time_ms <= before
        {
            return Err(format!("point {position} is at {time_ms} ms, not after the point before ({before} ms)"));
        }
        times.push(time_ms);
    }
    Ok(times)
}
