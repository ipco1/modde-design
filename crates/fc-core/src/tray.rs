//! The Unsorted tray of a board (DR7.3): items that belong to the board but have no place on its canvas yet.
//!
//! Items arrive when they are dropped on a board card or moved with "Move to board" without a point
//! (`board_move_items` without `at`), when the user sends a selection there ([`TraySend`], DR7.3.3), and later from
//! the web clipper and phone capture (DR15). Placing one ([`TrayPlace`], dragging it out of the tray panel, DR7.3.2)
//! gives it a position.
//!
//! The tray lives in the board's [`Document`] (`Document::tray`), so it is saved, undone and copied with the board.
//! An item keeps its id while it goes in and out of the tray, so links come back with it: a link with an item end
//! in the tray waits in [`Tray::links`] until every item it joins is on the canvas again. A wall goes with its cards
//! and an item with the drawings stuck to it. Board cards never go to the tray (the project tree reads them off the
//! canvas); a move without a point drops them at a free spot instead.
//!
//! Canvas code never sees tray items: they aren't in `Document::items`. Commands that edit an item address items on
//! the canvas, so a tray item is placed before it is edited.
//!
//! Deleting an entry ([`TrayDelete`], DR7.3) needs no placing first: it goes to the project's trash like any delete,
//! and a restore puts it back in the tray. A synced copy in the tray keeps following its group (`items/sync.rs`
//! writes the group's content on tray items too), so placing it never brings stale content.
//!
//! [`TrayCommand`] is wrapped by `Command::Tray` and serialized as `{"type": "tray", "op": "send", ...}`; the MCP
//! tool of an op is `tray_<op>` (`tray_send`, `tray_place`, `tray_delete`). `tray_read` lists the tray.

use crate::author::Stamp;
use crate::command::{CommandError, Outcome, free_spot};
use crate::items::Clip;
use crate::items::clip::{self, BoardCards, OutsideWall};
use crate::link::Link;
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind};
use crate::trash::{TrashedItem, TrashedItems};
use crate::wall;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Gap between items placed side by side from the tray (world units), on the 4 px grid.
const PLACE_GAP: f32 = 24.0;

/// A board's Unsorted tray.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Tray {
    /// In arrival order (oldest first). Positions are only kept relative to the items that arrived with them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Item>,
    /// Links with at least one item end in the tray. Their other end is in the tray or on the canvas.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Link>,
}

impl Tray {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty() && self.links.is_empty()
    }

    /// The items the tray panel lists and counts (DR7.3.1): those not stacked in a tray wall and not stuck to
    /// another tray item, oldest first.
    pub fn entries(&self) -> impl Iterator<Item = &Item> {
        let in_tray: HashSet<Id> = self.items.iter().map(|item| item.id).collect();
        self.items.iter().filter(move |item| !is_follower(item, &in_tray))
    }

    /// How many entries the tray holds.
    pub fn count(&self) -> usize {
        self.entries().count()
    }
}

/// Whether an item goes with another tray item: a card stacked in a wall, or a drawing stuck to an item.
fn is_follower(item: &Item, in_tray: &HashSet<Id>) -> bool {
    let is_stacked = item.parent.is_some_and(|wall_id| in_tray.contains(&wall_id));
    let is_stuck = match &item.kind {
        ItemKind::Drawing(drawing) => drawing.attached_to.is_some_and(|target| in_tray.contains(&target)),
        _ => false,
    };
    is_stacked || is_stuck
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TrayCommand {
    Send(TraySend),
    Place(TrayPlace),
    Delete(TrayDelete),
}

impl TrayCommand {
    pub fn board(&self) -> BoardId {
        match self {
            TrayCommand::Send(send) => send.board,
            TrayCommand::Place(place) => place.board,
            TrayCommand::Delete(delete) => delete.board,
        }
    }

    /// Items whose place the command changes.
    pub fn items(&self) -> &[Id] {
        match self {
            TrayCommand::Send(send) => &send.items,
            TrayCommand::Place(place) => &place.items,
            TrayCommand::Delete(delete) => &delete.items,
        }
    }
}

/// Takes items off the canvas into the board's Unsorted tray ("Send to tray" on a selection, DR7.3.3). Cards in a
/// sent wall and drawings stuck to a sent item go too; a card sent without its wall leaves the wall. Links to the
/// items wait in the tray until they are placed again. Locked items and board cards can't be sent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TraySend {
    pub board: BoardId,
    pub items: Vec<Id>,
}

/// Puts tray items on the canvas (dragging an entry out of the tray panel, DR7.3.2). The first item's center lands
/// at `at` and the others follow to its right, in the order given; each brings its wall cards and stuck drawings.
/// Returns the placed items in `items`, in the order given.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrayPlace {
    pub board: BoardId,
    /// Ids from `tray_read`.
    pub items: Vec<Id>,
    /// Center of the first placed item (world units). Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
}

/// Deletes tray items without placing them first (an entry's "Delete" in the tray panel). They go to the project's
/// trash like any delete, with the cards stacked in a deleted wall, the drawings stuck to them and the links that
/// waited for them; `trash_restore` puts them back in this tray, and undo works. Returns the deleted items in `items`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrayDelete {
    pub board: BoardId,
    /// Ids from `tray_read`.
    pub items: Vec<Id>,
}

/// Reads a board's Unsorted tray (`tray_read`, the tray panel).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrayRead {
    pub board: BoardId,
}

/// Applies a tray command made at `stamp`. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &TrayCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    match command {
        TrayCommand::Send(request) => send(ws, request),
        TrayCommand::Place(request) => place(ws, request),
        TrayCommand::Delete(request) => delete(ws, request, stamp),
    }
}

fn send(ws: &mut Workspace, request: &TraySend) -> Result<Outcome, CommandError> {
    let doc = doc_mut(ws, request.board)?;
    if request.items.is_empty() {
        return error("no items to send to the tray");
    }
    let by_id: HashMap<Id, &Item> = doc.items.iter().map(|item| (item.id, item)).collect();
    for id in &request.items {
        let Some(item) = by_id.get(id) else {
            return error(format!("item {id} does not exist on board {}", request.board));
        };
        if item.is_locked {
            return error(format!("item {id} is locked; unlock it first (items_lock)"));
        }
        if matches!(item.kind, ItemKind::BoardRef { .. }) {
            return error(format!("item {id} is a board card, which can't go to the tray; move its board instead"));
        }
    }
    let moved = take(doc, &request.items);
    Ok(Outcome { items: moved, ..Default::default() })
}

/// Moves `ids` and their followers from the canvas into the tray, with every link that touches them. Board cards are
/// left where they are. Returns the moved ids, in board order. Re-stacks the walls.
pub(crate) fn take(doc: &mut Document, ids: &[Id]) -> Vec<Id> {
    let moving = clip::with_followers(doc, ids, BoardCards::Skip);
    let is_moving: HashSet<Id> = moving.iter().copied().collect();
    let (moved, stays): (Vec<Item>, Vec<Item>) =
        std::mem::take(&mut doc.items).into_iter().partition(|item| is_moving.contains(&item.id));
    doc.items = stays;
    for mut item in moved {
        // A card sent without its wall leaves it.
        if item.parent.is_some_and(|wall_id| !is_moving.contains(&wall_id)) {
            item.parent = None;
        }
        doc.tray.items.push(item);
    }
    let is_moved_end = |end: &crate::link::Endpoint| end.item_id().is_some_and(|id| is_moving.contains(&id));
    let touches_moved = |link: &Link| is_moved_end(&link.from) || is_moved_end(&link.to);
    let (to_tray, kept): (Vec<Link>, Vec<Link>) = std::mem::take(&mut doc.links).into_iter().partition(touches_moved);
    doc.links = kept;
    doc.tray.links.extend(to_tray);
    wall::layout(doc);
    moving
}

/// Adds copies of a clip's items to the tray with fresh ids, as if they had arrived together (a move to another
/// board without a point, an item restored from the trash whose place is gone). Board cards in the clip are put on
/// the canvas at a free spot instead. Returns the new ids in clip order.
pub fn add_clip(doc: &mut Document, clip: &Clip) -> Vec<Id> {
    let offset = match clip.top_left() {
        Some(top_left) => free_spot(doc) - top_left,
        None => V2::ZERO,
    };
    let (pasted, _) = clip.paste(doc, offset, OutsideWall::Leave);
    let is_pasted: HashSet<Id> = pasted.iter().copied().collect();
    let to_tray: Vec<Id> = doc
        .items
        .iter()
        .filter(|item| is_pasted.contains(&item.id) && !matches!(item.kind, ItemKind::BoardRef { .. }))
        .map(|item| item.id)
        .collect();
    take(doc, &to_tray);
    pasted
}

fn place(ws: &mut Workspace, request: &TrayPlace) -> Result<Outcome, CommandError> {
    let doc = doc_mut(ws, request.board)?;
    if request.items.is_empty() {
        return error("no tray items to place");
    }
    let in_tray: HashSet<Id> = doc.tray.items.iter().map(|item| item.id).collect();
    if let Some(missing) = request.items.iter().find(|id| !in_tray.contains(id)) {
        return error(format!("item {missing} is not in the tray of board {}", request.board));
    }
    let mut next_left: Option<f32> = None;
    let start = free_spot(doc);
    let mut placed = Vec::new();
    for id in &request.items {
        // Placed already as another requested item's follower.
        if !doc.tray.items.iter().any(|item| item.id == *id) {
            continue;
        }
        let group = with_tray_followers(&doc.tray, [*id]);
        let leader = doc.tray.items.iter().find(|item| item.id == *id).expect("checked above").transform;
        let size = leader.size;
        let center = place_center(request.at, start, next_left, size);
        next_left = Some(center.x + size.x * 0.5 + PLACE_GAP);
        let offset = center - leader.pos;
        bring_out(doc, &group, *id, offset);
        placed.push(*id);
    }
    restore_links(doc);
    wall::layout(doc);
    Ok(Outcome { items: placed, ..Default::default() })
}

/// Takes the requested entries, with their followers and the links that waited for them, out of the tray and puts
/// them in the project's trash as one entry.
fn delete(ws: &mut Workspace, request: &TrayDelete, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let doc = doc_mut(ws, request.board)?;
    if request.items.is_empty() {
        return error("no tray items to delete");
    }
    let in_tray: HashSet<Id> = doc.tray.items.iter().map(|item| item.id).collect();
    if let Some(missing) = request.items.iter().find(|id| !in_tray.contains(id)) {
        return error(format!("item {missing} is not in the tray of board {}", request.board));
    }
    let doomed = with_tray_followers(&doc.tray, request.items.iter().copied());
    let mut items = Vec::with_capacity(doomed.len());
    let mut kept = Vec::with_capacity(doc.tray.items.len() - doomed.len());
    for (index, item) in std::mem::take(&mut doc.tray.items).into_iter().enumerate() {
        if doomed.contains(&item.id) {
            items.push(TrashedItem { index, item });
        } else {
            kept.push(item);
        }
    }
    doc.tray.items = kept;
    // A link that waited for a deleted item goes with it; the trash keeps it for a restore.
    let is_doomed_end = |end: &crate::link::Endpoint| end.item_id().is_some_and(|id| doomed.contains(&id));
    let touches_doomed = |link: &Link| is_doomed_end(&link.from) || is_doomed_end(&link.to);
    let all_links = std::mem::take(&mut doc.tray.links);
    let (links, waiting): (Vec<Link>, Vec<Link>) = all_links.into_iter().partition(touches_doomed);
    doc.tray.links = waiting;
    let deleted: Vec<Id> = items.iter().map(|trashed| trashed.item.id).collect();
    let trashed = TrashedItems { items, links, ..TrashedItems::default() };
    crate::trash::trash_tray_items(ws, request.board, trashed, stamp);
    Ok(Outcome { items: deleted, ..Default::default() })
}

/// Center of the next placed item of `size`: at `at` (or top-aligned at the free spot `start`) for the first one,
/// then each one to the right of the last, from `next_left` on, on the same row.
fn place_center(at: Option<V2>, start: V2, next_left: Option<f32>, size: V2) -> V2 {
    let Some(left) = next_left else { return at.unwrap_or(start + size * 0.5) };
    let row_y = match at {
        Some(at) => at.y,
        None => start.y + size.y * 0.5,
    };
    v2(left + size.x * 0.5, row_y)
}

/// `leaders` and the tray items that go with them: the cards stacked in them and the drawings stuck to any of them.
/// One pass over the tray, however many leaders.
fn with_tray_followers(tray: &Tray, leaders: impl IntoIterator<Item = Id>) -> HashSet<Id> {
    let mut group: HashSet<Id> = leaders.into_iter().collect();
    let walls = group.clone();
    for item in &tray.items {
        if item.parent.is_some_and(|wall| walls.contains(&wall)) {
            group.insert(item.id);
        }
    }
    for item in &tray.items {
        if let ItemKind::Drawing(drawing) = &item.kind
            && drawing.attached_to.is_some_and(|target| group.contains(&target))
        {
            group.insert(item.id);
        }
    }
    group
}

/// Moves `group` from the tray to the top of the canvas, shifted by `offset`. The leader leaves a tray wall it was
/// stacked in.
fn bring_out(doc: &mut Document, group: &HashSet<Id>, leader: Id, offset: V2) {
    let (out, stays): (Vec<Item>, Vec<Item>) =
        std::mem::take(&mut doc.tray.items).into_iter().partition(|item| group.contains(&item.id));
    doc.tray.items = stays;
    for mut item in out {
        item.transform.pos = item.transform.pos + offset;
        if item.id == leader {
            item.parent = None;
        }
        doc.items.push(item);
    }
}

/// Moves back to the canvas every tray link whose item ends are all on the canvas.
fn restore_links(doc: &mut Document) {
    let on_canvas: HashSet<Id> = doc.items.iter().map(|item| item.id).collect();
    let is_placed_end = |end: &crate::link::Endpoint| end.item_id().is_none_or(|id| on_canvas.contains(&id));
    let is_ready = |link: &Link| is_placed_end(&link.from) && is_placed_end(&link.to);
    let (ready, waiting): (Vec<Link>, Vec<Link>) = std::mem::take(&mut doc.tray.links).into_iter().partition(is_ready);
    doc.tray.links = waiting;
    doc.links.extend(ready);
}

fn doc_mut(ws: &mut Workspace, board: BoardId) -> Result<&mut Document, CommandError> {
    let found = ws.board_mut(board).map(|found| &mut found.doc);
    found.ok_or_else(|| CommandError(format!("board {board} does not exist")))
}

fn error<T>(message: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(message.into()))
}

#[cfg(test)]
mod tests;
