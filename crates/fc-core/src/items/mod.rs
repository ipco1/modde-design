//! Edits to the common fields of several items at once (DR4): locking, pasting, pasting a style, synced copies, and
//! creating many items in one call (DR16.5.2).
//!
//! [`ItemsCommand`] is wrapped by `Command::Items` and serialized as `{"type": "items", "op": "lock", ...}`. The
//! MCP tool of an op is `items_<op>` (`items_lock`). To add an edit: a variant here, its arms in [`apply`],
//! [`ItemsCommand::board`] and [`ItemsCommand::items`], and its tool in `fc-mcp/src/tools/items.rs`.
//!
//! - [`create`]: many items and the links between them in one call (`items_create`).
//! - [`clip`]: copies of items that paste on any board keeping their relative positions (copy, cut, duplicate).
//! - [`paste_text`]: what a text pasted from another app becomes (a note, a link card, a map).
//! - [`sync`]: synced copies and how an edit reaches every copy.
//!
//! The locked rule lives here too: [`check_unlocked`] refuses any command that would move, resize, rotate or
//! delete a locked item (DR4.8). Its content stays editable.

pub mod clip;
pub mod create;
pub mod paste_text;
pub mod sync;
#[cfg(test)]
mod tests;

pub use clip::Clip;
pub use create::{ItemRef, ItemsCreate, NewItem, NewLayout, NewLink};

use crate::author::Stamp;
use crate::board::BoardCommand;
use crate::command::{Command, CommandError, ItemCreate, ItemsDuplicate, Outcome, default_size, free_spot};
use crate::kinds;
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind, Style};
use crate::wall;
use crate::workspace::{BoardId, Workspace};
use clip::OutsideWall;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Offset of a duplicate from its original when none is given (world units).
const DUPLICATE_OFFSET: f32 = 24.0;
/// Stroke widths a pasted style accepts (world units), as `item_style` clamps them.
const MAX_STROKE_WIDTH: f32 = 200.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ItemsCommand {
    Create(ItemsCreate),
    Lock(ItemsLock),
    Paste(ItemsPaste),
    PasteText(ItemsPasteText),
    PasteStyle(ItemsPasteStyle),
    DesignPaste(clip::design::DesignPaste),
    PasteProperties(clip::design::properties::PasteProperties),
    SyncedCopy(ItemsSyncedCopy),
    Unsync(ItemsUnsync),
    Sync(ItemsSync),
}

impl ItemsCommand {
    /// The board the command changes. A synced copy changes the board its copies land on.
    pub fn board(&self) -> BoardId {
        match self {
            ItemsCommand::Create(create) => create.board,
            ItemsCommand::Lock(lock) => lock.board,
            ItemsCommand::Paste(paste) => paste.board,
            ItemsCommand::PasteText(paste) => paste.board,
            ItemsCommand::PasteStyle(paste) => paste.board,
            ItemsCommand::DesignPaste(paste) => paste.board,
            ItemsCommand::PasteProperties(paste) => paste.board,
            ItemsCommand::SyncedCopy(copy) => copy.to.unwrap_or(copy.board),
            ItemsCommand::Unsync(unsync) => unsync.board,
            ItemsCommand::Sync(sync) => sync.board,
        }
    }

    /// The existing items the command changes (stamped `edited`). Items it creates come from its `Outcome`.
    pub fn items(&self) -> &[Id] {
        match self {
            ItemsCommand::Lock(lock) => &lock.items,
            ItemsCommand::PasteStyle(paste) => &paste.items,
            ItemsCommand::DesignPaste(paste) => paste.replacement_targets(),
            ItemsCommand::PasteProperties(paste) => &paste.items,
            ItemsCommand::Unsync(unsync) => &unsync.items,
            ItemsCommand::Sync(sync) => &sync.items,
            ItemsCommand::Create(_)
            | ItemsCommand::Paste(_)
            | ItemsCommand::PasteText(_)
            | ItemsCommand::SyncedCopy(_) => &[],
        }
    }
}

/// Locks or unlocks items (context menu Lock / Unlock, Ctrl+Shift+L). A locked item can't be moved, resized,
/// rotated or deleted until it is unlocked; its content stays editable.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsLock {
    pub board: BoardId,
    pub items: Vec<Id>,
    /// `true` locks, `false` unlocks.
    pub is_locked: bool,
}

/// Pastes copied items on a board (Ctrl+V after Ctrl+C or Ctrl+X, on this board or another). The items keep their
/// positions relative to each other, links between them come along, and they get new ids (in `items` of the
/// outcome, in the clip's order). Get a clip with `items_copy`. Board cards in the clip are skipped; labels the
/// board's project doesn't have are dropped; reactions are not copied and a pasted item is not a synced copy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsPaste {
    pub board: BoardId,
    pub clip: Clip,
    /// Center of the pasted items (the pointer in the app). Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
}

/// Pastes text copied in another app (Ctrl+V): a Google Maps link becomes a map card, any other web link a link
/// card (a YouTube or Vimeo link a web video), Markdown a formatted note and other text a note with exactly that
/// text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsPasteText {
    pub board: BoardId,
    pub text: String,
    /// Center of the new item. Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
}

/// Gives items the style of a copied item (Ctrl+Alt+V, context menu "Paste style"): fill, stroke, stroke width and
/// text colour. Read an item's `style` with `board_read`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsPasteStyle {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub style: Style,
}

/// Makes synced copies of items (context menu "Synced copy"): each copy shares its content (text, data, caption,
/// style) with its original, so editing either one changes both; position and size stay each copy's own. Cards
/// of a copied wall get synced copies too. Board cards and drawings can't be synced. Returns the copies' ids.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsSyncedCopy {
    /// The board the originals are on.
    pub board: BoardId,
    pub items: Vec<Id>,
    /// The board the copies go to. Default: the same board.
    #[serde(default)]
    pub to: Option<BoardId>,
    /// Center of the copies. Default: 24 right and down of the originals on the same board, or right of the
    /// existing content on another board.
    #[serde(default)]
    pub at: Option<V2>,
}

/// Breaks the sync of items (context menu "Break sync"): they keep their current content and stop following the
/// other copies. A copy left alone in its group stops being synced too.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsUnsync {
    pub board: BoardId,
    pub items: Vec<Id>,
}

/// Makes existing items synced copies of other items: `items[i]` joins the sync group of `with[i]` (a new group
/// when `with[i]` has none) and takes its content (text, data, caption, style); position and size stay its own. The
/// app uses it for "Make it a synced copy" after Ctrl+D. Items already synced with another group leave it. Board
/// cards and drawings can't be synced. `items` and `with` have the same length and no item is in both lists.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsSync {
    pub board: BoardId,
    /// The items that become synced copies.
    pub items: Vec<Id>,
    /// What each one becomes a copy of, in the same order.
    pub with: Vec<Id>,
}

/// Applies an items command made at `stamp`. On error nothing is changed.
pub(crate) fn apply(ws: &mut Workspace, command: &ItemsCommand, stamp: &Stamp) -> Result<Outcome, CommandError> {
    match command {
        ItemsCommand::Create(create) => create::apply(ws, create, stamp),
        ItemsCommand::Lock(lock) => set_locked(doc_mut(ws, lock.board)?, lock),
        ItemsCommand::Paste(paste_items) => paste(ws, paste_items, stamp),
        ItemsCommand::PasteText(paste) => self::paste_text(ws, paste, stamp),
        ItemsCommand::PasteStyle(paste) => paste_style(doc_mut(ws, paste.board)?, paste),
        ItemsCommand::DesignPaste(paste) => clip::design::paste(ws, paste, stamp),
        ItemsCommand::PasteProperties(paste) => clip::design::properties::paste(ws, paste),
        ItemsCommand::SyncedCopy(copy) => sync::synced_copy(ws, copy, stamp),
        ItemsCommand::Unsync(unsync) => sync::unsync(ws, unsync),
        ItemsCommand::Sync(sync) => sync::sync_with(ws, sync, stamp),
    }
}

/// After any command: the content it changed reaches the other synced copies (see [`sync`]).
pub(crate) fn propagate_synced(ws: &mut Workspace, cmd: &Command, stamp: &Stamp) {
    sync::propagate(ws, cmd, stamp);
}

fn set_locked(doc: &mut Document, lock: &ItemsLock) -> Result<Outcome, CommandError> {
    check_exist(doc, &lock.items)?;
    let targets: HashSet<Id> = lock.items.iter().copied().collect();
    for item in doc.items.iter_mut().filter(|item| targets.contains(&item.id)) {
        item.is_locked = lock.is_locked;
    }
    Ok(Outcome::default())
}

fn paste(ws: &mut Workspace, paste: &ItemsPaste, stamp: &Stamp) -> Result<Outcome, CommandError> {
    doc(ws, paste.board)?;
    check_point(paste.at)?;
    let clip = checked_clip(ws, paste.board, &paste.clip, stamp, false)?;
    let target = doc(ws, paste.board)?;
    let offset = match (paste.at, clip.center(), clip.top_left()) {
        (Some(at), Some(center), _) => at - center,
        (None, _, Some(top_left)) => free_spot(target) - top_left,
        _ => return Err(CommandError("nothing to paste: the clip has no items".into())),
    };
    let target = doc_mut(ws, paste.board)?;
    let (items, links) = clip.paste(target, offset, OutsideWall::Leave);
    wall::layout(target);
    Ok(Outcome { items, links, ..Default::default() })
}

/// The clip of a paste, checked like `item_create` checks a new item, without board cards, without labels the
/// target project lacks, and without reactions or sync groups.
fn checked_clip(
    ws: &Workspace, board: BoardId, clip: &Clip, stamp: &Stamp, allows_design_structure: bool,
) -> Result<Clip, CommandError> {
    let mut clip = clip.clone();
    clip.items.retain(|item| !matches!(item.kind, ItemKind::BoardRef { .. }));
    let mut seen = HashSet::new();
    if let Some(repeated) = clip.items.iter().find(|item| !seen.insert(item.id)) {
        return Err(CommandError(format!("the clip has item {} twice", repeated.id)));
    }
    let known_labels: HashSet<_> = ws.project_info(board).labels.iter().map(|label| label.id).collect();
    for item in &mut clip.items {
        let transform = &item.transform;
        let is_placed = transform.pos.x.is_finite() && transform.pos.y.is_finite();
        let is_sized = transform.size.x > 0.0 && transform.size.y > 0.0;
        if !(is_placed && is_sized && transform.size.x.is_finite() && transform.size.y.is_finite()) {
            return Err(CommandError(format!("item {} needs a finite position and a positive size", item.id)));
        }
        let as_new = ItemCreate {
            board,
            kind: item.kind.clone(),
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        crate::references::check(ws, &Command::ItemCreate(as_new))?;
        let is_design_structure = matches!(&item.kind, ItemKind::Frame(frame) if !frame.role.is_artboard())
            || matches!(item.kind, ItemKind::Group(_));
        if !(allows_design_structure && is_design_structure) {
            kinds::prepare_new(&mut item.kind, stamp)?;
        }
        item.labels.retain(|label| known_labels.contains(label));
        item.reactions.clear();
        item.synced = None;
    }
    Ok(clip)
}

fn paste_text(ws: &mut Workspace, paste: &ItemsPasteText, stamp: &Stamp) -> Result<Outcome, CommandError> {
    if paste.text.trim().is_empty() {
        return Err(CommandError("nothing to paste: the text is empty".into()));
    }
    check_point(paste.at)?;
    let mut kind = paste_text::kind_for_text(&paste.text);
    kinds::prepare_new(&mut kind, stamp)?;
    let doc = doc_mut(ws, paste.board)?;
    let size = default_size(&kind);
    let pos = paste.at.unwrap_or_else(|| free_spot(doc) + size * 0.5);
    let id = doc.add_item(kind, pos, size);
    Ok(Outcome { items: vec![id], ..Default::default() })
}

fn paste_style(doc: &mut Document, paste: &ItemsPasteStyle) -> Result<Outcome, CommandError> {
    check_exist(doc, &paste.items)?;
    let mut style = paste.style.clone();
    style.stroke_width = if style.stroke_width.is_finite() { style.stroke_width.clamp(0.0, MAX_STROKE_WIDTH) } else { 0.0 };
    let targets: HashSet<Id> = paste.items.iter().copied().collect();
    for item in doc.items.iter_mut().filter(|item| targets.contains(&item.id)) {
        item.style = style.clone();
    }
    Ok(Outcome::default())
}

/// Duplicates items on their board (Ctrl+D, `items_duplicate`), with the cards of duplicated walls, the drawings
/// stuck to them and the links between them. A card whose wall isn't duplicated stays in that wall. Copies keep
/// their labels, not their reactions, and are not synced copies (DR4.5.1). Board cards are skipped.
pub(crate) fn duplicate(doc: &mut Document, duplicate: &ItemsDuplicate) -> Result<Outcome, CommandError> {
    check_exist(doc, &duplicate.items)?;
    let mut clip = Clip::copy(doc, &duplicate.items);
    for item in &mut clip.items {
        item.name = format!("{} copy", item.name);
        item.reactions.clear();
        item.synced = None;
    }
    let offset = duplicate.offset.unwrap_or(v2(DUPLICATE_OFFSET, DUPLICATE_OFFSET));
    let originals: Vec<Id> = clip.items.iter().map(|item| item.id).collect();
    let (items, links) = clip.paste(doc, offset, OutsideWall::Keep);
    // In an auto layout the copy comes right after its original, as in Figma.
    let pairs: Vec<(Id, Id)> = originals.into_iter().zip(items.iter().copied()).collect();
    crate::auto_layout::seat_copies(doc, &pairs);
    wall::layout(doc);
    Ok(Outcome { items, links, ..Default::default() })
}

/// `items` plus the cards of the walls among them and the members of the groups among them: deleting a wall
/// deletes its cards (DR4.7), deleting a group its members (`kinds/group.rs`).
pub(crate) fn with_wall_contents(doc: &Document, items: &[Id]) -> Vec<Id> {
    let items = &crate::kinds::group::with_members(doc, items);
    let asked: HashSet<Id> = items.iter().copied().collect();
    let mut all = items.to_vec();
    let is_in_asked_wall = |parent: Option<Id>| parent.is_some_and(|wall| asked.contains(&wall));
    for item in doc.items.iter().filter(|item| is_in_asked_wall(item.parent) && !asked.contains(&item.id)) {
        all.push(item.id);
    }
    all
}

fn check_point(point: Option<V2>) -> Result<(), CommandError> {
    match point {
        Some(point) if !(point.x.is_finite() && point.y.is_finite()) => {
            Err(CommandError("`at` must be a finite point".into()))
        }
        _ => Ok(()),
    }
}

pub(crate) fn check_exist(doc: &Document, items: &[Id]) -> Result<(), CommandError> {
    match items.iter().find(|id| doc.item(**id).is_none()) {
        Some(missing) => Err(CommandError(format!("item {missing} does not exist on this board"))),
        None => Ok(()),
    }
}

pub(crate) fn doc(ws: &Workspace, board: BoardId) -> Result<&Document, CommandError> {
    ws.board(board).map(|found| &found.doc).ok_or_else(|| CommandError(format!("board {board} does not exist")))
}

pub(crate) fn doc_mut(ws: &mut Workspace, board: BoardId) -> Result<&mut Document, CommandError> {
    let found = ws.board_mut(board).map(|found| &mut found.doc);
    found.ok_or_else(|| CommandError(format!("board {board} does not exist")))
}

/// Refuses a command that would move, resize, rotate or delete a locked item (DR4.8). Deleting a wall also
/// deletes its cards, so a locked card keeps its wall from being deleted.
pub(crate) fn check_unlocked(ws: &Workspace, cmd: &Command) -> Result<(), CommandError> {
    let Some((board, items)) = placed_items(cmd).or_else(|| moved_board_card(ws, cmd)) else { return Ok(()) };
    let Some(doc) = ws.board(board).map(|found| &found.doc) else { return Ok(()) };
    let items = if matches!(cmd, Command::ItemsDelete(_)) { with_wall_contents(doc, &items) } else { items };
    let targets: HashSet<Id> = items.into_iter().collect();
    match doc.items.iter().find(|item| item.is_locked && targets.contains(&item.id)) {
        Some(locked) => Err(CommandError(format!("item {} is locked; unlock it first (items_lock)", locked.id))),
        None => Ok(()),
    }
}

/// Deleting a board deletes its card on the parent board, and moving it moves the card: a locked card refuses both.
fn moved_board_card(ws: &Workspace, cmd: &Command) -> Option<(BoardId, Vec<Id>)> {
    let board = match cmd {
        Command::BoardDelete(delete) => delete.board,
        Command::BoardMove(move_board) => move_board.board,
        _ => return None,
    };
    let parent = ws.board(board)?.parent?;
    let is_card = |item: &&crate::model::Item| item.kind == (ItemKind::BoardRef { board });
    let card = ws.board(parent)?.doc.items.iter().find(is_card)?;
    Some((parent, vec![card.id]))
}

/// The items whose place, size, rotation or existence a command changes, and their board. Stacking image cards
/// removes them and splitting a stack removes it, so both count. Board deletes and moves are
/// [`moved_board_card`]'s, since their card is found on the parent board.
fn placed_items(cmd: &Command) -> Option<(BoardId, Vec<Id>)> {
    use Command as C;
    match cmd {
        C::ItemTransform(transform) => {
            let changes_place = transform.pos.is_some()
                || transform.x.is_some()
                || transform.y.is_some()
                || transform.size.is_some()
                || transform.rotation.is_some()
                || transform.scale.is_some();
            if !changes_place {
                return None;
            }
            Some((transform.board, vec![transform.item]))
        }
        C::ItemsMove(move_items) => Some((move_items.board, move_items.moves.iter().map(|m| m.item).collect())),
        C::ItemsDelete(delete) => Some((delete.board, delete.items.clone())),
        C::WallInsert(insert) => Some((insert.board, insert.items.clone())),
        C::WallDetach(detach) => Some((detach.board, detach.items.clone())),
        C::Board(BoardCommand::MoveItems(move_items)) => Some((move_items.from, move_items.items.clone())),
        C::Board(BoardCommand::CardRemove(remove)) => Some((remove.board, remove.items.clone())),
        C::Arrange(arrange) => Some((arrange.board(), arrange.items().to_vec())),
        C::Place(place) => Some((place.board(), place.items().to_vec())),
        C::ImageStackCreate(create) => Some((create.board, create.items.clone())),
        C::ImageStackSplit(split) => Some((split.board, vec![split.item])),
        C::Group(group) => Some((group.board(), group.items().to_vec())),
        C::Vector(vector) => Some((vector.board(), vector.items())),
        C::Design(design) => Some((design.board(), design.items())),
        C::ProjectCreate(_)
        | C::FreeWall(_)
        | C::Zone(_)
        | C::TextTypography(_)
        | C::Layout(_)
        | C::RulerGuide(_)
        | C::Variables(_)
        | C::Polygon(_)
        | C::Paint(_)
        | C::BoardCreate(_)
        | C::BoardRename(_)
        | C::BoardDelete(_)
        | C::BoardMove(_)
        | C::ItemCreate(_)
        | C::PathCreate(_)
        | C::ItemUpdate(_)
        | C::ItemStyle(_)
        | C::ItemsDuplicate(_)
        | C::ItemsReorder(_)
        | C::LinkCreate(_)
        | C::LinkUpdate(_)
        | C::LinkDelete(_)
        | C::KeySet(_)
        | C::KeyRemove(_)
        | C::Motion(_)
        | C::Project(_)
        | C::Board(BoardCommand::Update(_))
        | C::Board(BoardCommand::Duplicate(_))
        | C::Board(BoardCommand::CopyItems(_))
        | C::Items(_)
        | C::LineCreate(_)
        | C::FrameCreate(_)
        | C::LinkStyle(_)
        | C::Page(_)
        | C::Bookmark(_)
        | C::Map(_)
        | C::File(_)
        | C::Swatch(_)
        | C::Font(_)
        | C::Task(_)
        | C::Todo(_)
        | C::Table(_)
        | C::Kanban(_)
        | C::Drawing(_)
        | C::Comment(_)
        | C::Audio(_)
        | C::Link(_)
        | C::Image(_)
        | C::ImageStack(_)
        | C::RichText(_)
        | C::SwatchCreate(_)
        | C::People(_)
        | C::ItemDescribe(_)
        | C::Label(_)
        | C::Tray(_)
        | C::Reaction(_)
        | C::Favourite(_)
        | C::Trash(_)
        | C::Template(_)
        | C::Guide(_)
        | C::Frame(_)
        | C::Layer(_)
        | C::Branch(_)
        | C::DesignPages(_) => None,
    }
}
