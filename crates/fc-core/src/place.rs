//! Placing and sizing items relative to others (DR4.1.5, DR4.4): create the next item beside one, scale several
//! items together, give items the same width or height. Also the per-kind resize rules of DR4.4
//! ([`resize_rule`]), which the canvas's resize handles follow too.
//!
//! [`PlaceCommand`] is wrapped by `Command::Place` and serialized as `{"type": "place", "op": "next", ...}`. The
//! MCP tool of an op is `place_<op>` (`place_next`). To add one: a variant here, its arms in [`apply`],
//! [`PlaceCommand::board`] and [`PlaceCommand::items`], and its tool in `fc-mcp/src/tools/place.rs`.
//! Scaling and matching sizes move or resize items, so locked items refuse them (`items::check_unlocked`).
//!
//! [`grid`] holds where a group of new cards lands (a drop, an import): the media card size and the grid of centres.

mod grid;

pub use grid::{DROP_GAP, MEDIA_CARD_WIDTH, grid_centers, grid_extent, media_card_size};

use crate::author::Stamp;
use crate::command::{CommandError, Outcome};
use crate::kinds;
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, Item, ItemKind};
use crate::motion::Prop;
use crate::wall;
use crate::workspace::{BoardId, BoardKind, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Space between an item and the next one created beside it (world units, on the 4 px grid).
pub const NEXT_GAP: f32 = 24.0;
/// Scale factors `place_scale` accepts in one call. Outside this, a typo would make items vanish or explode.
const MIN_SCALE: f32 = 0.01;
const MAX_SCALE: f32 = 100.0;
/// Smallest side a scaled or matched item keeps (world units).
const MIN_SIDE: f32 = 4.0;
/// Font sizes a scaled text label can have (world units), as `item_update` clamps them.
const MIN_FONT_SIZE: f32 = 4.0;
const MAX_FONT_SIZE: f32 = 1000.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PlaceCommand {
    Next(PlaceNext),
    Scale(PlaceScale),
    MatchSize(PlaceMatchSize),
}

impl PlaceCommand {
    pub fn board(&self) -> BoardId {
        match self {
            PlaceCommand::Next(next) => next.board,
            PlaceCommand::Scale(scale) => scale.board,
            PlaceCommand::MatchSize(matching) => matching.board,
        }
    }

    /// The existing items the command moves or resizes (stamped `edited`). `next` only creates.
    pub fn items(&self) -> &[Id] {
        match self {
            PlaceCommand::Next(_) => &[],
            PlaceCommand::Scale(scale) => &scale.items,
            PlaceCommand::MatchSize(matching) => &matching.items,
        }
    }
}

/// Creates an empty item of the same kind and size next to `item` (Shift+Enter on a selected item), and with
/// `connect` an arrow from `item` to the new one (Ctrl+Enter). A card stacked in a wall gets its new sibling right
/// below it in the same wall when `direction` is `below`. When the spot is taken, the new item goes further along.
/// A board card creates a new board. Kinds that only exist with outside content (images, GIFs, videos, files,
/// links, image stacks, swatches, fonts, audio, pen paths) are refused: duplicate them instead. Returns the new
/// item (and board, and link).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlaceNext {
    pub board: BoardId,
    /// The item the new one goes next to; it gives the kind, size and style.
    pub item: Id,
    #[serde(default)]
    pub direction: Direction,
    /// Also draw an arrow from `item` to the new item.
    #[serde(default)]
    pub connect: bool,
}

/// Where a new item goes relative to its source.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// To the right, top edges lined up.
    #[default]
    Right,
    /// Below, left edges lined up. In a wall: the next card in the stack.
    Below,
}

/// Scales items together (dragging a corner of the box around a multi-selection): each item's size, and its
/// distance from `anchor`, is multiplied by `scale`. Text labels scale their font and pen paths their points;
/// notes keep a height that fits their text; cards stacked in a wall keep the size their wall gives them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlaceScale {
    pub board: BoardId,
    pub items: Vec<Id>,
    /// 0.01–100. 2 doubles everything, 0.5 halves it.
    pub scale: f32,
    /// The world point that stays where it is, usually the corner opposite the one dragged.
    pub anchor: V2,
}

/// Gives items the same width, height or both (context menu Same width / Same height / Same size), taken from the
/// largest, the smallest or the first item. Each item keeps its top-left corner. Images keep their aspect ratio,
/// text labels scale their font, and notes and walls keep a height that fits their content. Cards stacked in a
/// wall are left out (their wall sets their width); at least two other items are needed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlaceMatchSize {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub dimension: Dimension,
    #[serde(default)]
    pub to: SizeSource,
}

/// Which side `place_match_size` makes equal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    Width,
    Height,
    /// Width and height, each taken on its own.
    Both,
}

/// Whose size the other items take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SizeSource {
    #[default]
    Largest,
    Smallest,
    /// The first item in `items` (in the app, the first one selected).
    First,
}

/// How an item of a kind resizes (DR4.4). The canvas's resize handles and [`PlaceScale`] / [`PlaceMatchSize`]
/// follow the same rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResizeRule {
    /// Width and height change freely (Shift on a handle keeps the aspect ratio).
    Free,
    /// The aspect ratio stays unless forced (Shift on a handle frees it): images, GIFs, videos.
    KeepAspect,
    /// Resizing scales the content, so the aspect ratio always stays: text labels scale their font.
    ScalesContent,
    /// Only the width is set; the height follows the content: a note's text, a wall's cards.
    WidthOnly,
}

/// The resize rule of a kind.
pub fn resize_rule(kind: &ItemKind) -> ResizeRule {
    match kind {
        ItemKind::Note { .. } | ItemKind::Wall { .. } | ItemKind::Ticket(_) => ResizeRule::WidthOnly,
        // A kanban's height follows its tallest column.
        ItemKind::Kanban(_) => ResizeRule::WidthOnly,
        ItemKind::Text { .. } => ResizeRule::ScalesContent,
        ItemKind::Media { .. } | ItemKind::ImageStack(_) => ResizeRule::KeepAspect,
        ItemKind::Scene { .. }
        | ItemKind::Rect { .. }
        | ItemKind::Ellipse
        | ItemKind::Polygon(_)
        | ItemKind::Icon(_)
        | ItemKind::Group(_)
        | ItemKind::Path { .. }
        | ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::FramePreview(_)
        | ItemKind::Page(_)
        | ItemKind::Bookmark(_)
        | ItemKind::Map(_)
        | ItemKind::File(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Todo(_)
        | ItemKind::Table(_)
        | ItemKind::Drawing(_)
        | ItemKind::Comment(_)
        | ItemKind::GuideStep(_)
        | ItemKind::Frame(_)
        | ItemKind::FreeWall(_)
        | ItemKind::Zone(_)
        | ItemKind::Audio(_) => ResizeRule::Free,
    }
}

/// Applies a place command made at `stamp`. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &PlaceCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    match command {
        PlaceCommand::Next(next) => self::next(ws, next, stamp),
        PlaceCommand::Scale(scale) => self::scale(doc_mut(ws, scale.board)?, scale),
        PlaceCommand::MatchSize(matching) => match_size(doc_mut(ws, matching.board)?, matching),
    }
}

// ------------------------------------------------------------------ next

fn next(ws: &mut Workspace, next: &PlaceNext, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let doc = doc(ws, next.board)?;
    let source = item(doc, next.item)?.clone();
    let wall_slot = wall_slot_below(doc, &source, next.direction);
    let center = match wall_slot {
        Some(_) => source.transform.pos,
        None => free_spot_beside(doc, &source, next.direction),
    };
    let mut outcome = match &source.kind {
        ItemKind::BoardRef { board } => next_board(ws, next.board, *board, center)?,
        other => {
            let mut kind = blank_like(other)?;
            kinds::prepare_new(&mut kind, stamp)?;
            let doc = doc_mut(ws, next.board)?;
            let id = doc.add_item(kind, center, source.transform.size);
            if let Some(created) = doc.item_mut(id) {
                created.style = source.style;
            }
            Outcome { items: vec![id], ..Default::default() }
        }
    };
    let new_item = outcome.items[0];
    let doc = doc_mut(ws, next.board)?;
    if let Some((wall_id, index)) = wall_slot {
        wall::insert(doc, wall_id, new_item, index);
    } else if matches!(source.kind, ItemKind::Wall { .. }) {
        wall::layout(doc);
    }
    if next.connect
        && let Some(link) = doc.add_link(next.item, new_item)
    {
        outcome.links.push(link);
    }
    Ok(outcome)
}

/// A new board of the same kind as `source_board` (a folder's neighbour is a board: folders are not created any
/// more), with its card centred at `center` on `parent`.
fn next_board(ws: &mut Workspace, parent: BoardId, source_board: BoardId, center: V2) -> Result<Outcome, CommandError> {
    let kind = ws.board(source_board).map_or(BoardKind::Board, |board| board.kind);
    let kind = if kind == BoardKind::Folder { BoardKind::Board } else { kind };
    let name = match kind {
        BoardKind::Board | BoardKind::Folder => "New board",
        BoardKind::Design => "New design space",
        BoardKind::Pages => return Err(CommandError("documents have no canvas to place boards on".to_owned())),
    };
    let Some(board) = ws.add_child(parent, name, kind, center) else {
        return Err(CommandError(format!("board {parent} does not exist")));
    };
    let card = doc(ws, parent)?.items.iter().find(|item| item.kind == ItemKind::BoardRef { board }).map(|item| item.id);
    let Some(card) = card else { return Err(CommandError(format!("board {board} has no card"))) };
    Ok(Outcome { boards: vec![board], items: vec![card], ..Default::default() })
}

/// The wall and index right below `source`, when it is stacked in a wall and the new item goes below it.
fn wall_slot_below(doc: &Document, source: &Item, direction: Direction) -> Option<(Id, usize)> {
    let wall_id = source.parent.filter(|_| direction == Direction::Below)?;
    let index = wall::children(doc, wall_id).iter().position(|id| *id == source.id)?;
    Some((wall_id, index + 1))
}

/// Center of the first free spot beside `source` (or beside its wall, for a stacked card) in `direction`.
fn free_spot_beside(doc: &Document, source: &Item, direction: Direction) -> V2 {
    let size = source.transform.size;
    let reference = source.parent.and_then(|wall_id| doc.item(wall_id)).map_or(source.transform.aabb(), |wall_item| {
        let wall_box = wall_item.transform.aabb();
        let card_box = source.transform.aabb();
        Aabb { min: v2(wall_box.min.x, card_box.min.y), max: v2(wall_box.max.x, card_box.min.y + size.y) }
    });
    let side = match direction {
        Direction::Right => Side::Right,
        Direction::Below => Side::Below,
    };
    free_spot_near(doc, reference, size, side)
}

/// Center of the first spot for an item of `size` beside `reference` on `side`, [`NEXT_GAP`] away, that overlaps no
/// item outside a wall. Right and left line up top edges, below and above line up left edges. When the spot is
/// taken the item slides along the same side past whatever is in the way, [`NEXT_GAP`] beyond it, until it is free:
/// however many items there are, the answer overlaps none of them.
pub fn free_spot_near(doc: &Document, reference: Aabb, size: V2, side: Side) -> V2 {
    let mut top_left = match side {
        Side::Right => v2(reference.max.x + NEXT_GAP, reference.min.y),
        Side::Below => v2(reference.min.x, reference.max.y + NEXT_GAP),
        Side::Left => v2(reference.min.x - NEXT_GAP - size.x, reference.min.y),
        Side::Above => v2(reference.min.x, reference.min.y - NEXT_GAP - size.y),
    };
    let taken: Vec<Aabb> =
        doc.items.iter().filter(|item| item.parent.is_none()).map(|item| item.transform.aabb()).collect();
    // Each pass moves past one box that was in the way and never back, so a box is passed at most once.
    for _ in 0..=taken.len() {
        let candidate = Aabb { min: top_left, max: top_left + size };
        let Some(blocker) = taken.iter().find(|other| overlaps(other, &candidate)) else { break };
        top_left = past(blocker, top_left, size, side);
    }
    top_left + size * 0.5
}

/// `top_left` slid along `side` until a box of `size` clears `blocker` by [`NEXT_GAP`].
fn past(blocker: &Aabb, top_left: V2, size: V2, side: Side) -> V2 {
    match side {
        Side::Right => v2(blocker.max.x + NEXT_GAP, top_left.y),
        Side::Below => v2(top_left.x, blocker.max.y + NEXT_GAP),
        Side::Left => v2(blocker.min.x - NEXT_GAP - size.x, top_left.y),
        Side::Above => v2(top_left.x, blocker.min.y - NEXT_GAP - size.y),
    }
}

/// [`free_spot_near`] for the item `near` on `doc`, which is where agents ask for a spot (`items_create`,
/// `item_create` with `near`, `place_find_space`). Refuses an item that isn't on the board and a size that isn't
/// positive and finite, so a bad request is an error and not a spot nobody can use.
pub fn free_spot_beside_item(doc: &Document, near: Id, size: V2, side: Side) -> Result<V2, CommandError> {
    let is_usable = |side_length: f32| side_length.is_finite() && side_length > 0.0;
    if !is_usable(size.x) || !is_usable(size.y) {
        return Err(CommandError("size must be positive".to_owned()));
    }
    let Some(reference) = doc.item(near) else {
        return Err(CommandError(format!("item {near} does not exist on this board")));
    };
    Ok(free_spot_near(doc, doc.transform_at(reference, 0.0).aabb(), size, side))
}

/// Which side of an item a new one goes on (`items_create`, `place_find_space`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// To the right, top edges lined up.
    #[default]
    Right,
    /// Below, left edges lined up.
    Below,
    /// To the left, top edges lined up.
    Left,
    /// Above, left edges lined up.
    Above,
}

/// Boxes that share area (touching edges don't count, so items lined up with a gap of 0 aren't "taken").
fn overlaps(a: &Aabb, b: &Aabb) -> bool {
    a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y
}

/// An empty item of the same kind as `kind`, or an error for kinds that need outside content.
fn blank_like(kind: &ItemKind) -> Result<ItemKind, CommandError> {
    let blank = match kind {
        ItemKind::Note { .. } => ItemKind::Note { text: String::new() },
        // The same placeholder texts the canvas tools give a new scene and a new label.
        ItemKind::Scene { .. } => ItemKind::Scene { title: "New scene".into(), body: String::new() },
        ItemKind::Text { font_size, .. } => ItemKind::Text { text: "Text".into(), font_size: *font_size },
        ItemKind::Rect { radius } => ItemKind::Rect { radius: *radius },
        ItemKind::Ellipse => ItemKind::Ellipse,
        ItemKind::Wall { .. } => ItemKind::Wall { title: String::new() },
        ItemKind::Page(_) => ItemKind::Page(Default::default()),
        ItemKind::Map(_) => ItemKind::Map(Default::default()),
        ItemKind::Todo(_) => ItemKind::Todo(Default::default()),
        ItemKind::Table(_) => ItemKind::Table(Default::default()),
        ItemKind::Kanban(_) => ItemKind::Kanban(Default::default()),
        ItemKind::Ticket(_) => ItemKind::Ticket(Default::default()),
        ItemKind::Drawing(_) => ItemKind::Drawing(Default::default()),
        ItemKind::Comment(_) => ItemKind::Comment(Default::default()),
        ItemKind::Frame(frame) => ItemKind::Frame(frame.clone()),
        // Walls in sequence (DR7.1.6): the next one keeps the header look, not the title or the collapse.
        ItemKind::FreeWall(wall) => ItemKind::FreeWall(crate::kinds::FreeWall {
            header: wall.header,
            header_color: wall.header_color,
            ..Default::default()
        }),
        ItemKind::Zone(_) => ItemKind::Zone(Default::default()),
        ItemKind::Polygon(polygon) => ItemKind::Polygon(polygon.clone()),
        ItemKind::Icon(icon) => ItemKind::Icon(icon.clone()),
        // The next step of the same guide (a step card's "Add a step" also renumbers the later steps).
        ItemKind::GuideStep(step) => ItemKind::GuideStep(crate::kinds::GuideStep {
            guide: step.guide,
            guide_name: step.guide_name.clone(),
            number: step.number + 1,
            ..Default::default()
        }),
        ItemKind::BoardRef { .. }
        | ItemKind::BoardShortcut { .. }
        | ItemKind::FramePreview(_)
        | ItemKind::Group(_)
        | ItemKind::Path { .. }
        | ItemKind::Media { .. }
        | ItemKind::Bookmark(_)
        | ItemKind::File(_)
        | ItemKind::ImageStack(_)
        | ItemKind::Swatch(_)
        | ItemKind::Font(_)
        | ItemKind::Audio(_) => {
            let label = kind.label();
            let message = format!("a new {label} needs its content; duplicate it instead (items_duplicate)");
            return Err(CommandError(message));
        }
    };
    Ok(blank)
}

// ------------------------------------------------------------------ scale

fn scale(doc: &mut Document, request: &PlaceScale) -> Result<Outcome, CommandError> {
    if !(MIN_SCALE..=MAX_SCALE).contains(&request.scale) {
        return Err(CommandError(format!("scale must be between {MIN_SCALE} and {MAX_SCALE}")));
    }
    if !(request.anchor.x.is_finite() && request.anchor.y.is_finite()) {
        return Err(CommandError("anchor must be a finite point".into()));
    }
    let free = free_items(doc, &request.items)?;
    if free.is_empty() {
        return Err(CommandError("scale needs items that aren't stacked in a wall".into()));
    }
    let factor = request.scale;
    let mut has_wall = false;
    for id in free {
        let Some(item) = doc.item(id) else { continue };
        let pos = doc.transform_at(item, 0.0).pos;
        has_wall |= matches!(item.kind, ItemKind::Wall { .. });
        let new_pos = request.anchor + (pos - request.anchor) * factor;
        // ponytail: like `arrange_align`, the base transform (time 0) moves; animated items get a key at 0.
        doc.set_prop(id, Prop::X, new_pos.x, 0.0, false);
        doc.set_prop(id, Prop::Y, new_pos.y, 0.0, false);
        let Some(item) = doc.item_mut(id) else { continue };
        let old_size = item.transform.size;
        item.transform.size = (old_size * factor).max(v2(MIN_SIDE, MIN_SIDE));
        scale_content(item, v2(factor, factor));
    }
    if has_wall {
        wall::layout(doc);
    }
    Ok(Outcome::default())
}

/// Scales what is drawn inside a resized item by `factor` per axis: a pen path's points, a text label's font.
fn scale_content(item: &mut Item, factor: V2) {
    match &mut item.kind {
        ItemKind::Path { points, .. } => {
            for point in points.iter_mut() {
                point.p = v2(point.p.x * factor.x, point.p.y * factor.y);
                point.handle = v2(point.handle.x * factor.x, point.handle.y * factor.y);
            }
        }
        ItemKind::Text { font_size, .. } => *font_size = (*font_size * factor.y).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
        // ponytail: drawings keep their strokes' size; scale them here once DR5.17 stores strokes in local units.
        _ => {}
    }
}

/// The requested items that aren't stacked in a wall, in request order. Every id must exist.
fn free_items(doc: &Document, items: &[Id]) -> Result<Vec<Id>, CommandError> {
    if let Some(missing) = items.iter().find(|id| doc.item(**id).is_none()) {
        return Err(CommandError(format!("item {missing} does not exist on this board")));
    }
    let mut seen = HashSet::new();
    let is_free = |id: &&Id| doc.item(**id).is_some_and(|item| item.parent.is_none());
    Ok(items.iter().filter(is_free).copied().filter(|id| seen.insert(*id)).collect())
}

// ------------------------------------------------------------------ match size

fn match_size(doc: &mut Document, request: &PlaceMatchSize) -> Result<Outcome, CommandError> {
    let free = free_items(doc, &request.items)?;
    if free.len() < 2 {
        return Err(CommandError("matching sizes needs two or more items that aren't stacked in a wall".into()));
    }
    let sizes: Vec<V2> = free.iter().filter_map(|id| doc.item(*id)).map(|item| item.transform.size).collect();
    let target = target_size(&sizes, request.to);
    let mut has_wall = false;
    for id in free {
        let Some(item) = doc.item_mut(id) else { continue };
        has_wall |= matches!(item.kind, ItemKind::Wall { .. });
        let old = item.transform;
        let size = matched_size(resize_rule(&item.kind), old.size, target, request.dimension);
        let top_left = old.pos - old.size * 0.5;
        item.transform.size = size;
        item.transform.pos = top_left + size * 0.5;
        let factor = v2(size.x / old.size.x.max(1e-3), size.y / old.size.y.max(1e-3));
        scale_content(item, factor);
    }
    if has_wall {
        wall::layout(doc);
    }
    Ok(Outcome::default())
}

/// The width and height the items take, each picked on its own from `sizes` (never empty).
fn target_size(sizes: &[V2], to: SizeSource) -> V2 {
    let first = sizes[0];
    match to {
        SizeSource::First => first,
        SizeSource::Largest => sizes.iter().fold(first, |best, size| best.max(*size)),
        SizeSource::Smallest => sizes.iter().fold(first, |best, size| best.min(*size)),
    }
}

/// The size an item of `rule` and size `size` gets when its `dimension` takes `target`'s.
fn matched_size(rule: ResizeRule, size: V2, target: V2, dimension: Dimension) -> V2 {
    let wanted = match dimension {
        Dimension::Width => v2(target.x, size.y),
        Dimension::Height => v2(size.x, target.y),
        Dimension::Both => target,
    };
    let ratio = size.x / size.y.max(1e-3);
    let matched = match rule {
        ResizeRule::Free => wanted,
        ResizeRule::WidthOnly => v2(wanted.x, size.y),
        // A kept aspect follows the width, unless only the height was asked for.
        ResizeRule::KeepAspect | ResizeRule::ScalesContent => match dimension {
            Dimension::Height => v2(wanted.y * ratio, wanted.y),
            Dimension::Width | Dimension::Both => v2(wanted.x, wanted.x / ratio.max(1e-3)),
        },
    };
    matched.max(v2(MIN_SIDE, MIN_SIDE))
}

// ------------------------------------------------------------------ helpers

fn doc(ws: &Workspace, board: BoardId) -> Result<&Document, CommandError> {
    ws.board(board).map(|found| &found.doc).ok_or_else(|| CommandError(format!("board {board} does not exist")))
}

fn doc_mut(ws: &mut Workspace, board: BoardId) -> Result<&mut Document, CommandError> {
    let found = ws.board_mut(board).map(|found| &mut found.doc);
    found.ok_or_else(|| CommandError(format!("board {board} does not exist")))
}

fn item(doc: &Document, id: Id) -> Result<&Item, CommandError> {
    doc.item(id).ok_or_else(|| CommandError(format!("item {id} does not exist on this board")))
}

#[cfg(test)]
mod tests;
