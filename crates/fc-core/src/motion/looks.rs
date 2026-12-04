//! Animating a node's shape, gradient and trim (spec MO17.1 morph, MO17.2 trim path, MO17.4 gradients and image
//! fill).
//!
//! Numbers animate as ordinary tracks (`Property::TrimStart`, `TrimEnd`, `TrimOffset`, `GradientAngle`,
//! `ImageScale`). A shape and a gradient's stops are lists, so they have keys of their own on the layer
//! ([`ShapeKey`], [`StopsKey`]): a snapshot at an instant, with the easing of its two sides, which the viewer and
//! the renders draw by writing the sampled list onto the posed node ([`apply_look`]), as they write a fill key.
//!
//! - **Morph.** Two shapes with the same number of points mix point by point (position and handle). With different
//!   counts both are cut into [`RESAMPLE_POINTS`] corner points along their length first, so a square becomes a
//!   circle without anyone matching points by hand.
//! - **Trim path** shows only the stretch from `trim_start + trim_offset` to `trim_end + trim_offset` (per cent of
//!   the outline's length); on a closed outline it wraps round. The trimmed outline is an open path of corner
//!   points drawn along the curve, so the viewer and every export draw the same line.
//! - **Gradients.** Stops with the same count mix one by one; with different counts both gradients are read at
//!   every position of either and mixed. The angle and the image's scale are numbers (`Property`).

use super::easing::{self, Interpolation};
use crate::math::{V2, v2};
use crate::model::{Id, Item, ItemKind, PathPoint, Rgba};
use crate::paint::{self, FillKind, GradientStop};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Points both shapes of a morph are cut into when their counts differ.
// ponytail: 64 corner points read as a smooth curve at design sizes; a morph between very different shapes could
// match their corners instead.
pub const RESAMPLE_POINTS: usize = 64;
/// Most points a shape key holds.
pub const MAX_SHAPE_POINTS: usize = 512;
/// Two gradient positions closer than this are one when stops of different counts are mixed.
const SAME_POSITION: f32 = 1e-4;

/// The path's points at an instant (MO17.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShapeKey {
    /// Layer time.
    pub time_ms: f32,
    /// Local points, as `Path` keeps them (relative to the node's centre; `handle` is the outgoing handle).
    pub points: Vec<PathPoint>,
    /// Whether the outline closes (a morph takes the first key's).
    #[serde(default = "yes")]
    pub is_closed: bool,
    #[serde(default, skip_serializing_if = "Interpolation::is_linear")]
    pub ease_in: Interpolation,
    #[serde(default, skip_serializing_if = "Interpolation::is_linear")]
    pub ease_out: Interpolation,
}

fn yes() -> bool {
    true
}

/// The first gradient fill's stops at an instant (MO17.4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StopsKey {
    /// Layer time.
    pub time_ms: f32,
    pub stops: Vec<GradientStop>,
    #[serde(default, skip_serializing_if = "Interpolation::is_linear")]
    pub ease_in: Interpolation,
    #[serde(default, skip_serializing_if = "Interpolation::is_linear")]
    pub ease_out: Interpolation,
}

/// A snapshot key: its time and the easing of its two sides.
pub trait Keyed {
    fn time_ms(&self) -> f32;
    fn ease_in(&self) -> Interpolation;
    fn ease_out(&self) -> Interpolation;
}

impl ShapeKey {
    pub fn new(time_ms: f32, points: Vec<PathPoint>, is_closed: bool) -> Self {
        ShapeKey { time_ms, points, is_closed, ease_in: Interpolation::Linear, ease_out: Interpolation::Linear }
    }
}

impl StopsKey {
    pub fn new(time_ms: f32, stops: Vec<GradientStop>) -> Self {
        StopsKey { time_ms, stops, ease_in: Interpolation::Linear, ease_out: Interpolation::Linear }
    }
}

impl Keyed for ShapeKey {
    fn time_ms(&self) -> f32 {
        self.time_ms
    }
    fn ease_in(&self) -> Interpolation {
        self.ease_in
    }
    fn ease_out(&self) -> Interpolation {
        self.ease_out
    }
}

impl Keyed for StopsKey {
    fn time_ms(&self) -> f32 {
        self.time_ms
    }
    fn ease_in(&self) -> Interpolation {
        self.ease_in
    }
    fn ease_out(&self) -> Interpolation {
        self.ease_out
    }
}

/// The two keys around `time_ms` and how far between them it is (0 and the first key before the first, the last
/// after the last); `None` without keys.
fn locate<T: Keyed>(keys: &[T], time_ms: f32) -> Option<(&T, &T, f32)> {
    let first = keys.first()?;
    if time_ms <= first.time_ms() {
        return Some((first, first, 0.0));
    }
    let after = keys.partition_point(|key| key.time_ms() <= time_ms);
    let (Some(from), Some(to)) = (keys.get(after.wrapping_sub(1)), keys.get(after)) else {
        let last = keys.last()?;
        return Some((last, last, 0.0));
    };
    let span = to.time_ms() - from.time_ms();
    let fraction = if span > 0.0 { (time_ms - from.time_ms()) / span } else { 1.0 };
    Some((from, to, easing::progress(from.ease_out(), to.ease_in(), fraction)))
}

/// The shape at layer time `time_ms`.
pub fn sample_shape(keys: &[ShapeKey], time_ms: f32) -> Option<(Vec<PathPoint>, bool)> {
    let (from, to, progress) = locate(keys, time_ms)?;
    if std::ptr::eq(from, to) || progress == 0.0 {
        return Some((from.points.clone(), from.is_closed));
    }
    Some((morph(&from.points, &to.points, from.is_closed, progress), from.is_closed))
}

/// The stops at layer time `time_ms`.
pub fn sample_stops(keys: &[StopsKey], time_ms: f32) -> Option<Vec<GradientStop>> {
    let (from, to, progress) = locate(keys, time_ms)?;
    if std::ptr::eq(from, to) || progress == 0.0 {
        return Some(from.stops.clone());
    }
    Some(mix_stops(&from.stops, &to.stops, progress))
}

/// `a` moved `progress` of the way to `b` (beyond it when an easing overshoots).
pub fn morph(a: &[PathPoint], b: &[PathPoint], is_closed: bool, progress: f32) -> Vec<PathPoint> {
    let (a, b) = if a.len() == b.len() {
        (a.to_vec(), b.to_vec())
    } else {
        (resample(a, is_closed, RESAMPLE_POINTS), resample(b, is_closed, RESAMPLE_POINTS))
    };
    a.iter()
        .zip(&b)
        .map(|(a, b)| PathPoint { p: a.p + (b.p - a.p) * progress, handle: a.handle + (b.handle - a.handle) * progress })
        .collect()
}

/// `count` corner points spread evenly along the outline of `points`.
fn resample(points: &[PathPoint], is_closed: bool, count: usize) -> Vec<PathPoint> {
    let line = Polyline::of(points, is_closed);
    let steps = if is_closed { count } else { count.saturating_sub(1).max(1) };
    (0..count)
        .map(|index| PathPoint { p: line.at(line.total() * index as f32 / steps as f32), handle: V2::ZERO })
        .collect()
}

fn mix_color(a: Rgba, b: Rgba, progress: f32) -> Rgba {
    let channel = |index: usize| {
        let from = f32::from(a.0[index]);
        let to = f32::from(b.0[index]);
        (from + (to - from) * progress).round().clamp(0.0, 255.0) as u8
    };
    Rgba([channel(0), channel(1), channel(2), channel(3)])
}

fn mix_stops(a: &[GradientStop], b: &[GradientStop], progress: f32) -> Vec<GradientStop> {
    if a.len() == b.len() {
        return a
            .iter()
            .zip(b)
            .map(|(a, b)| GradientStop {
                at: a.at + (b.at - a.at) * progress,
                color: mix_color(a.color, b.color, progress),
                variable: a.variable.clone(),
            })
            .collect();
    }
    let mut positions: Vec<f32> = a.iter().chain(b).map(|stop| stop.at).collect();
    positions.sort_by(f32::total_cmp);
    positions.dedup_by(|next, kept| (*next - *kept).abs() < SAME_POSITION);
    positions.truncate(paint::MAX_STOPS);
    positions
        .into_iter()
        .map(|at| GradientStop::new(at, mix_color(paint::gradient_color(a, at), paint::gradient_color(b, at), progress)))
        .collect()
}

// ------------------------------------------------------------------ outlines and trim

/// An outline cut into straight pieces, with the length reached at each point.
struct Polyline {
    points: Vec<V2>,
    reached: Vec<f32>,
}

impl Polyline {
    /// The outline of `points`; a closed one ends where it started.
    fn of(points: &[PathPoint], is_closed: bool) -> Self {
        let mut line = Item::path_outline(points, is_closed);
        if is_closed && let Some(first) = line.first().copied() {
            line.push(first);
        }
        let mut reached = Vec::with_capacity(line.len());
        let mut total = 0.0;
        for (index, point) in line.iter().enumerate() {
            if index > 0 {
                total += (*point - line[index - 1]).length();
            }
            reached.push(total);
        }
        Polyline { points: line, reached }
    }

    fn total(&self) -> f32 {
        self.reached.last().copied().unwrap_or(0.0)
    }

    /// The point `distance` along the outline (clamped to it).
    fn at(&self, distance: f32) -> V2 {
        let (Some(first), Some(last)) = (self.points.first(), self.points.last()) else { return V2::ZERO };
        let distance = distance.clamp(0.0, self.total());
        let after = self.reached.partition_point(|reached| *reached <= distance);
        let (Some(from), Some(to)) = (after.checked_sub(1).and_then(|i| self.points.get(i)), self.points.get(after))
        else {
            return if distance <= 0.0 { *first } else { *last };
        };
        let (start, end) = (self.reached[after - 1], self.reached[after]);
        let along = if end > start { (distance - start) / (end - start) } else { 0.0 };
        from.lerp(*to, along)
    }

    /// The outline from `from` to `to` along it: the point at each end and every corner between.
    fn slice(&self, from: f32, to: f32) -> Vec<V2> {
        let mut out = vec![self.at(from)];
        out.extend(
            self.points.iter().zip(&self.reached).filter(|(_, reached)| **reached > from && **reached < to).map(|(p, _)| *p),
        );
        out.push(self.at(to));
        out
    }
}

/// The outline of `points` between `start` and `end` per cent of its length, slid by `offset` per cent: open
/// corner points, or `None` when nothing is drawn. The whole outline when the stretch covers it.
pub fn trim(points: &[PathPoint], is_closed: bool, start: f32, end: f32, offset: f32) -> Option<Vec<PathPoint>> {
    let (a, b) = ((start + offset) / 100.0, (end + offset) / 100.0);
    let (low, high) = (a.min(b), a.max(b));
    let line = Polyline::of(points, is_closed);
    let total = line.total();
    if high - low <= 1e-5 || total <= 0.0 {
        return None;
    }
    let corners = |line: Vec<V2>| line.into_iter().map(|p| PathPoint { p, handle: V2::ZERO });
    if is_closed {
        if high - low >= 1.0 - 1e-5 {
            return Some(points.to_vec());
        }
        let begin = low.rem_euclid(1.0);
        let finish = begin + (high - low);
        if finish <= 1.0 {
            return Some(corners(line.slice(begin * total, finish * total)).collect());
        }
        // Wraps round the start: the end of the outline, then its beginning (the same point joins them).
        let mut run = line.slice(begin * total, total);
        run.extend(line.slice(0.0, (finish - 1.0) * total).into_iter().skip(1));
        return Some(corners(run).collect());
    }
    let (low, high) = (low.clamp(0.0, 1.0), high.clamp(0.0, 1.0));
    if high - low <= 1e-5 {
        return None;
    }
    Some(corners(line.slice(low * total, high * total)).collect())
}

/// Whether trim values show the whole outline.
pub fn is_untrimmed(start: f32, end: f32, offset: f32) -> bool {
    start <= 0.0 && end >= 100.0 && offset == 0.0
}

/// An outline kept whole, with the stretch that stays drawn written as a dash pattern.
#[derive(Clone, Debug, PartialEq)]
pub struct DashedTrim {
    /// The whole outline: a closed one starts where the stretch starts, so the pattern needs no empty first dash.
    pub points: Vec<PathPoint>,
    pub is_closed: bool,
    /// Dash and gap lengths along the outline; empty when the stretch covers all of it.
    pub dashes: Vec<f32>,
}

/// Like [`trim`], but the outline stays whole and the stretch is a dash pattern on it, so a fill under the stroke
/// keeps its whole shape (Rive: trim is a stroke property). `None` when nothing is drawn.
pub fn trim_as_dashes(points: &[PathPoint], is_closed: bool, start: f32, end: f32, offset: f32) -> Option<DashedTrim> {
    let (a, b) = ((start + offset) / 100.0, (end + offset) / 100.0);
    let (low, high) = (a.min(b), a.max(b));
    let line = Polyline::of(points, is_closed);
    let total = line.total();
    if high - low <= 1e-5 || total <= 0.0 {
        return None;
    }
    let whole = |points: &[PathPoint]| DashedTrim { points: points.to_vec(), is_closed, dashes: Vec::new() };
    if is_closed {
        if high - low >= 1.0 - 1e-5 {
            return Some(whole(points));
        }
        let begin = low.rem_euclid(1.0) * total;
        let length = (high - low) * total;
        let mut run = line.slice(begin, total);
        run.extend(line.slice(0.0, begin).into_iter().skip(1));
        run.dedup_by(|next, kept| (*next - *kept).length() < SAME_POINT);
        if run.len() > 1 && (run[0] - run[run.len() - 1]).length() < SAME_POINT {
            run.pop();
        }
        let outline = run.into_iter().map(|p| PathPoint { p, handle: V2::ZERO }).collect();
        return Some(DashedTrim { points: outline, is_closed, dashes: vec![length, total - length] });
    }
    let (low, high) = (low.clamp(0.0, 1.0), high.clamp(0.0, 1.0));
    if high - low <= 1e-5 {
        return None;
    }
    if low <= 1e-5 && high >= 1.0 - 1e-5 {
        return Some(whole(points));
    }
    let (begin, length) = (low * total, (high - low) * total);
    // An open outline can't turn to start at the stretch, so the pattern opens with an empty dash.
    let dashes = if begin <= SAME_POINT { vec![length, total - length] } else { vec![0.0, begin, length, total - begin - length] };
    Some(DashedTrim { points: points.to_vec(), is_closed, dashes })
}

/// Points closer than this (world units) are the same.
const SAME_POINT: f32 = 1e-4;

/// Whether a fill shows under the item's stroke: its own colour or a fill layer, with its eye on.
fn has_visible_fill(item: &Item) -> bool {
    let own = paint::first_fill(item).is_some_and(|(_, is_visible)| is_visible);
    own || item.paint.as_ref().is_some_and(|paint| paint.fills.iter().any(|fill| fill.is_visible))
}

/// Trims `item`'s outline (a path, rectangle, ellipse or polygon; a frame holds content and isn't trimmed). An
/// outline with nothing left hides the node.
///
/// A shape with a visible fill keeps its whole fill and only the stroke is cut (a dash pattern on the whole closed
/// outline), whatever the trim is: QA 0.1.5b H3 lost the fill when the outline became an open path.
// ponytail: decision of the lead for the owner to confirm: as Rive, trim is a stroke property, so the fill stays
// whole. The cut is a dash pattern, so it replaces dashes the stroke had, and a per-side border (`sides`) is cut as
// before, with the fill lost.
pub fn apply_trim(item: &mut Item, start: f32, end: f32, offset: f32) {
    if is_untrimmed(start, end, offset) || matches!(item.kind, ItemKind::Frame(_)) {
        return;
    }
    let Some((points, is_closed)) = crate::vector::shape_points(item) else { return };
    let has_sides = item.paint.as_ref().is_some_and(|paint| paint.stroke.sides.is_some());
    if has_visible_fill(item) && !has_sides {
        trim_stroke_only(item, &points, is_closed, (start, end, offset));
        return;
    }
    match trim(&points, is_closed, start, end, offset) {
        Some(kept) => {
            let still_whole = is_closed && kept.len() == points.len() && kept == points;
            if !still_whole {
                item.kind = ItemKind::Path { points: kept, closed: false };
            }
        }
        None => item.is_hidden = true,
    }
}

/// The fill stays, the stroke is the stretch (see [`apply_trim`]).
fn trim_stroke_only(item: &mut Item, points: &[PathPoint], is_closed: bool, (start, end, offset): (f32, f32, f32)) {
    let Some(trimmed) = trim_as_dashes(points, is_closed, start, end, offset) else {
        // Nothing of the stroke is drawn; the fill is.
        item.style.stroke_width = 0.0;
        if let Some(paint) = &mut item.paint {
            paint.strokes.clear();
        }
        return;
    };
    if trimmed.dashes.is_empty() {
        return;
    }
    // The outline becomes a path, whose stroke sits on the line unless told otherwise: keep it where the shape's was.
    let align = item.paint.as_ref().and_then(|paint| paint.stroke.align).unwrap_or(crate::vector::default_align(&item.kind));
    let stroke = &mut item.paint.get_or_insert_with(Default::default).stroke;
    stroke.align = Some(align);
    stroke.dashes = trimmed.dashes;
    item.kind = ItemKind::Path { points: trimmed.points, closed: trimmed.is_closed };
}

// ------------------------------------------------------------------ writing onto the posed node

/// A node's shape and stops at an instant, to write onto it (`Pose::looks`).
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub node: Id,
    pub shape: Option<(Vec<PathPoint>, bool)>,
    pub stops: Option<Vec<GradientStop>>,
}

/// What the layer's shape and stop keys say at layer time `layer_time_ms`; `None` for a layer without such keys.
pub fn layer_look(layer: &super::composition::TimeLayer, layer_time_ms: f32) -> Option<Look> {
    if layer.shape_keys.is_empty() && layer.stop_keys.is_empty() {
        return None;
    }
    Some(Look {
        node: layer.node,
        shape: sample_shape(&layer.shape_keys, layer_time_ms),
        stops: sample_stops(&layer.stop_keys, layer_time_ms),
    })
}

/// Writes the look onto `item`: its path points and its first gradient fill's stops.
pub fn apply_look(item: &mut Item, look: &Look) {
    if let Some((points, is_closed)) = &look.shape
        && matches!(item.kind, ItemKind::Path { .. } | ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_))
    {
        item.kind = ItemKind::Path { points: points.clone(), closed: *is_closed };
    }
    if let Some(stops) = &look.stops
        && let Some(own) = first_gradient_mut(item)
    {
        own.clone_from(stops);
    }
}

/// The stops of the item's first visible gradient fill.
pub fn first_gradient(item: &Item) -> Option<&[GradientStop]> {
    item.paint.as_ref()?.fills.iter().find(|fill| fill.is_visible).and_then(|fill| fill.kind.stops())
}

fn first_gradient_mut(item: &mut Item) -> Option<&mut Vec<GradientStop>> {
    item.paint.as_mut()?.fills.iter_mut().filter(|fill| fill.is_visible).find_map(|fill| fill.kind.stops_mut())
}

/// Adds `degrees` to the first visible linear or angular gradient fill's angle.
pub fn turn_gradient(item: &mut Item, degrees: f32) {
    let Some(paint) = &mut item.paint else { return };
    let turnable = paint.fills.iter_mut().filter(|fill| fill.is_visible).find_map(|fill| match &mut fill.kind {
        FillKind::Linear { angle_degrees, .. } | FillKind::Angular { angle_degrees, .. } => Some(angle_degrees),
        _ => None,
    });
    if let Some(angle) = turnable {
        *angle += degrees;
    }
}

/// Multiplies the first visible image fill's scale by `factor`.
pub fn scale_image(item: &mut Item, factor: f32) {
    let Some(paint) = &mut item.paint else { return };
    let scaled = paint.fills.iter_mut().filter(|fill| fill.is_visible).find_map(|fill| match &mut fill.kind {
        FillKind::Image { scale, .. } => Some(scale),
        _ => None,
    });
    if let Some(scale) = scaled {
        *scale = (*scale * factor).clamp(paint::MIN_IMAGE_SCALE, paint::MAX_IMAGE_SCALE);
    }
}

/// The corner points of a shape the way the viewer would morph it: the item's own points as a path, or what
/// `vector::shape_points` gives a rectangle, ellipse or polygon.
pub fn shape_of(item: &Item) -> Option<(Vec<PathPoint>, bool)> {
    if matches!(item.kind, ItemKind::Frame(_)) {
        return None;
    }
    crate::vector::shape_points(item)
}

/// A point `v2(x, y)` as a corner (a helper for tests and agents' squares).
pub fn corner(x: f32, y: f32) -> PathPoint {
    PathPoint { p: v2(x, y), handle: V2::ZERO }
}
