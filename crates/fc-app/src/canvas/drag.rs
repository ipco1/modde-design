//! Primary-button drags: what a drag does depends on the tool, the keys held and what it started on. [`begin`]
//! picks the [`Drag`], [`update`] applies it every frame (as commands, so the board follows the pointer) and
//! [`end`] finishes it (drop into a wall or onto a board card, select the marquee or lasso, create the link).
//!
//! With the Select tool (DR4.2, DR4.3, DR4.4):
//! - on a handle: resize (per-kind rules from `fc_core::place::resize_rule`), rotate, connect; on a corner of the
//!   box around a multi-selection, scale the selection together (`place_scale`);
//! - on an item: move the selection. Shift keeps one axis, Alt duplicates first and moves the copies (DR4.5.1).
//!   Locked items stay where they are (DR4.8). Dropped on a wall the cards stack there; dropped on a board card
//!   they move into that board (`board_move_items`, DR4.3.4);
//! - on empty space: a marquee, or a lasso with Alt. Shift or Ctrl adds to the selection.

use super::cards;
use super::create::{CLICKED_SHAPE_SIZE, create_item, pen_add_point, place_with_tool};
use super::handles::{
    HANDLE_GRAB_SLOP, HANDLE_RADIUS, angle, handles, is_resizable, is_rotatable, resize_handles, scale_corners,
    selection_box, selection_corners, world_corners,
};
use super::hit::hit;
use fc_core::kinds::Polygon;
use super::paint::{CARD_RADIUS, Geo, radius};
use super::select::{self, LASSO_STEP, MAX_LASSO_POINTS};
use super::{Field, emit, snap};
use crate::app::FrankApp;
use crate::clipboard;
use crate::theme;
use crate::tool::Tool;
use eframe::egui::{self, Painter, Pos2, Rect, Stroke, StrokeKind};
use fc_core::auto_layout;
use fc_core::place::{self, PlaceCommand, PlaceScale, ResizeRule};
use fc_core::{Aabb, Command, Id, ItemKind, Transform, V2, command, v2, wall};
use std::collections::HashSet;

/// Shift snaps rotation to steps of this many degrees.
const ROTATE_SNAP_DEGREES: f32 = 15.0;
/// Smallest size a resize leaves (world units).
const MIN_RESIZE: f32 = 8.0;
/// Smallest font a resized text label gets (world units).
const MIN_RESIZED_FONT: f32 = 4.0;
/// A shape drag shorter than this on both axes counts as a click (world units).
const CLICK_DRAG: f32 = 4.0;
/// Smallest scale a selection can be dragged down to, from its size when the drag began.
const MIN_SELECTION_SCALE: f32 = 0.05;
/// A frame's scale step closer to 1 than this is skipped, so a still pointer sends no commands.
const SCALE_EPSILON: f32 = 1e-4;

/// The keys held when a drag or click starts.
#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    pub is_shift: bool,
    /// Ctrl, or ⌘ on a Mac.
    pub is_command: bool,
    pub is_alt: bool,
}

impl Held {
    pub fn of(modifiers: egui::Modifiers) -> Self {
        Held { is_shift: modifiers.shift, is_command: modifiers.command, is_alt: modifiers.alt }
    }
}

pub enum Drag {
    None,
    Pan,
    /// `drop` = wall + insertion index under the pointer (cards only), for the drop indicator. `board_drop` = the
    /// board card under the pointer, which the moved items go into when they are dropped.
    /// `flow_drop` = the slot of an auto layout frame under the pointer (Design): the layers wait where they are, the
    /// slot is drawn, and they land in it on release.
    Move {
        start: V2,
        origins: Vec<(Id, V2)>,
        drop: Option<(Id, usize)>,
        board_drop: Option<Id>,
        flow_drop: Option<auto_layout::FlowSlot>,
    },
    Marquee { start: V2, additive: bool },
    /// A freehand selection area (world points), closed back to its first point.
    Lasso { points: Vec<V2>, is_additive: bool },
    Resize { id: Id, corner: V2, original: Transform, original_kind: Box<ItemKind> },
    /// Scaling a multi-selection from `anchor`, the corner opposite the grabbed one; `grabbed` is where the pointer
    /// pressed and `applied` the scale sent so far, relative to the size when the drag began.
    Scale { items: Vec<Id>, anchor: V2, grabbed: V2, applied: f32 },
    Rotate { id: Id, center: V2, start_angle: f32, original: f32 },
    /// Design: a layer's corner radius, from the radius handle of `corner` (an index into
    /// `CornerRadii::to_array`). `original` is the layer's radii and `grabbed` the pointer when the drag began.
    Radius { id: Id, corner: usize, original: fc_core::corners::CornerRadii, grabbed: V2 },
    /// Design: a multi-selection's box resized by a handle. `sign` says which edges move per axis (-1 the left or
    /// top, 1 the right or bottom, 0 none), `start` is the box when the drag began, `applied` the box sent so far.
    GroupResize { items: Vec<Id>, sign: V2, grabbed: V2, start: Aabb, applied: Aabb },
    /// Design: a multi-selection turned around its box's centre; `applied` is the angle sent so far.
    GroupRotate { items: Vec<Id>, center: V2, start_angle: f32, applied: f32 },
    Create { id: Id, start: V2 },
    /// The Line tool: a straight line from `start` to the pointer, created as a pen path on release.
    Line { start: V2, end: V2, is_arrow: bool },
    /// A Design text box, section or slice, made on release.
    DesignBox { start: V2, end: V2, tool: Tool },
    Connect { from: Id },
    PenHandle,
}

/// Starts a drag at world point `start` (screen `screen_start`).
pub fn begin(app: &mut FrankApp, start: V2, screen_start: Pos2, rect: Rect, held: Held) {
    app.canvas.drag = match app.tool {
        Tool::Hand => Drag::Pan,
        // Draw mode's own pens took the pointer before; what reaches here is its Select tool.
        Tool::Select | Tool::Draw => begin_select(app, start, screen_start, rect, held),
        Tool::Scale => design_scale_drag(app, screen_start, rect),
        Tool::Line | Tool::Arrow => Drag::Line { start, end: start, is_arrow: app.tool == Tool::Arrow },
        Tool::Rect | Tool::Ellipse | Tool::Frame | Tool::Polygon | Tool::Star => {
            let kind = shape_kind(app.tool);
            match create_item(app, kind, start, v2(1.0, 1.0), None) {
                Some(id) => {
                    app.sel.set(id);
                    Drag::Create { id, start }
                }
                None => Drag::None,
            }
        }
        Tool::Connect => match hit(&app.doc, start, app.time) {
            Some(from) => Drag::Connect { from },
            None => Drag::None,
        },
        Tool::Pen => {
            if pen_add_point(app, start, screen_start, rect) {
                Drag::None
            } else {
                Drag::PenHandle
            }
        }
        Tool::Section | Tool::Slice => Drag::DesignBox { start, end: start, tool: app.tool },
        Tool::Text if crate::design::is_design_board(app) => Drag::DesignBox { start, end: start, tool: Tool::Text },
        Tool::Note | Tool::Scene | Tool::Text | Tool::Wall | Tool::Board => {
            place_with_tool(app, app.tool, start);
            Drag::None
        }
    };
}

/// The item a Rect, Ellipse or Frame tool creates.
pub fn shape_kind(tool: Tool) -> ItemKind {
    match tool {
        Tool::Rect => ItemKind::Rect { radius: 0.0 },
        Tool::Frame => ItemKind::Frame(Default::default()),
        Tool::Polygon => ItemKind::Polygon(Polygon::regular(fc_core::kinds::polygon::DEFAULT_POLYGON_CORNERS)),
        Tool::Star => ItemKind::Polygon(Polygon::star()),
        _ => ItemKind::Ellipse,
    }
}

/// Select tool: a handle of the selection, else the item under the pointer (moved with the selection), else a
/// marquee (or a lasso with Alt) on empty space.
fn begin_select(app: &mut FrankApp, start: V2, screen_start: Pos2, rect: Rect, held: Held) -> Drag {
    if let Some(drag) = handle_drag(app, screen_start, rect) {
        return drag;
    }
    let (is_additive, depth) = super::pointer::click_rule(app, held);
    let Some(id) = super::hit::pick(app, start, screen_start, rect, depth) else {
        if !is_additive {
            app.sel.clear();
        }
        if held.is_alt {
            return Drag::Lasso { points: vec![start], is_additive };
        }
        return Drag::Marquee { start, additive: is_additive };
    };
    if !app.sel.items.contains(&id) {
        if is_additive {
            app.sel.items.push(id);
        } else {
            app.sel.set(id);
        }
    }
    // Alt+drag: the copies are selected and move; the originals stay.
    if held.is_alt {
        return duplicate_and_move(app, start);
    }
    start_move(app, start)
}

/// Alt+drag on an item: duplicates the movable part of the selection in place and moves the copies (DR4.5.1).
/// Locked items and board cards are left out, since a locked copy wouldn't move and a board card isn't duplicated:
/// without that, the copy would sit unseen on its original.
fn duplicate_and_move(app: &mut FrankApp, start: V2) -> Drag {
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let is_movable = |item: &&fc_core::Item| {
        selected.contains(&item.id) && !item.is_locked && !matches!(item.kind, ItemKind::BoardRef { .. })
    };
    let movable: HashSet<Id> = app.doc.items.iter().filter(is_movable).map(|item| item.id).collect();
    app.sel.items.retain(|id| movable.contains(id));
    if app.sel.items.is_empty() || !clipboard::duplicate_in_place(app) {
        app.status = "Locked items and board cards aren't duplicated by Alt+drag".to_owned();
        return Drag::None;
    }
    start_move(app, start)
}

/// Starts moving the selection. Cards leave their wall as soon as the drag starts (unless their wall is moving with
/// them) and come to the front. Locked items stay, so a mixed selection moves without them.
fn start_move(app: &mut FrankApp, start: V2) -> Drag {
    let board = app.current;
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let mut unlocked = Vec::new();
    let mut detach = Vec::new();
    for item in app.doc.items.iter().filter(|item| selected.contains(&item.id) && !item.is_locked) {
        let is_wall_moving = item.parent.is_some_and(|parent| selected.contains(&parent));
        if is_wall_moving {
            continue;
        }
        if item.parent.is_some() {
            detach.push(item.id);
        }
        unlocked.push(item.id);
    }
    // Keep the selection's order, so the first selected item leads the snapping.
    let is_moving: HashSet<Id> = unlocked.iter().copied().collect();
    let moving: Vec<Id> = app.sel.items.iter().copied().filter(|id| is_moving.contains(id)).collect();
    if moving.is_empty() {
        if !selected.is_empty() {
            app.status = "Locked items don't move; unlock them first".to_owned();
        }
        return Drag::None;
    }
    if !detach.is_empty() {
        emit(app, Command::WallDetach(command::WallDetach { board, items: detach }));
    }
    // In a design space layers keep their order (as in Figma), so a dragged frame stays under its content.
    if !crate::design::is_design_board(app) {
        let reorder = command::ItemsReorder { board, items: moving.clone(), to: command::Order::Front };
        emit(app, Command::ItemsReorder(reorder));
    }
    let origins = moving
        .iter()
        .filter_map(|id| app.doc.item(*id).map(|item| (*id, app.doc.transform_at(item, app.time).pos)))
        .collect();
    Drag::Move { start, origins, drop: None, board_drop: None, flow_drop: None }
}

/// Resize / rotate / connect handles of the single selected item, or a corner of the multi-selection's box.
fn handle_drag(app: &mut FrankApp, screen: Pos2, rect: Rect) -> Option<Drag> {
    let is_near = |handle: Pos2| handle.distance(screen) <= HANDLE_RADIUS + HANDLE_GRAB_SLOP;
    if let Some(bounds) = selection_box(app) {
        if crate::design::is_design_board(app) {
            return group_drag(app, bounds, rect, screen);
        }
        return scale_drag(app, bounds, rect, screen);
    }
    if crate::design::is_design_board(app) {
        return design_handle_drag(app, screen, rect);
    }
    let id = app.sel.single()?;
    let item = app.doc.item(id)?;
    let transform = app.doc.transform_at(item, app.time);
    let cam = app.canvas.cam;
    let handles = handles(&transform, &cam, rect);
    if is_rotatable(item) && is_near(handles.rotate) {
        let center = transform.pos;
        let world = cam.to_world(rect, screen);
        let start_angle = angle(world - center);
        return Some(Drag::Rotate { id, center, start_angle, original: transform.rotation });
    }
    if is_near(handles.port) {
        return Some(Drag::Connect { from: id });
    }
    if is_resizable(item) {
        for (position, sign) in resize_handles(item, handles) {
            if is_near(position) {
                let original_kind = Box::new(item.kind.clone());
                return Some(Drag::Resize { id, corner: sign, original: transform, original_kind });
            }
        }
    }
    None
}

/// A design space's handles (`design::handles`): a corner or an edge resizes, just outside a corner rotates.
fn design_handle_drag(app: &mut FrankApp, screen: Pos2, rect: Rect) -> Option<Drag> {
    let (id, grab) = crate::design::handles::grab_at(app, screen, rect)?;
    let item = app.doc.item(id)?;
    let transform = app.doc.transform_at(item, app.time);
    match grab {
        crate::design::handles::Grab::Rotate => {
            let world = app.canvas.cam.to_world(rect, screen);
            let start_angle = angle(world - transform.pos);
            Some(Drag::Rotate { id, center: transform.pos, start_angle, original: transform.rotation })
        }
        crate::design::handles::Grab::Radius(corner) => {
            let grabbed = app.canvas.cam.to_world(rect, screen);
            Some(Drag::Radius { id, corner, original: fc_core::corners::radii_of(item), grabbed })
        }
        crate::design::handles::Grab::Resize(corner) => {
            crate::design::text_box_for_resize(app, id, corner);
            let item = app.doc.item(id)?;
            Some(Drag::Resize { id, corner, original: transform, original_kind: Box::new(item.kind.clone()) })
        }
    }
}

/// A design space's multi-selection handles (`design::handles::group_grab_at`): resize the box freely or rotate it.
fn group_drag(app: &FrankApp, bounds: Aabb, rect: Rect, screen: Pos2) -> Option<Drag> {
    let grab = crate::design::handles::group_grab_at(app, bounds, screen, rect)?;
    let items: Vec<Id> = app
        .sel
        .items
        .iter()
        .copied()
        .filter(|id| app.doc.item(*id).is_some_and(|item| item.parent.is_none() && !item.is_locked))
        .collect();
    if items.is_empty() {
        return None;
    }
    let grabbed = app.canvas.cam.to_world(rect, screen);
    let center = (bounds.min + bounds.max) * 0.5;
    match grab {
        crate::design::handles::Grab::Resize(sign) => {
            Some(Drag::GroupResize { items, sign, grabbed, start: bounds, applied: bounds })
        }
        crate::design::handles::Grab::Radius(_) => None,
        crate::design::handles::Grab::Rotate => {
            Some(Drag::GroupRotate { items, center, start_angle: angle(grabbed - center), applied: 0.0 })
        }
    }
}

/// A grabbed corner of the multi-selection's box scales its free, unlocked items from the opposite corner. The
/// scale is measured from the pressed point, so grabbing the handle (a few points outside the items) doesn't jump.
fn scale_drag(app: &FrankApp, bounds: Aabb, rect: Rect, screen: Pos2) -> Option<Drag> {
    let is_near = |handle: Pos2| handle.distance(screen) <= HANDLE_RADIUS + HANDLE_GRAB_SLOP;
    let screen_corners = selection_corners(app, bounds, rect);
    let grabbed_index = screen_corners.iter().position(|corner| is_near(*corner))?;
    let anchor = world_corners(bounds)[(grabbed_index + 2) % 4];
    let grabbed = app.canvas.cam.to_world(rect, screen);
    let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
    let items: Vec<Id> = app
        .doc
        .items
        .iter()
        .filter(|item| selected.contains(&item.id) && item.parent.is_none() && !item.is_locked)
        .map(|item| item.id)
        .collect();
    if items.is_empty() {
        return None;
    }
    Some(Drag::Scale { items, anchor, grabbed, applied: 1.0 })
}

fn design_scale_drag(app: &FrankApp, screen: Pos2, rect: Rect) -> Drag {
    let Some(selection) = crate::design::scale::selection(app) else { return Drag::None };
    let anchor = app.design_ui.scale.pivot(selection.bounds);
    if !scale_corners(app, selection.bounds, anchor, rect)
        .any(|corner| corner.distance(screen) <= HANDLE_RADIUS + HANDLE_GRAB_SLOP)
    {
        return Drag::None;
    }
    let grabbed = app.canvas.cam.to_world(rect, screen);
    Drag::Scale { items: selection.items, anchor, grabbed, applied: 1.0 }
}

/// Applies the drag with the pointer at world point `point` and the keys `held` now.
pub fn update(app: &mut FrankApp, point: V2, held: Held) {
    let is_shift = held.is_shift;
    let mut drag = std::mem::replace(&mut app.canvas.drag, Drag::None);
    match &mut drag {
        Drag::Move { start, origins, drop, board_drop, flow_drop } => {
            let moving: Vec<Id> = origins.iter().map(|(id, _)| *id).collect();
            *flow_drop = crate::design::flow::drop_target(app, &moving, point);
            if flow_drop.is_none() {
                update_move(app, point - *start, origins, is_shift);
            }
            (*drop, *board_drop) = drop_targets(app, origins, point);
        }
        Drag::Lasso { points, .. } => extend_lasso(app, points, point),
        Drag::Resize { id, corner, original, original_kind } => {
            let resize = Resize { id: *id, corner: *corner, original, original_kind };
            update_resize(app, &resize, point, held);
        }
        Drag::Scale { items, anchor, grabbed, applied } => update_scale(app, items, *anchor, *grabbed, applied, point),
        Drag::GroupResize { items, sign, grabbed, start, applied } => {
            let box_now = resized_box(*start, *sign, point - *grabbed);
            if box_now != *applied {
                crate::design::keys::resize_nodes(app, items, *applied, box_now);
                *applied = box_now;
            }
        }
        Drag::GroupRotate { items, center, start_angle, applied } => {
            let mut total = angle(point - *center) - *start_angle;
            if is_shift {
                let step = ROTATE_SNAP_DEGREES.to_radians();
                total = (total / step).round() * step;
            }
            if total != *applied {
                crate::design::keys::rotate_nodes(app, items, *center, total - *applied);
                *applied = total;
            }
        }
        Drag::Rotate { id, center, start_angle, original } => {
            let mut rotation = *original + angle(point - *center) - *start_angle;
            if is_shift {
                let step = ROTATE_SNAP_DEGREES.to_radians();
                rotation = (rotation / step).round() * step;
            }
            // In a design space a frame or group turns its content with it.
            let layer = app.doc.item(*id).filter(|_| crate::design::is_design_board(app) && !app.record);
            let turn = match layer {
                Some(layer) => crate::design::keys::set_rotation_command(app.current, layer, rotation),
                None => Command::ItemTransform(command::ItemTransform {
                    board: app.current,
                    item: *id,
                    rotation: Some(rotation),
                    time: app.time,
                    record: app.record,
                    ..Default::default()
                }),
            };
            emit(app, turn);
        }
        Drag::Radius { id, corner, original, grabbed } => {
            crate::design::handles::drag_radius(app, *id, *corner, *original, (*grabbed, point), held.is_alt);
        }
        Drag::Create { id, start } => update_create(app, *id, *start, point, is_shift),
        Drag::Line { start, end, .. } => *end = line_end(*start, point, is_shift),
        Drag::DesignBox { end, .. } => *end = point,
        Drag::PenHandle => {
            if let Some(last) = app.canvas.pen.last_mut() {
                last.handle = point - last.p;
            }
        }
        Drag::None | Drag::Pan | Drag::Marquee { .. } | Drag::Connect { .. } => {}
    }
    app.canvas.drag = drag;
}

/// Moves the dragged items by `delta` (Shift keeps one axis).
fn update_move(app: &mut FrankApp, mut delta: V2, origins: &[(Id, V2)], is_shift: bool) {
    if is_shift {
        if delta.x.abs() > delta.y.abs() {
            delta.y = 0.0;
        } else {
            delta.x = 0.0;
        }
    }
    // The first dragged item snaps; the others keep their place relative to it. Unsnapped, delta stays exact.
    if let Some((lead, lead_origin)) = origins.first() {
        let unsnapped = *lead_origin + delta;
        let snapped = snap::snap_item(app, *lead, unsnapped);
        if snapped != unsnapped {
            delta = snapped - *lead_origin;
        }
    }
    let moves: Vec<command::ItemPos> =
        origins.iter().map(|(id, origin)| command::ItemPos { item: *id, pos: *origin + delta }).collect();
    // The command re-stacks walls, so a moved wall's cards follow it.
    let cmd = command::ItemsMove { board: app.current, moves, time: app.time, record: app.record };
    emit(app, Command::ItemsMove(cmd));
}

/// Where the moved items would land if dropped at `point`: a wall slot (cards only, not when a wall moves), else a
/// board card that isn't one of them.
fn drop_targets(app: &FrankApp, origins: &[(Id, V2)], point: V2) -> (Option<(Id, usize)>, Option<Id>) {
    let moved_wall = origins.iter().any(|(id, _)| wall::is_wall(&app.doc, *id));
    if !moved_wall && let Some(wall_id) = wall::wall_at(&app.doc, point, None) {
        return (Some((wall_id, wall::insertion_index(&app.doc, wall_id, point))), None);
    }
    let moving: Vec<Id> = origins.iter().map(|(id, _)| *id).collect();
    (None, crate::boards::board_card_at(app, point, &moving).map(|(card, _)| card))
}

/// Adds the pointer to the lasso once it has moved [`LASSO_STEP`] screen points, up to [`MAX_LASSO_POINTS`].
fn extend_lasso(app: &FrankApp, points: &mut Vec<V2>, point: V2) {
    let step = LASSO_STEP / app.canvas.cam.zoom;
    let is_far_enough = points.last().is_none_or(|last| (point - *last).length() >= step);
    if is_far_enough && points.len() < MAX_LASSO_POINTS {
        points.push(point);
    }
}

/// A resize in progress: the item, the grabbed handle and the item as it was when the drag began.
struct Resize<'a> {
    id: Id,
    /// Per axis: -1 the left or top side, 1 the right or bottom, 0 an axis that stays (an edge handle).
    corner: V2,
    original: &'a Transform,
    original_kind: &'a ItemKind,
}

/// Resizes from the grabbed handle to `point`, keeping the opposite side in place (or, with Alt, the centre). The
/// kind's resize rule decides the aspect: images keep it unless Shift frees it, text labels always keep it (their
/// font scales), notes and walls only change width (the height follows the content), and the rest resize freely,
/// keeping the aspect with Shift. An edge handle changes one side; keeping the aspect then scales the other side
/// around its middle.
fn update_resize(app: &mut FrankApp, resize: &Resize, point: V2, held: Held) {
    let Resize { id, corner, original, original_kind } = *resize;
    let half = original.size * 0.5;
    let is_from_center = held.is_alt;
    let anchor = if is_from_center { V2::ZERO } else { v2(-corner.x * half.x, -corner.y * half.y) };
    let local = original.world_to_local(point);
    let pulled = (local - anchor).abs();
    let side = |sign: f32, pulled: f32, original: f32| match (sign == 0.0, is_from_center) {
        (true, _) => original,
        (false, true) => pulled * 2.0,
        (false, false) => pulled,
    };
    let mut size = v2(side(corner.x, pulled.x, original.size.x), side(corner.y, pulled.y, original.size.y));
    let mut rule = place::resize_rule(original_kind);
    // A Design text layer that wraps (auto height, fixed) resizes its box, never its font.
    let resizes_text_box = app.doc.item(id).is_some_and(crate::design::text_resizes_its_box);
    if resizes_text_box {
        rule = ResizeRule::Free;
    }
    let keeps_aspect = match rule {
        ResizeRule::KeepAspect => !held.is_shift,
        ResizeRule::ScalesContent => true,
        ResizeRule::Free => held.is_shift || (!resizes_text_box && cards::card(original_kind).keeps_aspect()),
        ResizeRule::WidthOnly => false,
    };
    if keeps_aspect {
        size = keep_aspect(original.size, size, corner);
    }
    size = snap::snap_size(app, size).max(v2(MIN_RESIZE, MIN_RESIZE));
    if !keeps_aspect && !is_from_center {
        // An edge handle leaves the other axis alone: grid snapping must not nudge it (a frame that hugs it would
        // turn Fixed on that axis).
        if corner.x == 0.0 {
            size.x = original.size.x;
        }
        if corner.y == 0.0 {
            size.y = original.size.y;
        }
    }
    if rule == ResizeRule::WidthOnly {
        size.y = original.size.y;
    }
    if matches!(original_kind, ItemKind::Wall { .. }) {
        size.x = size.x.max(cards::MIN_WALL_WIDTH);
    }
    // The centre moves by half the growth toward the grabbed side. An edge's other axis has no sign and stays put,
    // and so does everything with Alt.
    let center_local = if is_from_center { V2::ZERO } else { anchor + v2(corner.x * size.x, corner.y * size.y) * 0.5 };
    let mut center = original.local_to_world(center_local);
    if !is_from_center && !snap::is_grid_snapping(app) {
        size = if keeps_aspect {
            snap_size_keeping_aspect(app, resize, center, size)
        } else {
            // A width-only card (note, wall, ticket, kanban) grabbed by a corner snaps its side edge only.
            let snap_corner = if rule == ResizeRule::WidthOnly { v2(corner.x, 0.0) } else { corner };
            crate::design::guides::snap_resized(app, id, original, center, size, snap_corner).1
        };
        // The snap can pull an edge past the minimum size (or past the other edge): clamp again and put the
        // centre back from the edge that stays put.
        size = size.max(v2(MIN_RESIZE, MIN_RESIZE));
        if rule == ResizeRule::WidthOnly {
            size.y = original.size.y;
        }
        if matches!(original_kind, ItemKind::Wall { .. }) {
            size.x = size.x.max(cards::MIN_WALL_WIDTH);
        }
        center = original.local_to_world(anchor + v2(corner.x * size.x, corner.y * size.y) * 0.5);
    }
    // Text labels re-fit their box to the text every frame, so their font size is set from the
    // drag start instead of scaling relative to the current (auto-fitted) size.
    let text_font = match original_kind {
        ItemKind::Text { font_size, .. } if !resizes_text_box => {
            Some((font_size * size.y / original.size.y.max(1e-3)).max(MIN_RESIZED_FONT))
        }
        _ => None,
    };
    let board = app.current;
    // `scale_content` scales path points relative to the current size, which is last frame's
    // `size`, so the points end up at `original` points × size / original.size.
    let cmd = command::ItemTransform {
        board,
        item: id,
        pos: Some(center),
        size: Some(size),
        // A text box set by its handles (Design) keeps its font: the core would scale it with the height otherwise, so a
        // corner drag turned a 16 px label into a 36 px one (QA 0.1.5b H6).
        scale_content: text_font.is_none() && !resizes_text_box,
        time: app.time,
        record: app.record,
        ..Default::default()
    };
    // The command re-stacks a resized wall's cards.
    emit(app, Command::ItemTransform(cmd));
    if let Some(font_size) = text_font {
        let update = command::ItemUpdate { board, item: id, font_size: Some(font_size), ..Default::default() };
        emit(app, Command::ItemUpdate(update));
    }
}

/// The size of a resize that keeps its aspect ratio once the edge the pointer pulled snaps to a guide (DR3.5.3).
/// The moving edge of each axis is tried alone against the guides and the nearer snap wins; the other side then
/// follows, so the ratio of `resize.original` holds. `center` and `size` are the resize before snapping (world units).
fn snap_size_keeping_aspect(app: &FrankApp, resize: &Resize, center: V2, size: V2) -> V2 {
    let Resize { id, corner, original, .. } = *resize;
    let ratio = original.size.x / original.size.y.max(1e-3);
    let snapped_along = |moving: V2| crate::design::guides::snap_resized(app, id, original, center, size, moving).1;
    let by_width = if corner.x == 0.0 { size } else { snapped_along(v2(corner.x, 0.0)) };
    let by_height = if corner.y == 0.0 { size } else { snapped_along(v2(0.0, corner.y)) };
    let (width_change, height_change) = ((by_width.x - size.x).abs(), (by_height.y - size.y).abs());
    let from_width = || v2(by_width.x, by_width.x / ratio);
    let from_height = || v2(by_height.y * ratio, by_height.y);
    match (width_change > 0.0, height_change > 0.0) {
        (false, false) => size,
        (true, false) => from_width(),
        (false, true) => from_height(),
        (true, true) if width_change <= height_change => from_width(),
        (true, true) => from_height(),
    }
}

/// `size` with the ratio of `original`. From a corner the side pulled further leads; from an edge the pulled side
/// leads and the other follows.
fn keep_aspect(original: V2, size: V2, corner: V2) -> V2 {
    let ratio = original.x / original.y.max(1e-3);
    if corner.y == 0.0 {
        return v2(size.x, size.x / ratio);
    }
    if corner.x == 0.0 {
        return v2(size.y * ratio, size.y);
    }
    if size.x / size.y.max(1e-3) > ratio { v2(size.y * ratio, size.y) } else { v2(size.x, size.x / ratio) }
}

/// Scales the selection so the grabbed corner follows the pointer along the box's diagonal (uniformly, from
/// `anchor`). Each frame sends the step from the scale already applied, so the items end where the pointer is.
fn update_scale(app: &mut FrankApp, items: &[Id], anchor: V2, grabbed: V2, applied: &mut f32, point: V2) {
    let diagonal = grabbed - anchor;
    let length_squared = diagonal.x * diagonal.x + diagonal.y * diagonal.y;
    if length_squared <= f32::EPSILON {
        return;
    }
    let pulled = point - anchor;
    let target = ((pulled.x * diagonal.x + pulled.y * diagonal.y) / length_squared).max(MIN_SELECTION_SCALE);
    let step = target / *applied;
    if (step - 1.0).abs() < SCALE_EPSILON {
        return;
    }
    let scale = PlaceScale { board: app.current, items: items.to_vec(), scale: step, anchor };
    if app.dispatch(Command::Place(PlaceCommand::Scale(scale))).is_ok() {
        *applied = target;
    }
}

/// The multi-selection's box `start` with the edges `sign` names moved by `delta`, at least one unit on a side.
fn resized_box(start: Aabb, sign: V2, delta: V2) -> Aabb {
    let mut resized = start;
    if sign.x < 0.0 {
        resized.min.x = (start.min.x + delta.x).min(start.max.x - 1.0);
    } else if sign.x > 0.0 {
        resized.max.x = (start.max.x + delta.x).max(start.min.x + 1.0);
    }
    if sign.y < 0.0 {
        resized.min.y = (start.min.y + delta.y).min(start.max.y - 1.0);
    } else if sign.y > 0.0 {
        resized.max.y = (start.max.y + delta.y).max(start.min.y + 1.0);
    }
    resized
}

/// Sizes the shape being drawn from `start` to `point`. Shift makes it square.
fn update_create(app: &mut FrankApp, id: Id, start: V2, point: V2, is_shift: bool) {
    let mut delta = point - start;
    if is_shift {
        let side = delta.x.abs().max(delta.y.abs());
        delta = v2(side * delta.x.signum(), side * delta.y.signum());
    }
    let cmd = command::ItemTransform {
        board: app.current,
        item: id,
        pos: Some(start + delta * 0.5),
        size: Some(delta.abs().max(v2(1.0, 1.0))),
        time: app.time,
        ..Default::default()
    };
    emit(app, Command::ItemTransform(cmd));
}

/// Where a line drawn from `start` ends with the pointer at `point`: with Shift, on the nearest 45° direction.
fn line_end(start: V2, point: V2, is_shift: bool) -> V2 {
    let delta = point - start;
    if !is_shift {
        return point;
    }
    let step = std::f32::consts::FRAC_PI_4;
    let angle = (angle(delta) / step).round() * step;
    start + v2(angle.cos(), angle.sin()) * delta.length()
}

/// Finishes the drag with the pointer released at world point `point`.
pub fn end(app: &mut FrankApp, point: V2) {
    match std::mem::replace(&mut app.canvas.drag, Drag::None) {
        Drag::Move { origins, flow_drop: Some(slot), .. } => {
            let moving: Vec<Id> = origins.iter().map(|(id, _)| *id).collect();
            crate::design::flow::drop_into(app, &moving, &slot);
        }
        Drag::Move { origins, board_drop, .. } => end_move(app, &origins, point, board_drop),
        Drag::Marquee { start, additive } => {
            let ids = app.doc.items_in(Aabb::from_points(start, point), app.time);
            select::select_area(app, ids, start, additive);
        }
        Drag::Lasso { points, is_additive } => {
            let ids = select::lasso_hits(app, &points);
            let start = points.first().copied().unwrap_or(point);
            select::select_area(app, ids, start, is_additive);
        }
        Drag::Create { id, .. } => {
            let was_click = app
                .doc
                .item(id)
                .is_some_and(|item| item.transform.size.x < CLICK_DRAG && item.transform.size.y < CLICK_DRAG);
            if was_click {
                let size = Some(v2(CLICKED_SHAPE_SIZE, CLICKED_SHAPE_SIZE));
                let (board, time) = (app.current, app.time);
                let cmd = command::ItemTransform { board, item: id, size, time, ..Default::default() };
                emit(app, Command::ItemTransform(cmd));
            }
            super::create::finish_tool_use(app);
        }
        Drag::Connect { from } => end_connect(app, from, point),
        Drag::Line { start, end, is_arrow: true } => crate::design::create_arrow(app, start, end),
        Drag::Line { start, end, is_arrow: false } => crate::design::create_line(app, start, end),
        Drag::DesignBox { start, end, tool: Tool::Section } => {
            crate::design::create_region(app, start, end, fc_core::design_tree::NodeType::Section);
        }
        Drag::DesignBox { start, end, tool: Tool::Slice } => {
            crate::design::create_region(app, start, end, fc_core::design_tree::NodeType::Slice);
        }
        Drag::DesignBox { start, end, .. } => crate::design::text_tool::place_box(app, start, end),
        Drag::None
        | Drag::Pan
        | Drag::Resize { .. }
        | Drag::Scale { .. }
        | Drag::GroupResize { .. }
        | Drag::GroupRotate { .. }
        | Drag::Rotate { .. }
        | Drag::Radius { .. }
        | Drag::PenHandle => {}
    }
}

/// Dropped on a board card: the items move into that board. Dropped on a wall: the cards stack there, keeping
/// their top-to-bottom order. Walls were already re-stacked by the move commands.
fn end_move(app: &mut FrankApp, origins: &[(Id, V2)], point: V2, board_drop: Option<Id>) {
    let mut cards: Vec<Id> = origins.iter().map(|(id, _)| *id).collect();
    if let Some(card) = board_drop {
        if crate::boards::space_card::copy_into_space_card(app, &cards, card, origins) {
            return;
        }
        move_into_board_card(app, cards, card);
        return;
    }
    if cards::drop_ticket_cards(app, &cards, point) {
        return;
    }
    if cards::drop_page_on_table_row(app, &cards, point) {
        return;
    }
    let has_wall = cards.iter().any(|id| wall::is_wall(&app.doc, *id));
    if has_wall {
        super::arrange_menu::after_wall_drop(app, &cards);
        return;
    }
    let Some(target) = wall::wall_at(&app.doc, point, None) else { return };
    let first = wall::insertion_index(&app.doc, target, point);
    let top = |id: &Id| app.doc.item(*id).map_or(0.0, |item| item.transform.pos.y);
    cards.sort_by(|a, b| top(a).total_cmp(&top(b)));
    let cmd = command::WallInsert { board: app.current, wall: target, items: cards, index: Some(first) };
    emit(app, Command::WallInsert(cmd));
}

/// Moves `items` into the board shown by the board card or shortcut `card` (DR2.2.7, DR4.3.4), at a free spot
/// there; locked items stay (`boards::drop_on_board`).
pub fn move_into_board_card(app: &mut FrankApp, items: Vec<Id>, card: Id) {
    let board = match app.doc.item(card).map(|item| &item.kind) {
        Some(ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board }) => *board,
        _ => return,
    };
    crate::boards::drop_on_board(app, &items, board);
}

/// Links `from` to the item under `point`. On empty space, a note or a scene branches into a new card of its kind
/// (Storyflow), which opens for editing.
fn end_connect(app: &mut FrankApp, from: Id, point: V2) {
    let target = hit(&app.doc, point, app.time).filter(|to| *to != from);
    let to = target.or_else(|| branch(app, from, point));
    let Some(to) = to else { return };
    let link = command::LinkCreate { board: app.current, from, to, label: None };
    if let Ok(outcome) = app.dispatch(Command::LinkCreate(link))
        && let Some(&link) = outcome.links.first()
    {
        app.sel.clear();
        app.sel.link = Some(link);
    }
}

/// Creates the branch card of `from` right of `point`, and starts editing it.
fn branch(app: &mut FrankApp, from: Id, point: V2) -> Option<Id> {
    let source = app.doc.item(from)?;
    let kind = cards::card(&source.kind).branch_kind(source)?;
    let size = source.transform.size;
    let id = create_item(app, kind, point + v2(size.x * 0.5, 0.0), size, None)?;
    app.canvas.start_editing(id, Field::Main);
    Some(id)
}

/// Drag feedback this file owns: the lasso path, and the board card the moved items would go into.
pub fn paint(app: &FrankApp, painter: &Painter, rect: Rect) {
    match &app.canvas.drag {
        Drag::Lasso { points, .. } => select::paint_lasso(app, painter, rect, points),
        Drag::Move { board_drop: Some(card), .. } => paint_board_drop(app, painter, rect, *card),
        Drag::None
        | Drag::Pan
        | Drag::Move { board_drop: None, .. }
        | Drag::Marquee { .. }
        | Drag::Resize { .. }
        | Drag::Scale { .. }
        | Drag::GroupResize { .. }
        | Drag::GroupRotate { .. }
        | Drag::Rotate { .. }
        | Drag::Radius { .. }
        | Drag::Create { .. }
        | Drag::Line { .. }
        | Drag::DesignBox { .. }
        | Drag::Connect { .. }
        | Drag::PenHandle => {}
    }
}

/// Outlines the board card the moved items go into on release.
fn paint_board_drop(app: &FrankApp, painter: &Painter, rect: Rect, card: Id) {
    let Some(item) = app.doc.item(card) else { return };
    let transform = app.doc.transform_at(item, app.time);
    let geo = Geo::new(&app.canvas.cam, rect, &transform);
    let outline = radius(CARD_RADIUS * geo.scale);
    painter.rect_filled(geo.full(), outline, theme::accent_subtle());
    painter.rect_stroke(geo.full(), outline, Stroke::new(2.0, theme::accent()), StrokeKind::Outside);
}
