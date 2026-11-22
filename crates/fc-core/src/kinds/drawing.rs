//! Drawing: freehand strokes with pressure (DR5.17). Stroke points are in the item's local space
//! (relative to its center, like pen paths), so moving, scaling or rotating the item moves them.
//!
//! - A drawing's box fits its strokes: adding or erasing strokes refits it. A drawing left with no
//!   strokes by an eraser is deleted.
//! - A sketch (`has_frame`, DR5.17.8) is a framed card of a fixed size you draw inside: its box
//!   stays, and strokes outside it are cut off when painted. An empty sketch stays.
//! - A drawing can stick to another item (`attached_to`, the magnet of DR5.17.5): it follows that
//!   item's moves, resizes and rotations, stays right above it, and is copied and deleted with it
//!   (see [`magnet`]).
//! - The highlighter's strokes are translucent and painted under the pencil's.

pub mod erase;
pub mod magnet;

use super::{error, kind_command, wrong_kind};
use crate::command::{CommandError, Outcome};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind, Rgba, dist_to_segment};
use crate::patch;
use crate::workspace::BoardId;
use erase::EraseMode;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Points one drawing may hold, over all its strokes. A point is 12 bytes, so a full drawing is
/// ~600 KB, kept once per undo snapshot.
pub const MAX_POINTS_PER_DRAWING: usize = 50_000;
/// Stroke widths a drawing accepts (world units).
pub const MIN_STROKE_WIDTH: f32 = 0.5;
pub const MAX_STROKE_WIDTH: f32 = 200.0;
/// Eraser radii a drawing accepts (world units).
pub const MAX_ERASER_RADIUS: f32 = 500.0;
/// Smallest box a drawing keeps (world units), so a single dot still has a size.
const MIN_DRAWING_SIZE: f32 = 1.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Drawing {
    #[serde(default)]
    pub strokes: Vec<Stroke>,
    /// The item this drawing sticks to; it follows that item (DR5.17.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached_to: Option<Id>,
    /// A sketch card (DR5.17.8): a white framed card of a fixed size, drawn inside. Its box doesn't
    /// grow with the strokes.
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_frame: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Stroke {
    /// At least one point.
    pub points: Vec<StrokePoint>,
    #[serde(default)]
    pub tool: StrokeTool,
    pub color: Rgba,
    /// World units, at full pressure.
    pub width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StrokePoint {
    pub x: f32,
    pub y: f32,
    /// 0..1, scales the width at this point. 1 when the device has no pressure and the ink effect
    /// is off; the app's ink effect lowers it where the pen moves fast.
    #[serde(default = "full_pressure")]
    pub pressure: f32,
}

fn full_pressure() -> f32 {
    1.0
}

impl StrokePoint {
    pub fn pos(&self) -> V2 {
        v2(self.x, self.y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StrokeTool {
    #[default]
    Pencil,
    /// Translucent, drawn under the pencil strokes.
    Highlighter,
}

impl Drawing {
    pub(super) fn check(&self) -> Result<(), CommandError> {
        self.strokes.iter().try_for_each(check_stroke)?;
        check_budget(self.point_count())
    }

    pub fn point_count(&self) -> usize {
        self.strokes.iter().map(|stroke| stroke.points.len()).sum()
    }

    /// Stretches every stroke by `factor` along the item's axes (a resize). Stroke widths stay.
    pub(crate) fn stretch(&mut self, factor: V2) {
        for point in self.strokes.iter_mut().flat_map(|stroke| stroke.points.iter_mut()) {
            point.x *= factor.x;
            point.y *= factor.y;
        }
    }

    /// Whether a local point is on the ink, within `tolerance` (local units) of a stroke's edge. A
    /// sketch is hit anywhere inside its frame (`half_size` is half the item's box), and so is a
    /// drawing without strokes, so it can still be selected and deleted.
    pub fn contains_local(&self, local: V2, half_size: V2, tolerance: f32) -> bool {
        if self.has_frame || self.strokes.is_empty() {
            return local.x.abs() <= half_size.x && local.y.abs() <= half_size.y;
        }
        self.strokes.iter().any(|stroke| {
            let reach = stroke.width * 0.5 + tolerance;
            match stroke.points.as_slice() {
                [only] => (only.pos() - local).length() <= reach,
                points => points.windows(2).any(|pair| dist_to_segment(local, pair[0].pos(), pair[1].pos()) <= reach),
            }
        })
    }
}

fn check_stroke(stroke: &Stroke) -> Result<(), CommandError> {
    if stroke.points.is_empty() {
        return error("a stroke needs at least one point");
    }
    if !(MIN_STROKE_WIDTH..=MAX_STROKE_WIDTH).contains(&stroke.width) {
        return error(format!("stroke width must be {MIN_STROKE_WIDTH}–{MAX_STROKE_WIDTH}"));
    }
    let is_finite = |p: &StrokePoint| p.x.is_finite() && p.y.is_finite() && (0.0..=1.0).contains(&p.pressure);
    if !stroke.points.iter().all(is_finite) {
        return error("stroke points must be finite, with pressure 0–1");
    }
    Ok(())
}

fn check_budget(points: usize) -> Result<(), CommandError> {
    if points > MAX_POINTS_PER_DRAWING {
        return error(format!("a drawing holds at most {MAX_POINTS_PER_DRAWING} points; start a new drawing"));
    }
    Ok(())
}

kind_command!(
    /// Edits a drawing.
    DrawingCommand {
        StrokeAdd(DrawingStrokeAdd),
        StrokesErase(DrawingStrokesErase),
        Erase(DrawingErase),
        Update(DrawingUpdate),
    }
);

/// Adds a stroke to a drawing (drawing with the pencil or highlighter in draw mode). The drawing's
/// box grows to hold it, unless it is a sketch. Returns the stroke's index in `parts`.
///
/// To draw on an empty spot, create the drawing first with `item_create` (`{"Drawing": {}}` at the
/// stroke's first point), then add the stroke. Draw mode adds a stroke to the drawing it lands near
/// (see `drawing::magnet::group_target`) and sticks a new drawing to the card under it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DrawingStrokeAdd {
    pub board: BoardId,
    pub item: Id,
    /// Points in world units (not relative to the drawing).
    pub stroke: Stroke,
}

/// Erases whole strokes by index.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DrawingStrokesErase {
    pub board: BoardId,
    pub item: Id,
    /// Stroke indices, as in `strokes`.
    pub strokes: Vec<usize>,
}

/// Erases where an eraser passed over a drawing (the erasers of draw mode): every stroke it touches
/// (`mode: "strokes"`), or only the touched part of each stroke (`mode: "part"`, which can split a
/// stroke in two). A drawing left empty is deleted, unless it is a sketch.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DrawingErase {
    pub board: BoardId,
    pub item: Id,
    /// The eraser's path in world units (one point for a tap).
    pub path: Vec<V2>,
    /// The eraser's radius in world units, up to 500.
    pub radius: f32,
    pub mode: EraseMode,
}

/// Sticks a drawing to an item or unsticks it (DR5.17.5), or hides or shows it (DR5.17.7).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DrawingUpdate {
    pub board: BoardId,
    pub item: Id,
    /// `null` unsticks it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub attached_to: Option<Option<Id>>,
    /// Hidden drawings are neither painted nor hit (the draw bar's "Hide drawings").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_hidden: Option<bool>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &DrawingCommand) -> Result<Outcome, CommandError> {
    let item_id = cmd.item();
    if let DrawingCommand::Update(DrawingUpdate { attached_to: Some(Some(target)), .. }) = cmd {
        check_target(doc, item_id, *target)?;
    }
    let Some(item) = doc.item_mut(item_id) else {
        return error(format!("item {item_id} does not exist on this board"));
    };
    let transform = item.transform;
    let drawing = match &mut item.kind {
        ItemKind::Drawing(drawing) => drawing,
        other => return Err(wrong_kind(item_id, "drawing", other)),
    };
    if let DrawingCommand::Update(update) = cmd {
        patch::set(&mut item.is_hidden, &update.is_hidden);
    }
    match cmd {
        DrawingCommand::StrokeAdd(add) => {
            check_stroke(&add.stroke)?;
            check_budget(drawing.point_count() + add.stroke.points.len())?;
            let mut stroke = add.stroke.clone();
            for point in &mut stroke.points {
                let local = transform.world_to_local(point.pos());
                (point.x, point.y) = (local.x, local.y);
            }
            drawing.strokes.push(stroke);
            let index = u64::try_from(drawing.strokes.len() - 1).expect("a stroke index fits in u64");
            refit_item(doc, item_id);
            return Ok(Outcome { parts: vec![index], ..Default::default() });
        }
        DrawingCommand::StrokesErase(erase) => {
            if let Some(bad) = erase.strokes.iter().find(|index| **index >= drawing.strokes.len()) {
                return error(format!("stroke {bad} does not exist in this drawing"));
            }
            let mut index = 0;
            drawing.strokes.retain(|_| {
                let keep = !erase.strokes.contains(&index);
                index += 1;
                keep
            });
        }
        DrawingCommand::Erase(erase) => {
            check_eraser(erase)?;
            let local_path: Vec<V2> = erase.path.iter().map(|point| transform.world_to_local(*point)).collect();
            let local_radius = erase.radius / transform.scale.max(1e-4);
            erase::erase(&mut drawing.strokes, &local_path, local_radius, erase.mode);
        }
        DrawingCommand::Update(update) => patch::set(&mut drawing.attached_to, &update.attached_to),
    }
    if matches!(cmd, DrawingCommand::StrokesErase(_) | DrawingCommand::Erase(_)) {
        remove_or_refit(doc, item_id);
    }
    Ok(Outcome::default())
}

fn check_target(doc: &Document, drawing: Id, target: Id) -> Result<(), CommandError> {
    if target == drawing {
        return error("a drawing can't stick to itself");
    }
    match doc.item(target).map(|item| &item.kind) {
        None => error(format!("item {target} does not exist on this board")),
        Some(ItemKind::Drawing(_)) => error("a drawing sticks to a card, not to another drawing"),
        Some(_) => Ok(()),
    }
}

fn check_eraser(erase: &DrawingErase) -> Result<(), CommandError> {
    if erase.path.is_empty() || !erase.path.iter().all(|point| point.x.is_finite() && point.y.is_finite()) {
        return error("the eraser path needs at least one finite point");
    }
    if !(erase.radius > 0.0 && erase.radius <= MAX_ERASER_RADIUS) {
        return error(format!("the eraser radius must be more than 0 and at most {MAX_ERASER_RADIUS}"));
    }
    Ok(())
}

/// After an eraser: deletes a drawing with no strokes left (a sketch stays), else refits its box.
fn remove_or_refit(doc: &mut Document, item_id: Id) {
    let is_empty_drawing = doc.item(item_id).is_some_and(|item| {
        matches!(&item.kind, ItemKind::Drawing(drawing) if drawing.strokes.is_empty() && !drawing.has_frame)
    });
    if is_empty_drawing {
        doc.remove(&[item_id]);
    } else {
        refit_item(doc, item_id);
    }
}

/// Fits the item's box to its strokes (stroke widths included), keeping every stroke where it is on
/// the board. A sketch keeps its box.
fn refit_item(doc: &mut Document, item_id: Id) {
    let Some(item) = doc.item_mut(item_id) else { return };
    let ItemKind::Drawing(drawing) = &mut item.kind else { return };
    if drawing.has_frame {
        return;
    }
    let Some((center, size)) = refit(drawing) else { return };
    item.transform.pos = item.transform.local_to_world(center);
    item.transform.size = size;
}

/// Recenters the strokes on their bounding box (stroke widths included). Returns the old-local
/// center of that box and its size, for the item's new transform; `None` without strokes.
fn refit(drawing: &mut Drawing) -> Option<(V2, V2)> {
    let mut min = v2(f32::INFINITY, f32::INFINITY);
    let mut max = v2(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for stroke in &drawing.strokes {
        let half_width = stroke.width * 0.5;
        for point in &stroke.points {
            min = min.min(v2(point.x - half_width, point.y - half_width));
            max = max.max(v2(point.x + half_width, point.y + half_width));
        }
    }
    if !(min.x.is_finite() && max.x.is_finite()) {
        return None;
    }
    let center = (min + max) * 0.5;
    for point in drawing.strokes.iter_mut().flat_map(|stroke| stroke.points.iter_mut()) {
        point.x -= center.x;
        point.y -= center.y;
    }
    Some((center, (max - min).max(v2(MIN_DRAWING_SIZE, MIN_DRAWING_SIZE))))
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn stroke(points: &[(f32, f32)]) -> Stroke {
        let points = points.iter().map(|(x, y)| StrokePoint { x: *x, y: *y, pressure: 1.0 }).collect();
        Stroke { points, tool: StrokeTool::Pencil, color: Rgba::rgb(0, 0, 0), width: 2.0 }
    }

    fn add(item: Id, points: &[(f32, f32)]) -> DrawingCommand {
        DrawingCommand::StrokeAdd(DrawingStrokeAdd { board: 1, item, stroke: stroke(points) })
    }

    fn erase(item: Id, path: Vec<V2>, mode: EraseMode) -> DrawingCommand {
        DrawingCommand::Erase(DrawingErase { board: 1, item, path, radius: 5.0, mode })
    }

    fn strokes(doc: &Document, item: Id) -> Vec<Stroke> {
        match &doc.item(item).unwrap().kind {
            ItemKind::Drawing(drawing) => drawing.strokes.clone(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn adding_a_stroke_grows_the_box_and_keeps_world_positions() {
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Drawing(Drawing::default()), v2(100.0, 100.0), v2(1.0, 1.0));
        apply(&mut doc, &add(item, &[(100.0, 100.0), (140.0, 100.0)])).unwrap();
        apply(&mut doc, &add(item, &[(100.0, 160.0)])).unwrap();
        let found = doc.item(item).unwrap();
        assert_eq!(found.transform.size, v2(42.0, 62.0));
        let first = strokes(&doc, item)[0].points[1];
        assert_eq!(found.transform.local_to_world(first.pos()), v2(140.0, 100.0));
    }

    #[test]
    fn a_sketch_keeps_its_box_when_strokes_are_added_or_all_erased() {
        let mut doc = Document::default();
        let sketch = Drawing { has_frame: true, ..Default::default() };
        let item = doc.add_item(ItemKind::Drawing(sketch), v2(0.0, 0.0), v2(200.0, 150.0));
        apply(&mut doc, &add(item, &[(-10.0, 0.0), (10.0, 0.0)])).unwrap();
        assert_eq!(doc.item(item).unwrap().transform.size, v2(200.0, 150.0));
        apply(&mut doc, &erase(item, vec![v2(0.0, 0.0)], EraseMode::Strokes)).unwrap();
        assert!(strokes(&doc, item).is_empty());
        assert_eq!(doc.item(item).unwrap().transform.size, v2(200.0, 150.0), "an empty sketch stays");
    }

    #[test]
    fn the_stroke_eraser_takes_whole_strokes_and_an_emptied_drawing_goes() {
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Drawing(Drawing::default()), V2::ZERO, v2(1.0, 1.0));
        apply(&mut doc, &add(item, &[(0.0, 0.0), (100.0, 0.0)])).unwrap();
        apply(&mut doc, &add(item, &[(0.0, 50.0), (100.0, 50.0)])).unwrap();
        apply(&mut doc, &erase(item, vec![v2(50.0, -10.0), v2(50.0, 10.0)], EraseMode::Strokes)).unwrap();
        assert_eq!(strokes(&doc, item).len(), 1);
        assert_eq!(doc.item(item).unwrap().transform.pos, v2(50.0, 50.0), "the box refits to what is left");
        apply(&mut doc, &erase(item, vec![v2(50.0, 50.0)], EraseMode::Strokes)).unwrap();
        assert!(doc.item(item).is_none());
    }

    #[test]
    fn the_part_eraser_splits_a_stroke_where_it_passes() {
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Drawing(Drawing::default()), V2::ZERO, v2(1.0, 1.0));
        let line: Vec<(f32, f32)> = (0..=10).map(|step| (step as f32 * 10.0, 0.0)).collect();
        apply(&mut doc, &add(item, &line)).unwrap();
        apply(&mut doc, &erase(item, vec![v2(50.0, -20.0), v2(50.0, 20.0)], EraseMode::Part)).unwrap();
        let left = strokes(&doc, item);
        assert_eq!(left.len(), 2, "{left:?}");
        let transform = doc.item(item).unwrap().transform;
        let ends: Vec<f32> = left.iter().map(|s| transform.local_to_world(s.points.last().unwrap().pos()).x).collect();
        assert_eq!(ends, vec![40.0, 100.0]);
    }

    #[test]
    fn hiding_a_drawing_sets_its_hidden_flag() {
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Drawing(Drawing::default()), V2::ZERO, v2(1.0, 1.0));
        let hide = DrawingUpdate { board: 1, item, attached_to: None, is_hidden: Some(true) };
        apply(&mut doc, &DrawingCommand::Update(hide)).unwrap();
        assert!(doc.item(item).unwrap().is_hidden);
    }

    #[test]
    fn bad_strokes_erasers_and_targets_are_refused() {
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Drawing(Drawing::default()), V2::ZERO, v2(1.0, 1.0));
        let other = doc.add_item(ItemKind::Drawing(Drawing::default()), V2::ZERO, v2(1.0, 1.0));
        let empty = DrawingCommand::StrokeAdd(DrawingStrokeAdd { board: 1, item, stroke: stroke(&[]) });
        assert!(apply(&mut doc, &empty).is_err());
        let erase_missing = DrawingCommand::StrokesErase(DrawingStrokesErase { board: 1, item, strokes: vec![3] });
        assert!(apply(&mut doc, &erase_missing).is_err());
        assert!(apply(&mut doc, &erase(item, vec![], EraseMode::Part)).is_err());
        let stick = |target| DrawingCommand::Update(DrawingUpdate {
            board: 1,
            item,
            attached_to: Some(Some(target)),
            is_hidden: None,
        });
        assert!(apply(&mut doc, &stick(item)).is_err());
        assert!(apply(&mut doc, &stick(other)).is_err(), "drawings don't stick to drawings");
    }
}
