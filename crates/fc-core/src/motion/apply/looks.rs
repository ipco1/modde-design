//! `motion_apply`'s shape and gradient operations (MO17.1 morph, MO17.4 gradient stops). Trim path, the gradient
//! angle and the image scale are ordinary properties (`keys_set` with `trim_end`, `gradient_angle`, …).

use super::{Result, Run, check_time};
use crate::design_tree::NodeRef;
use crate::design_tree::spec::ColorValue;
use crate::math::v2;
use crate::model::{Id, PathPoint};
use crate::motion::composition::SAME_INSTANT_MS;
use crate::motion::easing::Interpolation;
use crate::motion::looks::{self, Keyed, MAX_SHAPE_POINTS, ShapeKey, StopsKey};
use crate::paint::{GradientStop, MAX_STOPS, MIN_STOPS};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A point of a shape key, in pixels from the node's centre.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShapePointInput {
    pub x: f32,
    pub y: f32,
    /// The outgoing bezier handle, in pixels from the point (the incoming one mirrors it). Default: a corner.
    #[serde(default)]
    pub handle_x: f32,
    #[serde(default)]
    pub handle_y: f32,
}

/// Keys a node's shape at an instant (Motion: the Shape row's ◆, or "Morph to…"); between two shape keys the path
/// morphs: points and handles are mixed, and when the counts differ both shapes are resampled to 64 points. The
/// node is a path, rectangle, ellipse or polygon. The shape comes from `points`, else from the design shape of the
/// node `from`, else from the node's own design shape. A key at the same instant replaces the old one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShapeKeySet {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub node: NodeRef,
    /// Composition time.
    pub time_ms: f32,
    /// The shape, in pixels from the node's centre (2 to 512 points).
    #[serde(default)]
    pub points: Option<Vec<ShapePointInput>>,
    /// Another node whose design shape this key takes (its points, from its own centre).
    #[serde(default)]
    pub from: Option<NodeRef>,
    /// Whether the outline closes. Default: as the source shape (a rectangle, ellipse or polygon is closed).
    #[serde(default)]
    pub is_closed: Option<bool>,
    /// How the shape arrives here from the key before (`linear`, `hold`, `{"bezier": [x, y]}`). Default: keep.
    #[serde(default)]
    pub ease_in: Option<Interpolation>,
    /// How it leaves towards the next key. Default: keep.
    #[serde(default)]
    pub ease_out: Option<Interpolation>,
}

/// Removes a node's shape keys (Motion: the Shape row's ◆ on a key): the one at `time_ms`, or all of them. The
/// node goes back to its design shape.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShapeKeysRemove {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub node: NodeRef,
    /// Composition time of the key. Default: every shape key.
    #[serde(default)]
    pub time_ms: Option<f32>,
}

/// A gradient stop as agents write it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StopInput {
    /// 0 to 1 along the gradient.
    pub at: f32,
    /// `#RRGGBB`, `#RRGGBBAA`, `[r, g, b, a]` or a colour variable such as `"$ink"`.
    pub color: ColorValue,
}

/// Keys the stops of a node's first visible gradient fill at an instant (Motion: the Fill section's gradient
/// ◆): between two keys positions and colours are mixed (stops of the same count one by one, else both gradients
/// are read at every position). The stops come from `stops`, else from the fill as designed. A key at the same
/// instant replaces the old one. The gradient's angle is the `gradient_angle` property.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StopsKeySet {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub node: NodeRef,
    /// Composition time.
    pub time_ms: f32,
    /// 2 to 16 stops.
    #[serde(default)]
    pub stops: Option<Vec<StopInput>>,
    #[serde(default)]
    pub ease_in: Option<Interpolation>,
    #[serde(default)]
    pub ease_out: Option<Interpolation>,
}

/// Removes a node's gradient stop keys: the one at `time_ms`, or all of them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StopsKeysRemove {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub node: NodeRef,
    /// Composition time of the key. Default: every stop key.
    #[serde(default)]
    pub time_ms: Option<f32>,
}

/// Puts `key` in time order; one at the same instant is replaced, keeping its easing where `key` has none to give.
fn put<T: Keyed>(keys: &mut Vec<T>, key: T) {
    if let Some(index) = keys.iter().position(|other| (other.time_ms() - key.time_ms()).abs() < SAME_INSTANT_MS) {
        keys[index] = key;
        return;
    }
    let index = keys.partition_point(|other| other.time_ms() < key.time_ms());
    keys.insert(index, key);
}

/// Takes the key at `time_ms` (or every key) out; how many went.
fn take<T: Keyed>(keys: &mut Vec<T>, time_ms: Option<f32>) -> usize {
    let before = keys.len();
    keys.retain(|key| time_ms.is_some_and(|time| (key.time_ms() - time).abs() >= SAME_INSTANT_MS));
    before - keys.len()
}

fn check_interpolation(side: Option<Interpolation>) -> Result<()> {
    side.map_or(Ok(()), |side| side.check().map(|_| ()))
}

impl Run<'_> {
    pub(super) fn shape_key_set(&mut self, set: &ShapeKeySet) -> Result<()> {
        let index = self.composition(&set.composition)?;
        let frame = self.compositions[index].frame;
        let node = self.one_node(frame, &set.node, "node")?;
        let time_ms = check_time(set.time_ms, "time_ms")?;
        check_interpolation(set.ease_in)?;
        check_interpolation(set.ease_out)?;
        let (points, is_closed) = match (&set.points, &set.from) {
            (Some(points), _) => {
                let closed = set.is_closed.unwrap_or(true);
                (points.iter().map(point_of).collect::<Result<Vec<_>>>()?, closed)
            }
            (None, Some(from)) => {
                let source = self.one_node(frame, from, "`from` node")?;
                self.design_shape(source)?
            }
            (None, None) => self.design_shape(node)?,
        };
        let is_closed = set.is_closed.unwrap_or(is_closed);
        if !(2..=MAX_SHAPE_POINTS).contains(&points.len()) {
            return Err(format!("a shape has 2 to {MAX_SHAPE_POINTS} points, not {}", points.len()));
        }
        // The node must be able to take the shape.
        self.design_shape(node)?;
        let layer = self.compositions[index].layer_mut(node);
        let layer_ms = time_ms - layer.offset_ms;
        let old = layer.shape_keys.iter().find(|key| (key.time_ms - layer_ms).abs() < SAME_INSTANT_MS);
        let mut key = ShapeKey::new(layer_ms, points, is_closed);
        key.ease_in = set.ease_in.or(old.map(|old| old.ease_in)).unwrap_or_default();
        key.ease_out = set.ease_out.or(old.map(|old| old.ease_out)).unwrap_or_default();
        put(&mut layer.shape_keys, key);
        if layer.shape_keys.len() > crate::motion::composition::MAX_KEYS_PER_TRACK {
            return Err(format!("a layer holds at most {} shape keys", crate::motion::composition::MAX_KEYS_PER_TRACK));
        }
        Ok(())
    }

    /// The points and closedness of `node`'s shape in Design.
    fn design_shape(&self, node: Id) -> Result<(Vec<PathPoint>, bool)> {
        let item = self.doc.item(node).ok_or_else(|| format!("{node} is not on this board"))?;
        looks::shape_of(item).ok_or_else(|| {
            format!("{} has no outline to morph; use a path, rectangle, ellipse or polygon", item.kind.label().to_lowercase())
        })
    }

    pub(super) fn shape_keys_remove(&mut self, remove: &ShapeKeysRemove) -> Result<()> {
        let index = self.composition(&remove.composition)?;
        let frame = self.compositions[index].frame;
        let node = self.one_node(frame, &remove.node, "node")?;
        let time_ms = remove.time_ms.map(|time| check_time(time, "time_ms")).transpose()?;
        let layer = self.compositions[index].layer_mut(node);
        let at = time_ms.map(|time| time - layer.offset_ms);
        if take(&mut layer.shape_keys, at) == 0 && time_ms.is_some() {
            return Err("that node has no shape key at that time; timeline_read shows them".into());
        }
        Ok(())
    }

    pub(super) fn stops_key_set(&mut self, set: &StopsKeySet) -> Result<()> {
        let index = self.composition(&set.composition)?;
        let frame = self.compositions[index].frame;
        let node = self.one_node(frame, &set.node, "node")?;
        let time_ms = check_time(set.time_ms, "time_ms")?;
        check_interpolation(set.ease_in)?;
        check_interpolation(set.ease_out)?;
        let designed = self.doc.item(node).and_then(looks::first_gradient).map(<[GradientStop]>::to_vec);
        let stops = match &set.stops {
            Some(inputs) => {
                let chain = crate::variables::mode_chain(&self.doc, self.palette, frame);
                inputs
                    .iter()
                    .map(|input| {
                        let (color, variable) = crate::motion::variables::key_color(self.palette, &chain, &input.color)?;
                        Ok(GradientStop { at: input.at, color, variable })
                    })
                    .collect::<Result<Vec<_>>>()?
            }
            None => designed.clone().ok_or("that node has no gradient fill; give `stops` or add one in Design")?,
        };
        if designed.is_none() {
            return Err("that node has no gradient fill to animate; add one in Design first".into());
        }
        if !(MIN_STOPS..=MAX_STOPS).contains(&stops.len()) {
            return Err(format!("a gradient has {MIN_STOPS} to {MAX_STOPS} stops, not {}", stops.len()));
        }
        if stops.iter().any(|stop| !stop.at.is_finite() || !(0.0..=1.0).contains(&stop.at)) {
            return Err("a stop's `at` goes from 0 to 1".into());
        }
        let layer = self.compositions[index].layer_mut(node);
        let layer_ms = time_ms - layer.offset_ms;
        let old = layer.stop_keys.iter().find(|key| (key.time_ms - layer_ms).abs() < SAME_INSTANT_MS);
        let mut key = StopsKey::new(layer_ms, stops);
        key.ease_in = set.ease_in.or(old.map(|old| old.ease_in)).unwrap_or_default();
        key.ease_out = set.ease_out.or(old.map(|old| old.ease_out)).unwrap_or_default();
        put(&mut layer.stop_keys, key);
        if layer.stop_keys.len() > crate::motion::composition::MAX_KEYS_PER_TRACK {
            return Err(format!("a layer holds at most {} stop keys", crate::motion::composition::MAX_KEYS_PER_TRACK));
        }
        Ok(())
    }

    pub(super) fn stops_keys_remove(&mut self, remove: &StopsKeysRemove) -> Result<()> {
        let index = self.composition(&remove.composition)?;
        let frame = self.compositions[index].frame;
        let node = self.one_node(frame, &remove.node, "node")?;
        let time_ms = remove.time_ms.map(|time| check_time(time, "time_ms")).transpose()?;
        let layer = self.compositions[index].layer_mut(node);
        let at = time_ms.map(|time| time - layer.offset_ms);
        if take(&mut layer.stop_keys, at) == 0 && time_ms.is_some() {
            return Err("that node has no stop key at that time; timeline_read shows them".into());
        }
        Ok(())
    }
}

fn point_of(input: &ShapePointInput) -> Result<PathPoint> {
    let max = crate::motion::composition::MAX_OFFSET;
    let numbers = [input.x, input.y, input.handle_x, input.handle_y];
    if numbers.iter().any(|number| !number.is_finite() || number.abs() > max) {
        return Err(format!("a shape point's numbers are pixels within ±{max}"));
    }
    Ok(PathPoint { p: v2(input.x, input.y), handle: v2(input.handle_x, input.handle_y) })
}
