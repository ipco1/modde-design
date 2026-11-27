//! Drawing and editing lines on the canvas with the Select tool (DR5.16.1, DR5.16.2):
//! - hovering a card shows a handle in the middle of each side; dragging one draws a line, which attaches to the
//!   card it is dropped on (at a side when the pointer is near that side's middle, else wherever the card faces
//!   the line) or ends at a free point on empty space;
//! - a selected line shows a handle at each end (drag to reconnect it or move a free end), a square on each bend
//!   (drag to move it, double-click to remove it) and a small dot between points (drag it to add a bend).
//!
//! The canvas calls [`handle`] before its own pointer handling (it returns true when it took the input) and
//! [`paint`] after the overlays. Every change is a command: `line_create`, `link_reconnect`, `link_style`.

use super::links;
use super::{Drag, emit};
use crate::app::FrankApp;
use super::paint::knob_fill;
use crate::theme::{self, vec};
use crate::tool::Tool;
use eframe::egui::{self, Painter, PointerButton, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use fc_core::link::route;
use fc_core::link::{Anchor, Endpoint, LinkCommand, LinkEnd, LinkReconnect};
use fc_core::{Command, Id, ItemKind, Transform, V2, command};

/// Radius of a side handle and of a line's end handle (screen points).
const HANDLE_RADIUS: f32 = 5.0;
/// Side handles sit this far outside the card's edge (screen points), clear of the card's own drag area.
const SIDE_HANDLE_OFFSET: f32 = 12.0;
/// A press this close to a handle grabs it (screen points).
const GRAB_DISTANCE: f32 = 9.0;
/// A dropped end attaches to a side when the pointer is this close to that side's middle (screen points).
const SIDE_SNAP_DISTANCE: f32 = 28.0;
/// Half the side of a bend's square handle (screen points).
const BEND_HALF_SIDE: f32 = 4.0;
/// Radius of the dot between two points that adds a bend (screen points).
const ADD_BEND_RADIUS: f32 = 3.5;
/// A new line dragged shorter than this (screen points) is dropped as a slip.
const MIN_NEW_LINE: f32 = 12.0;
/// Dash and gap of the new line's preview (screen points).
const PREVIEW_DASH: f32 = 8.0;
const PREVIEW_GAP: f32 = 5.0;
const SIDES: [Anchor; 4] = [Anchor::Top, Anchor::Right, Anchor::Bottom, Anchor::Left];

/// The connector drag in progress, if any.
#[derive(Default)]
pub struct ConnectorState {
    drag: Option<ConnectorDrag>,
}

enum ConnectorDrag {
    /// A new line from a side handle of `from`.
    New { from: Id, anchor: Anchor, start_screen: Pos2 },
    /// One end of the selected line.
    End { link: Id, end: LinkEnd },
    /// Bend `index` (in `waypoints`) of the selected line.
    Bend { link: Id, index: usize },
}

/// What a press can grab.
enum Grab {
    Side { item: Id, anchor: Anchor },
    End { link: Id, end: LinkEnd },
    Bend { link: Id, index: usize },
    /// The dot between two points: a new bend at `at`, inserted at `index` in `waypoints`.
    AddBend { link: Id, index: usize, at: V2 },
}

/// Handles the press, drag and double-click on connector handles. Returns true when it took the input.
pub fn handle(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) -> bool {
    if app.tool != Tool::Select || app.canvas.editing.is_some() {
        app.canvas.connector.drag = None;
        return false;
    }
    let cam = app.canvas.cam;
    if app.canvas.connector.drag.is_some() {
        let Some(screen) = response.interact_pointer_pos().or(response.hover_pos()) else { return true };
        let world = cam.to_world(rect, screen);
        if response.dragged_by(PointerButton::Primary) {
            update(app, world);
        }
        if response.drag_stopped() {
            end(app, world, screen, rect);
        }
        return true;
    }
    if response.drag_started_by(PointerButton::Primary) && matches!(app.canvas.drag, Drag::None) {
        let origin = ui.input(|i| i.pointer.press_origin());
        if let Some(origin) = origin
            && let Some(grab) = grab_at(app, origin, rect)
        {
            start(app, grab, origin);
            return true;
        }
    }
    if response.double_clicked()
        && let Some(screen) = response.interact_pointer_pos()
        && let Some(Grab::Bend { link, index }) = grab_at(app, screen, rect)
    {
        remove_bend(app, link, index);
        return true;
    }
    false
}

/// What is under a press at `screen`: the selected line's handles first, then the side handles of the card
/// under or next to the pointer.
fn grab_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Grab> {
    if let Some(grab) = line_grab(app, screen, rect) {
        return Some(grab);
    }
    let (item, transform) = edge_item(app, screen, rect)?;
    side_handles(app, item, &transform, rect)
        .into_iter()
        .find(|(_, handle)| handle.distance(screen) <= GRAB_DISTANCE)
        .map(|(anchor, _)| Grab::Side { item, anchor })
}

/// The handles of the selected line: its ends, its bends and the dots between its points.
struct LineHandles {
    link: Id,
    start: Pos2,
    end: Pos2,
    bends: Vec<Pos2>,
    /// World point of each "add a bend" dot, between control points `index` and `index + 1`.
    add_bends: Vec<V2>,
}

fn line_handles(app: &FrankApp, rect: Rect) -> Option<LineHandles> {
    let link_id = app.sel.link?;
    let link = app.doc.links.iter().find(|link| link.id == link_id)?;
    let items_by_id = links::items_by_id(&app.doc);
    let path = links::path(&app.doc, link, &items_by_id, app.time)?;
    let (first, last) = (*path.first()?, *path.last()?);
    let cam = app.canvas.cam;
    let mut controls = vec![first];
    controls.extend(&link.waypoints);
    controls.push(last);
    Some(LineHandles {
        link: link_id,
        start: cam.to_screen(rect, first),
        end: cam.to_screen(rect, last),
        bends: link.waypoints.iter().map(|point| cam.to_screen(rect, *point)).collect(),
        add_bends: controls.windows(2).map(|pair| (pair[0] + pair[1]) * 0.5).collect(),
    })
}

fn line_grab(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Grab> {
    let handles = line_handles(app, rect)?;
    let link = handles.link;
    let is_near = |handle: Pos2| handle.distance(screen) <= GRAB_DISTANCE;
    if is_near(handles.end) {
        return Some(Grab::End { link, end: LinkEnd::End });
    }
    if is_near(handles.start) {
        return Some(Grab::End { link, end: LinkEnd::Start });
    }
    if let Some(index) = handles.bends.iter().position(|bend| is_near(*bend)) {
        return Some(Grab::Bend { link, index });
    }
    let cam = app.canvas.cam;
    let add = handles.add_bends.iter().position(|at| is_near(cam.to_screen(rect, *at)))?;
    Some(Grab::AddBend { link, index: add, at: handles.add_bends[add] })
}

/// The card whose side handles show for the pointer at `screen`: the card under it, else the topmost card whose
/// box, grown by the handles' reach, holds it. Drawings and hidden items have no side handles.
fn edge_item(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<(Id, Transform)> {
    let cam = app.canvas.cam;
    let world = cam.to_world(rect, screen);
    let can_connect = |item: &fc_core::Item| !item.is_hidden && !matches!(item.kind, ItemKind::Drawing(_));
    if let Some(id) = super::hit::hit_at(app, world)
        && let Some(item) = app.doc.item(id).filter(|item| can_connect(item))
    {
        return Some((id, app.doc.transform_at(item, app.time)));
    }
    // Just outside a card, where its side handles sit: only the items near the pointer, through the board index
    // (this runs on every hover frame), or every item when a command changed the board earlier this frame.
    let reach = (SIDE_HANDLE_OFFSET + GRAB_DISTANCE) / cam.zoom.max(1e-4);
    let near = |item: &fc_core::Item| {
        let transform = app.doc.transform_at(item, app.time);
        let local = transform.world_to_local(world);
        let half = transform.size * 0.5 + fc_core::v2(reach, reach) / transform.scale.max(1e-4);
        let is_inside = local.x.abs() <= half.x && local.y.abs() <= half.y;
        if is_inside { Some((item.id, transform)) } else { None }
    };
    if !super::hit::is_index_fresh(app) {
        return app.doc.items.iter().rev().filter(|item| can_connect(item)).find_map(near);
    }
    let area = super::index::expand(fc_core::Aabb { min: world, max: world }, reach);
    let candidates = app.canvas.view.index.items_in(area);
    let near_items = candidates.iter().rev().filter_map(|index| app.doc.items.get(*index));
    near_items.filter(|item| can_connect(item)).find_map(near)
}

/// Screen positions of a card's side handles. The single selected card shows no right handle: its connect
/// port sits there.
fn side_handles(app: &FrankApp, item: Id, transform: &Transform, rect: Rect) -> Vec<(Anchor, Pos2)> {
    let cam = app.canvas.cam;
    let is_single_selection = app.sel.single() == Some(item);
    SIDES
        .into_iter()
        .filter(|anchor| !(is_single_selection && *anchor == Anchor::Right))
        .filter_map(|anchor| {
            let middle = route::side_middle(transform, anchor)?;
            let outward = vec(middle - transform.pos).normalized();
            Some((anchor, cam.to_screen(rect, middle) + outward * SIDE_HANDLE_OFFSET))
        })
        .collect()
}

fn start(app: &mut FrankApp, grab: Grab, origin: Pos2) {
    let drag = match grab {
        Grab::Side { item, anchor } => ConnectorDrag::New { from: item, anchor, start_screen: origin },
        Grab::End { link, end } => ConnectorDrag::End { link, end },
        Grab::Bend { link, index } => ConnectorDrag::Bend { link, index },
        Grab::AddBend { link, index, at } => {
            let Some(mut waypoints) = waypoints(app, link) else { return };
            waypoints.insert(index.min(waypoints.len()), at);
            set_waypoints(app, link, waypoints);
            ConnectorDrag::Bend { link, index }
        }
    };
    app.canvas.connector.drag = Some(drag);
}

fn update(app: &mut FrankApp, world: V2) {
    let board = app.current;
    match app.canvas.connector.drag {
        Some(ConnectorDrag::End { link, end }) => {
            let to = Endpoint::Point { point: world };
            emit(app, Command::Link(LinkCommand::Reconnect(LinkReconnect { board, link, end, to })));
        }
        Some(ConnectorDrag::Bend { link, index }) => {
            let Some(mut waypoints) = waypoints(app, link) else { return };
            let Some(bend) = waypoints.get_mut(index) else { return };
            *bend = world;
            set_waypoints(app, link, waypoints);
        }
        Some(ConnectorDrag::New { .. }) | None => {}
    }
}

fn end(app: &mut FrankApp, world: V2, screen: Pos2, rect: Rect) {
    let Some(drag) = app.canvas.connector.drag.take() else { return };
    let board = app.current;
    match drag {
        ConnectorDrag::New { from, anchor, start_screen } => {
            if screen.distance(start_screen) < MIN_NEW_LINE {
                return;
            }
            let to = drop_end(app, world, rect, Some(from)).unwrap_or(Endpoint::Point { point: world });
            let line = command::LineCreate { board, from: Endpoint::Item { item: from, anchor }, to, label: None };
            if let Ok(outcome) = app.dispatch(Command::LineCreate(line))
                && let Some(&link) = outcome.links.first()
            {
                app.sel.clear();
                app.sel.link = Some(link);
            }
        }
        ConnectorDrag::End { link, end } => {
            let other = app.doc.links.iter().find(|found| found.id == link).map(|found| match end {
                LinkEnd::Start => found.to,
                LinkEnd::End => found.from,
            });
            let other_item = other.and_then(|endpoint| endpoint.item_id());
            if let Some(to) = drop_end(app, world, rect, other_item) {
                emit(app, Command::Link(LinkCommand::Reconnect(LinkReconnect { board, link, end, to })));
            }
        }
        ConnectorDrag::Bend { .. } => {}
    }
}

/// The card end a line dropped at `world` attaches to, unless the card is `except` (the line's other end):
/// a side when the pointer is near its middle, else `Auto`. `None` over empty space.
fn drop_end(app: &FrankApp, world: V2, rect: Rect, except: Option<Id>) -> Option<Endpoint> {
    let target = super::hit::hit_at(app, world).filter(|id| Some(*id) != except)?;
    let item = app.doc.item(target)?;
    if matches!(item.kind, ItemKind::Drawing(_)) {
        return None;
    }
    let transform = app.doc.transform_at(item, app.time);
    Some(Endpoint::Item { item: target, anchor: snapped_side(app, &transform, world, rect) })
}

/// The side whose middle is within snapping distance of `world` on screen, else `Auto`.
fn snapped_side(app: &FrankApp, transform: &Transform, world: V2, rect: Rect) -> Anchor {
    let cam = app.canvas.cam;
    let side = route::nearest_side(transform, world);
    let Some(middle) = route::side_middle(transform, side) else { return Anchor::Auto };
    let distance = cam.to_screen(rect, middle).distance(cam.to_screen(rect, world));
    if distance <= SIDE_SNAP_DISTANCE { side } else { Anchor::Auto }
}

fn waypoints(app: &FrankApp, link: Id) -> Option<Vec<V2>> {
    app.doc.links.iter().find(|found| found.id == link).map(|found| found.waypoints.clone())
}

fn set_waypoints(app: &mut FrankApp, link: Id, waypoints: Vec<V2>) {
    let style = command::LinkStyle { board: app.current, link, waypoints: Some(waypoints), ..Default::default() };
    emit(app, Command::LinkStyle(style));
}

fn remove_bend(app: &mut FrankApp, link: Id, index: usize) {
    let Some(mut waypoints) = waypoints(app, link) else { return };
    if index < waypoints.len() {
        waypoints.remove(index);
        set_waypoints(app, link, waypoints);
    }
}

/// Paints the side handles of the hovered card, the new line being dragged, and the selected line's handles.
pub fn paint(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    if app.tool != Tool::Select || app.canvas.editing.is_some() {
        return;
    }
    let hover = ui.input(|i| i.pointer.hover_pos());
    match (&app.canvas.connector.drag, hover) {
        (Some(ConnectorDrag::New { from, anchor, .. }), Some(hover)) => {
            paint_new_line(app, painter, rect, *from, *anchor, hover);
        }
        (None, Some(hover)) if matches!(app.canvas.drag, Drag::None) && rect.contains(hover) => {
            paint_side_handles(app, painter, rect, hover);
        }
        _ => {}
    }
    paint_line_handles(app, painter, rect);
}

fn paint_side_handles(app: &FrankApp, painter: &Painter, rect: Rect, hover: Pos2) {
    let Some((item, transform)) = edge_item(app, hover, rect) else { return };
    for (_, handle) in side_handles(app, item, &transform, rect) {
        let is_hovered = handle.distance(hover) <= GRAB_DISTANCE;
        let fill = if is_hovered { theme::accent() } else { knob_fill() };
        painter.circle(handle, HANDLE_RADIUS, fill, Stroke::new(1.5, theme::accent()));
    }
}

fn paint_new_line(app: &FrankApp, painter: &Painter, rect: Rect, from: Id, anchor: Anchor, hover: Pos2) {
    let cam = app.canvas.cam;
    let Some(item) = app.doc.item(from) else { return };
    let transform = app.doc.transform_at(item, app.time);
    let world = cam.to_world(rect, hover);
    let start = cam.to_screen(rect, route::anchor_point(&transform, anchor, world));
    let mut tip = hover;
    if let Some(Endpoint::Item { item: target, anchor: target_anchor }) = drop_end(app, world, rect, Some(from))
        && let Some(target_item) = app.doc.item(target)
    {
        let target_transform = app.doc.transform_at(target_item, app.time);
        let geo = super::paint::Geo::new(&cam, rect, &target_transform);
        let outline = egui::epaint::RectShape::stroke(
            geo.full(),
            4.0,
            Stroke::new(1.5, theme::accent()),
            StrokeKind::Outside,
        );
        painter.add(outline.with_angle(target_transform.rotation));
        let start_world = cam.to_world(rect, start);
        tip = cam.to_screen(rect, route::anchor_point(&target_transform, target_anchor, start_world));
    }
    let stroke = Stroke::new(1.5, theme::accent());
    painter.extend(Shape::dashed_line(&[start, tip], stroke, PREVIEW_DASH, PREVIEW_GAP));
    links::arrow_head(painter, tip, tip - start, links::ARROW_SIZE, theme::accent());
}

fn paint_line_handles(app: &FrankApp, painter: &Painter, rect: Rect) {
    let Some(handles) = line_handles(app, rect) else { return };
    let cam = app.canvas.cam;
    let outline = Stroke::new(1.5, theme::accent());
    for at in &handles.add_bends {
        painter.circle(cam.to_screen(rect, *at), ADD_BEND_RADIUS, knob_fill(), Stroke::new(1.0, theme::accent()));
    }
    for bend in &handles.bends {
        let square = Rect::from_center_size(*bend, Vec2::splat(BEND_HALF_SIDE * 2.0));
        painter.rect(square, 1.0, knob_fill(), outline, StrokeKind::Middle);
    }
    for end in [handles.start, handles.end] {
        painter.circle(end, HANDLE_RADIUS, knob_fill(), outline);
    }
}
