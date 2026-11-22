//! Drawing: freehand strokes with pressure (DR5.17). Stroke points are in the item's local space
//! (relative to its center, like pen paths), so moving, scaling or rotating the item moves them.
//! A drawing can stick to another item (`attached_to`, the magnet of DR5.17.5).

use super::{error, kind_command, wrong_kind};
use crate::command::{CommandError, Outcome};
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind, Rgba};
use crate::patch;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Points one drawing may hold, over all its strokes. A point is 12 bytes, so a full drawing is
/// ~600 KB, kept once per undo snapshot.
pub const MAX_POINTS_PER_DRAWING: usize = 50_000;
/// Stroke widths a drawing accepts (world units).
pub const MIN_STROKE_WIDTH: f32 = 0.5;
pub const MAX_STROKE_WIDTH: f32 = 200.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Drawing {
    #[serde(default)]
    pub strokes: Vec<Stroke>,
    /// The item this drawing sticks to; it follows that item (DR5.17.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attached_to: Option<Id>,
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
    /// 0..1. 1 when the device has no pressure.
    #[serde(default = "full_pressure")]
    pub pressure: f32,
}

fn full_pressure() -> f32 {
    1.0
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

    fn point_count(&self) -> usize {
        self.strokes.iter().map(|stroke| stroke.points.len()).sum()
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
        Update(DrawingUpdate),
    }
);

/// Adds a stroke to a drawing (drawing with the pencil or highlighter). The drawing's box grows to
/// hold it. Returns the stroke's index in `parts`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DrawingStrokeAdd {
    pub board: BoardId,
    pub item: Id,
    /// Points in world units (not relative to the drawing).
    pub stroke: Stroke,
}

/// Erases whole strokes (the stroke eraser).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DrawingStrokesErase {
    pub board: BoardId,
    pub item: Id,
    /// Stroke indices, as in `strokes`.
    pub strokes: Vec<usize>,
}

/// Sticks a drawing to an item or unsticks it (DR5.17.5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DrawingUpdate {
    pub board: BoardId,
    pub item: Id,
    /// `null` unsticks it.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub attached_to: Option<Option<Id>>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &DrawingCommand) -> Result<Outcome, CommandError> {
    let item_id = cmd.item();
    if let DrawingCommand::Update(DrawingUpdate { attached_to: Some(Some(target)), .. }) = cmd {
        if *target == item_id {
            return error("a drawing can't stick to itself");
        }
        if doc.item(*target).is_none() {
            return error(format!("item {target} does not exist on this board"));
        }
    }
    let Some(item) = doc.item_mut(item_id) else {
        return error(format!("item {item_id} does not exist on this board"));
    };
    let transform = item.transform;
    let drawing = match &mut item.kind {
        ItemKind::Drawing(drawing) => drawing,
        other => return Err(wrong_kind(item_id, "drawing", other)),
    };
    match cmd {
        DrawingCommand::StrokeAdd(add) => {
            check_stroke(&add.stroke)?;
            check_budget(drawing.point_count() + add.stroke.points.len())?;
            let mut stroke = add.stroke.clone();
            for point in &mut stroke.points {
                let local = transform.world_to_local(v2(point.x, point.y));
                (point.x, point.y) = (local.x, local.y);
            }
            drawing.strokes.push(stroke);
            let index = drawing.strokes.len() - 1;
            let (center, size) = refit(drawing);
            let item = doc.item_mut(item_id).expect("found above");
            item.transform.pos = item.transform.local_to_world(center);
            item.transform.size = size;
            let index = u64::try_from(index).expect("a stroke index fits in u64");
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
        DrawingCommand::Update(update) => patch::set(&mut drawing.attached_to, &update.attached_to),
    }
    Ok(Outcome::default())
}

/// Recenters the strokes on their bounding box (stroke widths included). Returns the old-local
/// center of that box and its size, for the item's new transform.
fn refit(drawing: &mut Drawing) -> (V2, V2) {
    let mut min = v2(f32::INFINITY, f32::INFINITY);
    let mut max = v2(f32::NEG_INFINITY, f32::NEG_INFINITY);
    for stroke in &drawing.strokes {
        let half_width = stroke.width * 0.5;
        for point in &stroke.points {
            min = min.min(v2(point.x - half_width, point.y - half_width));
            max = max.max(v2(point.x + half_width, point.y + half_width));
        }
    }
    let center = (min + max) * 0.5;
    for point in drawing.strokes.iter_mut().flat_map(|stroke| stroke.points.iter_mut()) {
        point.x -= center.x;
        point.y -= center.y;
    }
    (center, (max - min).max(v2(1.0, 1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(points: &[(f32, f32)]) -> Stroke {
        let points = points.iter().map(|(x, y)| StrokePoint { x: *x, y: *y, pressure: 1.0 }).collect();
        Stroke { points, tool: StrokeTool::Pencil, color: Rgba::rgb(0, 0, 0), width: 2.0 }
    }

    #[test]
    fn adding_a_stroke_grows_the_box_and_keeps_world_positions() {
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Drawing(Drawing::default()), v2(100.0, 100.0), v2(1.0, 1.0));
        let add = |points: &[(f32, f32)]| DrawingCommand::StrokeAdd(DrawingStrokeAdd { board: 1, item, stroke: stroke(points) });
        apply(&mut doc, &add(&[(100.0, 100.0), (140.0, 100.0)])).unwrap();
        apply(&mut doc, &add(&[(100.0, 160.0)])).unwrap();
        let found = doc.item(item).unwrap();
        assert_eq!(found.transform.size, v2(42.0, 62.0));
        let ItemKind::Drawing(drawing) = &found.kind else { panic!() };
        let first = drawing.strokes[0].points[1];
        assert_eq!(found.transform.local_to_world(v2(first.x, first.y)), v2(140.0, 100.0));
    }

    #[test]
    fn bad_strokes_are_refused() {
        let mut doc = Document::default();
        let item = doc.add_item(ItemKind::Drawing(Drawing::default()), V2::ZERO, v2(1.0, 1.0));
        let empty = DrawingCommand::StrokeAdd(DrawingStrokeAdd { board: 1, item, stroke: stroke(&[]) });
        assert!(apply(&mut doc, &empty).is_err());
        let erase = DrawingCommand::StrokesErase(DrawingStrokesErase { board: 1, item, strokes: vec![3] });
        assert!(apply(&mut doc, &erase).is_err());
        let itself = DrawingCommand::Update(DrawingUpdate { board: 1, item, attached_to: Some(Some(item)) });
        assert!(apply(&mut doc, &itself).is_err());
    }
}
