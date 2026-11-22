//! Every user action as plain data (MCP parity, see `.kiro/skills/mcp-parity/SKILL.md`).
//!
//! The UI emits a [`Command`] for each action and `fc-mcp` turns each MCP tool call into the
//! same [`Command`]. Both go through [`apply`], the single code path that mutates a [`Workspace`].
//! Undo snapshots are taken by the caller around `apply` with `History<Workspace>`.
//!
//! Commands address boards by `BoardId` and items/links by their `Id` (unique per board).
//! Positions are world units, item positions are the item's **center**.
//! Each args struct is also the JSON input schema of its MCP tool (doc comments become descriptions).

use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind, PathPoint, Rgba};
use crate::motion::{Ease, Prop};
use crate::wall;
use crate::workspace::{BOARD_CARD_SIZE, BoardId, BoardKind, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One user action. Serialized as `{"type": "board_create", ...fields}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    ProjectCreate(ProjectCreate),
    BoardCreate(BoardCreate),
    BoardRename(BoardRename),
    BoardDelete(BoardDelete),
    BoardMove(BoardMove),
    ItemCreate(ItemCreate),
    PathCreate(PathCreate),
    ItemUpdate(ItemUpdate),
    ItemTransform(ItemTransform),
    ItemsMove(ItemsMove),
    ItemStyle(ItemStyle),
    ItemsDuplicate(ItemsDuplicate),
    ItemsDelete(ItemsDelete),
    ItemsReorder(ItemsReorder),
    WallInsert(WallInsert),
    WallDetach(WallDetach),
    LinkCreate(LinkCreate),
    LinkUpdate(LinkUpdate),
    LinkDelete(LinkDelete),
    KeySet(KeySet),
    KeyRemove(KeyRemove),
}

// ------------------------------------------------------------------ boards

/// Creates a top-level project (sidebar "+" next to Projects).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectCreate {
    pub name: String,
}

/// Creates a board or folder inside `parent` and drops its card on the parent canvas
/// (toolbar Board tool, canvas context menu, sidebar "New board inside").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardCreate {
    pub parent: BoardId,
    pub name: String,
    #[serde(default)]
    pub kind: BoardKind,
    /// Center of the new card on the parent canvas. Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
    /// Stack the card in this wall of the parent board.
    #[serde(default)]
    pub wall: Option<Id>,
    /// Position inside `wall` (0 = top). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
}

/// Renames a board (also updates its card label on the parent).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardRename {
    pub board: BoardId,
    pub name: String,
}

/// Deletes a board, everything inside it, and its card on the parent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardDelete {
    pub board: BoardId,
}

/// Moves a board inside another board, or to the top level with `parent: null` (sidebar drag).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardMove {
    pub board: BoardId,
    #[serde(default)]
    pub parent: Option<BoardId>,
    /// Card center on the new parent. Default: right of its content.
    #[serde(default)]
    pub at: Option<V2>,
}

// ------------------------------------------------------------------ items

/// Adds an item to a board: note, text, wall, scene, rectangle, ellipse, or a media card for an
/// already-imported asset. Boards are created with `board_create`, pen paths with `path_create`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemCreate {
    pub board: BoardId,
    pub kind: ItemKind,
    /// Center of the item. Default: right of the existing content.
    #[serde(default)]
    pub pos: Option<V2>,
    /// Default depends on the kind (e.g. note 220×120, wall 288×120).
    #[serde(default)]
    pub size: Option<V2>,
    #[serde(default)]
    pub name: Option<String>,
    /// Stack the new item in this wall.
    #[serde(default)]
    pub wall: Option<Id>,
    /// Position inside `wall` (0 = top). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
}

/// Adds a pen path from world-space points (Pen tool).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PathCreate {
    pub board: BoardId,
    /// At least 2 points. `handle` = outgoing bezier handle relative to `p` (zero = corner).
    pub points: Vec<PathPoint>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub name: Option<String>,
}

/// Edits an item's content (inline editing, inspector). Only fields that fit the item's kind are allowed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemUpdate {
    pub board: BoardId,
    pub item: Id,
    /// Layer name. On a board card this renames the board.
    #[serde(default)]
    pub name: Option<String>,
    /// Note or text label.
    #[serde(default)]
    pub text: Option<String>,
    /// Wall or scene title.
    #[serde(default)]
    pub title: Option<String>,
    /// Scene body.
    #[serde(default)]
    pub body: Option<String>,
    /// Media caption.
    #[serde(default)]
    pub caption: Option<String>,
    /// Text label font size.
    #[serde(default)]
    pub font_size: Option<f32>,
    /// Rectangle corner radius.
    #[serde(default)]
    pub radius: Option<f32>,
    /// Path closed or open.
    #[serde(default)]
    pub closed: Option<bool>,
}

/// Moves, resizes, rotates, scales or fades one item (drag, resize/rotate handles, inspector).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemTransform {
    pub board: BoardId,
    pub item: Id,
    /// New center.
    #[serde(default)]
    pub pos: Option<V2>,
    #[serde(default)]
    pub size: Option<V2>,
    /// Radians, clockwise.
    #[serde(default)]
    pub rotation: Option<f32>,
    #[serde(default)]
    pub scale: Option<f32>,
    /// 0..1
    #[serde(default)]
    pub opacity: Option<f32>,
    /// When resizing, also scale path points and text font size (like dragging a resize handle).
    #[serde(default)]
    pub scale_content: bool,
    /// Animation time. Animated properties are written as keyframes at this time.
    #[serde(default)]
    pub time: f32,
    /// Write every changed property as a keyframe at `time` (Record mode).
    #[serde(default)]
    pub record: bool,
}

/// One target position for `items_move`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemPos {
    pub item: Id,
    /// New center.
    pub pos: V2,
}

/// Moves several items at once (dragging a selection). Cards in a moved wall follow it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsMove {
    pub board: BoardId,
    pub moves: Vec<ItemPos>,
    #[serde(default)]
    pub time: f32,
    #[serde(default)]
    pub record: bool,
}

/// Changes colours and stroke (inspector Style section).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemStyle {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub fill: Option<Rgba>,
    #[serde(default)]
    pub stroke: Option<Rgba>,
    #[serde(default)]
    pub stroke_width: Option<f32>,
    #[serde(default)]
    pub text_color: Option<Rgba>,
}

/// Duplicates items (Ctrl+D). Board cards are skipped (a board has exactly one card).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsDuplicate {
    pub board: BoardId,
    pub items: Vec<Id>,
    /// Offset of the copies. Default 24, 24.
    #[serde(default)]
    pub offset: Option<V2>,
}

/// Deletes items (Delete key). Deleting a board card deletes that board and everything inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsDelete {
    pub board: BoardId,
    pub items: Vec<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// One step towards the front.
    Forward,
    /// One step towards the back.
    Backward,
    /// On top of everything.
    Front,
    /// Behind everything.
    Back,
}

/// Changes stacking order (context menu Bring forward / Send backward; dragging brings to front).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsReorder {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub to: Order,
}

/// Stacks cards in a wall at `index` (dropping cards on a wall), in the given order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WallInsert {
    pub board: BoardId,
    pub wall: Id,
    pub items: Vec<Id>,
    /// 0 = top. Default: end.
    #[serde(default)]
    pub index: Option<usize>,
}

/// Takes cards out of their wall; they stay where they are (dragging a card out of a wall).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WallDetach {
    pub board: BoardId,
    pub items: Vec<Id>,
}

// ------------------------------------------------------------------ links

/// Connects two items with an arrow (Connect tool).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkCreate {
    pub board: BoardId,
    pub from: Id,
    pub to: Id,
    #[serde(default)]
    pub label: Option<String>,
}

/// Changes a link's label (inspector, story choice text).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkUpdate {
    pub board: BoardId,
    pub link: Id,
    pub label: String,
}

/// Deletes a link.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkDelete {
    pub board: BoardId,
    pub link: Id,
}

// ------------------------------------------------------------------ motion (parked UI)

/// Sets a keyframe (inspector ◆ toggle). Creates the track if needed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeySet {
    pub board: BoardId,
    pub item: Id,
    pub prop: Prop,
    pub time: f32,
    pub value: f32,
    #[serde(default)]
    pub ease: Option<Ease>,
}

/// Removes the keyframe of `prop` at `time`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeyRemove {
    pub board: BoardId,
    pub item: Id,
    pub prop: Prop,
    pub time: f32,
}

// ------------------------------------------------------------------ results

/// What a command created, so callers (and agents) can chain calls.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Outcome {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boards: Vec<BoardId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Id>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandError(pub String);

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CommandError {}

fn err<T>(msg: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(msg.into()))
}

// ------------------------------------------------------------------ apply

impl Command {
    /// The board a command acts on, if it is board-local (used by the app to pick the canvas).
    pub fn board(&self) -> Option<BoardId> {
        use Command::*;
        Some(match self {
            ProjectCreate(_) => return None,
            BoardCreate(c) => c.parent,
            BoardRename(c) => c.board,
            BoardDelete(c) => c.board,
            BoardMove(c) => c.board,
            ItemCreate(c) => c.board,
            PathCreate(c) => c.board,
            ItemUpdate(c) => c.board,
            ItemTransform(c) => c.board,
            ItemsMove(c) => c.board,
            ItemStyle(c) => c.board,
            ItemsDuplicate(c) => c.board,
            ItemsDelete(c) => c.board,
            ItemsReorder(c) => c.board,
            WallInsert(c) => c.board,
            WallDetach(c) => c.board,
            LinkCreate(c) => c.board,
            LinkUpdate(c) => c.board,
            LinkDelete(c) => c.board,
            KeySet(c) => c.board,
            KeyRemove(c) => c.board,
        })
    }
}

/// Applies a command. On error nothing is changed.
pub fn apply(ws: &mut Workspace, cmd: &Command) -> Result<Outcome, CommandError> {
    use Command as C;
    match cmd {
        C::ProjectCreate(c) => Ok(Outcome { boards: vec![ws.add_project(non_empty(&c.name, "Untitled project"))], ..Default::default() }),
        C::BoardCreate(c) => board_create(ws, c),
        C::BoardRename(c) => {
            board(ws, c.board)?;
            ws.rename(c.board, non_empty(&c.name, "Untitled"));
            Ok(Outcome::default())
        }
        C::BoardDelete(c) => {
            board(ws, c.board)?;
            ws.delete(c.board);
            Ok(Outcome::default())
        }
        C::BoardMove(c) => {
            board(ws, c.board)?;
            if let Some(p) = c.parent {
                board(ws, p)?;
                if ws.is_descendant(p, c.board) {
                    return err(format!("can't move board {} into itself or one of its boards", c.board));
                }
            }
            let at = match (c.at, c.parent) {
                (Some(at), _) => at,
                (None, Some(p)) => free_spot(&board(ws, p)?.doc),
                (None, None) => V2::ZERO,
            };
            ws.move_board(c.board, c.parent, at);
            Ok(Outcome::default())
        }
        C::ItemsDelete(c) => {
            let doc = doc(ws, c.board)?;
            let boards: Vec<BoardId> = c
                .items
                .iter()
                .filter_map(|id| match doc.item(*id).map(|i| &i.kind) {
                    Some(ItemKind::BoardRef { board }) => Some(*board),
                    _ => None,
                })
                .collect();
            let doc = doc_mut(ws, c.board)?;
            doc.remove(&c.items);
            doc.items.iter_mut().filter(|i| i.parent.is_some_and(|p| c.items.contains(&p))).for_each(|i| i.parent = None);
            wall::layout(doc);
            for b in boards {
                ws.delete(b);
            }
            Ok(Outcome::default())
        }
        C::ItemUpdate(c) => {
            // A board card's name is the board's name.
            if let (Some(name), Some(ItemKind::BoardRef { board })) = (&c.name, doc(ws, c.board)?.item(c.item).map(|i| i.kind.clone())) {
                ws.rename(board, non_empty(name, "Untitled"));
                let rest = ItemUpdate { name: None, ..c.clone() };
                return item_update(doc_mut(ws, c.board)?, &rest);
            }
            item_update(doc_mut(ws, c.board)?, c)
        }
        _ => {
            let board = cmd.board().expect("board-local command");
            apply_doc(doc_mut(ws, board)?, cmd)
        }
    }
}

/// Board-local commands that only touch one canvas.
fn apply_doc(doc: &mut Document, cmd: &Command) -> Result<Outcome, CommandError> {
    use Command as C;
    match cmd {
        C::ItemCreate(c) => {
            if matches!(c.kind, ItemKind::BoardRef { .. }) {
                return err("create boards with board_create");
            }
            if let ItemKind::Path { .. } = c.kind {
                return err("create pen paths with path_create");
            }
            if let Some(w) = c.wall {
                wall_id(doc, w)?;
            }
            let size = c.size.unwrap_or_else(|| default_size(&c.kind));
            if size.x <= 0.0 || size.y <= 0.0 || !size.x.is_finite() || !size.y.is_finite() {
                return err("size must be positive");
            }
            let pos = c.pos.unwrap_or_else(|| free_spot(doc) + size * 0.5);
            let id = doc.add_item(c.kind.clone(), pos, size);
            if let Some(name) = c.name.as_deref().filter(|n| !n.is_empty())
                && let Some(it) = doc.item_mut(id)
            {
                it.name = name.to_owned();
            }
            if let Some(w) = c.wall {
                let n = wall::children(doc, w).len();
                wall::insert(doc, w, id, c.index.unwrap_or(n).min(n));
            } else if matches!(c.kind, ItemKind::Wall { .. }) {
                wall::layout(doc);
            }
            Ok(Outcome { items: vec![id], ..Default::default() })
        }
        C::PathCreate(c) => {
            let Some(id) = doc.add_path(c.points.clone(), c.closed) else { return err("a path needs at least 2 points") };
            if c.closed
                && let Some(it) = doc.item_mut(id)
            {
                it.style.fill = Rgba([124, 252, 138, 90]);
            }
            if let Some(name) = c.name.as_deref().filter(|n| !n.is_empty())
                && let Some(it) = doc.item_mut(id)
            {
                it.name = name.to_owned();
            }
            Ok(Outcome { items: vec![id], ..Default::default() })
        }
        C::ItemTransform(c) => {
            let it = item(doc, c.item)?;
            let old = it.transform.size;
            let in_wall = it.parent.is_some() || matches!(it.kind, ItemKind::Wall { .. });
            if let Some(size) = c.size {
                if size.x <= 0.0 || size.y <= 0.0 || !size.x.is_finite() || !size.y.is_finite() {
                    return err("size must be positive");
                }
                let it = doc.item_mut(c.item).expect("checked");
                it.transform.size = size;
                if c.scale_content {
                    let k = v2(size.x / old.x.max(1e-3), size.y / old.y.max(1e-3));
                    match &mut it.kind {
                        ItemKind::Path { points, .. } => {
                            for p in points.iter_mut() {
                                p.p = v2(p.p.x * k.x, p.p.y * k.y);
                                p.handle = v2(p.handle.x * k.x, p.handle.y * k.y);
                            }
                        }
                        ItemKind::Text { font_size, .. } => *font_size = (*font_size * k.y).max(4.0),
                        _ => {}
                    }
                }
            }
            let props = [
                (Prop::X, c.pos.map(|p| p.x)),
                (Prop::Y, c.pos.map(|p| p.y)),
                (Prop::Rotation, c.rotation),
                (Prop::Scale, c.scale),
                (Prop::Opacity, c.opacity),
            ];
            for (prop, v) in props {
                if let Some(v) = v.filter(|v| v.is_finite()) {
                    doc.set_prop(c.item, prop, v, c.time, c.record);
                }
            }
            if in_wall {
                wall::layout(doc);
            }
            Ok(Outcome::default())
        }
        C::ItemsMove(c) => {
            let mut walls = false;
            for m in &c.moves {
                let it = item(doc, m.item)?;
                walls |= it.parent.is_some() || matches!(it.kind, ItemKind::Wall { .. });
            }
            for m in &c.moves {
                doc.set_prop(m.item, Prop::X, m.pos.x, c.time, c.record);
                doc.set_prop(m.item, Prop::Y, m.pos.y, c.time, c.record);
            }
            if walls {
                wall::layout(doc);
            }
            Ok(Outcome::default())
        }
        C::ItemStyle(c) => {
            item(doc, c.item)?;
            let st = &mut doc.item_mut(c.item).expect("checked").style;
            if let Some(v) = c.fill {
                st.fill = v;
            }
            if let Some(v) = c.stroke {
                st.stroke = v;
            }
            if let Some(v) = c.stroke_width {
                st.stroke_width = v.clamp(0.0, 200.0);
            }
            if let Some(v) = c.text_color {
                st.text_color = v;
            }
            Ok(Outcome::default())
        }
        C::ItemsDuplicate(c) => {
            for id in &c.items {
                item(doc, *id)?;
            }
            let ids: Vec<Id> = c
                .items
                .iter()
                .copied()
                .filter(|id| !matches!(doc.item(*id).map(|i| &i.kind), Some(ItemKind::BoardRef { .. })))
                .collect();
            let new = doc.duplicate(&ids, c.offset.unwrap_or(v2(24.0, 24.0)));
            wall::layout(doc);
            Ok(Outcome { items: new, ..Default::default() })
        }
        C::ItemsReorder(c) => {
            for id in &c.items {
                item(doc, *id)?;
            }
            match c.to {
                Order::Forward => c.items.iter().rev().for_each(|id| doc.reorder(*id, 1)),
                Order::Backward => c.items.iter().for_each(|id| doc.reorder(*id, -1)),
                Order::Front | Order::Back => {
                    let (mut moved, rest): (Vec<_>, Vec<_>) =
                        std::mem::take(&mut doc.items).into_iter().partition(|i| c.items.contains(&i.id));
                    doc.items = if c.to == Order::Front {
                        let mut v = rest;
                        v.append(&mut moved);
                        v
                    } else {
                        moved.extend(rest);
                        moved
                    };
                }
            }
            Ok(Outcome::default())
        }
        C::WallInsert(c) => {
            wall_id(doc, c.wall)?;
            for id in &c.items {
                if wall::is_wall(doc, *id) {
                    return err(format!("item {id} is a wall; walls can't go in walls"));
                }
                item(doc, *id)?;
            }
            let n = wall::children(doc, c.wall).iter().filter(|id| !c.items.contains(id)).count();
            let first = c.index.unwrap_or(n).min(n);
            for (k, id) in c.items.iter().enumerate() {
                wall::insert(doc, c.wall, *id, first + k);
            }
            Ok(Outcome::default())
        }
        C::WallDetach(c) => {
            for id in &c.items {
                item(doc, *id)?;
            }
            for id in &c.items {
                wall::detach(doc, *id);
            }
            Ok(Outcome::default())
        }
        C::LinkCreate(c) => {
            item(doc, c.from)?;
            item(doc, c.to)?;
            if c.from == c.to {
                return err("a link needs two different items");
            }
            let Some(id) = doc.add_link(c.from, c.to) else { return err("these items are already linked") };
            if let Some(label) = &c.label
                && let Some(l) = doc.links.iter_mut().find(|l| l.id == id)
            {
                l.label = label.clone();
            }
            Ok(Outcome { links: vec![id], ..Default::default() })
        }
        C::LinkUpdate(c) => {
            let Some(l) = doc.links.iter_mut().find(|l| l.id == c.link) else { return err(format!("link {} does not exist", c.link)) };
            l.label = c.label.clone();
            Ok(Outcome::default())
        }
        C::LinkDelete(c) => {
            if !doc.links.iter().any(|l| l.id == c.link) {
                return err(format!("link {} does not exist", c.link));
            }
            doc.remove_link(c.link);
            Ok(Outcome::default())
        }
        C::KeySet(c) => {
            item(doc, c.item)?;
            if !c.time.is_finite() || !c.value.is_finite() {
                return err("time and value must be numbers");
            }
            doc.timeline.set_key(c.item, c.prop, c.time.max(0.0), c.value);
            if let Some(ease) = c.ease
                && let Some(t) = doc.timeline.track_mut(c.item, c.prop)
                && let Some(i) = t.key_at(c.time.max(0.0))
            {
                t.keys[i].ease = ease;
            }
            Ok(Outcome::default())
        }
        C::KeyRemove(c) => {
            item(doc, c.item)?;
            doc.timeline.remove_key(c.item, c.prop, c.time);
            Ok(Outcome::default())
        }
        C::ProjectCreate(_) | C::BoardCreate(_) | C::BoardRename(_) | C::BoardDelete(_) | C::BoardMove(_) | C::ItemsDelete(_) | C::ItemUpdate(_) => {
            unreachable!("workspace-level command")
        }
    }
}

fn board_create(ws: &mut Workspace, c: &BoardCreate) -> Result<Outcome, CommandError> {
    let parent = doc(ws, c.parent)?;
    if let Some(w) = c.wall {
        wall_id(parent, w)?;
    }
    let at = c.at.unwrap_or_else(|| free_spot(parent) + BOARD_CARD_SIZE * 0.5);
    let name = non_empty(&c.name, if c.kind == BoardKind::Folder { "Untitled folder" } else { "Untitled board" });
    let Some(id) = ws.add_child(c.parent, name, c.kind, at) else { return err(format!("board {} does not exist", c.parent)) };
    let doc = doc_mut(ws, c.parent)?;
    let card = doc.items.iter().find(|i| i.kind == (ItemKind::BoardRef { board: id })).map(|i| i.id);
    if let (Some(w), Some(card)) = (c.wall, card) {
        let n = wall::children(doc, w).len();
        wall::insert(doc, w, card, c.index.unwrap_or(n).min(n));
    }
    Ok(Outcome { boards: vec![id], items: card.into_iter().collect(), ..Default::default() })
}

fn item_update(doc: &mut Document, c: &ItemUpdate) -> Result<Outcome, CommandError> {
    let it = doc.item_mut(c.item).ok_or_else(|| CommandError(format!("item {} does not exist on board {}", c.item, c.board)))?;
    let label = it.kind.label();
    let bad = |field: &str| CommandError(format!("a {label} has no `{field}`"));
    // Validate first so an error changes nothing.
    match &it.kind {
        ItemKind::Note { .. } if c.title.is_some() || c.body.is_some() => return Err(bad("title/body")),
        ItemKind::Text { .. } | ItemKind::Note { .. } => {}
        _ if c.text.is_some() => return Err(bad("text")),
        _ => {}
    }
    if c.title.is_some() && !matches!(it.kind, ItemKind::Wall { .. } | ItemKind::Scene { .. }) {
        return Err(bad("title"));
    }
    if c.body.is_some() && !matches!(it.kind, ItemKind::Scene { .. }) {
        return Err(bad("body"));
    }
    if c.caption.is_some() && !matches!(it.kind, ItemKind::Media { .. }) {
        return Err(bad("caption"));
    }
    if c.font_size.is_some() && !matches!(it.kind, ItemKind::Text { .. }) {
        return Err(bad("font_size"));
    }
    if c.radius.is_some() && !matches!(it.kind, ItemKind::Rect { .. }) {
        return Err(bad("radius"));
    }
    if c.closed.is_some() && !matches!(it.kind, ItemKind::Path { .. }) {
        return Err(bad("closed"));
    }
    if let Some(n) = &c.name {
        it.name = n.clone();
    }
    match &mut it.kind {
        ItemKind::Note { text } | ItemKind::Text { text, .. } if c.text.is_some() => *text = c.text.clone().expect("checked"),
        _ => {}
    }
    match &mut it.kind {
        ItemKind::Wall { title } | ItemKind::Scene { title, .. } if c.title.is_some() => *title = c.title.clone().expect("checked"),
        _ => {}
    }
    match &mut it.kind {
        ItemKind::Scene { body, .. } if c.body.is_some() => *body = c.body.clone().expect("checked"),
        ItemKind::Media { caption, .. } if c.caption.is_some() => *caption = c.caption.clone().expect("checked"),
        ItemKind::Text { font_size, .. } if c.font_size.is_some() => *font_size = c.font_size.expect("checked").clamp(4.0, 1000.0),
        ItemKind::Rect { radius } if c.radius.is_some() => *radius = c.radius.expect("checked").max(0.0),
        ItemKind::Path { closed, .. } if c.closed.is_some() => *closed = c.closed.expect("checked"),
        _ => {}
    }
    Ok(Outcome::default())
}

// ------------------------------------------------------------------ helpers

/// Default size of a new item of this kind.
pub fn default_size(kind: &ItemKind) -> V2 {
    match kind {
        ItemKind::Note { .. } => v2(220.0, 120.0),
        ItemKind::Scene { .. } => v2(240.0, 140.0),
        ItemKind::Text { .. } => v2(60.0, 30.0),
        ItemKind::Wall { .. } => v2(wall::DEFAULT_WIDTH, wall::EMPTY_HEIGHT),
        ItemKind::Media { .. } => v2(280.0, 210.0),
        ItemKind::BoardRef { .. } => BOARD_CARD_SIZE,
        ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Path { .. } => v2(120.0, 120.0),
    }
}

/// Top-left corner of free space: 48 units right of the top-level content, top-aligned.
pub fn free_spot(doc: &Document) -> V2 {
    let mut bb: Option<(V2, V2)> = None;
    for it in doc.items.iter().filter(|i| i.parent.is_none()) {
        let a = it.transform.aabb();
        bb = Some(match bb {
            None => (a.min, a.max),
            Some((lo, hi)) => (lo.min(a.min), hi.max(a.max)),
        });
    }
    match bb {
        Some((lo, hi)) => v2(hi.x + 48.0, lo.y),
        None => V2::ZERO,
    }
}

fn non_empty<'a>(s: &'a str, fallback: &'a str) -> &'a str {
    let t = s.trim();
    if t.is_empty() { fallback } else { t }
}

fn board(ws: &Workspace, id: BoardId) -> Result<&crate::workspace::Board, CommandError> {
    ws.board(id).ok_or_else(|| CommandError(format!("board {id} does not exist")))
}

fn doc(ws: &Workspace, id: BoardId) -> Result<&Document, CommandError> {
    board(ws, id).map(|b| &b.doc)
}

fn doc_mut(ws: &mut Workspace, id: BoardId) -> Result<&mut Document, CommandError> {
    ws.board_mut(id).map(|b| &mut b.doc).ok_or_else(|| CommandError(format!("board {id} does not exist")))
}

fn item(doc: &Document, id: Id) -> Result<&crate::model::Item, CommandError> {
    doc.item(id).ok_or_else(|| CommandError(format!("item {id} does not exist on this board")))
}

fn wall_id(doc: &Document, id: Id) -> Result<(), CommandError> {
    if wall::is_wall(doc, id) { Ok(()) } else { err(format!("item {id} is not a wall")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws() -> (Workspace, BoardId) {
        let mut ws = Workspace::default();
        let p = ws.add_project("P");
        (ws, p)
    }

    fn run(ws: &mut Workspace, c: Command) -> Outcome {
        apply(ws, &c).unwrap_or_else(|e| panic!("{c:?}: {e}"))
    }

    #[test]
    fn json_shape_is_tagged() {
        let c = Command::BoardRename(BoardRename { board: 3, name: "X".into() });
        let j = serde_json::to_value(&c).unwrap();
        assert_eq!(j["type"], "board_rename");
        assert_eq!(serde_json::from_value::<Command>(j).unwrap(), c);
    }

    #[test]
    fn boards_create_rename_move_delete() {
        let (mut w, p) = ws();
        let a = run(&mut w, Command::BoardCreate(BoardCreate { parent: p, name: "A".into(), kind: BoardKind::Board, at: None, wall: None, index: None }));
        let a_id = a.boards[0];
        assert_eq!(a.items.len(), 1, "card on the parent");
        let f = run(&mut w, Command::BoardCreate(BoardCreate { parent: a_id, name: "".into(), kind: BoardKind::Folder, at: None, wall: None, index: None })).boards[0];
        assert_eq!(w.board(f).unwrap().name, "Untitled folder");
        run(&mut w, Command::BoardRename(BoardRename { board: f, name: "Refs".into() }));
        assert!(apply(&mut w, &Command::BoardMove(BoardMove { board: a_id, parent: Some(f), at: None })).is_err(), "cycle refused");
        run(&mut w, Command::BoardMove(BoardMove { board: f, parent: Some(p), at: None }));
        assert_eq!(w.children(p).len(), 2);
        run(&mut w, Command::BoardDelete(BoardDelete { board: a_id }));
        assert!(w.board(a_id).is_none());
        assert!(apply(&mut w, &Command::BoardDelete(BoardDelete { board: 999 })).is_err());
    }

    #[test]
    fn items_and_walls() {
        let (mut w, p) = ws();
        let wall = run(&mut w, Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::Wall { title: "Mood".into() }, pos: Some(V2::ZERO), size: None, name: None, wall: None, index: None })).items[0];
        let n1 = run(&mut w, Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::Note { text: "a".into() }, pos: None, size: None, name: None, wall: Some(wall), index: None })).items[0];
        let n2 = run(&mut w, Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::Note { text: "b".into() }, pos: None, size: None, name: None, wall: Some(wall), index: Some(0) })).items[0];
        let doc = &w.board(p).unwrap().doc;
        assert_eq!(wall::children(doc, wall), vec![n2, n1]);
        run(&mut w, Command::WallDetach(WallDetach { board: p, items: vec![n2] }));
        assert_eq!(wall::children(&w.board(p).unwrap().doc, wall), vec![n1]);
        run(&mut w, Command::ItemUpdate(ItemUpdate { board: p, item: n2, text: Some("hello".into()), ..Default::default() }));
        assert!(apply(&mut w, &Command::ItemUpdate(ItemUpdate { board: p, item: n2, caption: Some("x".into()), ..Default::default() })).is_err());
        run(&mut w, Command::ItemsMove(ItemsMove { board: p, moves: vec![ItemPos { item: n2, pos: v2(500.0, 10.0) }], time: 0.0, record: false }));
        assert_eq!(w.board(p).unwrap().doc.item(n2).unwrap().transform.pos, v2(500.0, 10.0));
        let dup = run(&mut w, Command::ItemsDuplicate(ItemsDuplicate { board: p, items: vec![n2], offset: None })).items;
        assert_eq!(dup.len(), 1);
        run(&mut w, Command::WallInsert(WallInsert { board: p, wall, items: vec![n2, dup[0]], index: Some(0) }));
        assert_eq!(wall::children(&w.board(p).unwrap().doc, wall), vec![n2, dup[0], n1]);
        run(&mut w, Command::ItemsDelete(ItemsDelete { board: p, items: vec![wall] }));
        assert!(w.board(p).unwrap().doc.items.iter().all(|i| i.parent.is_none()));
        assert!(apply(&mut w, &Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::BoardRef { board: p }, pos: None, size: None, name: None, wall: None, index: None })).is_err());
    }

    #[test]
    fn deleting_a_board_card_deletes_the_board_and_duplicate_skips_it() {
        let (mut w, p) = ws();
        let out = run(&mut w, Command::BoardCreate(BoardCreate { parent: p, name: "Child".into(), kind: BoardKind::Board, at: None, wall: None, index: None }));
        let (child, card) = (out.boards[0], out.items[0]);
        assert!(run(&mut w, Command::ItemsDuplicate(ItemsDuplicate { board: p, items: vec![card], offset: None })).items.is_empty());
        run(&mut w, Command::ItemUpdate(ItemUpdate { board: p, item: card, name: Some("Renamed".into()), ..Default::default() }));
        assert_eq!(w.board(child).unwrap().name, "Renamed");
        run(&mut w, Command::ItemsDelete(ItemsDelete { board: p, items: vec![card] }));
        assert!(w.board(child).is_none());
    }

    #[test]
    fn links_paths_style_order_keys() {
        let (mut w, p) = ws();
        let a = run(&mut w, Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::Ellipse, pos: Some(V2::ZERO), size: None, name: None, wall: None, index: None })).items[0];
        let b = run(&mut w, Command::PathCreate(PathCreate { board: p, points: vec![PathPoint { p: V2::ZERO, handle: V2::ZERO }, PathPoint { p: v2(10.0, 0.0), handle: V2::ZERO }], closed: false, name: None })).items[0];
        let l = run(&mut w, Command::LinkCreate(LinkCreate { board: p, from: a, to: b, label: Some("go".into()) })).links[0];
        assert!(apply(&mut w, &Command::LinkCreate(LinkCreate { board: p, from: a, to: b, label: None })).is_err(), "duplicate link");
        run(&mut w, Command::LinkUpdate(LinkUpdate { board: p, link: l, label: "went".into() }));
        run(&mut w, Command::ItemStyle(ItemStyle { board: p, item: a, fill: Some(Rgba::rgb(1, 2, 3)), ..Default::default() }));
        run(&mut w, Command::ItemsReorder(ItemsReorder { board: p, items: vec![b], to: Order::Back }));
        let doc = &w.board(p).unwrap().doc;
        assert_eq!(doc.items[0].id, b);
        assert_eq!(doc.item(a).unwrap().style.fill, Rgba::rgb(1, 2, 3));
        run(&mut w, Command::KeySet(KeySet { board: p, item: a, prop: Prop::X, time: 1.0, value: 5.0, ease: Some(Ease::Linear) }));
        assert!(w.board(p).unwrap().doc.timeline.is_animated(a));
        run(&mut w, Command::KeyRemove(KeyRemove { board: p, item: a, prop: Prop::X, time: 1.0 }));
        run(&mut w, Command::LinkDelete(LinkDelete { board: p, link: l }));
        assert!(w.board(p).unwrap().doc.links.is_empty());
    }

    #[test]
    fn transform_scales_content_only_when_asked() {
        let (mut w, p) = ws();
        let t = run(&mut w, Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::Text { text: "Hi".into(), font_size: 20.0 }, pos: Some(V2::ZERO), size: Some(v2(40.0, 20.0)), name: None, wall: None, index: None })).items[0];
        run(&mut w, Command::ItemTransform(ItemTransform { board: p, item: t, size: Some(v2(80.0, 40.0)), ..Default::default() }));
        assert!(matches!(w.board(p).unwrap().doc.item(t).unwrap().kind, ItemKind::Text { font_size, .. } if font_size == 20.0));
        run(&mut w, Command::ItemTransform(ItemTransform { board: p, item: t, size: Some(v2(160.0, 80.0)), scale_content: true, ..Default::default() }));
        assert!(matches!(w.board(p).unwrap().doc.item(t).unwrap().kind, ItemKind::Text { font_size, .. } if font_size == 40.0));
    }
}
