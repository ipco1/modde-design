//! Vector edit mode (Design, C5): double-click a pen path in a design space (or press Enter on it, or "Edit points"
//! in the properties panel) to edit its points. Drag a point to move it, drag a handle to bend its curve (the other
//! side mirrors), Alt+drag a point to pull a curve out of a corner, click a segment to add a point there,
//! double-click a point to switch it between corner and smooth, Delete removes the selected point. Esc, Enter or a
//! click away ends the mode.
//!
//! The points are edited in a working copy, in world units, and every finished gesture stores them with one
//! `vector_edit` command (one undo step). While in the mode the path is drawn by the overlay over its old self, and
//! the selection is empty, so Delete and the arrows act on points, not on the path.

use crate::app::FrankApp;
use crate::canvas;
use crate::theme;
use eframe::egui::{self, Key, Painter, PointerButton, Pos2, Rect, Shape, Stroke};
use fc_core::vector::{VectorCommand, VectorEdit};
use fc_core::{Command, Id, Item, ItemKind, PathPoint, V2};

/// A point or handle this close to the pointer is grabbed (screen points).
const GRAB_RADIUS: f32 = 8.0;
/// A click this close to a segment adds a point there (screen points).
const SEGMENT_RADIUS: f32 = 6.0;
/// Size of a point's square and a handle's dot (screen points).
const POINT_SIDE: f32 = 8.0;
const HANDLE_RADIUS: f32 = 3.5;
/// Steps a segment is cut into to find the click on it.
const SEGMENT_STEPS: usize = 24;
/// The handle a smooth point gets, as a share of the distance between its neighbours.
const SMOOTH_HANDLE: f32 = 0.25;

/// The path being edited and the gesture in progress.
pub struct VectorEditState {
    item: Id,
    /// The path's points in world units: `p` the anchor, `handle` its outgoing handle.
    points: Vec<PathPoint>,
    closed: bool,
    selected: Option<usize>,
    grab: Option<Grab>,
}

/// What a drag holds.
#[derive(Clone, Copy, PartialEq)]
enum Grab {
    Point(usize),
    /// The outgoing handle of a point; `is_incoming` grabs the mirrored one.
    Handle {
        index: usize,
        is_incoming: bool,
    },
}

/// Starts editing `item`'s points when it is a path in a design space. Returns whether it did.
pub fn enter(app: &mut FrankApp, item: Id) -> bool {
    if !super::is_design_board(app) {
        return false;
    }
    let Some(found) = app.doc.item(item) else { return false };
    let Some((points, closed)) = world_points(found) else { return false };
    app.design_ui.vector_edit = Some(VectorEditState { item, points, closed, selected: None, grab: None });
    app.sel.clear();
    true
}

/// Ends the mode and selects the path again.
pub fn exit(app: &mut FrankApp) {
    if let Some(state) = app.design_ui.vector_edit.take()
        && app.doc.item(state.item).is_some()
    {
        app.sel.set(state.item);
    }
}

fn world_points(item: &Item) -> Option<(Vec<PathPoint>, bool)> {
    let ItemKind::Path { points, closed } = &item.kind else { return None };
    let transform = item.transform;
    let world = points
        .iter()
        .map(|point| PathPoint {
            p: transform.local_to_world(point.p),
            handle: point.handle.rotate(transform.rotation) * transform.scale,
        })
        .collect();
    Some((world, *closed))
}

/// Pointer and keys while the mode is on. Returns whether it took them (the canvas then does nothing else).
pub fn handle(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) -> bool {
    let Some(state) = app.design_ui.vector_edit.as_ref() else { return false };
    if app.doc.item(state.item).is_none_or(|item| !matches!(item.kind, ItemKind::Path { .. })) {
        app.design_ui.vector_edit = None;
        return false;
    }
    if ui.input(|input| input.key_pressed(Key::Escape) || input.key_pressed(Key::Enter)) {
        exit(app);
        return true;
    }
    let wants_delete = ui.input(|input| input.key_pressed(Key::Delete) || input.key_pressed(Key::Backspace));
    if wants_delete && delete_selected(app) {
        return true;
    }
    let cam = app.canvas.cam;
    let Some(screen) = response.interact_pointer_pos().or(response.hover_pos()) else { return true };
    let is_alt = ui.input(|input| input.modifiers.alt);
    if response.drag_started_by(PointerButton::Primary) {
        let origin = ui.input(|input| input.pointer.press_origin()).unwrap_or(screen);
        return begin_drag(app, origin, rect, is_alt);
    }
    if response.dragged_by(PointerButton::Primary) {
        let world = cam.to_world(rect, screen);
        drag_to(app, world);
        return true;
    }
    if response.drag_stopped() {
        if app.design_ui.vector_edit.as_ref().is_some_and(|state| state.grab.is_some()) {
            if let Some(state) = app.design_ui.vector_edit.as_mut() {
                state.grab = None;
            }
            store(app);
        }
        return true;
    }
    if response.double_clicked() {
        if let Some(index) = point_at(app, screen, rect) {
            toggle_smooth(app, index);
        }
        return true;
    }
    if response.clicked() {
        if let Some(index) = point_at(app, screen, rect) {
            select(app, index);
        } else if let Some((segment, at)) = segment_at(app, screen, rect) {
            insert_point(app, segment, at);
        } else {
            exit(app);
            return false;
        }
        return true;
    }
    false
}

fn select(app: &mut FrankApp, index: usize) {
    if let Some(state) = app.design_ui.vector_edit.as_mut() {
        state.selected = Some(index);
    }
}

/// Move the selected anchor through the same command as a handle drag.
pub(crate) fn nudge_point(app: &mut FrankApp, delta: V2) -> bool {
    let Some(state) = app.design_ui.vector_edit.as_ref() else { return false };
    let Some(index) = state.selected.filter(|index| *index < state.points.len()) else { return true };
    if state.grab.is_some() {
        return true;
    }
    let mut points = state.points.clone();
    points[index].p = points[index].p + delta;
    let edit = VectorEdit { board: app.current, item: state.item, points, closed: Some(state.closed) };
    let command = Command::Vector(VectorCommand::Edit(edit));
    if app.dispatch(command).is_ok()
        && let Some(state) = app.design_ui.vector_edit.as_mut()
    {
        state.points[index].p = state.points[index].p + delta;
    }
    true
}

/// Grabs the handle or point under `origin`, or adds a point on the segment there and grabs it. A press on empty
/// space ends the mode and leaves the drag to the canvas.
fn begin_drag(app: &mut FrankApp, origin: Pos2, rect: Rect, is_alt: bool) -> bool {
    let grab = handle_at(app, origin, rect).or_else(|| {
        point_at(app, origin, rect)
            .map(|index| if is_alt { Grab::Handle { index, is_incoming: false } } else { Grab::Point(index) })
    });
    let grab = grab.or_else(|| {
        let (segment, at) = segment_at(app, origin, rect)?;
        Some(Grab::Point(insert_point_in_copy(app, segment, at)))
    });
    let Some(grab) = grab else {
        exit(app);
        return false;
    };
    let Some(state) = app.design_ui.vector_edit.as_mut() else { return true };
    state.grab = Some(grab);
    state.selected = Some(match grab {
        Grab::Point(index) | Grab::Handle { index, .. } => index,
    });
    true
}

fn drag_to(app: &mut FrankApp, world: V2) {
    let Some(state) = app.design_ui.vector_edit.as_mut() else { return };
    match state.grab {
        Some(Grab::Point(index)) => {
            if let Some(point) = state.points.get_mut(index) {
                point.p = world;
            }
        }
        Some(Grab::Handle { index, is_incoming }) => {
            if let Some(point) = state.points.get_mut(index) {
                let pulled = world - point.p;
                point.handle = if is_incoming { -pulled } else { pulled };
            }
        }
        None => {}
    }
}

/// Stores the working copy with one `vector_edit`.
fn store(app: &mut FrankApp) {
    let Some(state) = app.design_ui.vector_edit.as_ref() else { return };
    let edit =
        VectorEdit { board: app.current, item: state.item, points: state.points.clone(), closed: Some(state.closed) };
    canvas::emit(app, Command::Vector(VectorCommand::Edit(edit)));
}

fn delete_selected(app: &mut FrankApp) -> bool {
    let Some(state) = app.design_ui.vector_edit.as_mut() else { return false };
    let Some(index) = state.selected.take() else { return false };
    if state.points.len() <= 2 || index >= state.points.len() {
        app.status = "A path keeps at least two points".to_owned();
        return true;
    }
    state.points.remove(index);
    store(app);
    true
}

fn toggle_smooth(app: &mut FrankApp, index: usize) {
    let Some(state) = app.design_ui.vector_edit.as_mut() else { return };
    let count = state.points.len();
    if index >= count {
        return;
    }
    let point = state.points[index];
    state.points[index].handle = if point.handle != V2::ZERO {
        V2::ZERO
    } else {
        let previous = state.points[(index + count - 1) % count].p;
        let next = state.points[(index + 1) % count].p;
        (next - previous) * SMOOTH_HANDLE
    };
    state.selected = Some(index);
    store(app);
}

fn insert_point(app: &mut FrankApp, segment: usize, at: V2) {
    let index = insert_point_in_copy(app, segment, at);
    select(app, index);
    store(app);
}

/// Adds a corner point at `at` after point `segment`; returns its index.
fn insert_point_in_copy(app: &mut FrankApp, segment: usize, at: V2) -> usize {
    let Some(state) = app.design_ui.vector_edit.as_mut() else { return 0 };
    let index = segment + 1;
    state.points.insert(index, PathPoint { p: at, handle: V2::ZERO });
    index
}

fn screen_of(app: &FrankApp, rect: Rect, world: V2) -> Pos2 {
    app.canvas.cam.to_screen(rect, world)
}

fn point_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<usize> {
    let state = app.design_ui.vector_edit.as_ref()?;
    state.points.iter().position(|point| screen_of(app, rect, point.p).distance(screen) <= GRAB_RADIUS)
}

/// A handle of the selected point under the pointer.
fn handle_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Grab> {
    let state = app.design_ui.vector_edit.as_ref()?;
    let index = state.selected?;
    let point = state.points.get(index)?;
    if point.handle == V2::ZERO {
        return None;
    }
    for is_incoming in [false, true] {
        let end = if is_incoming { point.p - point.handle } else { point.p + point.handle };
        if screen_of(app, rect, end).distance(screen) <= GRAB_RADIUS {
            return Some(Grab::Handle { index, is_incoming });
        }
    }
    None
}

/// The segment under the pointer: the index of its first point and the world point on it.
fn segment_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<(usize, V2)> {
    let state = app.design_ui.vector_edit.as_ref()?;
    let count = state.points.len();
    let segments = if state.closed { count } else { count.saturating_sub(1) };
    let mut best: Option<(f32, usize, V2)> = None;
    for segment in 0..segments {
        let from = state.points[segment];
        let to = state.points[(segment + 1) % count];
        for step in 0..=SEGMENT_STEPS {
            let t = step as f32 / SEGMENT_STEPS as f32;
            let world = fc_core::math::cubic_bezier(from.p, from.p + from.handle, to.p - to.handle, to.p, t);
            let distance = screen_of(app, rect, world).distance(screen);
            if distance <= SEGMENT_RADIUS && best.is_none_or(|(nearest, _, _)| distance < nearest) {
                best = Some((distance, segment, world));
            }
        }
    }
    best.map(|(_, segment, world)| (segment, world))
}

/// Draws the working copy: its outline, its points (the selected one filled) and the selected point's handles.
pub fn paint(app: &FrankApp, painter: &Painter, rect: Rect) {
    let Some(state) = app.design_ui.vector_edit.as_ref() else { return };
    let accent = theme::accent();
    let line = Stroke::new(1.5, accent);
    let outline: Vec<Pos2> =
        Item::path_outline(&state.points, state.closed).into_iter().map(|world| screen_of(app, rect, world)).collect();
    if state.closed {
        painter.add(Shape::closed_line(outline, line));
    } else {
        painter.add(Shape::line(outline, line));
    }
    if let Some(point) = state.selected.and_then(|index| state.points.get(index))
        && point.handle != V2::ZERO
    {
        let anchor = screen_of(app, rect, point.p);
        for end in [point.p + point.handle, point.p - point.handle] {
            let end = screen_of(app, rect, end);
            painter.line_segment([anchor, end], Stroke::new(1.0, accent));
            painter.circle(end, HANDLE_RADIUS, theme::bg_panel(), Stroke::new(1.0, accent));
        }
    }
    for (index, point) in state.points.iter().enumerate() {
        let square = Rect::from_center_size(screen_of(app, rect, point.p), egui::vec2(POINT_SIDE, POINT_SIDE));
        let fill = if state.selected == Some(index) { accent } else { theme::bg_panel() };
        painter.rect(square, 1.0, fill, Stroke::new(1.0, accent), egui::StrokeKind::Inside);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::v2;

    #[test]
    fn world_points_turn_a_rotated_paths_local_points_into_world_units() {
        let mut doc = fc_core::Document::default();
        let corner = |x: f32| PathPoint { p: v2(x, 0.0), handle: V2::ZERO };
        let id = doc.add_path(vec![corner(0.0), corner(100.0)], false).unwrap();
        let item = doc.item_mut(id).unwrap();
        item.transform.rotation = std::f32::consts::FRAC_PI_2;
        if let ItemKind::Path { points, .. } = &mut item.kind {
            points[0].handle = v2(0.0, 10.0);
        }
        let (points, closed) = world_points(item).unwrap();
        assert!(!closed);
        assert!((points[0].p - v2(50.0, -50.0)).length() < 1e-3, "{:?}", points[0].p);
        assert!((points[0].handle - v2(-10.0, 0.0)).length() < 1e-3, "{:?}", points[0].handle);
    }
}
