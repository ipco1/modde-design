//! Groups (Design, B3.5) and mask groups (B11.2): several layers that select, move, resize and rotate as one.
//!
//! **Membership is a pointer on the member**: an item is in the group named by its `Item::group`, so two people
//! adding items to the same group at once never fight over one list. A group is an item of kind
//! `ItemKind::Group`; its box is always the box around its members (worked out again after every command by
//! [`refit`]), so it draws nothing itself. It sits in the stacking order right under its lowest member, and groups
//! nest (a group's own `group` is its parent group).
//!
//! Changing the group changes the members: [`Members::before`] notes the board before a board command and
//! [`Members::follow`] then moves, scales or rotates the members of every group the command moved, resized or
//! rotated, unless the command changed the members themselves. A group whose members are all gone is removed.
//!
//! A **mask group** (`is_mask`) shows its other members only inside its lowest member, the mask (Figma's "Use as
//! mask"). Deleting, duplicating and copying a group takes its members along (`items::with_wall_contents`,
//! `items::clip`).
//!
//! [`GroupCommand`] is wrapped by `Command::Group`: `group_create` (Ctrl+G, Ctrl+Alt+M for a mask) and
//! `group_ungroup` (Ctrl+Shift+G).

use crate::command::{CommandError, Outcome};
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind, Transform};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Most items one group command takes, so a bad call can't stall the board.
pub const MAX_ITEMS: usize = 10_000;
/// Smallest side a group's box gets, so a group of one line can still be picked (world units).
const MIN_SIDE: f32 = 1.0;

/// A group's own data. Its name, opacity and effects are the item's; its box is its members'.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Group {
    /// The lowest member is a mask: the other members show only inside it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_mask: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Group edits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum GroupCommand {
    Create(GroupCreate),
    Ungroup(GroupUngroup),
}

impl GroupCommand {
    pub fn board(&self) -> BoardId {
        match self {
            GroupCommand::Create(create) => create.board,
            GroupCommand::Ungroup(ungroup) => ungroup.board,
        }
    }

    /// The items the command changes.
    pub fn items(&self) -> &[Id] {
        match self {
            GroupCommand::Create(create) => &create.items,
            GroupCommand::Ungroup(ungroup) => &ungroup.groups,
        }
    }
}

/// Groups items (Design: select layers, Ctrl+G; "Use as mask", Ctrl+Alt+M, makes a mask group whose lowest item
/// is the mask). The items must share a parent group (or have none); the new group takes their place in the
/// stacking order, right under the topmost of them, and the items keep their order. Returns the group's id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GroupCreate {
    pub board: BoardId,
    pub items: Vec<Id>,
    /// The layer name; "Group N" (or "Mask N") when left out.
    #[serde(default)]
    pub name: Option<String>,
    /// Make a mask group: the lowest item clips the others.
    #[serde(default)]
    pub is_mask: bool,
}

/// Ungroups groups (Design: Ctrl+Shift+G): their members go to the group's parent group (or to none) and keep
/// their place; the groups are removed. Returns the members.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct GroupUngroup {
    pub board: BoardId,
    pub groups: Vec<Id>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &GroupCommand) -> Result<Outcome, CommandError> {
    if cmd.items().len() > MAX_ITEMS {
        return Err(CommandError(format!("a group command takes at most {MAX_ITEMS} items")));
    }
    match cmd {
        GroupCommand::Create(create) => create_group(doc, create),
        GroupCommand::Ungroup(ungroup) => ungroup_groups(doc, ungroup),
    }
}

pub(crate) fn create_group(doc: &mut Document, create: &GroupCreate) -> Result<Outcome, CommandError> {
    if create.items.is_empty() {
        return Err(CommandError("pick at least one item to group".into()));
    }
    let picked: HashSet<Id> = create.items.iter().copied().collect();
    let mut parent_group = None;
    for (position, id) in create.items.iter().enumerate() {
        let Some(item) = doc.item(*id) else {
            return Err(CommandError(format!("item {id} does not exist on this board")));
        };
        if item.parent.is_some() {
            return Err(CommandError(format!("item {id} is stacked in a wall; take it out first")));
        }
        if position == 0 {
            parent_group = item.group;
        } else if item.group != parent_group {
            return Err(CommandError("the items are in different groups".into()));
        }
    }
    if parent_group.is_some_and(|parent| picked.contains(&parent)) {
        return Err(CommandError("a group can't be grouped with its own members".into()));
    }
    let group_id = doc.alloc_id();
    let label = if create.is_mask { "Mask" } else { "Group" };
    let count = doc.items.iter().filter(|item| is_group(&item.kind)).count() + 1;
    let name = create.name.clone().filter(|name| !name.trim().is_empty()).unwrap_or(format!("{label} {count}"));
    let kind = ItemKind::Group(Group { is_mask: create.is_mask });
    let mut group = Item::new(group_id, name, kind, Transform::new(V2::ZERO, v2(MIN_SIDE, MIN_SIDE)));
    group.group = parent_group;
    // The members, in their order, go right above the group, which takes the place of the topmost member.
    let topmost = doc.items.iter().rposition(|item| picked.contains(&item.id)).expect("checked");
    let below = doc.items[..topmost].iter().filter(|item| !picked.contains(&item.id)).count();
    let (mut members, rest): (Vec<Item>, Vec<Item>) =
        std::mem::take(&mut doc.items).into_iter().partition(|item| picked.contains(&item.id));
    for member in &mut members {
        member.group = Some(group_id);
    }
    let mut items = rest;
    let tail = items.split_off(below);
    items.push(group);
    items.extend(members);
    items.extend(tail);
    doc.items = items;
    refit(doc);
    Ok(Outcome { items: vec![group_id], ..Default::default() })
}

fn ungroup_groups(doc: &mut Document, ungroup: &GroupUngroup) -> Result<Outcome, CommandError> {
    let mut members = Vec::new();
    for id in &ungroup.groups {
        let Some(item) = doc.item(*id) else {
            return Err(CommandError(format!("item {id} does not exist on this board")));
        };
        if !is_group(&item.kind) {
            return Err(CommandError(format!("item {id} is a {}, not a group", item.kind.label())));
        }
    }
    for id in &ungroup.groups {
        let Some(parent) = doc.item(*id).map(|group| group.group) else { continue };
        for item in doc.items.iter_mut().filter(|item| item.group == Some(*id)) {
            item.group = parent;
            members.push(item.id);
        }
    }
    let removed: HashSet<Id> = ungroup.groups.iter().copied().collect();
    doc.items.retain(|item| !removed.contains(&item.id));
    refit(doc);
    Ok(Outcome { items: members, ..Default::default() })
}

/// Whether the item is a group.
pub fn is_group(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Group(_))
}

/// The direct members of `group`, in stacking order (back to front).
pub fn members(doc: &Document, group: Id) -> Vec<Id> {
    doc.items.iter().filter(|item| item.group == Some(group)).map(|item| item.id).collect()
}

/// `group`'s members and their members, in stacking order.
pub fn descendants(doc: &Document, group: Id) -> Vec<Id> {
    let mut inside: HashSet<Id> = HashSet::from([group]);
    let mut found = Vec::new();
    // Members come after their group in the stacking order, so one pass finds every level.
    for item in &doc.items {
        if item.group.is_some_and(|parent| inside.contains(&parent)) {
            inside.insert(item.id);
            found.push(item.id);
        }
    }
    found
}

/// The item a click on `item` picks: its outermost group, or, when the user has entered `entered` (a
/// double-click into a group), the member of that group that holds `item`.
pub fn pick(doc: &Document, item: Id, entered: Option<Id>) -> Id {
    let parent_of = |id: Id| doc.item(id).and_then(|found| found.group);
    let mut current = item;
    // The step limit stops at a cycle of group pointers a hand-edited file could hold.
    for _ in 0..doc.items.len() {
        let Some(parent) = parent_of(current) else { break };
        if Some(parent) == entered || is_inside(doc, entered, parent) {
            return current;
        }
        current = parent;
    }
    current
}

/// Whether `group` is `ancestor` or inside it.
fn is_inside(doc: &Document, group: Option<Id>, ancestor: Id) -> bool {
    let mut current = group;
    for _ in 0..doc.items.len() {
        let Some(id) = current else { break };
        if id == ancestor {
            return true;
        }
        current = doc.item(id).and_then(|found| found.group);
    }
    false
}

/// `items` plus the members of the groups among them, at every depth.
pub(crate) fn with_members(doc: &Document, items: &[Id]) -> Vec<Id> {
    let mut all: Vec<Id> = items.to_vec();
    let mut seen: HashSet<Id> = items.iter().copied().collect();
    for item in &doc.items {
        if item.group.is_some_and(|group| seen.contains(&group)) && seen.insert(item.id) {
            all.push(item.id);
        }
    }
    all
}

/// Where every item was before a board command, so the members of a moved group can follow it.
pub(crate) struct Members {
    before: HashMap<Id, Transform>,
}

impl Members {
    /// Notes the board before a command. `None` when it has no group, so boards without groups pay one scan.
    pub(crate) fn before(doc: &Document) -> Option<Members> {
        if !doc.items.iter().any(|item| is_group(&item.kind)) {
            return None;
        }
        Some(Members { before: doc.items.iter().map(|item| (item.id, item.transform)).collect() })
    }

    /// Moves, scales or rotates the members of every group the command changed, unless it changed one of
    /// them itself, then fits every group to its members again.
    pub(crate) fn follow(self, doc: &mut Document) {
        // Outer groups first, so a moved outer group moves its inner groups before they are looked at.
        for group in groups_by_depth(doc) {
            let Some(old) = self.before.get(&group).copied() else { continue };
            let Some(new) = doc.item(group).map(|found| found.transform) else { continue };
            if same_place(&old, &new) {
                continue;
            }
            let member_ids = members(doc, group);
            let has_moved_member = member_ids.iter().any(|id| {
                let now = doc.item(*id).map(|found| found.transform);
                now.is_some_and(|now| self.before.get(id).is_some_and(|was| !same_place(was, &now)))
            });
            if has_moved_member {
                continue;
            }
            for id in member_ids {
                let Some(member) = doc.item_mut(id) else { continue };
                carry(member, &old, &new);
            }
        }
        refit(doc);
    }
}

/// Every group, outer groups before the groups inside them (whatever their stacking order).
fn groups_by_depth(doc: &Document) -> Vec<Id> {
    let mut groups: Vec<(usize, Id)> =
        doc.items.iter().filter(|item| is_group(&item.kind)).map(|item| (depth(doc, item.group), item.id)).collect();
    groups.sort_by_key(|(depth, _)| *depth);
    groups.into_iter().map(|(_, id)| id).collect()
}

/// How many groups hold an item whose group is `parent`. Stops at a cycle a hand-edited file could hold.
fn depth(doc: &Document, parent: Option<Id>) -> usize {
    let mut depth = 0;
    let mut current = parent;
    while let Some(id) = current {
        depth += 1;
        if depth > doc.items.len() {
            break;
        }
        current = doc.item(id).and_then(|found| found.group);
    }
    depth
}

fn same_place(a: &Transform, b: &Transform) -> bool {
    a.pos == b.pos && a.size == b.size && a.rotation == b.rotation
}

/// Moves `member` from where it sat in a group's box `old` to the same place in its box `new`: shifted, scaled
/// along the box's axes and turned with it.
fn carry(member: &mut Item, old: &Transform, new: &Transform) {
    let scale = v2(new.size.x / old.size.x.max(1e-3), new.size.y / old.size.y.max(1e-3));
    let local = (member.transform.pos - old.pos).rotate(-old.rotation);
    let scaled = v2(local.x * scale.x, local.y * scale.y);
    member.transform.pos = new.pos + scaled.rotate(new.rotation);
    member.transform.rotation += new.rotation - old.rotation;
    if scale == v2(1.0, 1.0) {
        return;
    }
    // ponytail: a member turned against its group scales along its own axes, not the group's; Figma skews it.
    member.transform.size = v2(member.transform.size.x * scale.x, member.transform.size.y * scale.y);
    match &mut member.kind {
        ItemKind::Path { points, .. } => {
            for point in points.iter_mut() {
                point.p = v2(point.p.x * scale.x, point.p.y * scale.y);
                point.handle = v2(point.handle.x * scale.x, point.handle.y * scale.y);
            }
        }
        ItemKind::Text { font_size, .. } => *font_size = (*font_size * scale.y).max(1.0),
        _ => {}
    }
}

/// Fits every group's box around its members (keeping the group's rotation) and removes groups with no member
/// left. Inner groups are fitted before the groups around them.
pub(crate) fn refit(doc: &mut Document) {
    if !doc.items.iter().any(|item| is_group(&item.kind)) {
        return;
    }
    let mut empty = HashSet::new();
    for group in groups_by_depth(doc).into_iter().rev() {
        let Some(rotation) = doc.item(group).map(|found| found.transform.rotation) else { continue };
        let corners: Vec<V2> = doc
            .items
            .iter()
            .filter(|item| item.group == Some(group))
            .flat_map(|item| item.transform.corners())
            .collect();
        let Some(first) = corners.first() else {
            empty.insert(group);
            continue;
        };
        let first = first.rotate(-rotation);
        let (mut min, mut max) = (first, first);
        for corner in &corners {
            let local = corner.rotate(-rotation);
            min = min.min(local);
            max = max.max(local);
        }
        let center = ((min + max) * 0.5).rotate(rotation);
        let size = (max - min).max(v2(MIN_SIDE, MIN_SIDE));
        if let Some(found) = doc.item_mut(group) {
            found.transform.pos = center;
            found.transform.size = size;
        }
    }
    if !empty.is_empty() {
        doc.items.retain(|item| !empty.contains(&item.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::author::{Author, Stamp};
    use crate::command::{self, Command, ItemCreate, ItemPos, ItemTransform, ItemsDelete, ItemsDuplicate, ItemsMove};
    use crate::workspace::Workspace;

    fn stamp() -> Stamp {
        Stamp { by: Author::User, at_ms: 0 }
    }

    fn create(ws: &mut Workspace, board: BoardId, pos: V2) -> Id {
        let kind = ItemKind::Rect { radius: 0.0 };
        let size = Some(v2(20.0, 20.0));
        let create = ItemCreate { board, kind, pos: Some(pos), size, name: None, wall: None, index: None };
        command::apply(ws, &Command::ItemCreate(create), &stamp()).unwrap().items[0]
    }

    fn group_of_two() -> (Workspace, BoardId, Id, Id, Id) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let first = create(&mut workspace, board, v2(0.0, 0.0));
        let second = create(&mut workspace, board, v2(100.0, 0.0));
        let create = GroupCreate { board, items: vec![first, second], name: None, is_mask: false };
        let outcome = command::apply(&mut workspace, &Command::Group(GroupCommand::Create(create)), &stamp()).unwrap();
        (workspace, board, outcome.items[0], first, second)
    }

    fn transform(workspace: &Workspace, board: BoardId, item: Id) -> Transform {
        workspace.board(board).unwrap().doc.item(item).unwrap().transform
    }

    #[test]
    fn a_group_fits_its_members_and_sits_right_under_them() {
        let (workspace, board, group, first, second) = group_of_two();
        let doc = &workspace.board(board).unwrap().doc;
        let order: Vec<Id> = doc.items.iter().map(|item| item.id).collect();
        assert_eq!(order, vec![group, first, second]);
        assert_eq!(transform(&workspace, board, group).pos, v2(50.0, 0.0));
        assert_eq!(transform(&workspace, board, group).size, v2(120.0, 20.0));
        assert_eq!(doc.item(first).unwrap().group, Some(group));
        assert_eq!(pick(doc, first, None), group);
        assert_eq!(pick(doc, first, Some(group)), first);
    }

    #[test]
    fn moving_a_group_moves_its_members_and_resizing_scales_them() {
        let (mut workspace, board, group, first, second) = group_of_two();
        let moves = vec![ItemPos { item: group, pos: v2(60.0, 10.0) }];
        let cmd = Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false });
        command::apply(&mut workspace, &cmd, &stamp()).unwrap();
        assert_eq!(transform(&workspace, board, first).pos, v2(10.0, 10.0));
        let resize = ItemTransform { board, item: group, size: Some(v2(240.0, 20.0)), ..Default::default() };
        command::apply(&mut workspace, &Command::ItemTransform(resize), &stamp()).unwrap();
        assert_eq!(transform(&workspace, board, second).pos, v2(160.0, 10.0));
        assert_eq!(transform(&workspace, board, second).size, v2(40.0, 20.0));
    }

    #[test]
    fn moving_a_member_refits_the_group_and_rotating_the_group_turns_the_members() {
        let (mut workspace, board, group, first, _) = group_of_two();
        let moves = vec![ItemPos { item: first, pos: v2(-100.0, 0.0) }];
        let cmd = Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false });
        command::apply(&mut workspace, &cmd, &stamp()).unwrap();
        assert_eq!(transform(&workspace, board, group).size, v2(220.0, 20.0));
        let turn = ItemTransform { board, item: group, rotation: Some(std::f32::consts::PI), ..Default::default() };
        command::apply(&mut workspace, &Command::ItemTransform(turn), &stamp()).unwrap();
        let turned = transform(&workspace, board, first);
        assert!((turned.pos - v2(100.0, 0.0)).length() < 1e-3, "{:?}", turned.pos);
        assert!((turned.rotation - std::f32::consts::PI).abs() < 1e-4);
    }

    #[test]
    fn ungrouping_frees_the_members_and_deleting_a_group_deletes_them() {
        let (mut workspace, board, group, first, second) = group_of_two();
        let ungroup = GroupUngroup { board, groups: vec![group] };
        let outcome =
            command::apply(&mut workspace, &Command::Group(GroupCommand::Ungroup(ungroup)), &stamp()).unwrap();
        assert_eq!(outcome.items, vec![first, second]);
        let doc = &workspace.board(board).unwrap().doc;
        assert!(doc.item(group).is_none());
        assert_eq!(doc.item(first).unwrap().group, None);

        let (mut workspace, board, group, first, _) = group_of_two();
        let delete = Command::ItemsDelete(ItemsDelete { board, items: vec![group] });
        command::apply(&mut workspace, &delete, &stamp()).unwrap();
        assert!(workspace.board(board).unwrap().doc.item(first).is_none());
    }

    #[test]
    fn deleting_every_member_removes_the_group_and_duplicating_copies_the_members() {
        let (mut workspace, board, group, first, second) = group_of_two();
        let duplicate = ItemsDuplicate { board, items: vec![group], offset: None };
        let copies = command::apply(&mut workspace, &Command::ItemsDuplicate(duplicate), &stamp()).unwrap().items;
        assert_eq!(copies.len(), 3);
        let doc = &workspace.board(board).unwrap().doc;
        assert_eq!(doc.item(copies[1]).unwrap().group, Some(copies[0]));
        let delete = Command::ItemsDelete(ItemsDelete { board, items: vec![first, second] });
        command::apply(&mut workspace, &delete, &stamp()).unwrap();
        assert!(workspace.board(board).unwrap().doc.item(group).is_none());
    }

    #[test]
    fn moving_a_group_in_the_layers_takes_its_members() {
        let (mut workspace, board, group, first, second) = group_of_two();
        let below = create(&mut workspace, board, v2(500.0, 0.0));
        let slot = crate::layers::LayerSlot::Behind(below);
        let layer_move = crate::layers::LayerMove { board, items: vec![group], slot };
        command::apply(&mut workspace, &Command::Layer(crate::layers::LayerCommand::Move(layer_move)), &stamp())
            .unwrap();
        let order: Vec<Id> = workspace.board(board).unwrap().doc.items.iter().map(|item| item.id).collect();
        assert_eq!(order, vec![group, first, second, below]);
    }

    #[test]
    fn grouping_refuses_items_of_different_groups_and_ungroup_refuses_a_rect() {
        let (mut workspace, board, _, first, _) = group_of_two();
        let loose = create(&mut workspace, board, v2(300.0, 0.0));
        let mixed = GroupCreate { board, items: vec![first, loose], name: None, is_mask: false };
        assert!(command::apply(&mut workspace, &Command::Group(GroupCommand::Create(mixed)), &stamp()).is_err());
        let wrong = GroupUngroup { board, groups: vec![loose] };
        assert!(command::apply(&mut workspace, &Command::Group(GroupCommand::Ungroup(wrong)), &stamp()).is_err());
    }
}
