//! Creating items from the canvas tools and menus. Every function ends in a command (`ItemCreate`,
//! `BoardCreate`, `PathCreate`), so an agent can do the same over MCP.

use super::Field;
use super::hit::wall_slot_at;
use super::overlays::PEN_CLOSE_DISTANCE;
use crate::app::FrankApp;
use crate::tool::Tool;
use eframe::egui::{Pos2, Rect};
use fc_core::{BoardKind, Command, Id, ItemKind, PathPoint, V2, command, v2, wall};

/// Sizes of new text items (world units).
const NOTE_SIZE: V2 = V2 { x: 220.0, y: 120.0 };
const SCENE_SIZE: V2 = V2 { x: 240.0, y: 140.0 };
const LABEL_SIZE: V2 = V2 { x: 60.0, y: 30.0 };
const LABEL_FONT: f32 = 24.0;

/// The text items a click creates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextItem {
    Note,
    Scene,
    /// A free text label.
    Label,
}

/// Adds a text item centred at `point` and starts editing it. A note over a wall is stacked in it there.
pub fn create_text_item(app: &mut FrankApp, text_item: TextItem, point: V2) {
    let (kind, size, field) = match text_item {
        TextItem::Note => (ItemKind::Note { text: String::new() }, NOTE_SIZE, Field::Main),
        TextItem::Scene => {
            let scene = ItemKind::Scene { title: "New scene".into(), body: String::new() };
            (scene, SCENE_SIZE, Field::Title)
        }
        TextItem::Label => (ItemKind::Text { text: "Text".into(), font_size: LABEL_FONT }, LABEL_SIZE, Field::Main),
    };
    let into_wall = if text_item == TextItem::Note { wall_slot_at(app, point) } else { None };
    app.tool = Tool::Select;
    let Some(id) = create_item(app, kind, point, size, into_wall) else { return };
    app.sel.set(id);
    app.canvas.start_editing(id, field);
}

/// Adds an item centred at `pos` on the current board (optionally stacked in a wall) via `ItemCreate`.
/// Returns the new id; on error the status line has the message.
pub fn create_item(app: &mut FrankApp, kind: ItemKind, pos: V2, size: V2, wall: Option<(Id, usize)>) -> Option<Id> {
    let cmd = command::ItemCreate {
        board: app.current,
        kind,
        pos: Some(pos),
        size: Some(size),
        name: None,
        wall: wall.map(|(wall_id, _)| wall_id),
        index: wall.map(|(_, index)| index),
    };
    app.dispatch(Command::ItemCreate(cmd)).ok()?.items.first().copied()
}

/// Adds a rectangle or ellipse of the default size at `point` and selects it.
pub fn add_shape(app: &mut FrankApp, kind: ItemKind, point: V2, size: f32) {
    if let Some(id) = create_item(app, kind, point, v2(size, size), None) {
        app.sel.set(id);
    }
    app.tool = Tool::Select;
}

/// Adds an empty wall at `point` and starts editing its title.
pub fn add_wall(app: &mut FrankApp, point: V2) {
    app.tool = Tool::Select;
    let kind = ItemKind::Wall { title: String::new() };
    let size = v2(wall::DEFAULT_WIDTH, wall::EMPTY_HEIGHT);
    let Some(id) = create_item(app, kind, point, size, None) else { return };
    app.sel.set(id);
    app.canvas.start_editing(id, Field::Title);
}

/// Adds a board or folder inside the current board, with its card at `point` (stacked in a wall when over one),
/// and starts editing its name.
pub fn add_board(app: &mut FrankApp, point: V2, kind: BoardKind) {
    let parent = app.current;
    let name = match kind {
        BoardKind::Board => "New board",
        BoardKind::Folder => "New folder",
    };
    app.tool = Tool::Select;
    let slot = wall_slot_at(app, point);
    let create = command::BoardCreate {
        parent,
        name: name.into(),
        kind,
        at: Some(point),
        wall: slot.map(|(wall_id, _)| wall_id),
        index: slot.map(|(_, index)| index),
    };
    let Ok(outcome) = app.dispatch(Command::BoardCreate(create)) else { return };
    let Some(&card) = outcome.items.first() else { return };
    app.sel.set(card);
    // ponytail: Milanote focuses the new board's name; I do the same (double-click the name row to rename later).
    app.canvas.start_editing(card, Field::Title);
}

/// Adds a pen point at `point` (screen `screen`). A click near the first point closes and commits the path.
/// Returns true if the path got closed.
pub fn pen_add_point(app: &mut FrankApp, point: V2, screen: Pos2, rect: Rect) -> bool {
    let cam = app.canvas.cam;
    if let Some(first) = app.canvas.pen.first()
        && app.canvas.pen.len() >= 2
        && cam.to_screen(rect, first.p).distance(screen) < PEN_CLOSE_DISTANCE
    {
        finish_pen(app, PathEnd::Closed);
        return true;
    }
    app.canvas.pen.push(PathPoint { p: point, handle: V2::ZERO });
    false
}

/// How a pen path ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathEnd {
    /// An open line.
    Open,
    /// Back to the first point; the command gives closed paths a fill.
    Closed,
}

/// Commits the pen path in progress as a `PathCreate` and selects it.
pub fn finish_pen(app: &mut FrankApp, end: PathEnd) {
    let points = std::mem::take(&mut app.canvas.pen);
    // Fewer than 2 points is not a path; leaving the Pen tool then just drops them (no error).
    if points.len() < 2 {
        return;
    }
    let cmd = command::PathCreate { board: app.current, points, closed: end == PathEnd::Closed, name: None };
    if let Ok(outcome) = app.dispatch(Command::PathCreate(cmd))
        && let Some(&id) = outcome.items.first()
    {
        app.sel.set(id);
        app.tool = Tool::Select;
    }
}
