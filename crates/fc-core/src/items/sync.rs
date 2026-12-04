//! Synced copies (DR4.6): copies that share their content with every item of their group, on any board.
//!
//! An item's `synced` field names its group. What is shared is the content: the kind's data (a note's text, a
//! to-do's tasks, a link card's URL...), the caption and the style. Position, size, layer, wall, lock and labels stay
//! each copy's own. [`propagate`] runs after every command that changes an item's content and writes the new content
//! on the other members of its group, so editing any copy updates all of them, and one undo takes the whole edit back.
//!
//! A member waiting in a board's Unsorted tray (DR7.3) is a member like any other: editing a copy writes on it too, so
//! placing it never brings stale content, and it counts when a group is left with one member.
//!
//! Board cards can't be synced (a board has one card), nor can drawings (they stick to an item on their own board).
//! Nor can items whose structure belongs to the board they are on: a frame or a group (their children), a free wall
//! (the items it hides while collapsed) and a zone (its place in the slide order). Writing such a kind on another
//! item would make two items share one list of children.

use super::clip::{Clip, OutsideWall};
use super::{ItemsSync, ItemsSyncedCopy, ItemsUnsync, check_exist, doc, doc_mut};
use crate::author::Stamp;
use crate::command::{Command, CommandError, Outcome, free_spot};
use crate::ids::SyncGroupId;
use crate::math::v2;
use crate::model::{Document, Id, Item, ItemKind, Style};
use crate::wall;
use crate::workspace::{BoardId, Workspace};
use std::collections::{HashMap, HashSet};

/// Where a synced copy lands on the same board when no point is given: down and right of its original.
const SAME_BOARD_OFFSET: f32 = 24.0;

/// Whether an item of this kind can have synced copies.
pub fn can_sync(kind: &ItemKind) -> bool {
    !matches!(
        kind,
        ItemKind::BoardRef { .. }
            | ItemKind::Drawing(_)
            | ItemKind::Frame(_)
            | ItemKind::Group(_)
            | ItemKind::FreeWall(_)
            | ItemKind::Zone(_)
    )
}

pub(crate) fn synced_copy(ws: &mut Workspace, copy: &ItemsSyncedCopy, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let source = doc(ws, copy.board)?;
    check_exist(source, &copy.items)?;
    if copy.items.is_empty() {
        return Err(CommandError("no items to copy".into()));
    }
    if let Some(item) = copy.items.iter().filter_map(|id| source.item(*id)).find(|item| !can_sync(&item.kind)) {
        let label = item.kind.label();
        return Err(CommandError(format!("item {} is a {label}; a {label} can't have synced copies", item.id)));
    }
    let to = copy.to.unwrap_or(copy.board);
    let target = doc(ws, to)?;
    let clip = Clip::copy(source, &copy.items);
    let offset = match (copy.at, to == copy.board) {
        (Some(at), _) => at - clip.center().unwrap_or(at),
        (None, true) => v2(SAME_BOARD_OFFSET, SAME_BOARD_OFFSET),
        (None, false) => free_spot(target) - clip.top_left().unwrap_or_default(),
    };
    let groups = groups_for(ws, &clip);
    let outside_wall = if to == copy.board { OutsideWall::Keep } else { OutsideWall::Leave };
    let target = doc_mut(ws, to)?;
    let (copies, links) = clip.paste(target, offset, outside_wall);
    for (source, copy_id) in clip.items.iter().zip(&copies) {
        if let (Some(group), Some(item)) = (groups.get(&source.id), target.items.iter_mut().find(|i| i.id == *copy_id))
        {
            item.synced = Some(*group);
            item.reactions.clear();
        }
    }
    wall::layout(target);
    let source = doc_mut(ws, copy.board)?;
    for item in source.items.iter_mut() {
        if let Some(group) = groups.get(&item.id)
            && item.synced != Some(*group)
        {
            item.synced = Some(*group);
            item.edited = Some(stamp.clone());
        }
    }
    Ok(Outcome { items: copies, links, ..Default::default() })
}

/// The group of each syncable clip item: its own group if it has one, else a new one.
fn groups_for(ws: &mut Workspace, clip: &Clip) -> HashMap<Id, SyncGroupId> {
    let mut groups = HashMap::new();
    for item in clip.items.iter().filter(|item| can_sync(&item.kind)) {
        let group = match item.synced {
            Some(group) => group,
            None => SyncGroupId(ws.alloc_id()),
        };
        groups.insert(item.id, group);
    }
    groups
}

pub(crate) fn unsync(ws: &mut Workspace, unsync: &ItemsUnsync) -> Result<Outcome, CommandError> {
    let doc = doc_mut(ws, unsync.board)?;
    check_exist(doc, &unsync.items)?;
    let targets: HashSet<Id> = unsync.items.iter().copied().collect();
    let mut groups: HashSet<SyncGroupId> = HashSet::new();
    for item in doc.items.iter_mut().filter(|item| targets.contains(&item.id)) {
        if let Some(group) = item.synced.take() {
            groups.insert(group);
        }
    }
    release_lone_members(ws, &groups);
    Ok(Outcome::default())
}

/// A group with a single member left is no longer a sync: that copy becomes independent too.
fn release_lone_members(ws: &mut Workspace, groups: &HashSet<SyncGroupId>) {
    let mut members: HashMap<SyncGroupId, usize> = HashMap::new();
    for item in ws.boards.values().flat_map(|board| items_with_tray(&board.doc)) {
        if let Some(group) = item.synced.filter(|group| groups.contains(group)) {
            *members.entry(group).or_default() += 1;
        }
    }
    for item in ws.boards.values_mut().flat_map(|board| items_with_tray_mut(&mut board.doc)) {
        if item.synced.is_some_and(|group| members.get(&group) == Some(&1)) {
            item.synced = None;
        }
    }
}

/// The items of a board: those on its canvas and those waiting in its Unsorted tray.
fn items_with_tray(doc: &Document) -> impl Iterator<Item = &Item> {
    doc.items.iter().chain(&doc.tray.items)
}

fn items_with_tray_mut(doc: &mut Document) -> impl Iterator<Item = &mut Item> {
    doc.items.iter_mut().chain(&mut doc.tray.items)
}

/// `items_sync`: `items[i]` joins `with[i]`'s group and takes its content. Checked first, so a refusal changes nothing.
pub(crate) fn sync_with(ws: &mut Workspace, sync: &ItemsSync, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let board = doc(ws, sync.board)?;
    if sync.items.is_empty() || sync.items.len() != sync.with.len() {
        return Err(CommandError("items and with must be lists of the same length, not empty".into()));
    }
    check_exist(board, &sync.items)?;
    check_exist(board, &sync.with)?;
    let targets: HashSet<Id> = sync.items.iter().copied().collect();
    if targets.len() != sync.items.len() || sync.with.iter().any(|id| targets.contains(id)) {
        return Err(CommandError("an item can be synced once, and not with itself or another item of the list".into()));
    }
    let all_ids = sync.items.iter().chain(&sync.with);
    if let Some(item) = all_ids.filter_map(|id| board.item(*id)).find(|item| !can_sync(&item.kind)) {
        let label = item.kind.label();
        return Err(CommandError(format!("item {} is a {label}; a {label} can't be synced", item.id)));
    }
    check_same_kinds(board, sync)?;
    let mut left_groups = HashSet::new();
    for (item_id, source_id) in sync.items.iter().zip(&sync.with) {
        let Some(source) = doc(ws, sync.board)?.item(*source_id) else { continue };
        let content = SharedContent::of(source);
        let existing_group = source.synced;
        let group = match existing_group {
            Some(group) => group,
            None => SyncGroupId(ws.alloc_id()),
        };
        for item in doc_mut(ws, sync.board)?.items.iter_mut() {
            if item.id == *source_id {
                item.synced = Some(group);
            } else if item.id == *item_id {
                left_groups.extend(item.synced.filter(|old| *old != group));
                item.synced = Some(group);
                content.write_on(item);
                item.edited = Some(stamp.clone());
            }
        }
    }
    release_lone_members(ws, &left_groups);
    Ok(Outcome::default())
}

/// Refuses a pair of items of different kinds: the copy would turn into the other kind.
fn check_same_kinds(board: &Document, sync: &ItemsSync) -> Result<(), CommandError> {
    for (item_id, source_id) in sync.items.iter().zip(&sync.with) {
        let (Some(item), Some(source)) = (board.item(*item_id), board.item(*source_id)) else { continue };
        if std::mem::discriminant(&item.kind) != std::mem::discriminant(&source.kind) {
            return Err(CommandError(format!(
                "item {} is a {} and item {} is a {}; only items of the same kind can be synced",
                item.id,
                item.kind.label(),
                source.id,
                source.kind.label(),
            )));
        }
    }
    Ok(())
}

/// The content synced copies share.
struct SharedContent {
    kind: ItemKind,
    caption: String,
    style: Style,
}

impl SharedContent {
    fn of(item: &Item) -> SharedContent {
        SharedContent { kind: item.kind.clone(), caption: item.caption.clone(), style: item.style.clone() }
    }

    fn is_on(&self, item: &Item) -> bool {
        item.kind == self.kind && item.caption == self.caption && item.style == self.style
    }

    fn write_on(&self, item: &mut Item) {
        item.kind = self.kind.clone();
        item.caption = self.caption.clone();
        item.style = self.style.clone();
    }
}

/// After `cmd` changed the content of synced items, writes that content on the other members of their groups, on
/// every board, and stamps them (and their boards) as edited.
pub(crate) fn propagate(ws: &mut Workspace, cmd: &Command, stamp: &Stamp) {
    if !changes_content(cmd) {
        return;
    }
    let edited: HashSet<Id> = cmd.edited_items().into_iter().collect();
    let Some(board) = cmd.board() else { return };
    let Some(source_doc) = ws.board(board).map(|found| &found.doc) else { return };
    let mut sources: HashMap<SyncGroupId, (Id, SharedContent)> = HashMap::new();
    for item in source_doc.items.iter().filter(|item| edited.contains(&item.id)) {
        if let Some(group) = item.synced {
            sources.entry(group).or_insert_with(|| (item.id, SharedContent::of(item)));
        }
    }
    if sources.is_empty() {
        return;
    }
    let mut changed_boards: Vec<BoardId> = Vec::new();
    for (board_id, found) in ws.boards.iter_mut() {
        let mut has_changed = false;
        for item in items_with_tray_mut(&mut found.doc) {
            let Some((source_id, content)) = item.synced.and_then(|group| sources.get(&group)) else { continue };
            let is_source = *board_id == board && item.id == *source_id;
            if is_source || content.is_on(item) {
                continue;
            }
            content.write_on(item);
            item.edited = Some(stamp.clone());
            has_changed = true;
        }
        if has_changed && *board_id != board {
            changed_boards.push(*board_id);
        }
    }
    for changed in changed_boards {
        let project = ws.project_of(changed);
        for board_to_stamp in [changed, project] {
            if let Some(found) = ws.board_mut(board_to_stamp) {
                found.changed = Some(stamp.clone());
            }
        }
    }
}

/// Whether a command can change an item's shared content (kind data, caption, style), as opposed to its place,
/// size, layer or lock.
pub(crate) fn changes_content(cmd: &Command) -> bool {
    use Command as C;
    match cmd {
        C::ItemUpdate(_)
        | C::ItemStyle(_)
        | C::Items(super::ItemsCommand::PasteStyle(_))
        | C::Page(_)
        | C::Bookmark(_)
        | C::Map(_)
        | C::File(_)
        | C::Swatch(_)
        | C::Font(_)
        | C::Todo(_)
        | C::Table(_)
        | C::Kanban(_)
        | C::Drawing(_)
        | C::Comment(_)
        | C::Audio(_)
        | C::Guide(_)
        | C::Frame(_)
        | C::Polygon(_)
        | C::Paint(_)
        // An image's asset is kind data and syncs; its crop and adjustments (`Item::image`) stay per copy, because a
        // crop also sizes the card. ponytail: sync adjustments too if the owner wants them shared.
        | C::Image(_)
        | C::ImageStack(_)
        | C::RichText(_)
        | C::Task(_)
        | C::TextTypography(_) => true,
        C::ProjectCreate(_)
        | C::Layer(_)
        | C::FreeWall(_)
        | C::Zone(_)
        | C::Layout(_)
        | C::RulerGuide(_)
        | C::Variables(_)
        | C::Design(_)
        | C::Group(_)
        | C::Vector(_)
        | C::Template(_)
        | C::BoardCreate(_)
        | C::BoardRename(_)
        | C::BoardDelete(_)
        | C::BoardMove(_)
        | C::ItemCreate(_)
        | C::PathCreate(_)
        | C::ItemTransform(_)
        | C::ItemsMove(_)
        | C::ItemsDuplicate(_)
        | C::ItemsDelete(_)
        | C::ItemsReorder(_)
        | C::WallInsert(_)
        | C::WallDetach(_)
        | C::LinkCreate(_)
        | C::LinkUpdate(_)
        | C::LinkDelete(_)
        | C::KeySet(_)
        | C::KeyRemove(_)
        | C::Motion(_)
        | C::Project(_)
        | C::Board(_)
        | C::Items(_)
        | C::Arrange(_)
        | C::Place(_)
        | C::LineCreate(_)
        | C::FrameCreate(_)
        | C::LinkStyle(_)
        | C::Link(_)
        | C::ImageStackCreate(_)
        | C::ImageStackSplit(_)
        | C::SwatchCreate(_)
        | C::People(_)
        // ponytail: a description stays on its copy; share it across synced copies if the owner wants that.
        | C::ItemDescribe(_)
        | C::Label(_)
        | C::Tray(_)
        | C::Reaction(_)
        | C::Favourite(_)
        | C::Trash(_)
        | C::Branch(_)
        | C::DesignPages(_) => false,
    }
}
