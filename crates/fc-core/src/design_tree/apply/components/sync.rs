//! Keeping instances true to their mains: the rebuild of one instance from its main (its parts keep their ids, then
//! property values and overrides are laid over), the sync of a whole board after each command, and the placing of
//! free parts after auto layout. The model is in `crate::components`.

use super::super::Run;
use super::{definitions, keep_edit};
use crate::components::{self, ComponentRole, Instance, Override, Part, Tree};
use crate::design_tree::spec::{NodeProps, NodeRef};
use crate::model::{Document, Id, Item, ItemKind};
use crate::variables::Palette;
use std::collections::{BTreeMap, HashMap, HashSet};

impl Run<'_> {

    /// Rebuilds one instance from its main: its own look, its parts (same ids as before), its nested instances,
    /// then its property values and overrides. Nothing when the main is gone.
    pub(super) fn sync_instance(&mut self, id: Id, depth: usize) {
        if depth > components::MAX_NESTING {
            return;
        }
        let Some(mut instance) = self.doc.item(id).and_then(components::instance).cloned() else { return };
        let Some(main) = self.doc.item(instance.main).filter(|main| components::is_main(main)).cloned() else { return };
        let tree = Tree::of(self.doc);
        if id == main.id || self.is_under(id, main.id) {
            return;
        }
        let sources = sources(self.doc, &tree, main.id);
        let old_block: Vec<Id> = tree.descendants(id);
        let mut old_items: HashMap<Id, Item> = HashMap::new();
        let mut mirror_of: HashMap<Id, Id> = HashMap::new();
        for old in &old_block {
            let Some(item) = self.doc.item(*old) else { continue };
            let source = match &item.component {
                Some(ComponentRole::Part(part)) => Some(part.source),
                Some(ComponentRole::Instance(nested)) => nested.source,
                _ => None,
            };
            let is_direct = tree.nearest_instance(self.doc, *old) == Some(id);
            if let Some(source) = source.filter(|_| is_direct) {
                mirror_of.entry(source).or_insert(*old);
            }
            old_items.insert(*old, item.clone());
        }
        for source in &sources {
            if !mirror_of.contains_key(source) {
                let new_id = self.doc.alloc_id();
                mirror_of.insert(*source, new_id);
            }
        }
        let remap = |parent: Option<Id>| -> Option<Id> {
            let parent = parent?;
            if parent == main.id { Some(id) } else { mirror_of.get(&parent).copied().or(Some(parent)) }
        };
        // The instance itself: the main's look, its own place, name and mode.
        let root = self.doc.item(id).cloned().expect("an instance");
        let root_corner = root.transform.pos - root.transform.size * 0.5;
        let follows_main = instance.main_size.is_none_or(|size| size == root.transform.size);
        let size = if follows_main { main.transform.size } else { root.transform.size };
        let main_corner = main.transform.pos - main.transform.size * 0.5;
        let mut block: Vec<Item> = Vec::with_capacity(sources.len());
        let mut nested: Vec<Id> = Vec::new();
        // Instances the user put in this instance's slots: rebuilt from their own mains after this one.
        let mut slotted: Vec<Id> = Vec::new();
        for source_id in &sources {
            let Some(source) = self.doc.item(*source_id) else { continue };
            let mirror_id = mirror_of[source_id];
            let old = old_items.get(&mirror_id);
            let mut item = source.clone();
            item.id = mirror_id;
            item.created = old.and_then(|old| old.created.clone());
            item.edited = old.and_then(|old| old.edited.clone());
            item.synced = None;
            item.frame = remap(source.frame);
            item.group = remap(source.group);
            remap_children(&mut item.kind, &mirror_of, main.id, id);
            if let ItemKind::Frame(data) = &mut item.kind {
                data.is_cover = false;
            }
            item.component = Some(match &source.component {
                Some(ComponentRole::Instance(inner)) => {
                    nested.push(mirror_id);
                    ComponentRole::Instance(Box::new(Instance { source: Some(*source_id), ..(**inner).clone() }))
                }
                _ => ComponentRole::Part(Part { source: *source_id }),
            });
            let source_corner = source.transform.pos - source.transform.size * 0.5;
            let target = root_corner + (source_corner - main_corner) + source.transform.size * 0.5;
            item.transform.pos = match old {
                Some(old) if is_laid_out(self.doc, &tree, source) => old.transform.pos,
                _ => target,
            };
            let slot_shift = old.map(|old| item.transform.pos - old.transform.pos);
            if components::is_slot(source)
                && let Some(old) = old
                && let (ItemKind::Frame(data), ItemKind::Frame(old_data)) = (&mut item.kind, &old.kind)
            {
                // The layout settings of what the instance put in the slot (the main's slot is empty).
                data.children.extend(old_data.children.iter().map(|(child, layout)| (*child, *layout)));
            }
            block.push(item);
            if components::is_slot(source)
                && let (Some(old), Some(shift)) = (old, slot_shift)
            {
                // The slot's content stays, moved along with the slot. A slot the main no longer has, or no longer
                // marks, takes its content with it.
                for inner in tree.descendants(old.id) {
                    let Some(mut content) = old_items.get(&inner).cloned() else { continue };
                    content.transform.pos = content.transform.pos + shift;
                    let is_own_instance = components::instance(&content).is_some_and(|held| held.source.is_none());
                    if is_own_instance && tree.nearest_instance(self.doc, inner) == Some(id) {
                        slotted.push(inner);
                    }
                    block.push(content);
                }
            }
            if let Some(old) = old.filter(|_| nested.last() == Some(&mirror_id)) {
                // A nested instance brings its own parts along; its sync below brings them up to date.
                let inner_ids = tree.descendants(old.id);
                block.extend(inner_ids.iter().filter_map(|inner| old_items.get(inner).cloned()));
            }
        }
        instance.main_size = Some(main.transform.size);
        let gone: HashSet<Id> = old_block.iter().copied().collect();
        self.doc.items.retain(|item| !gone.contains(&item.id));
        let root_index = self.doc.items.iter().position(|item| item.id == id).expect("the instance stays");
        let tail = self.doc.items.split_off(root_index + 1);
        self.doc.items.extend(block);
        self.doc.items.extend(tail);
        {
            let root = self.doc.item_mut(id).expect("the instance stays");
            let mode = match &root.kind {
                ItemKind::Frame(data) => data.variable_mode.clone(),
                _ => None,
            };
            root.kind = main.kind.clone();
            remap_children(&mut root.kind, &mirror_of, main.id, id);
            if let ItemKind::Frame(data) = &mut root.kind {
                data.variable_mode = mode;
                // The instance is a copy of the main: only the main can be the board's cover (`frame_update`).
                data.is_cover = false;
            }
            root.style = main.style.clone();
            root.tokens = main.tokens.clone();
            root.paint = main.paint.clone();
            root.typeface = main.typeface.clone();
            root.transform.size = size;
            root.transform.pos = root_corner + size * 0.5;
            root.component = Some(ComponentRole::Instance(Box::new(instance.clone())));
        }
        self.apply_changes(id, &instance, &nested, depth);
        for inner in slotted {
            self.sync_instance(inner, depth + 1);
        }
    }

    /// Lays an instance's property values, own changes and overrides over its rebuilt content, nested instances'
    /// swaps and variants first (they change what is rebuilt).
    fn apply_changes(&mut self, id: Id, instance: &Instance, nested: &[Id], depth: usize) {
        let tree = Tree::of(self.doc);
        let mut layers: Vec<(Option<String>, Override)> = Vec::new();
        for definition in definitions(self.doc, &tree, instance.main) {
            let value = instance.properties.get(&definition.name).unwrap_or(&definition.default);
            if let Some(edit) = definition.as_override(value) {
                layers.push((Some(definition.target.clone()), edit));
            }
        }
        layers.push((None, Override { props: instance.own.clone(), ..Override::default() }));
        layers.extend(instance.overrides.iter().map(|(path, edit)| (Some(path.clone()), edit.clone())));
        for (path, edit) in &layers {
            let Some(path) = path else { continue };
            let Some(target) = tree.find(self.doc, id, path) else { continue };
            if nested.contains(&target) {
                self.change_nested(&tree, target, edit);
            }
        }
        for inner in nested {
            self.sync_instance(*inner, depth + 1);
        }
        let tree = Tree::of(self.doc);
        for (path, edit) in &layers {
            if edit.props == NodeProps::default() {
                continue;
            }
            let target = match path {
                None => Some(id),
                Some(path) => tree.find(self.doc, id, path),
            };
            if let Some(target) = target {
                // ponytail: an override that no longer fits its node (the main's node changed type) is skipped
                // silently; design_check could list them when someone needs it.
                if self.set_props(target, &edit.props, false).is_err() {
                    continue;
                }
            }
        }
    }

    /// Gives a nested instance the swap, variant and property values an outer override asks for.
    fn change_nested(&mut self, tree: &Tree, nested: Id, edit: &Override) {
        let Some(mut inner) = self.doc.item(nested).and_then(components::instance).cloned() else { return };
        if let Some(NodeRef::Id(main)) = edit.component
            && self.doc.item(main).is_some_and(components::is_main)
        {
            inner.main = main;
        }
        if !edit.variant.is_empty()
            && let Ok(main) = self.variant_of(tree, inner.main, &edit.variant)
        {
            inner.main = main;
        }
        inner.properties.extend(edit.properties.iter().map(|(name, value)| (name.clone(), value.clone())));
        if let Some(item) = self.doc.item_mut(nested) {
            item.component = Some(ComponentRole::Instance(Box::new(inner)));
        }
    }
}

/// The nodes of a main an instance mirrors, in tree order: everything below it, but not below a nested instance
/// (that one is rebuilt from its own main) or a slot (its content is each instance's own).
pub(super) fn sources(doc: &Document, tree: &Tree, main: Id) -> Vec<Id> {
    let mut found = Vec::new();
    let mut stack: Vec<Id> = tree.children_of(main).iter().rev().copied().collect();
    while let Some(id) = stack.pop() {
        found.push(id);
        let is_nested_instance = doc.item(id).and_then(components::instance).is_some();
        let is_slot = doc.item(id).is_some_and(components::is_slot);
        if !is_nested_instance && !is_slot && found.len() < crate::design_tree::apply::MAX_NEW_NODES {
            stack.extend(tree.children_of(id).iter().rev());
        }
    }
    found
}

/// Whether a node's place comes from its parent's auto layout (so a sync leaves the place to the layout).
fn is_laid_out(doc: &Document, tree: &Tree, item: &Item) -> bool {
    if item.group.is_some() {
        return false;
    }
    let Some(parent) = tree.parent.get(&item.id).and_then(|parent| doc.item(*parent)) else { return false };
    match &parent.kind {
        ItemKind::Frame(data) if data.layout.is_some() => {
            !data.children.get(&item.id).is_some_and(|child| child.is_absolute)
        }
        _ => false,
    }
}

/// A frame's per-child layout settings, keyed by the mirrors' ids instead of the main's.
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
    let mut strays: Vec<Id> = Vec::new();
    let mut loose: Vec<Id> = Vec::new();
    for item in &doc.items {
        let parent_outer = tree.parent.get(&item.id).and_then(|parent| tree.outer_instance(doc, *parent));
        match &item.component {
            Some(ComponentRole::Part(_)) if parent_outer.is_none() => strays.push(item.id),
            Some(ComponentRole::Instance(instance)) if instance.source.is_some() && parent_outer.is_none() => {
                loose.push(item.id);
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
        }
    }
}

/// Puts every part that its parent doesn't lay out where its source sits in the main, measured from its parent's
/// corner, and moves what is inside a moved part with it. Run after auto layout, which places the laid-out parts
/// but leaves the content of a frame it moved for the first time where it was.
pub(crate) fn place_parts(doc: &mut Document) {
    if !doc.items.iter().any(|item| components::instance(item).is_some()) {
        return;
    }
    let tree = Tree::of(doc);
    let roots: Vec<Id> = doc
        .items
        .iter()
        .filter(|item| components::instance(item).is_some())
        .filter(|item| tree.parent.get(&item.id).is_none_or(|parent| tree.outer_instance(doc, *parent).is_none()))
        .map(|item| item.id)
        .collect();
    for root in roots {
        let mut deltas: HashMap<Id, crate::math::V2> = HashMap::new();
        for id in tree.descendants(root) {
            let Some(parent) = tree.parent.get(&id).copied() else { continue };
            let inherited = deltas.get(&parent).copied().unwrap_or(crate::math::V2::ZERO);
            let source = match doc.item(id).and_then(components::role) {
                Some(ComponentRole::Part(part)) => Some(part.source),
                Some(ComponentRole::Instance(nested)) => nested.source,
                _ => None,
            };
            let desired = source.and_then(|source| {
                let source_item = doc.item(source)?;
                if is_laid_out(doc, &tree, source_item) {
                    return None;
                }
                let source_parent = doc.item(*tree.parent.get(&source)?)?;
                let parent_item = doc.item(parent)?;
                let offset = corner(source_item) - corner(source_parent);
                Some(corner(parent_item) + offset)
            });
            let Some(item) = doc.item_mut(id) else { continue };
            item.transform.pos = item.transform.pos + inherited;
            let mut total = inherited;
            if let Some(desired) = desired {
                let shift = desired - (item.transform.pos - item.transform.size * 0.5);
                item.transform.pos = item.transform.pos + shift;
                total = total + shift;
            }
            if total != crate::math::V2::ZERO {
                deltas.insert(id, total);
            }
        }
    }
}

fn corner(item: &Item) -> crate::math::V2 {
    item.transform.pos - item.transform.size * 0.5
}

/// Rebuilds every instance of the board from its main (see `crate::components`), after keeping the edits the
/// command made to parts and instances (`before`) as overrides. Run by `command::apply` after every board command,
/// before auto layout.
// ponytail: every instance is rebuilt on every board command (one `Tree` per instance); fine for hundreds of
// nodes, worth a dirty check by main when boards hold thousands of instances.
pub(crate) fn sync(doc: &mut Document, palette: &Palette, before: Option<components::Before>) {
    if !doc.items.iter().any(|item| components::instance(item).is_some()) {
        clear_stray_parts(doc);
        return;
    }
    let mut run = Run {
        doc, palette, keys: BTreeMap::new(), created: Vec::new(), scope: Vec::new(), fitted_frames: Default::default(),
        draft_frames: None,
    };
    if let Some(before) = before {
        let edits = before.edits(run.doc);
        let tree = Tree::of(run.doc);
        for (id, edit) in edits {
            if let Some(outer) = tree.outer_instance(run.doc, id) {
                keep_edit(run.doc, &tree, outer, id, &edit);
            }
        }
    }
    let tree = Tree::of(run.doc);
    let roots: Vec<Id> = run
        .doc
        .items
        .iter()
        .filter(|item| components::instance(item).is_some_and(|instance| instance.source.is_none()))
        .filter(|item| tree.parent.get(&item.id).is_none_or(|parent| tree.outer_instance(run.doc, *parent).is_none()))
        .map(|item| item.id)
        .collect();
    for root in roots {
        run.sync_instance(root, 0);
    }
    clear_stray_parts(run.doc);
}

