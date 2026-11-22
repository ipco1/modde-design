//! Edits to a board as a whole: its settings (DR2.2.3–DR2.2.5, DR2.6), moving items to another board
//! (DR2.2.7 dropping cards on a board card, DR4.3.5 "Move to board") and duplicating a board with everything inside
//! (DR2.3.4, the project tree's "Duplicate").
//!
//! [`BoardCommand`] is wrapped by `Command::Board` and serialized as `{"type": "board", "op": "update", ...}`.
//! The MCP tool of an op is `board_<op>` (`board_update`, `board_move_items`, `board_duplicate`). To add an edit: a variant here, its
//! arms in [`apply`] and [`BoardCommand::board`], and its tool in `fc-mcp/src/tools/board.rs`.

use crate::author::Stamp;
use crate::board_settings::{self, BoardUpdate};
use crate::command::{CommandError, Outcome, free_spot};
use crate::link::Endpoint;
use crate::math::V2;
use crate::model::{Document, Id, Item, ItemKind};
use crate::motion::Prop;
use crate::wall;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BoardCommand {
    Update(BoardUpdate),
    MoveItems(BoardMoveItems),
    Duplicate(BoardDuplicate),
}

impl BoardCommand {
    /// The board the command changes. Moved items end up on `to`, so that is the board of a move.
    pub fn board(&self) -> BoardId {
        match self {
            BoardCommand::Update(update) => update.board,
            BoardCommand::MoveItems(move_items) => move_items.to,
            BoardCommand::Duplicate(duplicate) => duplicate.board,
        }
    }
}

/// Moves items from one board to another (dropping cards on a board card, "Move to board" in the context menu).
/// Cards in a moved wall and drawings stuck to a moved item go with it, and so do the links between moved items;
/// other links to them are removed. A moved board card moves its board inside `to`.
///
/// The items get new ids on `to`: `items` in the outcome holds them in the order given, then the cards and
/// drawings that followed; `links` holds the moved links. Locked items can't be moved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardMoveItems {
    /// The board the items are on now.
    pub from: BoardId,
    pub items: Vec<Id>,
    /// The board they move to.
    pub to: BoardId,
    /// Center of the moved items on `to` (world units). Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
}

/// Duplicates a board and every board inside it, with their items and links (the project tree's "Duplicate").
/// The copy is named "<name> copy" and its card lands next to the original's card on the same parent board. Cards
/// in the copies open the copied boards; shortcuts to boards inside the copied tree point at the copies too.
/// Projects (top-level boards) are duplicated with the project commands instead.
///
/// `boards` in the outcome holds the new boards, the copy of `board` first; `items` holds the new card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardDuplicate {
    pub board: BoardId,
    /// Center of the new card on the parent board (world units). Default: right of the original card.
    #[serde(default)]
    pub at: Option<V2>,
}

/// Gap between a board card and the card of its duplicate (world units), on the 4 px grid.
const DUPLICATE_GAP: f32 = 24.0;
/// Boards deeper than this inside the duplicated one aren't copied (a guard against a corrupt file's cycles).
const MAX_DUPLICATE_DEPTH: usize = 64;

/// Applies a board command made at `stamp`. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &BoardCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    match command {
        BoardCommand::Update(update) => board_settings::board_update(ws, update),
        BoardCommand::MoveItems(move_items) => self::move_items(ws, move_items, stamp),
        BoardCommand::Duplicate(duplicate) => self::duplicate(ws, duplicate, stamp),
    }
}

/// Refuses a shortcut (DR2.4) to a board that doesn't exist. Checked when the shortcut card is created.
pub(crate) fn check_shortcut_target(ws: &Workspace, board: BoardId) -> Result<(), CommandError> {
    match ws.board(board) {
        Some(_) => Ok(()),
        None => error(format!("board {board} does not exist, so a shortcut can't point at it")),
    }
}

fn duplicate(ws: &mut Workspace, request: &BoardDuplicate, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let Some(original) = ws.board(request.board) else {
        return error(format!("board {} does not exist", request.board));
    };
    let Some(parent) = original.parent else {
        return error("a project is duplicated with the project commands, not board_duplicate");
    };
    let parent_doc = doc(ws, parent)?;
    let is_original_card = |item: &&Item| item.kind == (ItemKind::BoardRef { board: request.board });
    let Some(original_card) = parent_doc.items.iter().find(is_original_card) else {
        return error(format!("board {} has no card on its parent board", request.board));
    };
    let original_card = original_card.clone();

    let subtree = subtree(ws, request.board);
    let new_ids: HashMap<BoardId, BoardId> = subtree.iter().map(|board| (*board, ws.alloc_id())).collect();
    for board in &subtree {
        let Some(mut copy) = ws.board(*board).cloned() else { continue };
        copy.id = new_ids[board];
        copy.parent = match copy.parent {
            _ if *board == request.board => Some(parent),
            Some(old_parent) => Some(new_ids.get(&old_parent).copied().unwrap_or(old_parent)),
            None => None,
        };
        if *board == request.board {
            copy.name = format!("{} copy", copy.name);
        }
        copy.created = None;
        copy.changed = None;
        copy.project = None;
        for item in &mut copy.doc.items {
            if let ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board } = &mut item.kind
                && let Some(new_board) = new_ids.get(board)
            {
                *board = *new_board;
            }
        }
        ws.boards.insert(copy.id, copy);
    }

    let copy_root = new_ids[&request.board];
    let copy_name = ws.board(copy_root).map(|board| board.name.clone()).unwrap_or_default();
    let at = request.at.unwrap_or_else(|| {
        let offset = original_card.transform.size.x + DUPLICATE_GAP;
        original_card.transform.pos + crate::math::v2(offset, 0.0)
    });
    let parent_doc = doc_mut(ws, parent)?;
    let mut card = original_card;
    card.id = parent_doc.alloc_id();
    card.kind = ItemKind::BoardRef { board: copy_root };
    card.name = copy_name;
    card.parent = None;
    card.is_locked = false;
    card.synced = None;
    card.transform.pos = at;
    card.created = Some(stamp.clone());
    card.edited = Some(stamp.clone());
    let card_id = card.id;
    parent_doc.items.push(card);
    stamp_source(ws, parent, stamp);

    let mut boards = vec![copy_root];
    boards.extend(subtree.iter().filter(|board| **board != request.board).map(|board| new_ids[board]));
    Ok(Outcome { boards, items: vec![card_id], ..Default::default() })
}

/// `board` and every board inside it, parents before their children.
fn subtree(ws: &Workspace, board: BoardId) -> Vec<BoardId> {
    let mut all = vec![board];
    let mut is_seen: HashSet<BoardId> = HashSet::from([board]);
    let mut level = vec![board];
    for _ in 0..MAX_DUPLICATE_DEPTH {
        let next: Vec<BoardId> =
            level.iter().flat_map(|parent| ws.children(*parent)).filter(|child| is_seen.insert(*child)).collect();
        if next.is_empty() {
            break;
        }
        all.extend(&next);
        level = next;
    }
    all
}

fn move_items(ws: &mut Workspace, request: &BoardMoveItems, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let from_doc = doc(ws, request.from)?;
    doc(ws, request.to)?;
    if request.from == request.to {
        return error("the items are already on that board");
    }
    if request.items.is_empty() {
        return error("no items to move");
    }
    if let Some(missing) = request.items.iter().find(|id| from_doc.item(**id).is_none()) {
        return error(format!("item {missing} does not exist on board {}", request.from));
    }
    let moving = with_followers(from_doc, &request.items);
    let moved_boards = board_cards(from_doc, &moving);
    if let Some(board) = moved_boards.iter().find(|board| ws.is_descendant(request.to, **board)) {
        return error(format!("can't move board {board} into itself or one of its boards"));
    }

    let from_doc = doc(ws, request.from)?;
    let copies = Copies::of(from_doc, &moving);
    let target = doc(ws, request.to)?;
    let offset = match request.at {
        Some(at) => at - copies.center(),
        None => free_spot(target) - copies.top_left(),
    };
    let target = doc_mut(ws, request.to)?;
    let outcome = copies.paste(target, offset, stamp);
    wall::layout(target);

    let source = doc_mut(ws, request.from)?;
    source.remove(&moving);
    for item in source.items.iter_mut().filter(|item| item.parent.is_some_and(|wall| moving.contains(&wall))) {
        item.parent = None;
    }
    wall::layout(source);
    for board in moved_boards {
        if let Some(moved) = ws.board_mut(board) {
            moved.parent = Some(request.to);
        }
    }
    stamp_source(ws, request.from, stamp);
    Ok(outcome)
}

/// `items` plus what moves with them: the cards of moved walls and the drawings stuck to moved items, in that
/// order after `items`.
fn with_followers(doc: &Document, items: &[Id]) -> Vec<Id> {
    let mut is_moving: HashSet<Id> = HashSet::new();
    let mut all: Vec<Id> = items.iter().copied().filter(|id| is_moving.insert(*id)).collect();
    for item in &doc.items {
        let is_in_moved_wall = item.parent.is_some_and(|wall| is_moving.contains(&wall));
        if is_in_moved_wall && is_moving.insert(item.id) {
            all.push(item.id);
        }
    }
    for item in &doc.items {
        let ItemKind::Drawing(drawing) = &item.kind else { continue };
        let is_stuck_to_moved = drawing.attached_to.is_some_and(|target| is_moving.contains(&target));
        if is_stuck_to_moved && is_moving.insert(item.id) {
            all.push(item.id);
        }
    }
    all
}

/// The boards whose cards are among `items`.
fn board_cards(doc: &Document, items: &[Id]) -> Vec<BoardId> {
    let is_moving: HashSet<Id> = items.iter().copied().collect();
    let card_board = |item: &Item| match item.kind {
        ItemKind::BoardRef { board } if is_moving.contains(&item.id) => Some(board),
        _ => None,
    };
    doc.items.iter().filter_map(card_board).collect()
}

/// Copies of moving items, their animation tracks and the links between them, taken from the source board.
/// Like `items::Clip`, but a move carries board cards (a clip leaves them out, since a copy of a board's card would
/// point at the same board) and keeps the request's order for the outcome.
struct Copies {
    /// In the order of the move request (requested items, then followers).
    items: Vec<Item>,
    tracks: Vec<crate::motion::Track>,
    links: Vec<crate::link::Link>,
}

impl Copies {
    fn of(doc: &Document, moving: &[Id]) -> Copies {
        let by_id: HashMap<Id, &Item> = doc.items.iter().map(|item| (item.id, item)).collect();
        let is_moving: HashSet<Id> = moving.iter().copied().collect();
        let items = moving.iter().filter_map(|id| by_id.get(id).map(|item| (*item).clone())).collect();
        let tracks = doc.timeline.tracks.iter().filter(|track| is_moving.contains(&track.item)).cloned().collect();
        let ends_move = |end: &Endpoint| end.item_id().is_none_or(|item| is_moving.contains(&item));
        let touches_moving = |link: &&crate::link::Link| {
            [link.from, link.to].iter().any(|end| end.item_id().is_some_and(|item| is_moving.contains(&item)))
        };
        let links = doc
            .links
            .iter()
            .filter(touches_moving)
            .filter(|link| ends_move(&link.from) && ends_move(&link.to))
            .cloned()
            .collect();
        Copies { items, tracks, links }
    }

    /// Bounds of the copies that aren't stacked in a wall (a wall places its own cards).
    fn bounds(&self) -> (V2, V2) {
        let mut free = self.items.iter().filter(|item| item.parent.is_none()).map(|item| item.transform.aabb());
        let Some(first) = free.next() else { return (V2::ZERO, V2::ZERO) };
        free.fold((first.min, first.max), |(min, max), bounds| (min.min(bounds.min), max.max(bounds.max)))
    }

    fn center(&self) -> V2 {
        let (min, max) = self.bounds();
        (min + max) * 0.5
    }

    fn top_left(&self) -> V2 {
        self.bounds().0
    }

    /// Adds the copies to `doc`, shifted by `offset`, with new ids. Returns the new item and link ids.
    fn paste(self, doc: &mut Document, offset: V2, stamp: &Stamp) -> Outcome {
        let new_ids: HashMap<Id, Id> = self.items.iter().map(|item| (item.id, doc.alloc_id())).collect();
        let mut outcome = Outcome::default();
        for mut item in self.items {
            item.id = new_ids[&item.id];
            // A card whose wall stays behind leaves the wall.
            item.parent = item.parent.and_then(|wall| new_ids.get(&wall).copied());
            item.transform.pos = item.transform.pos + offset;
            if let ItemKind::Drawing(drawing) = &mut item.kind {
                drawing.attached_to = drawing.attached_to.and_then(|target| new_ids.get(&target).copied());
            }
            // Moving is an edit: the item keeps who created it.
            item.edited = Some(stamp.clone());
            outcome.items.push(item.id);
            doc.items.push(item);
        }
        for mut track in self.tracks {
            track.item = new_ids[&track.item];
            let shift = match track.prop {
                Prop::X => offset.x,
                Prop::Y => offset.y,
                _ => 0.0,
            };
            track.keys.iter_mut().for_each(|key| key.value += shift);
            doc.timeline.tracks.push(track);
        }
        for mut link in self.links {
            link.id = doc.alloc_id();
            link.from = moved_end(link.from, &new_ids, offset);
            link.to = moved_end(link.to, &new_ids, offset);
            link.waypoints.iter_mut().for_each(|point| *point = *point + offset);
            outcome.links.push(link.id);
            doc.links.push(link);
        }
        outcome
    }
}

/// A link end after the move: an item end points at the item's new id, a free point shifts with the items.
fn moved_end(end: Endpoint, new_ids: &HashMap<Id, Id>, offset: V2) -> Endpoint {
    match end {
        Endpoint::Item { item, anchor } => Endpoint::Item { item: new_ids.get(&item).copied().unwrap_or(item), anchor },
        Endpoint::Point { point } => Endpoint::Point { point: point + offset },
    }
}

/// The source board of a move changed too: stamp it and its project. `command::apply` stamps the target.
fn stamp_source(ws: &mut Workspace, board: BoardId, stamp: &Stamp) {
    let project = ws.project_of(board);
    for changed in [board, project] {
        if let Some(changed) = ws.board_mut(changed) {
            changed.changed = Some(stamp.clone());
        }
    }
}

fn doc(ws: &Workspace, board: BoardId) -> Result<&Document, CommandError> {
    ws.board(board).map(|found| &found.doc).ok_or_else(|| CommandError(format!("board {board} does not exist")))
}

fn doc_mut(ws: &mut Workspace, board: BoardId) -> Result<&mut Document, CommandError> {
    let found = ws.board_mut(board).map(|found| &mut found.doc);
    found.ok_or_else(|| CommandError(format!("board {board} does not exist")))
}

fn error<T>(message: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(message.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::Author;
    use crate::command::{Command, ItemCreate, LinkCreate, apply};
    use crate::math::v2;
    use crate::workspace::BoardKind;

    fn user() -> Stamp {
        Stamp::new(Author::User, 1_000)
    }

    fn run(ws: &mut Workspace, cmd: Command) -> Outcome {
        apply(ws, &cmd, &user()).unwrap_or_else(|e| panic!("{cmd:?}: {e}"))
    }

    fn create(ws: &mut Workspace, board: BoardId, kind: ItemKind, pos: V2, wall: Option<Id>) -> Id {
        let create = ItemCreate { board, kind, pos: Some(pos), size: None, name: None, wall, index: None };
        run(ws, Command::ItemCreate(create)).items[0]
    }

    fn move_items(from: BoardId, items: Vec<Id>, to: BoardId, at: Option<V2>) -> Command {
        Command::Board(BoardCommand::MoveItems(BoardMoveItems { from, items, to, at }))
    }

    /// A project with an empty child board.
    fn two_boards() -> (Workspace, BoardId, BoardId) {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let cellar = ws.add_child(project, "Cellar", BoardKind::Board, v2(-500.0, 0.0)).unwrap();
        (ws, project, cellar)
    }

    #[test]
    fn moved_items_take_their_wall_cards_and_shared_links_and_leave_other_links() {
        let (mut ws, project, cellar) = two_boards();
        let wall = create(&mut ws, project, ItemKind::Wall { title: "Fog".into() }, V2::ZERO, None);
        let card = create(&mut ws, project, ItemKind::Note { text: "in wall".into() }, V2::ZERO, Some(wall));
        let note = create(&mut ws, project, ItemKind::Note { text: "loose".into() }, v2(600.0, 0.0), None);
        let stays = create(&mut ws, project, ItemKind::Note { text: "stays".into() }, v2(900.0, 0.0), None);
        run(&mut ws, Command::LinkCreate(LinkCreate { board: project, from: wall, to: note, label: None }));
        run(&mut ws, Command::LinkCreate(LinkCreate { board: project, from: note, to: stays, label: None }));

        let outcome = run(&mut ws, move_items(project, vec![wall, note], cellar, Some(v2(0.0, 0.0))));

        assert_eq!(outcome.items.len(), 3, "the wall, the note, then the wall's card");
        assert_eq!(outcome.links.len(), 1, "only the link between moved items");
        let source = &ws.board(project).unwrap().doc;
        assert!([wall, card, note].iter().all(|id| source.item(*id).is_none()));
        assert!(source.links.is_empty(), "the link to the item left behind is gone");
        let target = &ws.board(cellar).unwrap().doc;
        let (new_wall, new_card) = (outcome.items[0], outcome.items[2]);
        assert_eq!(wall::children(target, new_wall), vec![new_card]);
        let link = &target.links[0];
        assert_eq!((link.from.item_id(), link.to.item_id()), (Some(new_wall), Some(outcome.items[1])));
    }

    #[test]
    fn moved_items_keep_their_created_stamp_and_land_at_the_given_center() {
        let (mut ws, project, cellar) = two_boards();
        let note = create(&mut ws, project, ItemKind::Note { text: "a".into() }, v2(100.0, 100.0), None);
        let created = ws.board(project).unwrap().doc.item(note).unwrap().created.clone();
        let later = Stamp::new(Author::User, 9_000);
        let cmd = move_items(project, vec![note], cellar, Some(v2(40.0, 40.0)));
        let moved = apply(&mut ws, &cmd, &later).unwrap().items[0];
        let item = ws.board(cellar).unwrap().doc.item(moved).unwrap().clone();
        assert_eq!(item.transform.pos, v2(40.0, 40.0));
        assert_eq!(item.created, created);
        assert_eq!(item.edited, Some(later.clone()));
        assert_eq!(ws.board(project).unwrap().changed, Some(later), "the source board changed too");
    }

    #[test]
    fn a_moved_board_card_moves_its_board_but_never_into_itself() {
        let (mut ws, project, cellar) = two_boards();
        let attic = ws.add_child(project, "Attic", BoardKind::Board, v2(500.0, 0.0)).unwrap();
        let card_of = |ws: &Workspace, board: BoardId| {
            let doc = &ws.board(project).unwrap().doc;
            doc.items.iter().find(|item| item.kind == ItemKind::BoardRef { board }).map(|item| item.id).unwrap()
        };
        let attic_card = card_of(&ws, attic);
        run(&mut ws, move_items(project, vec![attic_card], cellar, None));
        assert_eq!(ws.board(attic).unwrap().parent, Some(cellar));
        assert_eq!(ws.children(cellar), vec![attic]);

        let cellar_card = card_of(&ws, cellar);
        let into_itself = move_items(project, vec![cellar_card], attic, None);
        assert!(apply(&mut ws, &into_itself, &user()).is_err(), "attic is inside cellar now");
    }

    #[test]
    fn a_drawing_stuck_to_a_moved_item_moves_with_it_and_stays_stuck() {
        let (mut ws, project, cellar) = two_boards();
        let image = create(&mut ws, project, ItemKind::Rect { radius: 0.0 }, v2(100.0, 100.0), None);
        let sketch = crate::kinds::drawing::Drawing { attached_to: Some(image), ..Default::default() };
        let stuck = create(&mut ws, project, ItemKind::Drawing(sketch), v2(100.0, 100.0), None);
        let loose = crate::kinds::drawing::Drawing::default();
        let loose = create(&mut ws, project, ItemKind::Drawing(loose), v2(900.0, 900.0), None);

        let outcome = run(&mut ws, move_items(project, vec![image], cellar, None));

        assert_eq!(outcome.items.len(), 2, "the shape, then the drawing stuck to it");
        let source = &ws.board(project).unwrap().doc;
        assert!(source.item(image).is_none() && source.item(stuck).is_none());
        assert!(source.item(loose).is_some(), "a drawing stuck to nothing stays");
        let target = &ws.board(cellar).unwrap().doc;
        let moved = target.item(outcome.items[1]).unwrap();
        let ItemKind::Drawing(drawing) = &moved.kind else { panic!("{:?}", moved.kind) };
        assert_eq!(drawing.attached_to, Some(outcome.items[0]), "it sticks to the moved shape's new id");
    }

    #[test]
    fn moving_to_the_same_board_or_a_missing_item_is_refused() {
        let (mut ws, project, cellar) = two_boards();
        let note = create(&mut ws, project, ItemKind::Note { text: "a".into() }, V2::ZERO, None);
        assert!(apply(&mut ws, &move_items(project, vec![note], project, None), &user()).is_err());
        assert!(apply(&mut ws, &move_items(project, vec![999], cellar, None), &user()).is_err());
        assert!(apply(&mut ws, &move_items(project, vec![note], 999, None), &user()).is_err());
    }
    fn duplicate(board: BoardId) -> Command {
        Command::Board(BoardCommand::Duplicate(BoardDuplicate { board, at: None }))
    }

    #[test]
    fn duplicating_a_board_copies_its_subtree_with_cards_pointing_at_the_copies() {
        let (mut ws, project, cellar) = two_boards();
        let crypt = ws.add_child(cellar, "Crypt", BoardKind::Folder, V2::ZERO).unwrap();
        create(&mut ws, crypt, ItemKind::Note { text: "bones".into() }, V2::ZERO, None);
        create(&mut ws, cellar, ItemKind::BoardShortcut { board: crypt }, v2(400.0, 0.0), None);

        let outcome = run(&mut ws, duplicate(cellar));

        let [cellar_copy, crypt_copy] = outcome.boards[..] else { panic!("two boards: {:?}", outcome.boards) };
        assert_eq!(ws.board(cellar_copy).unwrap().name, "Cellar copy");
        assert_eq!(ws.board(cellar_copy).unwrap().parent, Some(project));
        assert_eq!(ws.board(crypt_copy).unwrap().parent, Some(cellar_copy));
        assert_eq!(ws.board(crypt_copy).unwrap().kind, BoardKind::Folder);
        assert_eq!(ws.children(project), vec![cellar, cellar_copy]);
        assert_eq!(ws.children(cellar_copy), vec![crypt_copy]);
        assert_eq!(ws.board(crypt_copy).unwrap().doc.items.len(), 1, "the note was copied");
        let copied_items = &ws.board(cellar_copy).unwrap().doc.items;
        assert!(copied_items.iter().any(|item| item.kind == ItemKind::BoardShortcut { board: crypt_copy }));
        assert_eq!(ws.children(cellar), vec![crypt], "the original is untouched");
        let card = ws.board(project).unwrap().doc.item(outcome.items[0]).unwrap();
        assert_eq!(card.name, "Cellar copy");
        assert!(card.created.is_some());
    }

    #[test]
    fn duplicating_is_one_undo_step_and_refuses_projects() {
        let (mut ws, project, cellar) = two_boards();
        let before = ws.clone();
        let mut journal = crate::journal::Journal::new(&ws);
        let key = crate::journal::TransactionKey::Gesture;
        journal.apply(&mut ws, &duplicate(cellar), &user(), key).unwrap();
        journal.settle(&ws);
        journal.undo(&mut ws);
        assert_eq!(ws.boards.len(), before.boards.len());
        assert!(apply(&mut ws, &duplicate(project), &user()).is_err());
        assert!(apply(&mut ws, &duplicate(999), &user()).is_err());
    }

    #[test]
    fn a_shortcut_needs_an_existing_board_and_reads_broken_after_a_delete() {
        let (mut ws, project, cellar) = two_boards();
        let missing = ItemCreate {
            board: project,
            kind: ItemKind::BoardShortcut { board: 999 },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        assert!(apply(&mut ws, &Command::ItemCreate(missing), &user()).is_err());
        let shortcut = create(&mut ws, project, ItemKind::BoardShortcut { board: cellar }, v2(800.0, 0.0), None);
        assert_eq!(ws.children(project), vec![cellar], "a shortcut doesn't make a child board");
        run(&mut ws, Command::BoardDelete(crate::command::BoardDelete { board: cellar }));
        let item = ws.board(project).unwrap().doc.item(shortcut).unwrap();
        assert_eq!(item.kind, ItemKind::BoardShortcut { board: cellar }, "the shortcut stays, pointing nowhere");
        assert!(ws.board(cellar).is_none());
    }
}
