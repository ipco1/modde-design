//! Keeping instances true to their mains (`C4`): after a command, the instances of the mains it changed are
//! rebuilt, and nothing else is touched.
//!
//! A rebuild gives each source node of the main (in tree order) its mirror in the instance. A mirror is the part
//! whose `source` is that node; after a swap or a variant switch, the part whose source has the same name path in its
//! own main; otherwise a new part. Matched parts keep their ids. Each mirror is the source's values, with the groups
//! its part overrides put back from the part's own values, then the instance's property values on top. When the
//! parts and their order are what they were, the new items are written over the old ones in place (the value path);
//! when they changed, the instance's block is replaced (the structural path). Both give the same document: a test
//! forces the structural path to check it.
//!
//! Instances nested in a main are rebuilt first (a main's rank is one more than the deepest main it holds an
//! instance of), so an instance of the outer main copies up-to-date content.

use super::super::MAX_NEW_NODES;
use crate::components::watch::{Dirty, overridden_of};
use crate::components::{
    self, ComponentRole, Group, Instance, ItemIndex, NamePath, Part, PropertyKind, PropertyValue, Tree, groups,
};
use crate::math::V2;
use crate::model::{Document, Id, Item, ItemKind};
use std::collections::{BTreeSet, HashMap, HashSet};

/// What a rebuild keeps of a part's overrides when the instance changes main.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Retention {
    /// Every override carries over to the part matched by name path (an ordinary sync, and a swap).
    All,
    /// A variant switch: an override survives where the two variants' nodes agree on that group; text always.
    WhereVariantsAgree,
}

#[cfg(test)]
thread_local! {
    /// Test switch: always replace an instance's block, never write the new items over the old ones.
    pub(crate) static FORCE_STRUCTURAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
thread_local! {
    /// Test counter: how many instances a sync rebuilt.
    pub(crate) static REBUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One instance to rebuild, with how its old parts are kept.
#[derive(Clone, Copy)]
struct Target {
    id: Id,
    retention: Retention,
    /// An instance placed inside a main: the instances of that main copy its content, so it is put in place first.
    is_inside_main: bool,
}

/// Rebuilds the instances of the dirty mains (and the ones named). Returns the roots it rebuilt, which
/// `place_parts` puts right once auto layout ran.
pub(crate) fn sync(doc: &mut Document, dirty: &Dirty) -> Vec<Id> {
    if dirty.is_empty() {
        return Vec::new();
    }
    let mut sync = Sync::new(doc);
    sync.refresh_defaults(&dirty.mains);
    let targets = sync.targets(dirty);
    let mut rebuilt = Vec::with_capacity(targets.len());
    for target in targets {
        if sync.done.contains(&target.id) {
            continue;
        }
        sync.rebuild(target, 0);
        if target.is_inside_main {
            sync.flush();
        }
        rebuilt.push(target.id);
    }
    sync.finish();
    rebuilt
}

/// Rebuilds one instance now (an operation that changed what it follows), with its nested ones.
pub(crate) fn rebuild_instance(doc: &mut Document, root: Id, retention: Retention) {
    let mut sync = Sync::new(doc);
    sync.rebuild(Target { id: root, retention, is_inside_main: false }, 0);
    sync.finish();
    doc.items.iter_mut().filter(|item| item.id == root).for_each(|item| {
        if let Some(ComponentRole::Instance(inner)) = &mut item.component {
            inner.needs_placing = true;
        }
    });
}

struct Sync<'a> {
    doc: &'a mut Document,
    tree: Tree,
    index: ItemIndex,
    /// Roots rebuilt already, nested ones included.
    done: HashSet<Id>,
    /// Blocks to put in place of an instance's old content at the end: root → (old ids, new items).
    replaced: Vec<(Id, Vec<Id>, Vec<Item>)>,
}

/// The nodes of a main an instance mirrors, in tree order: everything below it, but not below a nested instance
/// (that one is rebuilt from its own main) or a slot (its content is each instance's own).
pub(crate) fn sources(doc: &Document, tree: &Tree, index: &ItemIndex, main: Id) -> Vec<Id> {
    let mut found = Vec::new();
    let mut stack: Vec<Id> = tree.children_of(main).iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        found.push(id);
        let item = index.get(doc, id);
        let is_nested_instance = item.and_then(components::instance).is_some();
        let is_slot = item.is_some_and(components::is_slot);
        if !is_nested_instance && !is_slot && found.len() < MAX_NEW_NODES {
            stack.extend(tree.children_of(id).iter().rev());
        }
    }
    found
}

impl<'a> Sync<'a> {
    fn new(doc: &'a mut Document) -> Sync<'a> {
        let tree = Tree::of(doc);
        let index = ItemIndex::of(doc);
        Sync { doc, tree, index, done: HashSet::new(), replaced: Vec::new() }
    }

    fn item(&self, id: Id) -> Option<&Item> {
        self.index.get(self.doc, id)
    }

    // ------------------------------------------------------------- defaults

    /// A property's default is what the node it drives shows in its main (`C5.7`): hiding the node, or editing the
    /// text, changes the default. A set's properties follow its first variant. Copies of other pages follow their
    /// source.
    fn refresh_defaults(&mut self, mains: &HashSet<Id>) {
        let mut updates: Vec<(Id, usize, PropertyValue)> = Vec::new();
        for main in mains {
            let Some(item) = self.item(*main).filter(|item| components::linked(item).is_none()) else { continue };
            let has_own = matches!(&item.component, Some(ComponentRole::Main(data)) if !data.properties.is_empty());
            let holder = match (has_own, item.frame) {
                (true, _) | (false, None) => item.id,
                (false, Some(set)) => set,
            };
            if holder != item.id {
                let first = self.tree.children_of(holder).iter().find(|child| self.item(**child).is_some_and(components::is_main));
                if first != Some(main) {
                    continue;
                }
            }
            let Some(holder_item) = self.item(holder) else { continue };
            for (index, definition) in super::own_definitions(holder_item).iter().enumerate() {
                let Some(node) = self.tree.find(self.doc, *main, &definition.target).and_then(|node| self.item(node)) else {
                    continue;
                };
                let value = match (&definition.kind, &node.kind) {
                    (PropertyKind::Boolean, _) => PropertyValue::Bool(!node.is_hidden),
                    (PropertyKind::Text, ItemKind::Text { text, .. }) => {
                        PropertyValue::Text(crate::richtext::plain_text(text))
                    }
                    (PropertyKind::InstanceSwap, _) => match components::instance(node) {
                        Some(nested) => PropertyValue::Component(nested.main),
                        None => continue,
                    },
                    (PropertyKind::Text, _) => continue,
                };
                if value != definition.default {
                    updates.push((holder, index, value));
                }
            }
        }
        for (holder, index, value) in updates {
            let Some(position) = self.index.position(holder) else { continue };
            match &mut self.doc.items[position].component {
                Some(ComponentRole::Main(data)) => data.properties[index].default = value,
                Some(ComponentRole::Set(data)) => data.properties[index].default = value,
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------- what to rebuild

    /// The instances to rebuild, innermost mains first. The dirty set grows outward: a main that holds an instance
    /// of a dirty main is dirty too.
    fn targets(&mut self, dirty: &Dirty) -> Vec<Target> {
        let instances: Vec<(Id, Id, Option<Id>)> = self
            .doc
            .items
            .iter()
            .filter_map(|item| components::instance(item).map(|inner| (item.id, inner.main, inner.source)))
            .collect();
        // For each main, the mains of the instances placed inside it.
        let mut holds: HashMap<Id, Vec<Id>> = HashMap::new();
        let mut holder_of: HashMap<Id, Id> = HashMap::new();
        for (id, main, source) in &instances {
            if source.is_some() {
                continue;
            }
            if let Some(holder) = self.tree.enclosing_main(&self.index, self.doc, *id).filter(|holder| holder != id) {
                holds.entry(holder).or_default().push(*main);
                holder_of.insert(*id, holder);
            }
        }
        let mut dirty_mains = dirty.mains.clone();
        loop {
            let before = dirty_mains.len();
            for (holder, inner) in &holds {
                if inner.iter().any(|main| dirty_mains.contains(main)) {
                    dirty_mains.insert(*holder);
                }
            }
            if dirty_mains.len() == before {
                break;
            }
        }
        let mut ranks: HashMap<Id, usize> = HashMap::new();
        let mut targets: Vec<(usize, bool, usize, Target)> = Vec::new();
        for (order, (id, main, _)) in instances.iter().enumerate() {
            let forced = dirty.instances.contains(id);
            if !dirty_mains.contains(main) && !forced {
                continue;
            }
            let rank = rank_of(*main, &holds, &mut ranks, 0);
            let is_inside_main = holder_of.contains_key(id);
            targets.push((rank, !is_inside_main, order, Target { id: *id, retention: Retention::All, is_inside_main }));
        }
        targets.sort_by_key(|(rank, is_ordinary, order, _)| (*rank, *is_ordinary, *order));
        targets.into_iter().map(|(_, _, _, target)| target).collect()
    }

    // ------------------------------------------------------------- rebuilding

    /// Rebuilds one instance: its own look, then its content.
    fn rebuild(&mut self, target: Target, depth: usize) {
        if depth > components::MAX_NESTING || !self.done.insert(target.id) {
            return;
        }
        let Some(root) = self.item(target.id).cloned() else { return };
        let Some(inst) = components::instance(&root).cloned() else { return };
        let Some(main) = self.item(inst.main).filter(|main| components::is_main(main)).cloned() else { return };
        if target.id == main.id || self.is_inside(target.id, main.id) {
            return;
        }
        #[cfg(test)]
        REBUILT.with(|count| count.set(count.get() + 1));
        let outer = inst.source.and_then(|source| self.item(source)).filter(|outer| {
            components::instance(outer).is_some_and(|outer| outer.main == inst.main)
        });
        let look = outer.cloned().unwrap_or_else(|| main.clone());
        let layers = outer.map(|outer| self.parts_by_source(outer.id));
        let mut new_root = self.root_item(&root, &inst, &main, &look);
        let block = self.build_block(&new_root, &inst, &main, layers.as_ref(), target.retention, depth);
        link_children(&mut new_root, &block.mirror_of, main.id);
        restore_sizing(&mut new_root, &block.sizing_kept, &root);
        let position = self.index.position(root.id).expect("the instance is in the board");
        self.doc.items[position] = new_root;
        let old_ids = self.tree.descendants(root.id);
        let new_ids: Vec<Id> = block.items.iter().map(|item| item.id).collect();
        #[cfg(test)]
        let forced = FORCE_STRUCTURAL.with(std::cell::Cell::get);
        #[cfg(not(test))]
        let forced = false;
        if new_ids == old_ids && !forced {
            for item in block.items {
                if let Some(position) = self.index.position(item.id) {
                    self.doc.items[position] = item;
                }
            }
        } else {
            self.replaced.push((root.id, old_ids, block.items));
        }
    }

    fn is_inside(&self, node: Id, ancestor: Id) -> bool {
        let mut current = self.tree.parent.get(&node).copied();
        for _ in 0..crate::kinds::frame::MAX_DEPTH {
            let Some(id) = current else { return false };
            if id == ancestor {
                return true;
            }
            current = self.tree.parent.get(&id).copied();
        }
        false
    }

    /// The instance's own item after the rebuild: the look of `look` with the groups it overrides put back, and
    /// what is its own kept (place, rotation, and for a root its name, visibility and lock).
    fn root_item(&self, old: &Item, inst: &Instance, main: &Item, look: &Item) -> Item {
        let own: &[Group] = if inst.source.is_none() { &ROOT_OWN } else { &NESTED_OWN };
        let mut item = look.clone();
        item.id = old.id;
        item.created.clone_from(&old.created);
        item.edited.clone_from(&old.edited);
        item.synced = None;
        item.key.clone_from(&old.key);
        item.parent = old.parent;
        item.frame = old.frame;
        item.group = old.group;
        item.is_locked = old.is_locked;
        item.transform.rotation = old.transform.rotation;
        item.transform.scale = old.transform.scale;
        for group in inst.overridden.iter().copied().filter(|group| !own.contains(group)) {
            groups::copy(old, &mut item, group);
        }
        let owns_name_and_visibility = inst.source.is_none();
        if owns_name_and_visibility {
            groups::copy(old, &mut item, Group::Name);
            groups::copy(old, &mut item, Group::Visible);
        }
        let old_corner = old.transform.pos - old.transform.size * 0.5;
        let follows_main = inst.main_size.is_none_or(|size| size == old.transform.size);
        let size = if follows_main && !inst.overridden.contains(&Group::Size) { main.transform.size } else { old.transform.size };
        item.transform.size = size;
        item.transform.pos = old_corner + size * 0.5;
        if let ItemKind::Frame(data) = &mut item.kind {
            data.is_cover = false;
            data.slot = false;
        }
        let mut next = inst.clone();
        next.main_size = Some(main.transform.size);
        next.needs_placing = true;
        item.component = Some(ComponentRole::Instance(Box::new(next)));
        item
    }

    /// The content of an instance: one item per source node of its main, in tree order, each followed by what it
    /// brings (a nested instance's parts, a slot's content). `layers` are the outer main's changes to a nested
    /// instance's parts, by the node they mirror.
    fn build_block(
        &mut self,
        root: &Item,
        inst: &Instance,
        main: &Item,
        layers: Option<&HashMap<Id, Item>>,
        retention: Retention,
        depth: usize,
    ) -> Block {
        let sources = sources(self.doc, &self.tree, &self.index, main.id);
        let old_parts = self.direct_parts(root.id);
        let matched = self.match_parts(main.id, &sources, &old_parts, retention);
        let mut mirror_of: HashMap<Id, Id> = HashMap::new();
        for source in &sources {
            let mirror = match matched.get(source) {
                Some(found) => found.old.id,
                None => self.doc.alloc_id(),
            };
            mirror_of.insert(*source, mirror);
        }
        let driven = self.driven_values(main.id, inst);
        let root_corner = root.transform.pos - root.transform.size * 0.5;
        let main_corner = main.transform.pos - main.transform.size * 0.5;
        let mut block = Block { items: Vec::with_capacity(sources.len()), mirror_of, sizing_kept: HashMap::new() };
        let mut direct: Vec<usize> = Vec::with_capacity(sources.len());
        for source_id in &sources {
            let Some(source) = self.item(*source_id).cloned() else { continue };
            let mirror_id = block.mirror_of[source_id];
            let found = matched.get(source_id);
            let old = found.map(|found| &found.old);
            let kept = found.map_or_else(BTreeSet::new, |found| found.kept.clone());
            let layer = layers.and_then(|layers| layers.get(source_id));
            let mut item = self.derive(&source, layer, old, mirror_id, kept);
            if let Some(ComponentRole::Instance(inner)) = &source.component {
                self.shape_nested(&mut item, inner, old, driven.get(source_id));
            } else {
                apply_driven(&mut item, driven.get(source_id));
            }
            let source_corner = source.transform.pos - source.transform.size * 0.5;
            let target = root_corner + (source_corner - main_corner) + source.transform.size * 0.5;
            item.transform.pos = match old {
                Some(old) if self.is_laid_out(&source) => old.transform.pos,
                _ => target,
            };
            item.frame = remap(source.frame, &block.mirror_of, main.id, root.id);
            item.group = remap(source.group, &block.mirror_of, main.id, root.id);
            if overridden_of(&item).contains(&Group::Sizing) {
                block.sizing_kept.insert(mirror_id, ());
            }
            let shift = old.map(|old| item.transform.pos - old.transform.pos);
            let mut extra: Vec<Item> = Vec::new();
            if components::instance(&item).is_some() {
                self.done.insert(item.id);
                extra = self.nested_block(&mut item, &source, old, depth);
            } else if components::is_slot(&source) && let (Some(old), Some(shift)) = (old, shift) {
                extra = self.slot_content(&mut item, old, shift);
            }
            direct.push(block.items.len());
            block.items.push(item);
            block.items.extend(extra);
        }
        // Frames list the settings of their children by id: the mirrors' ids, not the main's.
        for position in direct {
            let item = &mut block.items[position];
            link_children(item, &block.mirror_of, main.id);
            if let Some(was) = old_parts.iter().find(|old| old.id == item.id) {
                restore_sizing(item, &block.sizing_kept, was);
            }
        }
        let _ = depth;
        block
    }

    /// A mirror of `source`: its values, then the groups the old part overrides, put back.
    fn derive(&self, source: &Item, layer: Option<&Item>, old: Option<&Item>, id: Id, kept: BTreeSet<Group>) -> Item {
        let mut item = source.clone();
        item.id = id;
        item.synced = None;
        item.created = old.and_then(|old| old.created.clone());
        item.edited = old.and_then(|old| old.edited.clone());
        if let Some(old) = old {
            item.is_locked = old.is_locked;
        }
        if let ItemKind::Frame(data) = &mut item.kind {
            data.is_cover = false;
        }
        if let Some(layer) = layer {
            for group in overridden_of(layer) {
                groups::copy(layer, &mut item, *group);
            }
        }
        if let Some(old) = old {
            for group in &kept {
                groups::copy(old, &mut item, *group);
            }
        }
        item.component = Some(match &source.component {
            Some(ComponentRole::Instance(inner)) => {
                let mut nested = (**inner).clone();
                nested.source = Some(source.id);
                nested.overridden = kept;
                nested.needs_placing = false;
                ComponentRole::Instance(Box::new(nested))
            }
            _ => ComponentRole::Part(Part { source: source.id, overridden: kept }),
        });
        item
    }

    /// A nested instance mirror's own main and property values: the outer main's, unless this instance changed them.
    fn shape_nested(&self, item: &mut Item, source_instance: &Instance, old: Option<&Item>, driven: Option<&DrivenValue>) {
        let old_instance = old.and_then(components::instance);
        let Some(ComponentRole::Instance(nested)) = &mut item.component else { return };
        nested.main = source_instance.main;
        nested.properties.clone_from(&source_instance.properties);
        if let Some(old_instance) = old_instance {
            if nested.overridden.contains(&Group::Swap) || nested.overridden.contains(&Group::Variant) {
                if self.index.get(self.doc, old_instance.main).is_some_and(components::is_main) {
                    nested.main = old_instance.main;
                } else {
                    nested.overridden.remove(&Group::Swap);
                    nested.overridden.remove(&Group::Variant);
                }
            }
            if nested.overridden.contains(&Group::Props) {
                nested.properties.clone_from(&old_instance.properties);
            }
            nested.main_size = old_instance.main_size;
        }
        if let Some(driven) = driven {
            if let Some(main) = driven.swap.filter(|main| self.index.get(self.doc, *main).is_some_and(components::is_main)) {
                nested.main = main;
            }
            apply_driven_visible_text(item, driven);
        }
    }

    /// The parts of a nested instance's mirror, rebuilt from its main (which may be another than the outer main's
    /// nested instance's: a swap, a variant, an instance swap property).
    fn nested_block(&mut self, item: &mut Item, source: &Item, old: Option<&Item>, depth: usize) -> Vec<Item> {
        let Some(nested) = components::instance(item).cloned() else { return Vec::new() };
        let Some(nested_main) = self.item(nested.main).filter(|main| components::is_main(main)).cloned() else {
            return old.map(|old| self.carry_old_block(old)).unwrap_or_default();
        };
        if depth >= components::MAX_NESTING {
            return Vec::new();
        }
        let outer_main = components::instance(source).map(|outer| outer.main);
        let follows_outer = outer_main == Some(nested.main);
        if !follows_outer {
            // Another main: its look, with what this instance keeps of its own.
            let kept = overridden_of(item).clone();
            let mut placed = self.derive(&nested_main, None, old, item.id, kept);
            groups::copy(item, &mut placed, Group::Name);
            groups::copy(item, &mut placed, Group::Visible);
            placed.key.clone_from(&item.key);
            placed.frame = item.frame;
            placed.group = item.group;
            placed.transform.pos = item.transform.pos;
            placed.component = item.component.clone();
            *item = placed;
        }
        let layers = follows_outer.then(|| self.parts_by_source(source.id));
        let block = self.build_block(item, &nested, &nested_main, layers.as_ref(), Retention::All, depth + 1);
        link_children(item, &block.mirror_of, nested_main.id);
        if let Some(old) = old {
            restore_sizing(item, &block.sizing_kept, old);
        }
        if let Some(ComponentRole::Instance(inner)) = &mut item.component {
            inner.main_size = Some(nested_main.transform.size);
        }
        block.items
    }

    fn carry_old_block(&self, old: &Item) -> Vec<Item> {
        self.tree.descendants(old.id).into_iter().filter_map(|id| self.item(id).cloned()).collect()
    }

    /// The direct parts of `root` by the node they mirror, as they are now.
    fn parts_by_source(&self, root: Id) -> HashMap<Id, Item> {
        self.direct_parts(root).into_iter().filter_map(|part| Some((source_of(&part)?, part))).collect()
    }

    /// What an instance put in a slot: its items move with the slot, and the slot's `slot` group is set while it
    /// has any. The slot part's layout settings for them stay with it.
    fn slot_content(&self, slot: &mut Item, old: &Item, shift: V2) -> Vec<Item> {
        let mut content: Vec<Item> = Vec::new();
        for inner in self.tree.descendants(old.id) {
            let Some(mut item) = self.item(inner).cloned() else { continue };
            item.transform.pos = item.transform.pos + shift;
            content.push(item);
        }
        if let (ItemKind::Frame(data), ItemKind::Frame(old_data)) = (&mut slot.kind, &old.kind) {
            data.children.extend(old_data.children.iter().map(|(child, layout)| (*child, *layout)));
        }
        if let Some(ComponentRole::Part(part)) = &mut slot.component {
            if content.is_empty() {
                part.overridden.remove(&Group::Slot);
            } else {
                part.overridden.insert(Group::Slot);
            }
        }
        content
    }

    // ------------------------------------------------------------- matching

    /// The parts of an instance that mirror its nodes (not what a nested instance or a slot holds), in tree order.
    fn direct_parts(&self, root: Id) -> Vec<Item> {
        let mut found = Vec::new();
        let mut stack: Vec<Id> = self.tree.children_of(root).iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            let Some(item) = self.item(id) else { continue };
            match &item.component {
                Some(ComponentRole::Part(_)) => {
                    found.push(item.clone());
                    if !components::is_slot(item) {
                        stack.extend(self.tree.children_of(id).iter().rev());
                    }
                }
                Some(ComponentRole::Instance(nested)) if nested.source.is_some() => found.push(item.clone()),
                _ => {}
            }
        }
        found
    }

    /// Which old part mirrors each source node: by source id, else by the name path of the old part's source in its
    /// own main. Each old part is used once.
    fn match_parts(&self, main: Id, sources: &[Id], old: &[Item], retention: Retention) -> HashMap<Id, Found> {
        let wanted: HashSet<Id> = sources.iter().copied().collect();
        let mut matched: HashMap<Id, Found> = HashMap::new();
        let mut used: HashSet<Id> = HashSet::new();
        for part in old {
            let Some(source) = source_of(part) else { continue };
            if wanted.contains(&source) && !matched.contains_key(&source) {
                matched.insert(source, Found { old: part.clone(), kept: overridden_of(part).clone() });
                used.insert(part.id);
            }
        }
        let unmatched_old: Vec<&Item> = old.iter().filter(|part| !used.contains(&part.id)).collect();
        if unmatched_old.is_empty() || matched.len() == sources.len() {
            return matched;
        }
        let mut by_path: HashMap<NamePath, &Item> = HashMap::new();
        for part in unmatched_old {
            let Some(source) = source_of(part) else { continue };
            let Some(old_main) = self.tree.enclosing_main(&self.index, self.doc, source) else { continue };
            if let Some(path) = self.tree.name_path(&self.index, self.doc, old_main, source) {
                by_path.entry(path).or_insert(part);
            }
        }
        let unmatched_sources: Vec<Id> = sources.iter().copied().filter(|source| !matched.contains_key(source)).collect();
        for source in unmatched_sources {
            let Some(path) = self.tree.name_path(&self.index, self.doc, main, source) else { continue };
            let Some(part) = by_path.remove(&path) else { continue };
            let kept = self.retained(part, source, retention);
            matched.insert(source, Found { old: part.clone(), kept });
        }
        matched
    }

    /// The overrides a part brings to a node of another main: all, or (a variant switch) only where the variants
    /// agree; text always.
    fn retained(&self, part: &Item, new_source: Id, retention: Retention) -> BTreeSet<Group> {
        let all = overridden_of(part).clone();
        if retention == Retention::All {
            return all;
        }
        let (Some(was), Some(now)) = (source_of(part).and_then(|id| self.item(id)), self.item(new_source)) else {
            return all;
        };
        all.into_iter().filter(|group| *group == Group::Text || groups::is_equal(was, now, *group)).collect()
    }

    fn is_laid_out(&self, item: &Item) -> bool {
        if item.group.is_some() {
            return false;
        }
        let Some(parent) = self.tree.parent.get(&item.id).and_then(|parent| self.item(*parent)) else { return false };
        match &parent.kind {
            ItemKind::Frame(data) if data.layout.is_some() => {
                !data.children.get(&item.id).is_some_and(|child| child.is_absolute)
            }
            _ => false,
        }
    }

    // ------------------------------------------------------------- properties

    /// What the instance's own property values put on its nodes: by the main's node they drive.
    fn driven_values(&self, main: Id, inst: &Instance) -> HashMap<Id, DrivenValue> {
        let mut driven: HashMap<Id, DrivenValue> = HashMap::new();
        for definition in components::definitions(self.doc, main) {
            let Some(value) = inst.properties.get(&definition.name) else { continue };
            let Some(node) = self.tree.find(self.doc, main, &definition.target) else { continue };
            let entry = driven.entry(node).or_default();
            match (definition.kind, value) {
                (PropertyKind::Boolean, PropertyValue::Bool(is_visible)) => entry.visible = Some(*is_visible),
                (PropertyKind::Text, PropertyValue::Text(text)) => entry.text = Some(text.clone()),
                (PropertyKind::InstanceSwap, PropertyValue::Component(swap)) => entry.swap = Some(*swap),
                _ => {}
            }
        }
        driven
    }

    // ------------------------------------------------------------- finishing

    /// Puts the replaced blocks in place, in one pass over the board, and takes the tree and the index again.
    fn flush(&mut self) {
        if self.replaced.is_empty() {
            return;
        }
        let mut gone: HashSet<Id> = HashSet::new();
        let mut after: HashMap<Id, Vec<Item>> = HashMap::new();
        for (root, old_ids, new_items) in std::mem::take(&mut self.replaced) {
            gone.extend(old_ids);
            after.insert(root, new_items);
        }
        let old_items = std::mem::take(&mut self.doc.items);
        let mut items = Vec::with_capacity(old_items.len());
        for item in old_items {
            if gone.contains(&item.id) {
                continue;
            }
            let id = item.id;
            items.push(item);
            if let Some(block) = after.remove(&id) {
                items.extend(block);
            }
        }
        self.doc.items = items;
        self.tree = Tree::of(self.doc);
        self.index = ItemIndex::of(self.doc);
    }

    fn finish(mut self) {
        self.flush();
    }
}

/// Groups an instance placed on its own keeps as its own.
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

/// Groups a nested instance's mirror keeps as its own when rebuilt by itself: the choices of main and properties.
const NESTED_OWN: [Group; 4] = [Group::Swap, Group::Variant, Group::Props, Group::Slot];

/// An old part and the overridden groups of it that carry to its new mirror.
struct Found {
    old: Item,
    kept: BTreeSet<Group>,
}

/// The new content of an instance.
struct Block {
    items: Vec<Item>,
    /// Source node → its mirror's id.
    mirror_of: HashMap<Id, Id>,
    /// Mirrors whose `sizing` group is overridden: their settings in the parent's layout stay.
    sizing_kept: HashMap<Id, ()>,
}

/// Values the instance's property values put on one node.
#[derive(Default, Clone)]
struct DrivenValue {
    visible: Option<bool>,
    text: Option<String>,
    swap: Option<Id>,
}

fn apply_driven(item: &mut Item, driven: Option<&DrivenValue>) {
    if let Some(driven) = driven {
        apply_driven_visible_text(item, driven);
    }
}

fn apply_driven_visible_text(item: &mut Item, driven: &DrivenValue) {
    if let Some(is_visible) = driven.visible {
        item.is_hidden = !is_visible;
    }
    if let (Some(words), ItemKind::Text { text, .. }) = (&driven.text, &mut item.kind) {
        text.clone_from(words);
    }
}

fn source_of(item: &Item) -> Option<Id> {
    match &item.component {
        Some(ComponentRole::Part(part)) => Some(part.source),
        Some(ComponentRole::Instance(nested)) => nested.source,
        _ => None,
    }
}

/// A mirror's parent: the instance for what is directly in the main, else the parent's mirror.
fn remap(parent: Option<Id>, mirror_of: &HashMap<Id, Id>, main: Id, root: Id) -> Option<Id> {
    let parent = parent?;
    if parent == main { Some(root) } else { mirror_of.get(&parent).copied().or(Some(parent)) }
}

/// A frame's settings for its children, keyed by the mirrors' ids instead of the main's.
fn link_children(item: &mut Item, mirror_of: &HashMap<Id, Id>, main: Id) {
    let root = item.id;
    remap_children(&mut item.kind, mirror_of, main, root);
}

/// As `link_children`, on a frame's data: a child that is the main itself becomes `instance`.
pub(super) fn remap_children(kind: &mut ItemKind, mirror_of: &HashMap<Id, Id>, main: Id, instance: Id) {
    let ItemKind::Frame(data) = kind else { return };
    data.children = std::mem::take(&mut data.children)
        .into_iter()
        .map(|(child, layout)| {
            let child = if child == main { instance } else { mirror_of.get(&child).copied().unwrap_or(child) };
            (child, layout)
        })
        .collect();
}

/// Puts back the sizing of the children whose `sizing` group is overridden, from the item as it was.
fn restore_sizing(item: &mut Item, kept: &HashMap<Id, ()>, was: &Item) {
    let (ItemKind::Frame(data), ItemKind::Frame(old_data)) = (&mut item.kind, &was.kind) else { return };
    for (child, layout) in data.children.iter_mut() {
        if kept.contains_key(child)
            && let Some(old_layout) = old_data.children.get(child)
        {
            groups::copy_sizing(old_layout, layout);
        }
    }
}

/// A main's rank: 0 when it holds no instance, else one more than the deepest main it holds an instance of.
fn rank_of(main: Id, holds: &HashMap<Id, Vec<Id>>, memo: &mut HashMap<Id, usize>, depth: usize) -> usize {
    if let Some(rank) = memo.get(&main) {
        return *rank;
    }
    if depth > components::MAX_NESTING {
        return 0;
    }
    let rank = holds
        .get(&main)
        .map_or(0, |inner| inner.iter().map(|inside| rank_of(*inside, holds, memo, depth + 1) + 1).max().unwrap_or(0));
    memo.insert(main, rank);
    rank
}

/// Parts outside any instance (a part copied out, an instance deleted around it) become plain nodes, and nested
/// instances whose outer instance is gone stand on their own.
pub(crate) fn clear_stray_parts(doc: &mut Document) {
    let has_parts = doc.items.iter().any(|item| {
        matches!(&item.component, Some(ComponentRole::Part(_)))
            || components::instance(item).is_some_and(|instance| instance.source.is_some())
    });
    if !has_parts {
        return;
    }
    let tree = Tree::of(doc);
    let index = ItemIndex::of(doc);
    let mut strays: HashSet<Id> = HashSet::new();
    let mut loose: HashSet<Id> = HashSet::new();
    for item in &doc.items {
        let is_part = matches!(&item.component, Some(ComponentRole::Part(_)));
        let is_nested = components::instance(item).is_some_and(|instance| instance.source.is_some());
        if !is_part && !is_nested {
            continue;
        }
        let parent_outer = tree.parent.get(&item.id).and_then(|parent| outer_instance(&tree, &index, doc, *parent));
        match (is_part, parent_outer) {
            (true, None) => {
                strays.insert(item.id);
            }
            (false, None) => {
                loose.insert(item.id);
            }
            _ => {}
        }
    }
    for item in doc.items.iter_mut() {
        if strays.contains(&item.id) {
            components::make_plain(item);
        } else if loose.contains(&item.id)
            && let Some(ComponentRole::Instance(instance)) = &mut item.component
        {
            instance.source = None;
            instance.overridden.clear();
        }
    }
}

/// `Tree::outer_instance` over an index.
fn outer_instance(tree: &Tree, index: &ItemIndex, doc: &Document, node: Id) -> Option<Id> {
    let mut outer = None;
    let mut current = Some(node);
    for _ in 0..=crate::kinds::frame::MAX_DEPTH {
        let Some(id) = current else { break };
        let item = index.get(doc, id);
        match item.and_then(components::role) {
            Some(ComponentRole::Instance(_)) => outer = Some(id),
            Some(ComponentRole::Part(_)) => {
                if id != node && item.is_some_and(components::is_slot_part) {
                    break;
                }
            }
            _ => break,
        }
        current = tree.parent.get(&id).copied();
    }
    outer
}

/// Puts every part that its parent doesn't lay out where its source sits in the main, measured from its parent's
/// corner, and moves what is inside a moved part with it. Run after auto layout, which places the laid-out parts
/// but leaves the content of a frame it moved for the first time where it was. Only the instances a sync rebuilt
/// ask for it.
pub(crate) fn place_parts(doc: &mut Document) {
    let wants: Vec<Id> = doc
        .items
        .iter()
        .filter(|item| components::instance(item).is_some_and(|inner| inner.needs_placing))
        .map(|item| item.id)
        .collect();
    if wants.is_empty() {
        return;
    }
    let tree = Tree::of(doc);
    let index = ItemIndex::of(doc);
    let mut roots: Vec<Id> = Vec::new();
    for id in wants {
        let outermost = outer_instance(&tree, &index, doc, id).unwrap_or(id);
        if !roots.contains(&outermost) {
            roots.push(outermost);
        }
    }
    let mut moves: Vec<(Id, V2)> = Vec::new();
    for root in roots {
        let mut deltas: HashMap<Id, V2> = HashMap::new();
        for id in tree.descendants(root) {
            let Some(parent) = tree.parent.get(&id).copied() else { continue };
            let inherited = deltas.get(&parent).copied().unwrap_or(V2::ZERO);
            let Some(item) = index.get(doc, id) else { continue };
            let desired = source_of(item).and_then(|source| {
                let source_item = index.get(doc, source)?;
                if is_laid_out_item(doc, &index, &tree, source_item) {
                    return None;
                }
                let source_parent = index.get(doc, *tree.parent.get(&source)?)?;
                let parent_item = index.get(doc, parent)?;
                let offset = corner(source_item) - corner(source_parent);
                Some(corner(parent_item) + offset)
            });
            let mut position = item.transform.pos + inherited;
            let mut total = inherited;
            if let Some(desired) = desired {
                let shift = desired - (position - item.transform.size * 0.5);
                position = position + shift;
                total = total + shift;
            }
            if total != V2::ZERO {
                deltas.insert(id, total);
            }
            moves.push((id, position));
        }
    }
    for (id, position) in moves {
        if let Some(item) = doc.item_mut(id) {
            item.transform.pos = position;
        }
    }
    for item in doc.items.iter_mut() {
        if let Some(ComponentRole::Instance(inner)) = &mut item.component {
            inner.needs_placing = false;
        }
    }
}

fn is_laid_out_item(doc: &Document, index: &ItemIndex, tree: &Tree, item: &Item) -> bool {
    if item.group.is_some() {
        return false;
    }
    let Some(parent) = tree.parent.get(&item.id).and_then(|parent| index.get(doc, *parent)) else { return false };
    match &parent.kind {
        ItemKind::Frame(data) if data.layout.is_some() => !data.children.get(&item.id).is_some_and(|child| child.is_absolute),
        _ => false,
    }
}

fn corner(item: &Item) -> V2 {
    item.transform.pos - item.transform.size * 0.5
}
