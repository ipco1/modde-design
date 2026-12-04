//! Creating items from the canvas tools and menus (DR4.1). Every function ends in a command (`ItemCreate`,
//! `BoardCreate`, `PathCreate`, `PlaceNext`), so an agent can do the same over MCP.
//!
//! A card tool (note, wall, board, scene, text, and the click size of the shapes) puts its card down in three
//! ways that end in [`place_with_tool`]: a click with the tool, the tool's key with the pointer over the canvas,
//! and a drag of the tool's button from the toolbar onto the canvas. While the tool is active (or its button is
//! dragged), [`paint_ghost`] shows where the card will land, with the hint pill "Click to place · Esc to cancel"
//! (kit D-05); it does the same for an item kind armed from the toolbar (`toolbar::armed_entry`). A card put down
//! over a wall stacks in it (notes and boards); elsewhere its top-left corner lands on the grid while the board
//! snaps.

use super::Field;
use super::drag::Drag;
use super::hit::wall_slot_at;
use super::overlays::PEN_CLOSE_DISTANCE;
use super::paint::{CARD_RADIUS, WALL_RADIUS, radius};
use super::snap;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::tool::{DraggedTool, Tool};
use eframe::egui::{self, CornerRadius, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2, vec2};
use fc_core::place::{Direction, PlaceCommand, PlaceNext};
use fc_core::workspace::BOARD_CARD_SIZE;
use fc_core::{BoardKind, Command, Id, Item, ItemKind, PathPoint, V2, command, v2, wall};

/// Sizes of new text items (world units).
const NOTE_SIZE: V2 = V2 { x: 220.0, y: 120.0 };
const SCENE_SIZE: V2 = V2 { x: 240.0, y: 140.0 };
const LABEL_SIZE: V2 = V2 { x: 60.0, y: 30.0 };
const LABEL_FONT: f32 = 24.0;
/// A shape put down with a click (or a shape drag shorter than a few units) gets this size (world units).
pub const CLICKED_SHAPE_SIZE: f32 = 120.0;
// ponytail: the ghost's look (accent tint at 6 %, accent outline at 60 %) is my choice; the kit's D-05 ghost is the
// card itself at half opacity, which needs each card to paint a preview.
/// Fill and outline strength of the ghost preview.
const GHOST_FILL_ALPHA: f32 = 0.06;
const GHOST_STROKE_ALPHA: f32 = 0.6;
// ponytail: an armed item kind has no size until its command runs, so its ghost is a card of this size with the
// kind's icon. Give `AddEntry` a size if a kind lands far from its ghost.
/// The ghost of an item kind armed from the toolbar (world units), and its icon's size on screen.
const ENTRY_GHOST_SIZE: V2 = V2 { x: 240.0, y: 160.0 };
const ENTRY_GHOST_ICON: f32 = 24.0;
/// The hint pill under the ghost: its text, height, padding left and right, and gap below the ghost (screen points).
const PLACE_HINT: &str = "Click to place · Esc to cancel";
const HINT_PILL_HEIGHT: f32 = 24.0;
const HINT_PILL_PADDING_X: f32 = 8.0;
const HINT_PILL_GAP: f32 = 8.0;

/// The text items a click creates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextItem {
    Note,
    Scene,
    /// A free text label.
    Label,
}

/// Whether "create next" also draws an arrow from the selected item to the new one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextLink {
    /// Shift+Enter.
    None,
    /// Ctrl+Enter (⌘+Enter on a Mac).
    Arrow,
}

/// The size of the card a tool puts down, or `None` for tools that don't put a card down where the pointer is
/// (select, hand, connect, pen).
pub fn placed_size(tool: Tool) -> Option<V2> {
    match tool {
        Tool::Note => Some(NOTE_SIZE),
        Tool::Scene => Some(SCENE_SIZE),
        Tool::Text => Some(LABEL_SIZE),
        Tool::Wall => Some(v2(wall::DEFAULT_WIDTH, wall::EMPTY_HEIGHT)),
        Tool::Board => Some(BOARD_CARD_SIZE),
        Tool::Rect | Tool::Ellipse | Tool::Frame | Tool::Polygon | Tool::Star => {
            Some(v2(CLICKED_SHAPE_SIZE, CLICKED_SHAPE_SIZE))
        }
        Tool::Select | Tool::Hand | Tool::Scale | Tool::Connect | Tool::Pen | Tool::Draw | Tool::Line | Tool::Arrow | Tool::Section | Tool::Slice => None,
    }
}

/// Puts the card of `tool` down at world point `point` (a click, a key at the pointer, a drop from the toolbar).
/// Text cards open for editing. Tools without a card do nothing.
pub fn place_with_tool(app: &mut FrankApp, tool: Tool, point: V2) {
    // Design's text starts where the pointer is, empty, as in Figma.
    if tool == Tool::Text && crate::design::is_design_board(app) {
        crate::design::text_tool::place(app, point);
        return;
    }
    let Some(size) = placed_size(tool) else { return };
    let center = placed_center(app, point, size);
    match tool {
        Tool::Note => create_text_item(app, TextItem::Note, center),
        Tool::Scene => create_text_item(app, TextItem::Scene, center),
        Tool::Text => create_text_item(app, TextItem::Label, center),
        Tool::Wall => add_wall(app, center),
        Tool::Board => add_board(app, center, BoardKind::Board),
        Tool::Rect => add_shape(app, ItemKind::Rect { radius: 0.0 }, center, CLICKED_SHAPE_SIZE),
        Tool::Ellipse => add_shape(app, ItemKind::Ellipse, center, CLICKED_SHAPE_SIZE),
        Tool::Frame => add_shape(app, ItemKind::Frame(Default::default()), center, CLICKED_SHAPE_SIZE),
        Tool::Polygon | Tool::Star => add_shape(app, super::drag::shape_kind(tool), center, CLICKED_SHAPE_SIZE),
        Tool::Select | Tool::Hand | Tool::Scale | Tool::Connect | Tool::Pen | Tool::Draw | Tool::Line | Tool::Arrow | Tool::Section | Tool::Slice => {}
    }
}

/// Center of a new card of `size` put down at `point`: the point itself over a wall (the card stacks there), else
/// with the card's top-left corner on the grid while the board snaps.
fn placed_center(app: &FrankApp, point: V2, size: V2) -> V2 {
    if wall_slot_at(app, point).is_some() {
        return point;
    }
    let half = size * 0.5;
    snap::snap_point(app, point - half) + half
}

/// The ghost of the card the pointer would put down (DR4.1.2, kit D-05) and the hint pill under it: while a card
/// tool is active and no drag runs, while a tool button is dragged from the toolbar, or while an item kind armed
/// from the toolbar waits for its click. `hover` is the pointer on screen.
pub fn paint_ghost(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect, hover: Pos2) {
    if !rect.contains(hover) {
        return;
    }
    let dragged = egui::DragAndDrop::payload::<DraggedTool>(ui.ctx()).map(|dragged| dragged.0);
    let is_idle = matches!(app.canvas.drag, Drag::None) && app.canvas.editing.is_none();
    let is_over_canvas = super::pointer::is_over_canvas(ui.ctx(), rect, hover);
    if dragged.is_none()
        && is_idle
        && is_over_canvas
        && let Some(entry) = crate::toolbar::armed_entry(ui.ctx())
    {
        let ghost = paint_entry_ghost(app, painter, rect, hover, entry.icon);
        paint_place_hint(painter, rect, ghost);
        return;
    }
    let tool = match dragged {
        Some(tool) => tool,
        None if is_idle && is_over_canvas => app.tool,
        None => return,
    };
    let Some(size) = placed_size(tool) else { return };
    let cam = app.canvas.cam;
    let center = placed_center(app, cam.to_world(rect, hover), size);
    let screen_size = egui::vec2(size.x, size.y) * cam.zoom;
    let ghost = Rect::from_center_size(cam.to_screen(rect, center), screen_size);
    let fill = theme::accent().gamma_multiply(GHOST_FILL_ALPHA);
    let stroke = Stroke::new(1.0, theme::accent().gamma_multiply(GHOST_STROKE_ALPHA));
    match tool {
        Tool::Ellipse => {
            let half = ghost.size() * 0.5;
            let ellipse = egui::epaint::EllipseShape { center: ghost.center(), radius: half, fill, stroke, angle: 0.0 };
            painter.add(ellipse);
        }
        Tool::Wall => {
            painter.rect(ghost, radius(WALL_RADIUS * cam.zoom), fill, stroke, StrokeKind::Inside);
        }
        Tool::Rect | Tool::Text | Tool::Frame | Tool::Polygon | Tool::Star => {
            painter.rect(ghost, 0.0, fill, stroke, StrokeKind::Inside);
        }
        Tool::Note
        | Tool::Scene
        | Tool::Board
        | Tool::Select
        | Tool::Hand
        | Tool::Scale
        | Tool::Connect
        | Tool::Pen
        | Tool::Draw
        | Tool::Line
        | Tool::Section
        | Tool::Slice
        | Tool::Arrow => {
            painter.rect(ghost, radius(CARD_RADIUS * cam.zoom), fill, stroke, StrokeKind::Inside);
        }
    }
    // A button dragged from the toolbar drops on release; only a click needs the hint.
    if dragged.is_none() {
        paint_place_hint(painter, rect, ghost);
    }
}

/// The ghost of an armed item kind: a card centred on the pointer with the kind's icon. Returns it on screen.
fn paint_entry_ghost(app: &FrankApp, painter: &Painter, rect: Rect, hover: Pos2, icon: Icon) -> Rect {
    let size = egui::vec2(ENTRY_GHOST_SIZE.x, ENTRY_GHOST_SIZE.y) * app.canvas.cam.zoom;
    let ghost = Rect::from_center_size(hover, size);
    let fill = theme::accent().gamma_multiply(GHOST_FILL_ALPHA);
    let stroke = Stroke::new(1.0, theme::accent().gamma_multiply(GHOST_STROKE_ALPHA));
    let corner = radius(CARD_RADIUS * app.canvas.cam.zoom);
    painter.with_clip_rect(rect).rect(ghost, corner, fill, stroke, StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(ghost.center(), Vec2::splat(ENTRY_GHOST_ICON));
    icons::paint(painter, icon_rect, icon, theme::accent().gamma_multiply(GHOST_STROKE_ALPHA));
    ghost
}

/// The dark "Click to place · Esc to cancel" pill under the ghost's bottom-left corner, kept inside the canvas.
fn paint_place_hint(painter: &Painter, canvas: Rect, ghost: Rect) {
    // The tooltip fill is dark in both themes, so the text on it is the white of text on the accent.
    let text_color = theme::palette().text_on_accent;
    let galley = painter.layout_no_wrap(PLACE_HINT.to_owned(), theme::regular(theme::UI_SM), text_color);
    let size = vec2(galley.size().x + 2.0 * HINT_PILL_PADDING_X, HINT_PILL_HEIGHT);
    let below = pos2(ghost.left(), ghost.bottom() + HINT_PILL_GAP);
    let max = canvas.max - size;
    let min = pos2(below.x.clamp(canvas.left(), max.x.max(canvas.left())), below.y.min(max.y));
    let pill = Rect::from_min_size(min, size).round();
    painter.rect_filled(pill, CornerRadius::same((HINT_PILL_HEIGHT / 2.0) as u8), theme::bg_tooltip());
    painter.galley(pill.center() - galley.size() / 2.0, galley, text_color);
}

/// After a creation tool added something: back to Select, unless Settings › Canvas › Keep the tool after use is
/// on (`prefs.rs` `keeps_tool_after_use`), which keeps the tool for the next one.
pub fn finish_tool_use(app: &mut FrankApp) {
    if crate::prefs::get().keeps_tool_after_use {
        return;
    }
    app.tool = Tool::Select;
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
    finish_tool_use(app);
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
    finish_tool_use(app);
}

/// Adds an empty wall at `point` and starts editing its title.
pub fn add_wall(app: &mut FrankApp, point: V2) {
    finish_tool_use(app);
    let kind = ItemKind::Wall { title: String::new() };
    let size = v2(wall::DEFAULT_WIDTH, wall::EMPTY_HEIGHT);
    let Some(id) = create_item(app, kind, point, size, None) else { return };
    app.sel.set(id);
    app.canvas.start_editing(id, Field::Title);
}

/// Adds a board or design space inside the current board, with its card at `point` (stacked in a wall when over
/// one), and starts editing its name. Folders are not created any more (a board does the same).
pub fn add_board(app: &mut FrankApp, point: V2, kind: BoardKind) {
    let parent = app.current;
    let name = match kind {
        BoardKind::Board => "New board",
        BoardKind::Folder => return,
        BoardKind::Design => "New design space",
        // Documents are made in the project tree (`project_page_create`); they have no card to place.
        BoardKind::Pages => return,
    };
    finish_tool_use(app);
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
    // The user's preferences for new boards (DR18), in the same undo step.
    if let Some(update) = outcome.boards.first().and_then(|board| crate::prefs::new_board_update(*board)) {
        let _ = app.dispatch(Command::Board(fc_core::board::BoardCommand::Update(update)));
    }
    let Some(&card) = outcome.items.first() else { return };
    app.sel.set(card);
    // ponytail: Milanote focuses the new board's name; I do the same (double-click the name row to rename later).
    app.canvas.start_editing(card, Field::Title);
}

/// Creates an empty item of the same kind and size next to the single selected item (DR4.1.5, Shift+Enter): below
/// it when it is stacked in a wall, else to its right. With [`NextLink::Arrow`] (Ctrl+Enter) an arrow joins
/// them. The new item is selected, and a text card opens for editing.
pub fn create_next(app: &mut FrankApp, link: NextLink) {
    let Some(item) = app.sel.single().and_then(|id| app.doc.item(id)) else {
        app.status = "Select one item to add the next one beside it".to_owned();
        return;
    };
    let direction = if item.parent.is_some() { Direction::Below } else { Direction::Right };
    let next = PlaceNext { board: app.current, item: item.id, direction, connect: link == NextLink::Arrow };
    let Ok(outcome) = app.dispatch(Command::Place(PlaceCommand::Next(next))) else { return };
    let Some(&created) = outcome.items.first() else { return };
    app.sel.set(created);
    let field = app.doc.item(created).and_then(text_field);
    if let Some(field) = field {
        app.canvas.start_editing(created, field);
    }
}

/// The text a new card of this kind opens for editing, if it has one the inline editor shows.
fn text_field(item: &Item) -> Option<Field> {
    match item.kind {
        ItemKind::Note { .. } | ItemKind::Text { .. } => Some(Field::Main),
        ItemKind::Scene { .. } | ItemKind::Wall { .. } | ItemKind::BoardRef { .. } => Some(Field::Title),
        ItemKind::FreeWall(_) | ItemKind::Zone(_) => Some(Field::Title),
        ItemKind::GuideStep(_) => Some(Field::Part(crate::canvas::cards::GUIDE_TITLE_PART)),
        ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Path { .. }
        | ItemKind::Media { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::FramePreview(_)
        | ItemKind::Page(_)
        | ItemKind::Bookmark(_)
        | ItemKind::Map(_)
        | ItemKind::File(_)
        | ItemKind::ImageStack(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Todo(_)
        | ItemKind::Table(_)
        | ItemKind::Kanban(_)
        | ItemKind::Ticket(_)
        | ItemKind::Drawing(_)
        | ItemKind::Comment(_)
        | ItemKind::Audio(_)
        | ItemKind::Frame(_)
        | ItemKind::Polygon(_)
        | ItemKind::Icon(_)
        | ItemKind::Group(_) => None,
    }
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
        finish_tool_use(app);
    }
}
