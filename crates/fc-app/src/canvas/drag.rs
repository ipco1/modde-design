//! Primary-button drags: what a drag does depends on the tool and on what it started on. [`begin`] picks the
//! [`Drag`], [`update`] applies it every frame (as commands, so the board follows the pointer) and [`end`]
//! finishes it (drop into a wall, select the marquee, create the link).

use super::cards;
use super::create::{TextItem, add_board, add_wall, create_item, create_text_item, pen_add_point};
use super::handles::{HANDLE_GRAB_SLOP, HANDLE_RADIUS, angle, handles, is_resizable, is_rotatable};
use super::hit::hit;
use super::{Field, emit, snap};
use crate::app::FrankApp;
use crate::tool::Tool;
use eframe::egui::{Pos2, Rect};
use fc_core::{Aabb, BoardKind, Command, Document, Id, ItemKind, Transform, V2, command, v2, wall};

/// Shift snaps rotation to steps of this many degrees.
const ROTATE_SNAP_DEGREES: f32 = 15.0;
/// Smallest size a resize leaves (world units).
const MIN_RESIZE: f32 = 8.0;
/// Smallest font a resized text label gets (world units).
const MIN_RESIZED_FONT: f32 = 4.0;
/// A shape drag shorter than this on both axes counts as a click (world units)...
const CLICK_DRAG: f32 = 4.0;
/// ...and the shape gets this size instead (world units).
pub const CLICKED_SHAPE_SIZE: f32 = 120.0;

pub enum Drag {
    None,
    Pan,
    /// `drop` = wall + insertion index under the pointer (cards only), for the drop indicator.
    Move { start: V2, origins: Vec<(Id, V2)>, drop: Option<(Id, usize)> },
    Marquee { start: V2, additive: bool },
    Resize { id: Id, corner: V2, original: Transform, original_kind: ItemKind },
    Rotate { id: Id, center: V2, start_angle: f32, original: f32 },
    Create { id: Id, start: V2 },
    Connect { from: Id },
    PenHandle,
}

/// Starts a drag at world point `start` (screen `screen_start`).
pub fn begin(app: &mut FrankApp, start: V2, screen_start: Pos2, rect: Rect, is_shift: bool) {
    app.canvas.drag = match app.tool {
        Tool::Hand => Drag::Pan,
        // Draw mode's own pens took the pointer before; what reaches here is its Select tool.
        Tool::Select | Tool::Draw => begin_select(app, start, screen_start, rect, is_shift),
        Tool::Rect | Tool::Ellipse => {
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
        Tool::Note => {
            create_text_item(app, TextItem::Note, start);
            Drag::None
        }
        Tool::Scene => {
            create_text_item(app, TextItem::Scene, start);
            Drag::None
        }
        Tool::Text => {
            create_text_item(app, TextItem::Label, start);
            Drag::None
        }
        Tool::Wall => {
            add_wall(app, start);
            Drag::None
        }
        Tool::Board => {
            add_board(app, start, BoardKind::Board);
            Drag::None
        }
    };
}

/// The item a Rect or Ellipse tool creates.
pub fn shape_kind(tool: Tool) -> ItemKind {
    if tool == Tool::Rect { ItemKind::Rect { radius: 0.0 } } else { ItemKind::Ellipse }
}

/// Select tool: a handle of the selected item, else the item under the pointer (moved with the selection),
/// else a marquee on empty space.
fn begin_select(app: &mut FrankApp, start: V2, screen_start: Pos2, rect: Rect, is_shift: bool) -> Drag {
    if let Some(drag) = handle_drag(app, screen_start, rect) {
        return drag;
    }
    let Some(id) = hit(&app.doc, start, app.time) else {
        if !is_shift {
            app.sel.clear();
        }
        return Drag::Marquee { start, additive: is_shift };
    };
    if !app.sel.items.contains(&id) {
        if is_shift {
            app.sel.items.push(id);
        } else {
            app.sel.set(id);
        }
    }
    start_move(app, start)
}

/// Starts moving the selection. Cards leave their wall as soon as the drag starts
/// (unless their wall is moving with them) and come to the front.
fn start_move(app: &mut FrankApp, start: V2) -> Drag {
    let board = app.current;
    let selection = app.sel.items.clone();
    let parent_moves = |doc: &Document, id: Id| {
        doc.item(id).and_then(|item| item.parent).is_some_and(|parent| selection.contains(&parent))
    };
    let detach: Vec<Id> = selection
        .iter()
        .copied()
        .filter(|id| !parent_moves(&app.doc, *id) && app.doc.item(*id).is_some_and(|item| item.parent.is_some()))
        .collect();
    if !detach.is_empty() {
        emit(app, Command::WallDetach(command::WallDetach { board, items: detach }));
    }
    let moving: Vec<Id> = selection.iter().copied().filter(|id| !parent_moves(&app.doc, *id)).collect();
    if !moving.is_empty() {
        let reorder = command::ItemsReorder { board, items: moving.clone(), to: command::Order::Front };
        emit(app, Command::ItemsReorder(reorder));
    }
    let origins = moving
        .iter()
        .filter_map(|id| app.doc.item(*id).map(|item| (*id, app.doc.transform_at(item, app.time).pos)))
        .collect();
    Drag::Move { start, origins, drop: None }
}

/// Resize / rotate / connect handles of the single selected item.
fn handle_drag(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Drag> {
    let id = app.sel.single()?;
    let item = app.doc.item(id)?;
    let transform = app.doc.transform_at(item, app.time);
    let cam = app.canvas.cam;
    let handles = handles(&transform, &cam, rect);
    let is_near = |handle: Pos2| handle.distance(screen) <= HANDLE_RADIUS + HANDLE_GRAB_SLOP;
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
        let signs = [v2(-1.0, -1.0), v2(1.0, -1.0), v2(1.0, 1.0), v2(-1.0, 1.0)];
        for (corner, sign) in handles.corners.iter().zip(signs) {
            if is_near(*corner) {
                return Some(Drag::Resize { id, corner: sign, original: transform, original_kind: item.kind.clone() });
            }
        }
    }
    None
}

/// Applies the drag with the pointer at world point `point`.
pub fn update(app: &mut FrankApp, point: V2, is_shift: bool) {
    let mut drag = std::mem::replace(&mut app.canvas.drag, Drag::None);
    match &mut drag {
        Drag::Move { start, origins, drop } => *drop = update_move(app, point - *start, origins, point, is_shift),
        Drag::Resize { id, corner, original, original_kind } => {
            update_resize(app, *id, *corner, original, original_kind, point, is_shift);
        }
        Drag::Rotate { id, center, start_angle, original } => {
            let mut rotation = *original + angle(point - *center) - *start_angle;
            if is_shift {
                let step = ROTATE_SNAP_DEGREES.to_radians();
                rotation = (rotation / step).round() * step;
            }
            let cmd = command::ItemTransform {
                board: app.current,
                item: *id,
                rotation: Some(rotation),
                time: app.time,
                record: app.record,
                ..Default::default()
            };
            emit(app, Command::ItemTransform(cmd));
        }
        Drag::Create { id, start } => update_create(app, *id, *start, point, is_shift),
        Drag::PenHandle => {
            if let Some(last) = app.canvas.pen.last_mut() {
                last.handle = point - last.p;
            }
        }
        Drag::None | Drag::Pan | Drag::Marquee { .. } | Drag::Connect { .. } => {}
    }
    app.canvas.drag = drag;
}

/// Moves the dragged items by `delta` (Shift keeps one axis). Returns the wall slot under the pointer for the drop
/// indicator, unless a wall is among the moved items.
fn update_move(
    app: &mut FrankApp,
    mut delta: V2,
    origins: &[(Id, V2)],
    point: V2,
    is_shift: bool,
) -> Option<(Id, usize)> {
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
    let moved_wall = origins.iter().any(|(id, _)| wall::is_wall(&app.doc, *id));
    // The command re-stacks walls, so a moved wall's cards follow it.
    let cmd = command::ItemsMove { board: app.current, moves, time: app.time, record: app.record };
    emit(app, Command::ItemsMove(cmd));
    if moved_wall {
        return None;
    }
    let wall_id = wall::wall_at(&app.doc, point, None)?;
    Some((wall_id, wall::insertion_index(&app.doc, wall_id, point)))
}

/// Resizes from the grabbed `corner` (signs: -1 = left/top, 1 = right/bottom) to `point`, keeping the opposite
/// corner in place. Text labels and media keep their aspect; Shift keeps it for everything.
fn update_resize(
    app: &mut FrankApp,
    id: Id,
    corner: V2,
    original: &Transform,
    original_kind: &ItemKind,
    point: V2,
    is_shift: bool,
) {
    let half = original.size * 0.5;
    let anchor = v2(-corner.x * half.x, -corner.y * half.y);
    let local = original.world_to_local(point);
    let mut size = (local - anchor).abs();
    if is_shift || cards::card(original_kind).keeps_aspect() {
        let ratio = original.size.x / original.size.y.max(1e-3);
        size = if size.x / size.y.max(1e-3) > ratio { v2(size.y * ratio, size.y) } else { v2(size.x, size.x / ratio) };
    }
    size = snap::snap_size(app, size).max(v2(MIN_RESIZE, MIN_RESIZE));
    if matches!(original_kind, ItemKind::Wall { .. }) {
        size.x = size.x.max(cards::MIN_WALL_WIDTH);
    }
    let center = original.local_to_world(anchor + v2(corner.x * size.x, corner.y * size.y) * 0.5);
    // Text labels re-fit their box to the text every frame, so their font size is set from the
    // drag start instead of scaling relative to the current (auto-fitted) size.
    let text_font = match original_kind {
        ItemKind::Text { font_size, .. } => {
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
        scale_content: text_font.is_none(),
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

/// Finishes the drag with the pointer released at world point `point`.
pub fn end(app: &mut FrankApp, point: V2) {
    match std::mem::replace(&mut app.canvas.drag, Drag::None) {
        Drag::Move { origins, .. } => end_move(app, &origins, point),
        Drag::Marquee { start, additive } => {
            let ids = app.doc.items_in(Aabb::from_points(start, point), app.time);
            if !additive {
                app.sel.clear();
            }
            for id in ids {
                if !app.sel.items.contains(&id) {
                    app.sel.items.push(id);
                }
            }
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
            app.tool = Tool::Select;
        }
        Drag::Connect { from } => end_connect(app, from, point),
        Drag::None | Drag::Pan | Drag::Resize { .. } | Drag::Rotate { .. } | Drag::PenHandle => {}
    }
}

/// Dropped on a wall: stack the cards there, keeping their top-to-bottom order.
/// Walls were already re-stacked by the move commands.
fn end_move(app: &mut FrankApp, origins: &[(Id, V2)], point: V2) {
    let mut cards: Vec<Id> = origins.iter().map(|(id, _)| *id).collect();
    let has_wall = cards.iter().any(|id| wall::is_wall(&app.doc, *id));
    if has_wall {
        return;
    }
    let Some(target) = wall::wall_at(&app.doc, point, None) else { return };
    let first = wall::insertion_index(&app.doc, target, point);
    let top = |id: &Id| app.doc.item(*id).map_or(0.0, |item| item.transform.pos.y);
    cards.sort_by(|a, b| top(a).total_cmp(&top(b)));
    let cmd = command::WallInsert { board: app.current, wall: target, items: cards, index: Some(first) };
    emit(app, Command::WallInsert(cmd));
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
