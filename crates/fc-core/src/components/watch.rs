//! What a command did to the components of a board: which overrides its edits made, whether it was allowed to,
//! and which mains it changed.
//!
//! Commands don't know about overrides. A command edits items; [`Watch::start`] notes the parts and instances it
//! names before it runs, and [`Watch::finish`] compares them with how they are after, group by group
//! ([`record`]): a group that changed and now differs from the node it mirrors is overridden, one that is back at
//! the main's value is not. Then it refuses what an instance can't change (`C3`) and lists the mains whose subtree
//! changed, which are the only ones the sync rebuilds instances of.
//!
//! A board without instances pays nothing: [`Watch::start`] returns `None`. A command that names only plain layers
//! (a drag) is told apart with light passes over the items, with no allocation per item.

use super::groups::{self, ALL_GROUPS, Group};
use super::{ComponentRole, MAX_OVERRIDES, Part, PropertyValue, Tree, instance, is_main, is_slot_part, role};
use crate::auto_layout::ChildLayout;
use crate::command::CommandError;
use crate::model::{Document, Id, Item, ItemKind};
use crate::typography::TextResize;
use std::collections::{BTreeSet, HashMap, HashSet};

/// Why a part can't be changed, shown with the refused command.
pub const LOCKED_STRUCTURE: &str = "edit the main component, or detach the instance first";

/// Groups an instance root never overrides: they are the instance's own (its place in the design, its choices of
/// main, variant and properties), not changes to what the main draws.
const ROOT_OWN: [Group; 8] = [
    Group::Name,
    Group::Visible,
    Group::Size,
    Group::Sizing,
    Group::Swap,
    Group::Variant,
    Group::Props,
    Group::Slot,
];

/// Up to this many ids, a linear look-up over the slice beats hashing them: a gesture names one to a few items, and
/// the lookup runs once per item of the board.
const FEW_IDS: usize = 8;

/// The ids a pass over the board looks for.
struct Wanted<'a> {
    few: &'a [Id],
    many: Option<HashSet<Id>>,
}

impl<'a> Wanted<'a> {
    fn of(ids: &'a [Id]) -> Wanted<'a> {
        let many = (ids.len() > FEW_IDS).then(|| ids.iter().copied().collect());
        Wanted { few: ids, many }
    }

    fn has(&self, id: Id) -> bool {
        match &self.many {
            Some(set) => set.contains(&id),
            None => self.few.contains(&id),
        }
    }
}

/// A part or an instance as it was before a command.
pub(crate) struct Snap {
    item: Item,
    /// The item's settings in its parent's layout (the `sizing` group).
    sizing: Option<ChildLayout>,
}

/// The mains a command changed, and the instances that must be rebuilt whatever their main did.
#[derive(Default)]
pub(crate) struct Dirty {
    pub mains: HashSet<Id>,
    pub instances: Vec<Id>,
}

impl Dirty {
    pub fn is_empty(&self) -> bool {
        self.mains.is_empty() && self.instances.is_empty()
    }
}

/// The note taken before a command (see the module doc).
pub(crate) struct Watch {
    touched: Vec<Id>,
    snaps: Vec<Snap>,
    mains_before: HashSet<Id>,
    /// The touched items as they were, kept when a refusal is possible: a part is among them, or the command can
    /// add items. A refusal puts them back and removes what the command created.
    restore: Option<Vec<Item>>,
}

impl Watch {
    /// Notes `touched` (the items the command names) before it runs. `None` on a board without components.
    /// `can_add_items` is set for commands that create or paste items, which can land inside an instance.
    pub fn start(doc: &Document, touched: &[Id], can_add_items: bool) -> Option<Watch> {
        // One pass: is there a component at all, and what are the touched items like?
        let wanted = Wanted::of(touched);
        let mut has_component = false;
        let mut found: Vec<&Item> = Vec::with_capacity(touched.len());
        for item in &doc.items {
            has_component |= item.component.is_some();
            if wanted.has(item.id) {
                found.push(item);
            }
        }
        if !has_component {
            return None;
        }
        let snaps: Vec<Snap> = found
            .iter()
            .filter(|item| matches!(role(item), Some(ComponentRole::Part(_) | ComponentRole::Instance(_))))
            .map(|item| Snap { item: (*item).clone(), sizing: layout_of(doc, item) })
            .collect();
        let mains_before = mains_above(doc, &found);
        // A refusal (a locked part, too many overrides) puts the touched items back, so they are kept whenever the
        // command can be refused.
        let restore = (!snaps.is_empty() || can_add_items).then(|| found.iter().map(|item| (*item).clone()).collect());
        Some(Watch { touched: touched.to_vec(), snaps, mains_before, restore })
    }

    /// Checks what the command did to parts, records the overrides its edits made and returns what to sync.
    /// On a refusal the touched items are put back, what the command created is removed, and the error says why.
    pub fn finish(self, doc: &mut Document, created: &[Id]) -> Result<Dirty, CommandError> {
        if let Some(reason) = refusal(doc, &self.snaps, &self.touched, created) {
            if let Some(before) = self.restore {
                undo(doc, before, created);
            }
            return Err(CommandError(reason));
        }
        if let Err(reason) = record(doc, &self.snaps) {
            if let Some(before) = self.restore {
                undo(doc, before, created);
            }
            return Err(CommandError(reason));
        }
        mark_slots(doc, created);
        let mut ids = self.touched;
        ids.extend_from_slice(created);
        let mut mains = mains_around(doc, &ids);
        mains.extend(self.mains_before);
        Ok(Dirty { mains, instances: Vec::new() })
    }
}

/// Puts the touched items back as they were and removes what the command created.
// ponytail: only the items the command names are restored; a command that also moved others (cards of a wall, the
// content of a frame) leaves those moved when a part makes it refuse. Keep a full copy of the board when that bites.
fn undo(doc: &mut Document, before: Vec<Item>, created: &[Id]) {
    for item in before {
        if let Some(slot) = doc.items.iter_mut().find(|current| current.id == item.id) {
            *slot = item;
        }
    }
    if !created.is_empty() {
        doc.remove(created);
    }
}

fn is_root(item: &Item) -> bool {
    instance(item).is_some_and(|inner| inner.source.is_none())
}

/// The parts and instances among `ids`, as they are now.
pub(crate) fn snap(doc: &Document, ids: &[Id]) -> Vec<Snap> {
    if ids.is_empty() {
        return Vec::new();
    }
    let wanted = Wanted::of(ids);
    doc.items
        .iter()
        .filter(|item| wanted.has(item.id))
        .filter(|item| matches!(role(item), Some(ComponentRole::Part(_) | ComponentRole::Instance(_))))
        .map(|item| Snap { item: item.clone(), sizing: layout_of(doc, item) })
        .collect()
}

fn layout_of(doc: &Document, item: &Item) -> Option<ChildLayout> {
    let parent = doc.item(item.frame?)?;
    match &parent.kind {
        ItemKind::Frame(frame) => frame.children.get(&item.id).copied(),
        _ => None,
    }
}

/// The mains (and the variants of the sets) that are, or hold, any of `ids`. Light passes over the items: one per
/// level of nesting, none when `ids` are plain layers at the top of the board.
pub(crate) fn mains_around(doc: &Document, ids: &[Id]) -> HashSet<Id> {
    if ids.is_empty() {
        return HashSet::new();
    }
    let wanted = Wanted::of(ids);
    let found: Vec<&Item> = doc.items.iter().filter(|item| wanted.has(item.id)).collect();
    mains_above(doc, &found)
}

/// As [`mains_around`], for items already found.
fn mains_above(doc: &Document, start: &[&Item]) -> HashSet<Id> {
    let mut found = HashSet::new();
    let mut sets = HashSet::new();
    let mut seen: HashSet<Id> = start.iter().map(|item| item.id).collect();
    let mut frontier: HashSet<Id> = HashSet::new();
    let mut note = |item: &Item, frontier: &mut HashSet<Id>, seen: &mut HashSet<Id>| match role(item) {
        Some(ComponentRole::Main(_)) => {
            found.insert(item.id);
        }
        other => {
            if matches!(other, Some(ComponentRole::Set(_))) {
                sets.insert(item.id);
            }
            if let Some(parent) = crate::design_tree::tree_parent(item)
                && seen.insert(parent)
            {
                frontier.insert(parent);
            }
        }
    };
    for item in start {
        note(item, &mut frontier, &mut seen);
    }
    for _ in 0..crate::kinds::frame::MAX_DEPTH {
        if frontier.is_empty() {
            break;
        }
        let mut next = HashSet::new();
        for item in doc.items.iter().filter(|item| frontier.contains(&item.id)) {
            note(item, &mut next, &mut seen);
        }
        frontier = next;
    }
    if !sets.is_empty() {
        found.extend(
            doc.items
                .iter()
                .filter(|item| is_main(item) && item.frame.is_some_and(|frame| sets.contains(&frame)))
                .map(|item| item.id),
        );
    }
    found
}

// ------------------------------------------------------------------ recording

/// What recording found for one part or instance: its new override groups and the property values its edit set.
struct Recorded {
    id: Id,
    overridden: BTreeSet<Group>,
    property_values: Vec<(String, Option<PropertyValue>)>,
    holder: Option<Id>,
}

/// Compares each snapped part or instance with how it is now and updates its `overridden` groups. Refuses, with
/// nothing recorded, when an instance would hold more than [`MAX_OVERRIDES`] overridden groups (`C2.7`).
pub(crate) fn record(doc: &mut Document, snaps: &[Snap]) -> Result<(), String> {
    if snaps.is_empty() {
        return Ok(());
    }
    let driven = Driven::of(doc, snaps);
    let recorded: Vec<Recorded> = snaps.iter().filter_map(|snap| recorded_for(doc, snap, &driven)).collect();
    check_override_limit(doc, &recorded)?;
    for entry in recorded {
        let Some(item) = doc.item_mut(entry.id) else { continue };
        *overridden_mut(item) = entry.overridden;
        if let Some(holder) = entry.holder.and_then(|id| doc.item_mut(id))
            && let Some(ComponentRole::Instance(inner)) = &mut holder.component
        {
            for (name, value) in entry.property_values {
                match value {
                    Some(value) => inner.properties.insert(name, value),
                    None => inner.properties.remove(&name),
                };
            }
        }
    }
    Ok(())
}

/// The groups one snapped item overrides now (`C2.2` to `C2.5`), or `None` when it is gone or mirrors nothing.
fn recorded_for(doc: &Document, snap: &Snap, driven: &Driven) -> Option<Recorded> {
    let after = doc.item(snap.item.id)?;
    let (source_id, is_root) = source_of(after)?;
    let source = doc.item(source_id)?;
    let source_sizing = layout_of(doc, source);
    let after_sizing = layout_of(doc, after);
    let mut overridden = overridden_of(after).clone();
    let kinds_differ = std::mem::discriminant(&after.kind) != std::mem::discriminant(&source.kind);
    let mut property_values: Vec<(String, Option<PropertyValue>)> = Vec::new();
    for group in ALL_GROUPS {
        if (is_root && ROOT_OWN.contains(&group)) || group == Group::Slot || kinds_differ {
            continue;
        }
        if let Some(name) = driven.drives(after, group) {
            // A node a component property drives is edited through that property: its value is the edit.
            if !groups::is_equal(&snap.item, after, group) {
                let at_source = groups::is_equal(after, source, group);
                property_values.push((name.to_owned(), (!at_source).then(|| property_value(after, group)).flatten()));
            }
            continue;
        }
        let (is_changed, is_at_source) = match group {
            Group::Sizing => (
                !groups::sizing_equal(snap.sizing.as_ref(), after_sizing.as_ref()),
                groups::sizing_equal(after_sizing.as_ref(), source_sizing.as_ref()),
            ),
            Group::Size if is_size_derived(doc, after, after_sizing.as_ref()) => continue,
            _ => (!groups::is_equal(&snap.item, after, group), groups::is_equal(after, source, group)),
        };
        if !is_changed {
            continue;
        }
        if is_at_source {
            overridden.remove(&group);
        } else {
            overridden.insert(group);
        }
    }
    classify_swap(doc, after, source, &mut overridden);
    Some(Recorded { id: after.id, overridden, property_values, holder: nearest_instance(doc, after) })
}

/// Refuses a recording that would leave one instance with more than [`MAX_OVERRIDES`] overridden groups.
fn check_override_limit(doc: &Document, recorded: &[Recorded]) -> Result<(), String> {
    // Groups gained per outermost instance; a recording that only clears or keeps groups never hits the limit.
    let mut gained: HashMap<Id, usize> = HashMap::new();
    for entry in recorded {
        let Some(item) = doc.item(entry.id) else { continue };
        let growth = entry.overridden.len().saturating_sub(overridden_of(item).len());
        if growth == 0 {
            continue;
        }
        if let Some(root) = outermost_instance(doc, item) {
            *gained.entry(root).or_default() += growth;
        }
    }
    if gained.is_empty() {
        return Ok(());
    }
    let tree = Tree::of(doc);
    for (root, growth) in gained {
        let held: usize = std::iter::once(root)
            .chain(tree.descendants(root))
            .filter_map(|id| doc.item(id))
            .map(|item| overridden_of(item).len())
            .sum();
        if held + growth > MAX_OVERRIDES {
            return Err(format!("an instance keeps at most {MAX_OVERRIDES} overridden groups; reset some first"));
        }
    }
    Ok(())
}

/// The instance root an item belongs to: itself when it is one, else the closest root above it.
fn outermost_instance(doc: &Document, item: &Item) -> Option<Id> {
    if is_root(item) {
        return Some(item.id);
    }
    let mut current = crate::design_tree::tree_parent(item);
    for _ in 0..crate::kinds::frame::MAX_DEPTH {
        let parent = doc.item(current?)?;
        if is_root(parent) {
            return Some(parent.id);
        }
        current = crate::design_tree::tree_parent(parent);
    }
    None
}

/// The value a component property takes from a node it drives.
fn property_value(item: &Item, group: Group) -> Option<PropertyValue> {
    match (group, &item.kind) {
        (Group::Visible, _) => Some(PropertyValue::Bool(!item.is_hidden)),
        (Group::Text, ItemKind::Text { text, .. }) => Some(PropertyValue::Text(crate::richtext::plain_text(text))),
        (Group::Swap, _) => instance(item).map(|inner| PropertyValue::Component(inner.main)),
        _ => None,
    }
}

/// The instance an item is a part of: the closest one above it (an instance root has none above it that counts).
fn nearest_instance(doc: &Document, item: &Item) -> Option<Id> {
    let mut current = crate::design_tree::tree_parent(item);
    for _ in 0..crate::kinds::frame::MAX_DEPTH {
        let parent = doc.item(current?)?;
        if instance(parent).is_some() {
            return Some(parent.id);
        }
        current = crate::design_tree::tree_parent(parent);
    }
    None
}

/// A nested instance with another main than its source's: a swap, or a variant when both are in one set.
fn classify_swap(doc: &Document, after: &Item, source: &Item, overridden: &mut BTreeSet<Group>) {
    let (Some(now), Some(was)) = (instance(after), instance(source)) else { return };
    if now.source.is_none() {
        return;
    }
    overridden.remove(&Group::Swap);
    overridden.remove(&Group::Variant);
    if now.main == was.main {
        return;
    }
    let set_of = |main: Id| doc.item(main).and_then(|item| item.frame);
    let is_variant = set_of(now.main).is_some() && set_of(now.main) == set_of(was.main);
    overridden.insert(if is_variant { Group::Variant } else { Group::Swap });
}

/// The node an instance's part or root mirrors, and whether it is an instance root (its source is its main).
fn source_of(item: &Item) -> Option<(Id, bool)> {
    match role(item)? {
        ComponentRole::Part(Part { source, .. }) => Some((*source, false)),
        ComponentRole::Instance(inner) => match inner.source {
            Some(source) => Some((source, false)),
            None => Some((inner.main, true)),
        },
        ComponentRole::Main(_) | ComponentRole::Set(_) => None,
    }
}

pub(crate) fn overridden_of(item: &Item) -> &std::collections::BTreeSet<Group> {
    static NONE: std::collections::BTreeSet<Group> = std::collections::BTreeSet::new();
    match &item.component {
        Some(ComponentRole::Part(part)) => &part.overridden,
        Some(ComponentRole::Instance(inner)) => &inner.overridden,
        _ => &NONE,
    }
}

pub(crate) fn overridden_mut(item: &mut Item) -> &mut std::collections::BTreeSet<Group> {
    match item.component.get_or_insert_with(|| ComponentRole::Part(Part { source: 0, overridden: Default::default() })) {
        ComponentRole::Part(part) => &mut part.overridden,
        ComponentRole::Instance(inner) => &mut inner.overridden,
        ComponentRole::Main(_) | ComponentRole::Set(_) => unreachable!("only parts and instances record overrides"),
    }
}

/// Whether layout, constraints or the text produce the item's size, so a change of it is not an override (`C2.4`).
fn is_size_derived(doc: &Document, item: &Item, layout: Option<&ChildLayout>) -> bool {
    if let ItemKind::Text { .. } = item.kind
        && crate::design_tree::text::resize(item) != TextResize::Fixed
    {
        return true;
    }
    if let ItemKind::Frame(frame) = &item.kind
        && let Some(auto) = &frame.layout
        && (auto.width == crate::auto_layout::FrameSizing::Hug || auto.height == crate::auto_layout::FrameSizing::Hug)
    {
        return true;
    }
    let in_flow_layout = item
        .frame
        .and_then(|parent| doc.item(parent))
        .is_some_and(|parent| matches!(&parent.kind, ItemKind::Frame(frame) if frame.layout.is_some()));
    let settings = layout.copied().unwrap_or_default();
    in_flow_layout
        && !settings.is_absolute
        && (settings.width != crate::auto_layout::Sizing::Fixed || settings.height != crate::auto_layout::Sizing::Fixed)
}

/// The groups a component property drives, by the node they drive, with the property's name: an edit of such a
/// node sets the property's value on the instance instead of overriding the group.
struct Driven {
    by_source: HashMap<Id, Vec<(Group, String)>>,
}

impl Driven {
    fn of(doc: &Document, snaps: &[Snap]) -> Driven {
        let mut by_source: HashMap<Id, Vec<(Group, String)>> = HashMap::new();
        let mut mains: HashSet<Id> = HashSet::new();
        for snap in snaps {
            if let Some(main) = main_followed(doc, &snap.item) {
                mains.insert(main);
            }
        }
        mains.retain(|main| !super::definitions(doc, *main).is_empty());
        if mains.is_empty() {
            return Driven { by_source };
        }
        let tree = Tree::of(doc);
        for main in mains {
            for definition in super::definitions(doc, main) {
                if let Some(node) = tree.find(doc, main, &definition.target) {
                    by_source.entry(node).or_default().push((definition.group(), definition.name.clone()));
                }
            }
        }
        Driven { by_source }
    }

    /// The property that drives `group` of the node `item` mirrors.
    fn drives(&self, item: &Item, group: Group) -> Option<&str> {
        let (source, _) = source_of(item)?;
        let driven = self.by_source.get(&source)?;
        driven.iter().find(|(driven_group, _)| *driven_group == group).map(|(_, name)| name.as_str())
    }
}

/// The main of the instance a part or nested instance is in; an instance root's own main.
fn main_followed(doc: &Document, item: &Item) -> Option<Id> {
    if let Some(inner) = instance(item).filter(|inner| inner.source.is_none()) {
        return Some(inner.main);
    }
    let mut current = crate::design_tree::tree_parent(item);
    for _ in 0..crate::kinds::frame::MAX_DEPTH {
        let parent = doc.item(current?)?;
        if let Some(inner) = instance(parent) {
            return Some(inner.main);
        }
        current = crate::design_tree::tree_parent(parent);
    }
    None
}

// ------------------------------------------------------------------ refusals

/// The reason a command can't stand, when it changed what an instance doesn't allow (`C3.1`, `C3.2`).
fn refusal(doc: &Document, snaps: &[Snap], touched: &[Id], created: &[Id]) -> Option<String> {
    for snap in snaps.iter().filter(|snap| !is_root(&snap.item)) {
        let Some(after) = doc.item(snap.item.id) else { continue };
        let root_also_moved = touched.iter().any(|id| *id != after.id && owns(doc, *id, after.id));
        // The top-left corner: a text that grows to its words keeps it while its centre moves.
        let corner = |item: &Item| item.transform.pos - item.transform.size * 0.5;
        let moved = corner(after) != corner(&snap.item) || after.transform.rotation != snap.item.transform.rotation;
        if moved && !root_also_moved {
            return Some(format!("can't move or rotate \"{}\": it is inside an instance; {LOCKED_STRUCTURE}", after.name));
        }
        if after.frame != snap.item.frame || after.group != snap.item.group {
            return Some(format!("can't move \"{}\" out of its instance; {LOCKED_STRUCTURE}", after.name));
        }
    }
    // Items made inside a copied instance are its own parts, not additions to an instance.
    let is_plain = |id: &Id| {
        doc.item(*id).is_some_and(|item| {
            !matches!(role(item), Some(ComponentRole::Part(_))) && !instance(item).is_some_and(|inner| inner.source.is_some())
        })
    };
    let landed = created.iter().filter(|id| is_plain(id)).find_map(|id| part_around(doc, *id));
    landed.map(|part| format!("can't add layers inside the instance (node {part}); {LOCKED_STRUCTURE}"))
}

/// Whether `root` is an instance root that holds `node`. Walks up from `node`.
fn owns(doc: &Document, root: Id, node: Id) -> bool {
    let mut current = doc.item(node).and_then(crate::design_tree::tree_parent);
    for _ in 0..crate::kinds::frame::MAX_DEPTH {
        let Some(id) = current else { return false };
        if id == root {
            return true;
        }
        current = doc.item(id).and_then(crate::design_tree::tree_parent);
    }
    false
}

/// The part an item was created inside, unless a slot's content holds it (that is the instance's own).
fn part_around(doc: &Document, id: Id) -> Option<Id> {
    let mut current = doc.item(id).and_then(crate::design_tree::tree_parent);
    for _ in 0..crate::kinds::frame::MAX_DEPTH {
        let parent = doc.item(current?)?;
        match role(parent) {
            Some(ComponentRole::Part(_)) if is_slot_part(parent) => return None,
            Some(ComponentRole::Part(_)) => return Some(parent.id),
            Some(ComponentRole::Instance(inner)) if inner.source.is_some() => return Some(parent.id),
            Some(ComponentRole::Instance(_)) => return None,
            _ => {}
        }
        current = crate::design_tree::tree_parent(parent);
    }
    None
}

/// An instance's copy of a slot has the `slot` group set while it holds content: the items created in it set it.
fn mark_slots(doc: &mut Document, created: &[Id]) {
    let slots: Vec<Id> = created
        .iter()
        .filter_map(|id| doc.item(*id).and_then(crate::design_tree::tree_parent))
        .filter(|parent| doc.item(*parent).is_some_and(is_slot_part))
        .collect();
    for slot in slots {
        if let Some(item) = doc.item_mut(slot) {
            overridden_mut(item).insert(Group::Slot);
        }
    }
}

// ------------------------------------------------------------------ commands on parts

/// Refuses a command that adds, reorders or removes parts of an instance: its structure is its main's (`C3.1`).
pub(crate) fn refuse_on_parts(doc: &Document, cmd: &crate::command::Command) -> Result<(), CommandError> {
    use crate::command::Command;
    let (ids, what) = match cmd {
        Command::ItemsReorder(reorder) => (&reorder.items, "reorder"),
        Command::ItemsDuplicate(duplicate) => (&duplicate.items, "duplicate"),
        _ => return Ok(()),
    };
    for id in ids {
        let Some(item) = doc.item(*id) else { continue };
        let is_part = matches!(role(item), Some(ComponentRole::Part(_)))
            || instance(item).is_some_and(|inner| inner.source.is_some());
        if is_part {
            return Err(CommandError(format!(
                "can't {what} \"{}\": it is inside an instance; {LOCKED_STRUCTURE}",
                item.name
            )));
        }
    }
    Ok(())
}

/// A delete of nodes inside an instance hides them instead (`C3.3`). Returns the ids left to delete.
pub(crate) fn hide_parts(doc: &mut Document, ids: &[Id]) -> Vec<Id> {
    if !doc.items.iter().any(|item| instance(item).is_some()) {
        return ids.to_vec();
    }
    let wanted: HashSet<Id> = ids.iter().copied().collect();
    let mut hidden: HashSet<Id> = HashSet::new();
    for item in doc.items.iter_mut().filter(|item| wanted.contains(&item.id)) {
        let is_part = matches!(role(item), Some(ComponentRole::Part(_)))
            || instance(item).is_some_and(|inner| inner.source.is_some());
        if is_part {
            item.is_hidden = true;
            hidden.insert(item.id);
        }
    }
    ids.iter().copied().filter(|id| !hidden.contains(id)).collect()
}

/// Every main that has an instance: for commands that can change any of them (Motion).
pub(crate) fn all_mains(doc: &Document) -> Dirty {
    Dirty {
        mains: doc.items.iter().filter_map(|item| instance(item).map(|inner| inner.main)).collect(),
        instances: Vec::new(),
    }
}
