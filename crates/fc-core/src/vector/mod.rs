//! Vector editing (Design, C4, C5, C3, C9, B11.1): change a pen path's points after it is placed, turn shapes into
//! paths (flatten), combine shapes (union, subtract, intersect, exclude) and turn a stroke into a shape (outline
//! stroke). Boolean and stroke geometry come from `i_overlay`; the results are pen paths whose holes are joined to
//! their outer edge by a two-way cut (`triangulate::keyhole`), since a path has one contour.
//!
//! [`VectorCommand`] is wrapped by `Command::Vector`; the MCP tool of an op is `vector_<op>`.

pub mod triangulate;

use crate::command::{CommandError, Outcome};
use crate::kinds::group;
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind, PathPoint, Rgba};
use crate::paint::{StrokeAlign, StrokeCap, StrokeJoin};
use crate::workspace::BoardId;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::float::single::SingleFloatOverlay;
use i_overlay::mesh::float::stroke::offset::StrokeOffset;
use i_overlay::mesh::float::style::{LineCap, LineJoin, StrokeStyle};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Most points a path keeps, so a bad call can't stall the board.
pub const MAX_POINTS: usize = 20_000;
/// Most items one vector command takes.
pub const MAX_ITEMS: usize = 1_000;
/// Points on a flattened ellipse's outline when it is cut by a boolean (a flattened ellipse keeps 4 curves).
const ELLIPSE_SEGMENTS: usize = 64;
/// A circle's bezier handle, as a share of its radius.
const CIRCLE_HANDLE: f32 = 0.552_284_8;
/// Arc steps of round joins and caps in outlined strokes (radians of turn per step).
const ROUND_STEP: f64 = 0.25;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum VectorCommand {
    Edit(VectorEdit),
    Cut(VectorCut),
    Flatten(VectorFlatten),
    Boolean(VectorBoolean),
    Outline(VectorOutline),
}

impl VectorCommand {
    pub fn board(&self) -> BoardId {
        match self {
            VectorCommand::Edit(edit) => edit.board,
            VectorCommand::Cut(cut) => cut.board,
            VectorCommand::Flatten(flatten) => flatten.board,
            VectorCommand::Boolean(boolean) => boolean.board,
            VectorCommand::Outline(outline) => outline.board,
        }
    }

    /// The items the command changes or replaces.
    pub fn items(&self) -> Vec<Id> {
        match self {
            VectorCommand::Edit(edit) => vec![edit.item],
            VectorCommand::Cut(cut) => vec![cut.item],
            VectorCommand::Flatten(flatten) => flatten.items.clone(),
            VectorCommand::Boolean(boolean) => boolean.items.clone(),
            VectorCommand::Outline(outline) => outline.items.clone(),
        }
    }
}

/// Sets a pen path's points (vector edit mode: drag points and handles, click a segment to add a point, Delete
/// removes one). Points are in world units, like `path_create`'s; each point's `handle` is its outgoing bezier
/// handle and the incoming one mirrors it. The path keeps its rotation, scale and style.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VectorEdit {
    pub board: BoardId,
    pub item: Id,
    /// At least 2 points.
    pub points: Vec<PathPoint>,
    /// Close or open the path; left out keeps it.
    #[serde(default)]
    pub closed: Option<bool>,
}

/// Cuts a pen path at one of its points (vector edit mode's Cut tool, `X`). A closed path opens there: it keeps its
/// shape and gains a copy of that point as its other end. An open path splits into two: the first keeps the item
/// (its points up to the cut), and the second is a new path with the same name, style and paint (its points from the
/// cut on), placed right over it. The cut point is shared, so no curve changes. Returns the new path, if any.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VectorCut {
    pub board: BoardId,
    pub item: Id,
    /// Which point to cut at, counted in the path's own order from 0. An open path can only be cut at a point
    /// between its two ends.
    pub index: usize,
}

/// Turns rectangles, ellipses and polygons into pen paths that look the same, so their points can be edited
/// (Design: Flatten, Ctrl+E). Paths are left as they are. Each item keeps its id, place, style and paint.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VectorFlatten {
    pub board: BoardId,
    pub items: Vec<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BooleanOp {
    /// Everything any shape covers.
    Union,
    /// The lowest shape minus the shapes over it.
    Subtract,
    /// What every shape covers.
    Intersect,
    /// What an odd number of shapes covers.
    Exclude,
}

impl BooleanOp {
    pub fn label(self) -> &'static str {
        match self {
            BooleanOp::Union => "Union",
            BooleanOp::Subtract => "Subtract",
            BooleanOp::Intersect => "Intersect",
            BooleanOp::Exclude => "Exclude",
        }
    }
}

/// Combines two or more shapes into one (Design: Boolean ▸ Union, Subtract, Intersect, Exclude). The result is a
/// pen path with the lowest shape's style, in the place of the topmost shape; when it falls apart into several
/// pieces they come back as one group. The shapes are removed. Curves are kept as many short lines. Returns the
/// new path or group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VectorBoolean {
    pub board: BoardId,
    /// Rectangles, ellipses, polygons and closed paths, at least 2.
    pub items: Vec<Id>,
    pub op: BooleanOp,
}

/// Turns each item's stroke into a filled shape of the stroke's colour, right over the item, keeping its width,
/// position (inside, centre, outside), caps and joins (Design: Outline stroke, Ctrl+Alt+O). The item loses its
/// stroke; an open path, which has no fill, is replaced. Returns the new paths.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VectorOutline {
    pub board: BoardId,
    pub items: Vec<Id>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &VectorCommand) -> Result<Outcome, CommandError> {
    let items = cmd.items();
    if items.len() > MAX_ITEMS {
        return Err(CommandError(format!("a vector command takes at most {MAX_ITEMS} items")));
    }
    for id in &items {
        if doc.item(*id).is_none() {
            return Err(CommandError(format!("item {id} does not exist on this board")));
        }
    }
    match cmd {
        VectorCommand::Edit(edit) => edit_points(doc, edit),
        VectorCommand::Cut(cut) => cut_path(doc, cut),
        VectorCommand::Flatten(flatten) => {
            for id in &flatten.items {
                flatten_item(doc, *id)?;
            }
            Ok(Outcome::default())
        }
        VectorCommand::Boolean(boolean) => combine(doc, boolean),
        VectorCommand::Outline(outline) => outline_strokes(doc, outline),
    }
}

fn edit_points(doc: &mut Document, edit: &VectorEdit) -> Result<Outcome, CommandError> {
    if edit.points.len() < 2 || edit.points.len() > MAX_POINTS {
        return Err(CommandError(format!("a path has 2 to {MAX_POINTS} points")));
    }
    let is_finite =
        |point: &PathPoint| [point.p.x, point.p.y, point.handle.x, point.handle.y].iter().all(|v| v.is_finite());
    if !edit.points.iter().all(is_finite) {
        return Err(CommandError("points must be numbers".into()));
    }
    let item = doc.item_mut(edit.item).expect("checked");
    let ItemKind::Path { points, closed } = &mut item.kind else {
        return Err(crate::kinds::wrong_kind(edit.item, "path", &item.kind));
    };
    let transform = item.transform;
    let scale = transform.scale.max(1e-4);
    *points = edit
        .points
        .iter()
        .map(|point| PathPoint {
            p: transform.world_to_local(point.p),
            handle: point.handle.rotate(-transform.rotation) / scale,
        })
        .collect();
    if let Some(is_closed) = edit.closed {
        *closed = is_closed;
    }
    recenter(item);
    Ok(Outcome::default())
}

fn cut_path(doc: &mut Document, cut: &VectorCut) -> Result<Outcome, CommandError> {
    let position = doc.items.iter().position(|item| item.id == cut.item).expect("checked");
    let item = &mut doc.items[position];
    let ItemKind::Path { points, closed } = &mut item.kind else {
        return Err(crate::kinds::wrong_kind(cut.item, "path", &item.kind));
    };
    if cut.index >= points.len() {
        return Err(CommandError(format!("the path has {} points, so point {} does not exist", points.len(), cut.index)));
    }
    if *closed {
        if points.len() + 1 > MAX_POINTS {
            return Err(CommandError(format!("a path has 2 to {MAX_POINTS} points")));
        }
        let cut_point = points[cut.index];
        points.rotate_left(cut.index);
        points.push(cut_point);
        *closed = false;
        recenter(item);
        return Ok(Outcome::default());
    }
    if cut.index == 0 || cut.index + 1 >= points.len() {
        return Err(CommandError("an open path is cut at a point between its two ends".into()));
    }
    let second_points = points.split_off(cut.index);
    points.push(second_points[0]);
    // Both pieces start from the same transform, in the same local space, and each recentres on its own.
    let mut second = item.clone();
    recenter(item);
    second.kind = ItemKind::Path { points: second_points, closed: false };
    // The new path is its own thing: no shared sync group, notes or reactions of the first.
    second.synced = None;
    second.reactions.clear();
    second.description = None;
    second.id = doc.alloc_id();
    recenter(&mut second);
    let new_id = second.id;
    doc.items.insert(position + 1, second);
    Ok(Outcome { items: vec![new_id], ..Default::default() })
}

/// Moves a path's points so its local box is centred on its position again, and sets its size to that box.
pub(crate) fn recenter(item: &mut Item) {
    let ItemKind::Path { points, closed } = &mut item.kind else { return };
    let outline = Item::path_outline(points, *closed);
    let Some(first) = outline.first() else { return };
    let (mut min, mut max) = (*first, *first);
    for point in &outline {
        min = min.min(*point);
        max = max.max(*point);
    }
    let center = (min + max) * 0.5;
    for point in points.iter_mut() {
        point.p = point.p - center;
    }
    let transform = &mut item.transform;
    transform.pos = transform.pos + (center * transform.scale).rotate(transform.rotation);
    transform.size = (max - min).max(v2(1.0, 1.0));
}

/// The pen points that draw a shape, in its local space, or `None` for kinds that have no outline.
pub fn shape_points(item: &Item) -> Option<(Vec<PathPoint>, bool)> {
    let half = item.transform.size * 0.5;
    let corner = |p: V2| PathPoint { p, handle: V2::ZERO };
    match &item.kind {
        ItemKind::Path { points, closed } => Some((points.clone(), *closed)),
        ItemKind::Rect { .. } | ItemKind::Frame(_) => {
            let radii = crate::corners::radii_of(item).fitted(item.transform.size);
            Some((rounded_rect_points(half, radii), true))
        }
        ItemKind::Ellipse => {
            let handle = half * CIRCLE_HANDLE;
            let points = vec![
                PathPoint { p: v2(0.0, -half.y), handle: v2(handle.x, 0.0) },
                PathPoint { p: v2(half.x, 0.0), handle: v2(0.0, handle.y) },
                PathPoint { p: v2(0.0, half.y), handle: v2(-handle.x, 0.0) },
                PathPoint { p: v2(-half.x, 0.0), handle: v2(0.0, -handle.y) },
            ];
            Some((points, true))
        }
        ItemKind::Polygon(polygon) => {
            Some((polygon.outline(item.transform.size).into_iter().map(corner).collect(), true))
        }
        _ => None,
    }
}

/// A rectangle with each corner rounded by its own radius (already fitted to the box). A rounded corner is the
/// arc between two points whose handles follow the edges, so the straight sides stay straight; a square corner is
/// one point. With four equal radii the points are the usual 8 of a rounded rectangle.
fn rounded_rect_points(half: V2, radii: crate::corners::CornerRadii) -> Vec<PathPoint> {
    let (x, y) = (half.x, half.y);
    let arc = |radius: f32, start: V2, start_direction: V2, end: V2, end_direction: V2| -> Vec<PathPoint> {
        if radius <= 0.0 {
            return vec![PathPoint { p: start, handle: V2::ZERO }];
        }
        let handle = radius * CIRCLE_HANDLE;
        vec![
            PathPoint { p: start, handle: start_direction * handle },
            PathPoint { p: end, handle: end_direction * handle },
        ]
    };
    let right = v2(1.0, 0.0);
    let down = v2(0.0, 1.0);
    let left = v2(-1.0, 0.0);
    let up = v2(0.0, -1.0);
    let [top_left, top_right, bottom_right, bottom_left] = radii.to_array();
    let mut points = Vec::new();
    points.extend(arc(top_right, v2(x - top_right, -y), right, v2(x, -y + top_right), down));
    points.extend(arc(bottom_right, v2(x, y - bottom_right), down, v2(x - bottom_right, y), left));
    points.extend(arc(bottom_left, v2(-x + bottom_left, y), left, v2(-x, y - bottom_left), up));
    points.extend(arc(top_left, v2(-x, -y + top_left), up, v2(-x + top_left, -y), right));
    // Start at the top left corner's end, so the points are in the same order as ever.
    points.rotate_right(1);
    points
}

/// The outline of a shape as a polygon in its local space (curves cut into short lines), and whether it is closed.
pub fn local_outline(item: &Item) -> Option<(Vec<V2>, bool)> {
    if let ItemKind::Ellipse = item.kind {
        let half = item.transform.size * 0.5;
        let points = (0..ELLIPSE_SEGMENTS)
            .map(|index| {
                let angle = index as f32 / ELLIPSE_SEGMENTS as f32 * std::f32::consts::TAU;
                v2(angle.cos() * half.x, angle.sin() * half.y)
            })
            .collect();
        return Some((points, true));
    }
    let (points, closed) = shape_points(item)?;
    Some((Item::path_outline(&points, closed), closed))
}

fn world_outline(item: &Item) -> Option<(Vec<V2>, bool)> {
    let (points, closed) = local_outline(item)?;
    Some((points.into_iter().map(|point| item.transform.local_to_world(point)).collect(), closed))
}

fn flatten_item(doc: &mut Document, id: Id) -> Result<(), CommandError> {
    let item = doc.item_mut(id).expect("checked");
    if matches!(item.kind, ItemKind::Path { .. }) {
        return Ok(());
    }
    let Some((points, closed)) = shape_points(item) else {
        return Err(CommandError(format!("a {} can't be flattened into a path", item.kind.label().to_lowercase())));
    };
    if matches!(item.kind, ItemKind::Frame(_)) {
        return Err(CommandError("a frame can't be flattened into a path".into()));
    }
    item.kind = ItemKind::Path { points, closed };
    recenter(item);
    Ok(())
}

type Contour = Vec<[f64; 2]>;

fn to_contour(points: &[V2]) -> Contour {
    points.iter().map(|point| [f64::from(point.x), f64::from(point.y)]).collect()
}

fn from_contour(contour: &[[f64; 2]]) -> Vec<V2> {
    contour.iter().map(|[x, y]| v2(*x as f32, *y as f32)).collect()
}

fn combine(doc: &mut Document, boolean: &VectorBoolean) -> Result<Outcome, CommandError> {
    if boolean.items.len() < 2 {
        return Err(CommandError("pick at least 2 shapes to combine".into()));
    }
    let picked: HashSet<Id> = boolean.items.iter().copied().collect();
    let ordered: Vec<&Item> = doc.items.iter().filter(|item| picked.contains(&item.id)).collect();
    let mut outlines = Vec::with_capacity(ordered.len());
    for item in &ordered {
        match world_outline(item) {
            Some((points, true)) => outlines.push(to_contour(&points)),
            _ => return Err(CommandError(format!("item {} is not a closed shape", item.id))),
        }
    }
    let lowest = ordered[0].clone();
    let parent_group = lowest.group;
    let mut result: Vec<Vec<Contour>> = vec![vec![outlines[0].clone()]];
    for clip in &outlines[1..] {
        let rule = match boolean.op {
            BooleanOp::Union => OverlayRule::Union,
            BooleanOp::Subtract => OverlayRule::Difference,
            BooleanOp::Intersect => OverlayRule::Intersect,
            BooleanOp::Exclude => OverlayRule::Xor,
        };
        result = result.overlay(clip, rule, FillRule::NonZero);
    }
    if result.is_empty() {
        return Err(CommandError(format!("the {} is empty", boolean.op.label().to_lowercase())));
    }
    let topmost = doc.items.iter().rposition(|item| picked.contains(&item.id)).expect("checked");
    let below = doc.items[..topmost].iter().filter(|item| !picked.contains(&item.id)).count();
    doc.items.retain(|item| !picked.contains(&item.id));
    let style_source = lowest;
    let paths = add_shapes(doc, &result, &style_source, boolean.op.label());
    place_at(doc, &paths, below);
    for path in &paths {
        if let Some(item) = doc.item_mut(*path) {
            item.group = parent_group;
        }
    }
    let Some(&first) = paths.first() else { return Ok(Outcome::default()) };
    if paths.len() == 1 {
        return Ok(Outcome { items: vec![first], ..Default::default() });
    }
    // `create_group` works on this board's document and never reads `board`.
    let create =
        group::GroupCreate { board: 0, items: paths, name: Some(boolean.op.label().to_owned()), is_mask: false };
    group::create_group(doc, &create)
}

/// Adds one closed path per shape (holes keyholed into it), styled like `source`, on top. Returns their ids.
fn add_shapes(doc: &mut Document, shapes: &[Vec<Contour>], source: &Item, name: &str) -> Vec<Id> {
    let mut ids = Vec::new();
    for shape in shapes {
        let Some(outer) = shape.first() else { continue };
        let holes: Vec<Vec<V2>> = shape[1..].iter().map(|hole| from_contour(hole)).collect();
        let mut polygon = triangulate::keyhole(&from_contour(outer), &holes);
        // Back to screen winding (clockwise on screen), as the pen draws.
        polygon.reverse();
        let points: Vec<PathPoint> = polygon.into_iter().map(|p| PathPoint { p, handle: V2::ZERO }).collect();
        let Some(id) = doc.add_path(points, true) else { continue };
        if let Some(item) = doc.item_mut(id) {
            item.name = name.to_owned();
            item.style = source.style.clone();
            item.paint = source.paint.clone();
            item.transform.opacity = source.transform.opacity;
        }
        ids.push(id);
    }
    ids
}

/// Moves `ids` (just added on top) to sit right over the first `below` other items.
fn place_at(doc: &mut Document, ids: &[Id], below: usize) {
    let moved: HashSet<Id> = ids.iter().copied().collect();
    let (added, mut rest): (Vec<Item>, Vec<Item>) =
        std::mem::take(&mut doc.items).into_iter().partition(|item| moved.contains(&item.id));
    let tail = rest.split_off(below.min(rest.len()));
    rest.extend(added);
    rest.extend(tail);
    doc.items = rest;
}

fn outline_strokes(doc: &mut Document, outline: &VectorOutline) -> Result<Outcome, CommandError> {
    let mut created = Vec::new();
    for id in &outline.items {
        let item = doc.item(*id).expect("checked").clone();
        let width = item.style.stroke_width;
        if width <= 0.0 || item.style.stroke.0[3] == 0 {
            return Err(CommandError(format!("item {id} has no stroke")));
        }
        let Some((points, closed)) = world_outline(&item) else {
            return Err(CommandError(format!("a {} has no stroke to outline", item.kind.label().to_lowercase())));
        };
        let stroke_style = item.paint.as_ref().map(|paint| paint.stroke.clone()).unwrap_or_default();
        let align = stroke_style.align.unwrap_or(default_align(&item.kind));
        let shapes = stroke_shapes(&points, closed, width * item.transform.scale, &stroke_style, align);
        if shapes.is_empty() {
            continue;
        }
        let mut source = item.clone();
        source.style.fill = item.style.stroke;
        source.style.stroke = Rgba::TRANSPARENT;
        source.style.stroke_width = 0.0;
        source.paint = None;
        let index = doc.items.iter().position(|found| found.id == *id).expect("checked");
        let paths = add_shapes(doc, &shapes, &source, &format!("{} stroke", item.name));
        place_at(doc, &paths, index + 1);
        for path in &paths {
            if let Some(found) = doc.item_mut(*path) {
                found.group = item.group;
            }
        }
        let has_fill = closed && item.style.fill.0[3] > 0;
        if has_fill {
            let found = doc.item_mut(*id).expect("checked");
            found.style.stroke_width = 0.0;
        } else {
            doc.items.retain(|found| found.id != *id);
        }
        created.extend(paths);
    }
    Ok(Outcome { items: created, ..Default::default() })
}

/// Where a kind's stroke sits when its paint doesn't say: inside rectangles and frames, on the line elsewhere
/// (what the canvas has always drawn).
pub fn default_align(kind: &ItemKind) -> StrokeAlign {
    match kind {
        ItemKind::Rect { .. } | ItemKind::Frame(_) => StrokeAlign::Inside,
        _ => StrokeAlign::Center,
    }
}

/// The area a stroke covers, as shapes (outer contour, then holes), in the outline's space.
pub fn stroke_shapes(
    points: &[V2],
    closed: bool,
    width: f32,
    style: &crate::paint::StrokeStyle,
    align: StrokeAlign,
) -> Vec<Vec<Contour>> {
    let is_offset = closed && align != StrokeAlign::Center;
    let stroke_width = if is_offset { width * 2.0 } else { width };
    let cap = match style.cap {
        StrokeCap::Butt => LineCap::Butt,
        StrokeCap::Round => LineCap::Round(ROUND_STEP),
        StrokeCap::Square => LineCap::Square,
    };
    let join = match style.join {
        StrokeJoin::Miter => LineJoin::Miter(0.1),
        StrokeJoin::Round => LineJoin::Round(ROUND_STEP),
        StrokeJoin::Bevel => LineJoin::Bevel,
    };
    let stroke = StrokeStyle::new(f64::from(stroke_width)).start_cap(cap.clone()).end_cap(cap).line_join(join);
    let contour = to_contour(points);
    let band = contour.stroke(stroke, closed);
    if !is_offset {
        return band;
    }
    let rule = if align == StrokeAlign::Inside { OverlayRule::Intersect } else { OverlayRule::Difference };
    band.overlay(&contour, rule, FillRule::NonZero)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate, PathCreate};
    use crate::workspace::Workspace;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn add(ws: &mut Workspace, board: BoardId, kind: ItemKind, pos: V2, size: V2) -> Id {
        let create = ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall: None, index: None };
        command::apply(ws, &Command::ItemCreate(create), &stamp()).unwrap().items[0]
    }

    fn run(ws: &mut Workspace, cmd: VectorCommand) -> Result<Outcome, CommandError> {
        command::apply(ws, &Command::Vector(cmd), &stamp())
    }

    fn board() -> (Workspace, BoardId) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        (workspace, board)
    }

    fn area(item: &Item) -> f32 {
        let (outline, _) = local_outline(item).unwrap();
        triangulate::signed_area(&outline).abs() * 0.5
    }

    #[test]
    fn vector_edit_moves_a_point_and_recentres_the_path() {
        let (mut workspace, board) = board();
        let corner = |x: f32, y: f32| PathPoint { p: v2(x, y), handle: V2::ZERO };
        let create =
            PathCreate { board, points: vec![corner(0.0, 0.0), corner(100.0, 0.0)], closed: false, name: None };
        let path = command::apply(&mut workspace, &Command::PathCreate(create), &stamp()).unwrap().items[0];
        let points = vec![corner(0.0, 0.0), corner(100.0, 0.0), corner(100.0, 50.0)];
        run(&mut workspace, VectorCommand::Edit(VectorEdit { board, item: path, points, closed: Some(true) })).unwrap();
        let item = workspace.board(board).unwrap().doc.item(path).unwrap();
        assert_eq!(item.transform.pos, v2(50.0, 25.0));
        assert_eq!(item.transform.size, v2(100.0, 50.0));
        let ItemKind::Path { points, closed } = &item.kind else { panic!("still a path") };
        assert!(*closed);
        assert_eq!(points[2].p, v2(50.0, 25.0));
    }

    #[test]
    fn flattening_keeps_the_shape_and_refuses_a_note() {
        let (mut workspace, board) = board();
        let rect = add(&mut workspace, board, ItemKind::Rect { radius: 10.0 }, v2(0.0, 0.0), v2(100.0, 60.0));
        let star = add(
            &mut workspace,
            board,
            ItemKind::Polygon(crate::kinds::polygon::Polygon::star()),
            v2(300.0, 0.0),
            v2(100.0, 100.0),
        );
        run(&mut workspace, VectorCommand::Flatten(VectorFlatten { board, items: vec![rect, star] })).unwrap();
        let doc = &workspace.board(board).unwrap().doc;
        let flat_rect = doc.item(rect).unwrap();
        assert!(matches!(&flat_rect.kind, ItemKind::Path { points, closed: true } if points.len() == 8));
        assert!((flat_rect.transform.size - v2(100.0, 60.0)).length() < 0.5);
        assert!(matches!(&doc.item(star).unwrap().kind, ItemKind::Path { points, .. } if points.len() == 10));
        let note = add(&mut workspace, board, ItemKind::Note { text: String::new() }, v2(0.0, 500.0), v2(100.0, 100.0));
        assert!(run(&mut workspace, VectorCommand::Flatten(VectorFlatten { board, items: vec![note] })).is_err());
    }

    #[test]
    fn booleans_combine_two_squares() {
        let expect = [(BooleanOp::Union, 7_200.0), (BooleanOp::Subtract, 3_200.0), (BooleanOp::Intersect, 800.0)];
        for (op, expected_area) in expect {
            let (mut workspace, board) = board();
            let a = add(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(100.0, 40.0));
            let b = add(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(50.0, 0.0), v2(40.0, 100.0));
            let outcome = run(&mut workspace, VectorCommand::Boolean(VectorBoolean { board, items: vec![a, b], op }));
            let result = outcome.unwrap().items[0];
            let doc = &workspace.board(board).unwrap().doc;
            assert!(doc.item(a).is_none() && doc.item(b).is_none(), "{op:?} removes the shapes");
            let path = doc.item(result).unwrap();
            assert!((area(path) - expected_area).abs() < 1.0, "{op:?}: {}", area(path));
        }
    }

    #[test]
    fn a_subtract_that_cuts_a_hole_keeps_the_ring_and_a_split_comes_back_as_a_group() {
        let (mut workspace, board) = board();
        let outer = add(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(100.0, 100.0));
        let inner = add(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(40.0, 40.0));
        let op = BooleanOp::Subtract;
        let ring = run(&mut workspace, VectorCommand::Boolean(VectorBoolean { board, items: vec![outer, inner], op }));
        let ring = ring.unwrap().items[0];
        let path = workspace.board(board).unwrap().doc.item(ring).unwrap().clone();
        let (outline, _) = local_outline(&path).unwrap();
        let triangles = triangulate::triangulate(&outline);
        let filled: f32 = triangles
            .iter()
            .map(|[a, b, c]| triangulate::signed_area(&[outline[*a], outline[*b], outline[*c]]).abs() * 0.5)
            .sum();
        assert!((filled - 8_400.0).abs() < 1.0, "{filled}");

        let wide = add(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(500.0, 0.0), v2(100.0, 20.0));
        let bar = add(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(500.0, 0.0), v2(20.0, 100.0));
        let op = BooleanOp::Subtract;
        let split = run(&mut workspace, VectorCommand::Boolean(VectorBoolean { board, items: vec![wide, bar], op }));
        let group = split.unwrap().items[0];
        let doc = &workspace.board(board).unwrap().doc;
        assert!(group::is_group(&doc.item(group).unwrap().kind));
        assert_eq!(group::members(doc, group).len(), 2);
    }

    #[test]
    fn outlining_a_line_replaces_it_with_a_filled_band() {
        let (mut workspace, board) = board();
        let corner = |x: f32| PathPoint { p: v2(x, 0.0), handle: V2::ZERO };
        let create = PathCreate { board, points: vec![corner(0.0), corner(100.0)], closed: false, name: None };
        let line = command::apply(&mut workspace, &Command::PathCreate(create), &stamp()).unwrap().items[0];
        let stroke = workspace.board(board).unwrap().doc.item(line).unwrap().style.stroke;
        let width = workspace.board(board).unwrap().doc.item(line).unwrap().style.stroke_width;
        let outcome = run(&mut workspace, VectorCommand::Outline(VectorOutline { board, items: vec![line] })).unwrap();
        let doc = &workspace.board(board).unwrap().doc;
        assert!(doc.item(line).is_none());
        let band = doc.item(outcome.items[0]).unwrap();
        assert_eq!(band.style.fill, stroke);
        assert!((area(band) - 100.0 * width).abs() < 1.0, "{}", area(band));
    }

    /// A path of `count` corner points in a row, 100 units apart, on a new board.
    fn row_path(count: usize, closed: bool) -> (Workspace, BoardId, Id) {
        let (mut workspace, board) = board();
        let points = (0..count).map(|step| PathPoint { p: v2(step as f32 * 100.0, 0.0), handle: V2::ZERO }).collect();
        let create = PathCreate { board, points, closed, name: Some("Line".into()) };
        let path = command::apply(&mut workspace, &Command::PathCreate(create), &stamp()).unwrap().items[0];
        (workspace, board, path)
    }

    fn path_points(workspace: &Workspace, board: BoardId, item: Id) -> Vec<V2> {
        let found = workspace.board(board).unwrap().doc.item(item).unwrap();
        let ItemKind::Path { points, .. } = &found.kind else { panic!("not a path") };
        points.iter().map(|point| found.transform.local_to_world(point.p)).collect()
    }

    #[test]
    fn cutting_an_open_path_at_a_middle_point_splits_it_in_two_that_share_the_cut_point() {
        let (mut workspace, board, path) = row_path(4, false);
        let outcome = run(&mut workspace, VectorCommand::Cut(VectorCut { board, item: path, index: 2 })).unwrap();
        let second = outcome.items[0];
        let first_points = path_points(&workspace, board, path);
        let second_points = path_points(&workspace, board, second);
        assert_eq!(first_points, vec![v2(0.0, 0.0), v2(100.0, 0.0), v2(200.0, 0.0)]);
        assert_eq!(second_points, vec![v2(200.0, 0.0), v2(300.0, 0.0)]);
        let doc = &workspace.board(board).unwrap().doc;
        let position = |id: Id| doc.items.iter().position(|item| item.id == id).unwrap();
        assert_eq!(position(second), position(path) + 1, "the second piece sits right over the first");
        assert_eq!(doc.item(second).unwrap().style, doc.item(path).unwrap().style);
        assert_eq!(doc.item(second).unwrap().name, "Line");
    }

    #[test]
    fn cutting_a_closed_path_opens_it_at_that_point_without_changing_its_shape() {
        let (mut workspace, board, path) = row_path(3, true);
        let outcome = run(&mut workspace, VectorCommand::Cut(VectorCut { board, item: path, index: 1 })).unwrap();
        assert!(outcome.items.is_empty(), "no new path");
        let doc = &workspace.board(board).unwrap().doc;
        let ItemKind::Path { closed, .. } = &doc.item(path).unwrap().kind else { panic!("not a path") };
        assert!(!closed);
        let points = path_points(&workspace, board, path);
        assert_eq!(points, vec![v2(100.0, 0.0), v2(200.0, 0.0), v2(0.0, 0.0), v2(100.0, 0.0)]);
    }

    #[test]
    fn a_cut_at_an_end_or_past_the_last_point_is_refused_and_changes_nothing() {
        let (mut workspace, board, path) = row_path(3, false);
        for index in [0, 2, 3, usize::MAX] {
            let refused = run(&mut workspace, VectorCommand::Cut(VectorCut { board, item: path, index }));
            assert!(refused.is_err(), "index {index}");
        }
        assert_eq!(workspace.board(board).unwrap().doc.items.len(), 1);
        assert_eq!(path_points(&workspace, board, path).len(), 3);
        let rect = add(&mut workspace, board, ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(10.0, 10.0));
        assert!(run(&mut workspace, VectorCommand::Cut(VectorCut { board, item: rect, index: 1 })).is_err());
    }
}
