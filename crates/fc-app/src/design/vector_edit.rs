//! Vector edit mode (Design, C5): double-click a pen path in a design space (or press Enter on it, or "Edit points"
//! in the properties panel) to edit its points. The floating bar over the path (`vector_bar.rs`) picks the tool:
//!
//! - **Move** (V): drag a point to move it, drag a handle to bend its curve (the other side mirrors), Alt+drag a
//!   point to pull a curve out of a corner, click a segment to add a point there, double-click a point to switch it
//!   between corner and smooth, Delete removes the selected points, Shift+click adds a point to the selection.
//! - **Pen** (P): click empty space to add a point at the end of the path, click the other end's point to close it.
//! - **Bend**: click a point to switch it between corner and smooth, drag from it to pull its handles out.
//! - **Cut** (X): click a point (or a segment) to cut the path there: a closed path opens, an open one splits in two.
//! - **Lasso** (Q): drag around points to select them, then move, nudge or delete them together.
//!
//! Esc, Enter, the bar's Done or a click on empty space with Move ends the mode.
//!
//! The points are edited in a working copy, in world units, and every finished gesture stores them with one
//! `vector_edit` command (one undo step; a cut is one `vector_cut`). While in the mode the path is drawn by the
//! overlay over its old self, and the selection is empty, so Delete and the arrows act on points, not on the path.

use super::vector_bar::VectorTool;
use crate::app::FrankApp;
use crate::canvas;
use crate::theme;
use eframe::egui::{self, Color32, Key, Painter, PointerButton, Pos2, Rect, Shape, Stroke, StrokeKind};
use fc_core::vector::{MAX_POINTS, VectorCommand, VectorCut, VectorEdit};
use fc_core::{Command, Id, Item, ItemKind, PathPoint, V2};

/// A point or handle this close to the pointer is grabbed (screen points).
const GRAB_RADIUS: f32 = 8.0;
/// A click this close to a segment adds a point there (screen points).
const SEGMENT_RADIUS: f32 = 6.0;
/// Diameter of a point's round dot and side of a handle's square (kit `Canvas/VectorPoints`: 8 and 6).
const POINT_DIAMETER: f32 = 8.0;
const HANDLE_SIDE: f32 = 6.0;
/// The path's line and a handle's line (kit: 1.5 and 1).
const PATH_WIDTH: f32 = 1.5;
const HANDLE_LINE_WIDTH: f32 = 1.0;
/// The fill of an unselected point and of a handle: white in both themes, like the canvas selection's corner
/// squares (kit `Canvas/VectorPoints`).
const POINT_FILL: Color32 = Color32::WHITE;
/// Steps a segment is cut into to find the click on it.
const SEGMENT_STEPS: usize = 24;
/// The handle a smooth point gets, as a share of the distance between its neighbours.
const SMOOTH_HANDLE: f32 = 0.25;
/// Points a lasso keeps while it is drawn; at 1.5 points apart that is far more than a hand draws around a path.
const MAX_LASSO_POINTS: usize = 2_000;
/// The lasso's fill: the selection blue at this alpha (0..=255).
const LASSO_FILL_ALPHA: u8 = 24;

/// The path being edited and the gesture in progress.
pub struct VectorEditState {
    item: Id,
    /// The path's points in world units: `p` the anchor, `handle` its outgoing handle.
    points: Vec<PathPoint>,
    closed: bool,
    /// The selected points, the one picked last at the end (its handles show).
    selected: Vec<usize>,
    grab: Option<Grab>,
    tool: VectorTool,
    /// The lasso being drawn, in world units.
    lasso: Vec<V2>,
}

/// What a drag holds.
#[derive(Clone, Copy, PartialEq)]
enum Grab {
    Point(usize),
    /// Every selected point, moved by the pointer's change since `last` (world units).
    Selection {
        last: V2,
    },
    /// The outgoing handle of a point; `is_incoming` grabs the mirrored one.
    Handle {
        index: usize,
        is_incoming: bool,
    },
    Lasso,
}

impl VectorEditState {
    /// The point whose handles show: the last one picked.
    fn primary(&self) -> Option<usize> {
        self.selected.last().copied()
    }
}

/// Starts editing `item`'s points when it is a path in a design space. Returns whether it did.
pub fn enter(app: &mut FrankApp, item: Id) -> bool {
    if !super::is_design_board(app) {
        return false;
    }
    let Some(found) = app.doc.item(item) else { return false };
    let Some((points, closed)) = world_points(found) else { return false };
    let state = VectorEditState {
        item,
        points,
        closed,
        selected: Vec::new(),
        grab: None,
        tool: VectorTool::Move,
        lasso: Vec::new(),
    };
    app.design_ui.vector_edit = Some(state);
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

/// The tool of the bar while the mode is on.
pub fn tool(app: &FrankApp) -> Option<VectorTool> {
    app.design_ui.vector_edit.as_ref().map(|state| state.tool)
}

/// The selected points, by index in the path's own order.
#[cfg(test)]
pub fn selected_points(app: &FrankApp) -> Vec<usize> {
    app.design_ui.vector_edit.as_ref().map(|state| state.selected.clone()).unwrap_or_default()
}

/// Picks the bar's tool; a gesture or a lasso in progress is dropped.
pub fn set_tool(app: &mut FrankApp, tool: VectorTool) {
    if let Some(state) = app.design_ui.vector_edit.as_mut() {
        state.tool = tool;
        state.grab = None;
        state.lasso.clear();
    }
}

/// A tool key (V, P) pressed while the mode is on picks the bar's tool instead of the canvas tool. Returns whether
/// it took the key.
pub fn pick_tool_with_key(app: &mut FrankApp, tool: crate::tool::Tool) -> bool {
    let picked = match tool {
        crate::tool::Tool::Select => VectorTool::Move,
        crate::tool::Tool::Pen => VectorTool::Pen,
        _ => return false,
    };
    if app.design_ui.vector_edit.is_none() {
        return false;
    }
    set_tool(app, picked);
    true
}

/// The box of the points on screen, for the bar to sit over.
pub fn screen_bounds(app: &FrankApp, canvas: Rect) -> Option<Rect> {
    let state = app.design_ui.vector_edit.as_ref()?;
    let mut screen = state.points.iter().map(|point| screen_of(app, canvas, point.p));
    let first = screen.next()?;
    Some(screen.fold(Rect::from_min_max(first, first), |bounds, point| bounds.union(Rect::from_min_max(point, point))))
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
    pick_tool_from_keys(app, ui);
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
        end_drag(app);
        return true;
    }
    if response.double_clicked() {
        if let Some(index) = point_at(app, screen, rect)
            && tool(app) != Some(VectorTool::Cut)
        {
            toggle_smooth(app, index);
        }
        return true;
    }
    if response.clicked() {
        let is_shift = ui.input(|input| input.modifiers.shift);
        return click(app, screen, rect, is_shift);
    }
    false
}

/// X (Cut) and Q (Lasso), which no canvas tool uses; V and P come through `pick_tool_with_key`.
fn pick_tool_from_keys(app: &mut FrankApp, ui: &egui::Ui) {
    if ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    let pressed = |key: Key| ui.input(|input| input.key_pressed(key) && input.modifiers.is_none());
    if pressed(Key::X) {
        set_tool(app, VectorTool::Cut);
    } else if pressed(Key::Q) {
        set_tool(app, VectorTool::Lasso);
    }
}

/// A click: what it does depends on the tool. Returns false when the click ended the mode, so the canvas can
/// treat it as its own.
fn click(app: &mut FrankApp, screen: Pos2, rect: Rect, is_shift: bool) -> bool {
    let Some(tool) = tool(app) else { return false };
    let point = point_at(app, screen, rect);
    match (tool, point) {
        (VectorTool::Move, Some(index)) => select(app, index, is_shift),
        (VectorTool::Move, None) => {
            if let Some((segment, at)) = segment_at(app, screen, rect) {
                insert_point(app, segment, at);
            } else {
                exit(app);
                return false;
            }
        }
        (VectorTool::Pen, Some(index)) => {
            if is_closing_click(app, index) {
                close_path(app);
            } else {
                select(app, index, is_shift);
            }
        }
        (VectorTool::Pen, None) => {
            if let Some((segment, at)) = segment_at(app, screen, rect) {
                insert_point(app, segment, at);
            } else {
                let world = app.canvas.cam.to_world(rect, screen);
                append_point(app, world);
                store(app);
            }
        }
        (VectorTool::Bend, Some(index)) => toggle_smooth(app, index),
        (VectorTool::Bend, None) => {}
        (VectorTool::Cut, Some(index)) => cut_at(app, index),
        (VectorTool::Cut, None) => {
            if let Some((segment, at)) = segment_at(app, screen, rect) {
                let index = insert_point_in_copy(app, segment, at);
                store(app);
                cut_at(app, index);
            }
        }
        (VectorTool::Lasso, _) => {
            if let Some(state) = app.design_ui.vector_edit.as_mut() {
                state.selected.clear();
            }
        }
    }
    true
}

/// Picks `index`; with Shift it joins the selection (or leaves it when it is in).
fn select(app: &mut FrankApp, index: usize, is_shift: bool) {
    let Some(state) = app.design_ui.vector_edit.as_mut() else { return };
    if !is_shift {
        state.selected = vec![index];
    } else if let Some(position) = state.selected.iter().position(|picked| *picked == index) {
        state.selected.remove(position);
    } else {
        state.selected.push(index);
    }
}

/// Moves the selected anchors through the same command as a handle drag.
pub(crate) fn nudge_point(app: &mut FrankApp, delta: V2) -> bool {
    let Some(state) = app.design_ui.vector_edit.as_ref() else { return false };
    let selected: Vec<usize> = state.selected.iter().copied().filter(|index| *index < state.points.len()).collect();
    if selected.is_empty() || state.grab.is_some() {
        return true;
    }
    let mut points = state.points.clone();
    for index in &selected {
        points[*index].p = points[*index].p + delta;
    }
    let edit = VectorEdit { board: app.current, item: state.item, points, closed: Some(state.closed) };
    let command = Command::Vector(VectorCommand::Edit(edit));
    if app.dispatch(command).is_ok()
        && let Some(state) = app.design_ui.vector_edit.as_mut()
    {
        for index in &selected {
            state.points[*index].p = state.points[*index].p + delta;
        }
    }
    true
}

/// Starts the gesture the tool makes of a drag from `origin`. A press on empty space with Move ends the mode and
/// leaves the drag to the canvas.
fn begin_drag(app: &mut FrankApp, origin: Pos2, rect: Rect, is_alt: bool) -> bool {
    let Some(tool) = tool(app) else { return false };
    match tool {
        VectorTool::Move => begin_move_drag(app, origin, rect, is_alt),
        VectorTool::Pen => begin_pen_drag(app, origin, rect),
        VectorTool::Bend => {
            if let Some(index) = point_at(app, origin, rect) {
                select(app, index, false);
                set_grab(app, Grab::Handle { index, is_incoming: false });
            }
            true
        }
        VectorTool::Cut => true,
        VectorTool::Lasso => {
            let world = app.canvas.cam.to_world(rect, origin);
            if let Some(state) = app.design_ui.vector_edit.as_mut() {
                state.lasso = vec![world];
            }
            set_grab(app, Grab::Lasso);
            true
        }
    }
}

fn set_grab(app: &mut FrankApp, grab: Grab) {
    if let Some(state) = app.design_ui.vector_edit.as_mut() {
        state.grab = Some(grab);
    }
}

/// Grabs the handle or point under `origin`, or adds a point on the segment there and grabs it.
fn begin_move_drag(app: &mut FrankApp, origin: Pos2, rect: Rect, is_alt: bool) -> bool {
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
    let world = app.canvas.cam.to_world(rect, origin);
    let Some(state) = app.design_ui.vector_edit.as_mut() else { return true };
    let grab = match grab {
        Grab::Point(index) if state.selected.len() > 1 && state.selected.contains(&index) => {
            Grab::Selection { last: world }
        }
        other => other,
    };
    if let Grab::Point(index) | Grab::Handle { index, .. } = grab
        && !state.selected.contains(&index)
    {
        state.selected = vec![index];
    }
    state.grab = Some(grab);
    true
}

/// A drag with the Pen on a point or a segment moves it, as Move does; on empty space it adds a point at the end of
/// the path and drags that one into place.
fn begin_pen_drag(app: &mut FrankApp, origin: Pos2, rect: Rect) -> bool {
    if point_at(app, origin, rect).is_some() || segment_at(app, origin, rect).is_some() {
        return begin_move_drag(app, origin, rect, false);
    }
    let world = app.canvas.cam.to_world(rect, origin);
    if let Some(index) = append_point(app, world) {
        set_grab(app, Grab::Point(index));
    }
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
        Some(Grab::Selection { last }) => {
            let delta = world - last;
            for index in state.selected.clone() {
                if let Some(point) = state.points.get_mut(index) {
                    point.p = point.p + delta;
                }
            }
            state.grab = Some(Grab::Selection { last: world });
        }
        Some(Grab::Handle { index, is_incoming }) => {
            if let Some(point) = state.points.get_mut(index) {
                let pulled = world - point.p;
                point.handle = if is_incoming { -pulled } else { pulled };
            }
        }
        Some(Grab::Lasso) if state.lasso.len() < MAX_LASSO_POINTS => state.lasso.push(world),
        Some(Grab::Lasso) | None => {}
    }
}

/// A drag ends: a lasso selects what it holds, any other gesture stores the working copy.
fn end_drag(app: &mut FrankApp) {
    let Some(state) = app.design_ui.vector_edit.as_mut() else { return };
    let Some(grab) = state.grab.take() else { return };
    if grab == Grab::Lasso {
        let lasso = std::mem::take(&mut state.lasso);
        state.selected = points_inside(&state.points, &lasso);
        return;
    }
    store(app);
}

/// Indices of the anchors inside the `lasso` polygon (world units). A lasso of fewer than 3 points holds none.
fn points_inside(points: &[PathPoint], lasso: &[V2]) -> Vec<usize> {
    if lasso.len() < 3 {
        return Vec::new();
    }
    (0..points.len()).filter(|index| is_inside(lasso, points[*index].p)).collect()
}

/// Whether `point` is inside the polygon (even-odd rule: a ray to the right crosses an odd number of edges).
fn is_inside(polygon: &[V2], point: V2) -> bool {
    let mut is_in = false;
    let mut previous = polygon[polygon.len() - 1];
    for current in polygon {
        let crosses_height = (current.y > point.y) != (previous.y > point.y);
        if crosses_height {
            let crossing_x = (previous.x - current.x) * (point.y - current.y) / (previous.y - current.y) + current.x;
            if point.x < crossing_x {
                is_in = !is_in;
            }
        }
        previous = *current;
    }
    is_in
}

/// Stores the working copy with one `vector_edit`.
fn store(app: &mut FrankApp) {
    let Some(state) = app.design_ui.vector_edit.as_ref() else { return };
    let edit =
        VectorEdit { board: app.current, item: state.item, points: state.points.clone(), closed: Some(state.closed) };
    canvas::emit(app, Command::Vector(VectorCommand::Edit(edit)));
}

/// Removes the selected points; a path keeps at least two.
fn delete_selected(app: &mut FrankApp) -> bool {
    let Some(state) = app.design_ui.vector_edit.as_mut() else { return false };
    if state.selected.is_empty() {
        return false;
    }
    let mut doomed = std::mem::take(&mut state.selected);
    doomed.retain(|index| *index < state.points.len());
    doomed.sort_unstable();
    doomed.dedup();
    if state.points.len().saturating_sub(doomed.len()) < 2 {
        app.status = "A path keeps at least two points".to_owned();
        return true;
    }
    for index in doomed.into_iter().rev() {
        state.points.remove(index);
    }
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
    state.selected = vec![index];
    store(app);
}

fn insert_point(app: &mut FrankApp, segment: usize, at: V2) {
    let index = insert_point_in_copy(app, segment, at);
    select(app, index, false);
    store(app);
}

/// Adds a corner point at `at` after point `segment`; returns its index.
fn insert_point_in_copy(app: &mut FrankApp, segment: usize, at: V2) -> usize {
    let Some(state) = app.design_ui.vector_edit.as_mut() else { return 0 };
    let index = segment + 1;
    state.points.insert(index, PathPoint { p: at, handle: V2::ZERO });
    state.selected = vec![index];
    index
}

/// Adds a corner point at `world` past the end of an open path: after the last point, or before the first when that
/// one is the selected point. Returns its index; `None` for a closed path or a path at its point limit.
fn append_point(app: &mut FrankApp, world: V2) -> Option<usize> {
    let state = app.design_ui.vector_edit.as_mut()?;
    if state.closed {
        return None;
    }
    if state.points.len() >= MAX_POINTS {
        app.status = format!("A path has at most {MAX_POINTS} points");
        return None;
    }
    let point = PathPoint { p: world, handle: V2::ZERO };
    let is_extending_the_start = state.primary() == Some(0) && state.points.len() > 1;
    let index = if is_extending_the_start {
        state.points.insert(0, point);
        0
    } else {
        state.points.push(point);
        state.points.len() - 1
    };
    state.selected = vec![index];
    Some(index)
}

/// Whether a Pen click on point `index` joins the two ends of an open path: the path has a body, and the click is on
/// one end while the other end is the selected point.
fn is_closing_click(app: &FrankApp, index: usize) -> bool {
    let Some(state) = app.design_ui.vector_edit.as_ref() else { return false };
    let last = state.points.len().saturating_sub(1);
    let other_end = match index {
        0 => last,
        _ if index == last => 0,
        _ => return false,
    };
    !state.closed && state.points.len() >= 3 && state.primary() == Some(other_end)
}

fn close_path(app: &mut FrankApp) {
    if let Some(state) = app.design_ui.vector_edit.as_mut() {
        state.closed = true;
        state.selected.clear();
    }
    store(app);
}

/// Cuts the path at point `index` with `vector_cut`, then reads the first piece (or the opened path) back.
fn cut_at(app: &mut FrankApp, index: usize) {
    let Some(state) = app.design_ui.vector_edit.as_ref() else { return };
    let item = state.item;
    let cut = VectorCut { board: app.current, item, index };
    canvas::emit(app, Command::Vector(VectorCommand::Cut(cut)));
    reload(app);
}

/// Takes the working copy from the board again, with nothing selected.
fn reload(app: &mut FrankApp) {
    let Some(item) = app.design_ui.vector_edit.as_ref().map(|state| state.item) else { return };
    let Some((points, closed)) = app.doc.item(item).and_then(world_points) else { return };
    if let Some(state) = app.design_ui.vector_edit.as_mut() {
        state.points = points;
        state.closed = closed;
        state.selected.clear();
    }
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
    let index = state.primary()?;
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

/// Draws the working copy as the kit's `Canvas/VectorPoints`: the outline in the selection blue, round points
/// (white, the selected ones filled), the primary point's handles as white squares on a thin line, and the lasso.
pub fn paint(app: &FrankApp, painter: &Painter, rect: Rect) {
    let Some(state) = app.design_ui.vector_edit.as_ref() else { return };
    let blue = theme::selection_box();
    let line = Stroke::new(PATH_WIDTH, blue);
    let outline: Vec<Pos2> =
        Item::path_outline(&state.points, state.closed).into_iter().map(|world| screen_of(app, rect, world)).collect();
    if state.closed {
        painter.add(Shape::closed_line(outline, line));
    } else {
        painter.add(Shape::line(outline, line));
    }
    if let Some(point) = state.primary().and_then(|index| state.points.get(index))
        && point.handle != V2::ZERO
    {
        let anchor = screen_of(app, rect, point.p);
        for end in [point.p + point.handle, point.p - point.handle] {
            let end = screen_of(app, rect, end);
            painter.line_segment([anchor, end], Stroke::new(HANDLE_LINE_WIDTH, blue));
            let square = Rect::from_center_size(end, egui::vec2(HANDLE_SIDE, HANDLE_SIDE));
            painter.rect(square, 0.0, POINT_FILL, Stroke::new(1.0, blue), StrokeKind::Inside);
        }
    }
    for (index, point) in state.points.iter().enumerate() {
        let fill = if state.selected.contains(&index) { blue } else { POINT_FILL };
        let center = screen_of(app, rect, point.p);
        painter.circle(center, POINT_DIAMETER * 0.5, fill, Stroke::new(1.0, blue));
    }
    paint_lasso(app, painter, rect, state);
}

fn paint_lasso(app: &FrankApp, painter: &Painter, rect: Rect, state: &VectorEditState) {
    if state.lasso.len() < 2 {
        return;
    }
    let blue = theme::selection_box();
    let screen: Vec<Pos2> = state.lasso.iter().map(|world| screen_of(app, rect, *world)).collect();
    let fill = Color32::from_rgba_unmultiplied(blue.r(), blue.g(), blue.b(), LASSO_FILL_ALPHA);
    painter.add(Shape::convex_polygon(screen.clone(), fill, Stroke::NONE));
    painter.add(Shape::closed_line(screen, Stroke::new(HANDLE_LINE_WIDTH, blue)));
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

    #[test]
    fn a_lasso_holds_the_points_inside_its_outline_and_a_stray_click_holds_none() {
        let corner = |x: f32, y: f32| PathPoint { p: v2(x, y), handle: V2::ZERO };
        let points = [corner(0.0, 0.0), corner(50.0, 50.0), corner(200.0, 200.0)];
        let lasso = [v2(-10.0, -10.0), v2(80.0, -10.0), v2(80.0, 80.0), v2(-10.0, 80.0)];
        assert_eq!(points_inside(&points, &lasso), vec![0, 1]);
        assert!(points_inside(&points, &lasso[..2]).is_empty(), "a line is not an area");
        assert!(points_inside(&points, &[]).is_empty());
    }

    #[test]
    fn the_inside_test_follows_a_concave_outline() {
        // An L shape: the notch at the top right is outside.
        let polygon = [v2(0.0, 0.0), v2(40.0, 0.0), v2(40.0, 40.0), v2(100.0, 40.0), v2(100.0, 100.0), v2(0.0, 100.0)];
        assert!(is_inside(&polygon, v2(20.0, 20.0)));
        assert!(is_inside(&polygon, v2(80.0, 80.0)));
        assert!(!is_inside(&polygon, v2(80.0, 20.0)), "the notch");
        assert!(!is_inside(&polygon, v2(-5.0, 50.0)));
    }
}
