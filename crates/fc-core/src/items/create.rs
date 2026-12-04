//! Creating many items in one call (DR16.5.2), for agents that build a board from an idea: a wall with its cards,
//! a row of notes, a mind map with its links. One command, so one undo step.
//!
//! Each item goes through the same checks and follow-ups as `item_create` (it is applied as one), and each link as
//! `link_create`. A part that fails is reported in the outcome's `skipped` with its reason and the rest is applied;
//! when nothing at all could be created, the call fails and nothing changes.
//!
//! Items refer to each other by a `key` the call gives them, so a card can go into a wall made earlier in the same
//! call and a link can join two new items. The keys come back in the outcome's `names`.
//!
//! The call can also arrange what it made ([`NewLayout`]): a mind map, a flow chart or a masonry of pictures is one
//! call, not a create and a layout.

use crate::arrange::{ArrangeCommand, ItemsLayout, LayoutShape, SequenceOrder};
use crate::author::Stamp;
use crate::command::{self, Command, CommandError, ItemCreate, ItemUpdate, LinkCreate, Outcome, Skipped, SkippedPart};
use crate::math::V2;
use crate::model::{Id, ItemKind};
use crate::origin::Origin;
use crate::place::{self, Side};
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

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
    /// Arrange the items of this call once they and their links exist (a mind map is `tree`, a flow chart `flow`,
    /// a mood board of pictures `masonry`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<NewLayout>,
}

/// One item of an [`ItemsCreate`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NewItem {
    /// A name for this item within the call, used by later `wall`, `near`, `links` and `layout` entries, and
    /// returned in `names`. Each key once.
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
    /// Text under the item. Every kind has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    /// Where the item's content came from, shown as "From …" or as a credit line (author, site, licence). Only
    /// what a tool or the user gave you: never an invented author or licence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
}

/// An arrow of an [`ItemsCreate`], drawn after its items.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NewLink {
    pub from: ItemRef,
    pub to: ItemRef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// How an [`ItemsCreate`] arranges what it made: the same layouts as `arrange_layout`, applied to the items of the
/// call that aren't stacked in a wall, in the order the call lists them. Items given a `pos` are arranged too.
/// A layout that can't be applied (fewer than two such items, an unknown `center`) is listed in `skipped` and the
/// items stay where they were placed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NewLayout {
    pub shape: LayoutShape,
    /// Space between items, world units (default 16).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f32>,
    /// Grid and masonry: the number of columns, 1–200. Default: about the square root of the item count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<u32>,
    /// Masonry: the width every item takes, world units (24–4000). Default: the median width of the items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_width: Option<f32>,
    /// Orbit: the item the others circle around. Tree: the root of the mind map. An id, or the key of an item of
    /// this call. Default: the first item laid out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<ItemRef>,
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
            ItemRef::Key(key) => names
                .get(key)
                .copied()
                .ok_or_else(|| format!("no item with key \"{key}\" before this one")),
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
            Err(reason) => outcome.skipped.push(Skipped {
                part: SkippedPart::Item,
                index,
                key: entry.key.clone(),
                reason,
            }),
        }
    }
    for (index, link) in create.links.iter().enumerate() {
        match create_link(ws, create.board, link, &outcome.names, stamp) {
            Ok(id) => outcome.links.push(id),
            Err(reason) => outcome.skipped.push(Skipped {
                part: SkippedPart::Link,
                index,
                key: None,
                reason,
            }),
        }
    }
    if let Some(layout) = &create.layout
        && !outcome.items.is_empty()
        && let Err(reason) = lay_out(ws, create.board, layout, &outcome, stamp)
    {
        outcome.skipped.push(Skipped {
            part: SkippedPart::Layout,
            index: 0,
            key: None,
            reason,
        });
    }
    if outcome.items.is_empty() && outcome.links.is_empty() {
        let reasons: Vec<String> = outcome.skipped.iter().map(describe).collect();
        return Err(CommandError(format!("nothing was created: {}", reasons.join("; "))));
    }
    Ok(outcome)
}

/// Creates one entry as an `item_create`, after resolving its keys and finding its spot, then gives it its caption
/// and credit as an `item_update`. A bad credit is refused before anything is created.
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
    let origin = entry
        .origin
        .as_ref()
        .map(Origin::checked)
        .transpose()
        .map_err(|error| error.0)?;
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
    let item = created
        .items
        .first()
        .copied()
        .ok_or_else(|| "the item was not created".to_owned())?;
    if entry.caption.is_some() || origin.is_some() {
        let details = ItemUpdate {
            board,
            item,
            caption: entry.caption.clone(),
            origin: origin.map(Some),
            ..Default::default()
        };
        command::apply(ws, &Command::ItemUpdate(details), stamp).map_err(|error| error.0)?;
    }
    Ok(item)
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
    let doc = &ws
        .board(board)
        .ok_or_else(|| format!("board {board} does not exist"))?
        .doc;
    let size = entry.size.unwrap_or_else(|| command::default_size(&entry.kind));
    place::free_spot_beside_item(doc, anchor, size, entry.side)
        .map(Some)
        .map_err(|error| error.0)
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
    let link_create = LinkCreate {
        board,
        from,
        to,
        label: link.label.clone(),
    };
    let created = command::apply(ws, &Command::LinkCreate(link_create), stamp).map_err(|error| error.0)?;
    created
        .links
        .first()
        .copied()
        .ok_or_else(|| format!("items {from} and {to} are already linked"))
}

/// Arranges the call's items that aren't stacked in a wall, in the order the call made them, as `arrange_layout`.
fn lay_out(
    ws: &mut Workspace,
    board: BoardId,
    layout: &NewLayout,
    outcome: &Outcome,
    stamp: &Stamp,
) -> Result<(), String> {
    let doc = &ws
        .board(board)
        .ok_or_else(|| format!("board {board} does not exist"))?
        .doc;
    let stacked: HashSet<Id> = doc
        .items
        .iter()
        .filter(|item| item.parent.is_some())
        .map(|item| item.id)
        .collect();
    let items: Vec<Id> = outcome
        .items
        .iter()
        .copied()
        .filter(|id| !stacked.contains(id))
        .collect();
    let center = layout
        .center
        .as_ref()
        .map(|center| center.resolve(&outcome.names))
        .transpose()?;
    let arrange = ItemsLayout {
        board,
        items,
        shape: layout.shape,
        gap: layout.gap,
        columns: layout.columns,
        column_width: layout.column_width,
        center,
        order: SequenceOrder::List,
    };
    command::apply(ws, &Command::Arrange(ArrangeCommand::Layout(arrange)), stamp)
        .map(drop)
        .map_err(|error| error.0)
}

fn describe(skipped: &Skipped) -> String {
    let part = match skipped.part {
        SkippedPart::Item => "item",
        SkippedPart::Link => "link",
        SkippedPart::Layout => "layout",
    };
    format!("{part} {}: {}", skipped.index, skipped.reason)
}

#[cfg(test)]
mod tests;
