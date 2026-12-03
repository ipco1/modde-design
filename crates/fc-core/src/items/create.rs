//! Creating many items in one call (DR16.5.2), for agents that build a board from an idea: a wall with its cards,
//! a row of notes, a mind map with its links. One command, so one undo step.
//!
//! Each item goes through the same checks and follow-ups as `item_create` (it is applied as one), and each link as
//! `link_create`. A part that fails is reported in the outcome's `skipped` with its reason and the rest is applied;
//! when nothing at all could be created, the call fails and nothing changes.
//!
//! Items refer to each other by a `key` the call gives them, so a card can go into a wall made earlier in the same
//! call and a link can join two new items. The keys come back in the outcome's `names`.

use crate::author::Stamp;
use crate::command::{self, Command, CommandError, ItemCreate, LinkCreate, Outcome, Skipped, SkippedPart};
use crate::math::{Aabb, V2};
use crate::model::{Id, ItemKind};
use crate::place::{self, Side};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Items one `items_create` call accepts. More would make one undo step too heavy to keep.
// ponytail: 500 covers a large mood board built at once; no spec gives a number.
pub const MAX_BATCH_ITEMS: usize = 500;
/// Links one `items_create` call accepts.
pub const MAX_BATCH_LINKS: usize = 1_000;

/// Adds many items to a board in one call, and links between them: a wall with its cards, a row of notes, a mind
/// map. Each item takes what `item_create` takes, plus a `key` other entries can point at. An item without `pos` or
/// `wall` goes in the first free spot beside `near` (or beside the previous such item of this call, or right of the
/// board's content for the first), without overlapping anything. Items that fail are listed in `skipped` with their
/// reason and the rest are created; the result's `names` maps each key to its new id. One undo step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsCreate {
    pub board: BoardId,
    /// The items, created in this order (at most 500).
    pub items: Vec<NewItem>,
    /// Arrows to draw once the items exist (at most 1000).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<NewLink>,
}

/// One item of an [`ItemsCreate`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NewItem {
    /// A name for this item within the call, used by later `wall`, `near` and `links` entries, and returned in
    /// `names`. Each key once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub kind: ItemKind,
    /// Center of the item. Leave out to place it automatically (see `near`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pos: Option<V2>,
    /// Default depends on the kind (e.g. note 220×120, wall 288×120).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<V2>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Stack the item in this wall: an existing wall's id or the key of a wall made earlier in this call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wall: Option<ItemRef>,
    /// Position inside `wall` (0 = top). Default: end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    /// Without `pos` or `wall`: the item to place this one beside (an id, or the key of an earlier item).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near: Option<ItemRef>,
    /// Which side of `near` (or of the previous placed item). Default: right.
    #[serde(default)]
    pub side: Side,
}

/// An arrow of an [`ItemsCreate`], drawn after its items.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NewLink {
    pub from: ItemRef,
    pub to: ItemRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// An item already on the board (its id) or one made earlier in the same call (its key).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ItemRef {
    Id(Id),
    Key(String),
}

impl ItemRef {
    fn resolve(&self, names: &BTreeMap<String, Id>) -> Result<Id, String> {
        match self {
            ItemRef::Id(id) => Ok(*id),
            ItemRef::Key(key) => names.get(key).copied().ok_or_else(|| format!("no item with key \"{key}\" before this one")),
        }
    }
}

pub(crate) fn apply(ws: &mut Workspace, create: &ItemsCreate, stamp: &Stamp) -> Result<Outcome, CommandError> {
    if ws.board(create.board).is_none() {
        return Err(CommandError(format!("board {} does not exist", create.board)));
    }
    if create.items.len() > MAX_BATCH_ITEMS || create.links.len() > MAX_BATCH_LINKS {
        let message = format!("one call creates at most {MAX_BATCH_ITEMS} items and {MAX_BATCH_LINKS} links");
        return Err(CommandError(message));
    }
    if create.items.is_empty() && create.links.is_empty() {
        return Err(CommandError("nothing to create: items and links are empty".into()));
    }
    let mut outcome = Outcome::default();
    let mut previous_placed: Option<Id> = None;
    for (index, entry) in create.items.iter().enumerate() {
        match create_item(ws, create.board, entry, previous_placed, &outcome.names, stamp) {
            Ok(id) => {
                outcome.items.push(id);
                if let Some(key) = &entry.key {
                    outcome.names.insert(key.clone(), id);
                }
                if entry.wall.is_none() {
                    previous_placed = Some(id);
                }
            }
            Err(reason) => outcome.skipped.push(Skipped { part: SkippedPart::Item, index, key: entry.key.clone(), reason }),
        }
    }
    for (index, link) in create.links.iter().enumerate() {
        match create_link(ws, create.board, link, &outcome.names, stamp) {
            Ok(id) => outcome.links.push(id),
            Err(reason) => outcome.skipped.push(Skipped { part: SkippedPart::Link, index, key: None, reason }),
        }
    }
    if outcome.items.is_empty() && outcome.links.is_empty() {
        let reasons: Vec<String> = outcome.skipped.iter().map(describe).collect();
        return Err(CommandError(format!("nothing was created: {}", reasons.join("; "))));
    }
    Ok(outcome)
}

/// Creates one entry as an `item_create`, after resolving its keys and finding its spot.
fn create_item(
    ws: &mut Workspace,
    board: BoardId,
    entry: &NewItem,
    previous_placed: Option<Id>,
    names: &BTreeMap<String, Id>,
    stamp: &Stamp,
) -> Result<Id, String> {
    if let Some(key) = &entry.key
        && names.contains_key(key)
    {
        return Err(format!("the key \"{key}\" is used by an earlier item"));
    }
    let wall = entry.wall.as_ref().map(|wall| wall.resolve(names)).transpose()?;
    let pos = match (entry.pos, wall) {
        (Some(pos), _) => Some(pos),
        (None, Some(_)) => None,
        (None, None) => automatic_spot(ws, board, entry, previous_placed, names)?,
    };
    let item_create = ItemCreate {
        board,
        kind: entry.kind.clone(),
        pos,
        size: entry.size,
        name: entry.name.clone(),
        wall,
        index: entry.index,
    };
    let created = command::apply(ws, &Command::ItemCreate(item_create), stamp).map_err(|error| error.0)?;
    created.items.first().copied().ok_or_else(|| "the item was not created".to_owned())
}

/// The centre of the first free spot beside the entry's `near` item (or the previous placed one) on its side.
/// `None` without either: `item_create` then puts it right of the board's content.
fn automatic_spot(
    ws: &Workspace,
    board: BoardId,
    entry: &NewItem,
    previous_placed: Option<Id>,
    names: &BTreeMap<String, Id>,
) -> Result<Option<V2>, String> {
    let anchor = match &entry.near {
        Some(near) => near.resolve(names)?,
        None => match previous_placed {
            Some(previous) => previous,
            None => return Ok(None),
        },
    };
    let doc = &ws.board(board).ok_or_else(|| format!("board {board} does not exist"))?.doc;
    let Some(anchor_item) = doc.item(anchor) else { return Err(format!("item {anchor} does not exist on this board")) };
    let reference: Aabb = doc.transform_at(anchor_item, 0.0).aabb();
    let size = entry.size.unwrap_or_else(|| command::default_size(&entry.kind));
    Ok(Some(place::free_spot_near(doc, reference, size, entry.side)))
}

fn create_link(
    ws: &mut Workspace,
    board: BoardId,
    link: &NewLink,
    names: &BTreeMap<String, Id>,
    stamp: &Stamp,
) -> Result<Id, String> {
    let from = link.from.resolve(names)?;
    let to = link.to.resolve(names)?;
    let link_create = LinkCreate { board, from, to, label: link.label.clone() };
    let created = command::apply(ws, &Command::LinkCreate(link_create), stamp).map_err(|error| error.0)?;
    created.links.first().copied().ok_or_else(|| format!("items {from} and {to} are already linked"))
}

fn describe(skipped: &Skipped) -> String {
    let part = match skipped.part {
        SkippedPart::Item => "item",
        SkippedPart::Link => "link",
    };
    format!("{part} {}: {}", skipped.index, skipped.reason)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::Author;
    use crate::items::ItemsCommand;
    use crate::journal::{Journal, TransactionKey};
    use crate::math::v2;
    use crate::wall;

    fn user() -> Stamp {
        Stamp::new(Author::User, 0)
    }

    fn note(text: &str) -> NewItem {
        NewItem {
            key: None,
            kind: ItemKind::Note { text: text.into() },
            pos: None,
            size: Some(v2(100.0, 40.0)),
            name: None,
            wall: None,
            index: None,
            near: None,
            side: Side::Right,
        }
    }

    fn keyed(key: &str, mut item: NewItem) -> NewItem {
        item.key = Some(key.into());
        item
    }

    fn run(ws: &mut Workspace, create: ItemsCreate) -> Result<Outcome, CommandError> {
        command::apply(ws, &Command::Items(ItemsCommand::Create(create)), &user())
    }

    fn board() -> (Workspace, BoardId) {
        let mut ws = Workspace::default();
        let board = ws.add_project("Manor");
        (ws, board)
    }

    #[test]
    fn a_wall_and_its_cards_are_made_in_one_call() {
        let (mut ws, board) = board();
        let wall_entry = NewItem { kind: ItemKind::Wall { title: "Mood".into() }, size: None, ..note("") };
        let mut first = note("fog");
        first.wall = Some(ItemRef::Key("mood".into()));
        let mut second = note("candles");
        second.wall = Some(ItemRef::Key("mood".into()));
        let create = ItemsCreate { board, items: vec![keyed("mood", wall_entry), first, second], links: Vec::new() };
        let outcome = run(&mut ws, create).unwrap();
        assert_eq!(outcome.items.len(), 3);
        assert!(outcome.skipped.is_empty());
        let wall_id = outcome.names["mood"];
        let doc = &ws.board(board).unwrap().doc;
        assert_eq!(wall::children(doc, wall_id), vec![outcome.items[1], outcome.items[2]]);
    }

    #[test]
    fn a_bad_item_is_skipped_with_its_reason_and_the_rest_is_made() {
        let (mut ws, board) = board();
        let mut bad = note("lost");
        bad.wall = Some(ItemRef::Key("nowhere".into()));
        let links = vec![
            NewLink { from: ItemRef::Key("a".into()), to: ItemRef::Key("b".into()), label: None },
            NewLink { from: ItemRef::Key("a".into()), to: ItemRef::Key("ghost".into()), label: None },
        ];
        let create = ItemsCreate { board, items: vec![keyed("a", note("a")), bad, keyed("b", note("b"))], links };
        let outcome = run(&mut ws, create).unwrap();
        assert_eq!(outcome.items.len(), 2);
        assert_eq!(outcome.links.len(), 1);
        assert_eq!(outcome.skipped.len(), 2);
        assert_eq!((outcome.skipped[0].part, outcome.skipped[0].index), (SkippedPart::Item, 1));
        assert!(outcome.skipped[0].reason.contains("nowhere"), "{:?}", outcome.skipped);
        assert_eq!((outcome.skipped[1].part, outcome.skipped[1].index), (SkippedPart::Link, 1));
    }

    #[test]
    fn a_call_where_nothing_can_be_made_fails_and_changes_nothing() {
        let (mut ws, board) = board();
        let before = ws.clone();
        let mut bad = note("x");
        bad.wall = Some(ItemRef::Id(999));
        assert!(run(&mut ws, ItemsCreate { board, items: vec![bad], links: Vec::new() }).is_err());
        assert_eq!(ws, before);
    }

    #[test]
    fn items_without_a_position_go_beside_near_without_overlapping() {
        let (mut ws, board) = board();
        let anchor = run(&mut ws, ItemsCreate { board, items: vec![NewItem { pos: Some(V2::ZERO), ..note("hub") }], links: Vec::new() })
            .unwrap()
            .items[0];
        // Something already sits right of the anchor: the first new note has to go past it.
        let blocker = NewItem { pos: Some(v2(50.0 + place::NEXT_GAP + 50.0, 0.0)), ..note("blocker") };
        run(&mut ws, ItemsCreate { board, items: vec![blocker], links: Vec::new() }).unwrap();
        let near = |text| NewItem { near: Some(ItemRef::Id(anchor)), ..note(text) };
        let below = NewItem { near: Some(ItemRef::Id(anchor)), side: Side::Below, ..note("under") };
        let outcome = run(&mut ws, ItemsCreate { board, items: vec![near("one"), near("two"), below], links: Vec::new() }).unwrap();
        let doc = &ws.board(board).unwrap().doc;
        let boxes: Vec<Aabb> = doc.items.iter().map(|item| item.transform.aabb()).collect();
        for (a, first) in boxes.iter().enumerate() {
            for second in &boxes[a + 1..] {
                let overlaps = first.min.x < second.max.x && first.max.x > second.min.x && first.min.y < second.max.y && first.max.y > second.min.y;
                assert!(!overlaps, "{first:?} overlaps {second:?}");
            }
        }
        let pos = |id| doc.item(id).unwrap().transform.pos;
        assert_eq!(pos(outcome.items[0]).y, 0.0, "beside, top edges lined up");
        assert!(pos(outcome.items[0]).x > 100.0 && pos(outcome.items[1]).x > pos(outcome.items[0]).x);
        assert_eq!(pos(outcome.items[2]), v2(0.0, 40.0 + place::NEXT_GAP));
    }

    #[test]
    fn items_without_near_make_a_row_after_the_content() {
        let (mut ws, board) = board();
        let outcome = run(&mut ws, ItemsCreate { board, items: vec![note("a"), note("b"), note("c")], links: Vec::new() }).unwrap();
        let doc = &ws.board(board).unwrap().doc;
        let pos: Vec<V2> = outcome.items.iter().map(|id| doc.item(*id).unwrap().transform.pos).collect();
        assert_eq!(pos[1].y, pos[0].y);
        assert_eq!(pos[2].x - pos[1].x, 100.0 + place::NEXT_GAP);
    }

    #[test]
    fn the_whole_batch_is_one_undo_step() {
        let (mut ws, board) = board();
        let mut journal = Journal::new(&ws);
        let links = vec![NewLink { from: ItemRef::Key("a".into()), to: ItemRef::Key("b".into()), label: None }];
        let create = ItemsCreate { board, items: vec![keyed("a", note("a")), keyed("b", note("b"))], links };
        let cmd = Command::Items(ItemsCommand::Create(create));
        journal.apply(&mut ws, &cmd, &user(), TransactionKey::Gesture).unwrap();
        journal.settle(&ws);
        assert_eq!(ws.board(board).unwrap().doc.items.len(), 2);
        journal.undo(&mut ws);
        // Ids aren't handed out again after an undo, so the board's id counter may differ; its content may not.
        let doc = &ws.board(board).unwrap().doc;
        assert!(doc.items.is_empty() && doc.links.is_empty());
    }
}
