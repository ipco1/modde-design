//! Reset, push, restore and property binding: the operations that act on an instance as a whole or on a main's
//! properties, apart from the swap and the edits to parts (`../components.rs`).

use super::super::{Result, Run};
use super::{BindField, InstancePushOp, InstanceResetOp, MainRestoreOp, PropertyBindOp, check_definitions, own_definitions, sync};
use crate::components::watch;
use crate::components::{self, ComponentProperty, ComponentRole, Group, MainComponent, PropertyKind, PropertyValue, Tree};
use crate::model::{Id, ItemKind};
use std::collections::BTreeMap;

impl Run<'_> {
    /// Clears overridden groups (all, or the ones named) of an instance, a part or a nested instance and what is
    /// inside it, and the instance's property values when it is reset whole.
    pub(in super::super) fn instance_reset(&mut self, op: &InstanceResetOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        let Some(outer) = tree.outer_instance(self.doc, id) else {
            return Err(format!("node {id} is not an instance or inside one"));
        };
        let is_whole = op.groups.is_none() && op.properties.is_none();
        let mut scope: Vec<Id> = vec![id];
        scope.extend(tree.descendants(id).into_iter().filter(|inside| tree.outer_instance(self.doc, *inside) == Some(outer)));
        let mut clear_slots: Vec<Id> = Vec::new();
        for target in &scope {
            let Some(item) = self.doc.item_mut(*target) else { continue };
            if !matches!(item.component, Some(ComponentRole::Part(_) | ComponentRole::Instance(_))) {
                continue;
            }
            let overridden = watch::overridden_mut(item);
            let drop: Vec<Group> = match &op.groups {
                Some(groups) => groups.iter().copied().filter(|group| overridden.contains(group)).collect(),
                None if is_whole || op.properties.is_none() => overridden.iter().copied().collect(),
                None => Vec::new(),
            };
            for group in &drop {
                overridden.remove(group);
                if *group == Group::Slot {
                    clear_slots.push(*target);
                }
            }
            if let Some(ComponentRole::Instance(inner)) = &mut item.component {
                let clears_props = is_whole || op.groups.as_ref().is_some_and(|groups| groups.contains(&Group::Props));
                if clears_props && (*target == id || inner.source.is_none()) {
                    inner.properties.clear();
                }
                if let Some(names) = &op.properties
                    && *target == id
                {
                    for name in names {
                        inner.properties.remove(name);
                    }
                }
            }
        }
        for slot in clear_slots {
            for child in tree.children_of(slot).to_vec() {
                self.delete(child);
            }
        }
        sync::rebuild_instance(self.doc, outer, sync::Retention::All);
        Ok(())
    }

    /// Writes the overridden values of an instance (not its size, swaps, properties or slot content) into its main,
    /// then clears them on the instance.
    pub(in super::super) fn instance_push(&mut self, op: &InstancePushOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        let Some(outer) = tree.outer_instance(self.doc, id) else {
            return Err(format!("node {id} is not an instance or inside one"));
        };
        let Some(instance) = self.doc.item(outer).and_then(components::instance) else {
            return Err(format!("node {id} is not an instance or inside one"));
        };
        let main_id = instance.main;
        if let Some(link) = self.doc.item(instance.main).and_then(components::linked) {
            return Err(format!("the main is a copy of a component of page {}: push the change there", link.page));
        }
        let mut scope: Vec<Id> = vec![id];
        scope.extend(tree.descendants(id).into_iter().filter(|inside| tree.outer_instance(self.doc, *inside) == Some(outer)));
        let mut pushed = 0;
        for target in scope {
            let Some(item) = self.doc.item(target).cloned() else { continue };
            let Some((source, is_root)) = push_source(&item) else { continue };
            let overridden: Vec<Group> = watch::overridden_of(&item).iter().copied().collect();
            for group in overridden {
                let is_own = matches!(
                    group,
                    Group::Size | Group::Swap | Group::Variant | Group::Props | Group::Slot | Group::Sizing
                );
                if is_own || (is_root && matches!(group, Group::Name | Group::Visible)) {
                    continue;
                }
                if let Some(main_node) = self.doc.item_mut(source) {
                    components::groups::copy(&item, main_node, group);
                    pushed += 1;
                }
                if let Some(own) = self.doc.item_mut(target) {
                    watch::overridden_mut(own).remove(&group);
                }
            }
        }
        if pushed == 0 {
            return Err("nothing to push: the instance has no changes that belong to its main".into());
        }
        // The other instances copy what the main has now.
        self.forced.mains.insert(main_id);
        Ok(())
    }

    /// Rebuilds a deleted main from an instance of it, with its old id and the parts' source ids, so every other
    /// instance follows it again.
    pub(in super::super) fn main_restore(&mut self, op: &MainRestoreOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        let Some(instance) = self.doc.item(id).and_then(components::instance).cloned() else {
            return Err(format!("node {id} is not an instance"));
        };
        if instance.source.is_some() {
            return Err("restore the main from the outer instance".into());
        }
        if self.doc.item(instance.main).is_some() {
            return Err(format!("the main component {} exists; nothing to restore", instance.main));
        }
        let root = self.doc.item(id).cloned().expect("resolved");
        let mut main = root.clone();
        main.id = instance.main;
        main.component = Some(ComponentRole::Main(MainComponent::default()));
        main.frame = None;
        main.group = None;
        main.name = format!("{} (restored)", root.name);
        let free = crate::kinds::frame::free_position(self.doc, root.transform.size);
        main.transform.pos = free;
        let delta = main.transform.pos - root.transform.pos;
        let parts: Vec<Id> = tree
            .descendants(id)
            .into_iter()
            .filter(|inside| tree.nearest_instance(self.doc, *inside) == Some(id))
            .collect();
        let mut restored = vec![];
        let mut mirrors: BTreeMap<Id, Id> = BTreeMap::new();
        for part in &parts {
            if let Some(item) = self.doc.item(*part)
                && let Some(source) = push_source(item).map(|(source, _)| source)
            {
                mirrors.insert(*part, source);
            }
        }
        for part in &parts {
            let Some(mut item) = self.doc.item(*part).cloned() else { continue };
            let Some(source) = mirrors.get(part).copied() else { continue };
            if components::is_slot_part(&item) {
                // A slot is empty in its main.
            }
            item.id = source;
            item.transform.pos = item.transform.pos + delta;
            item.component = match item.component.take() {
                Some(ComponentRole::Instance(mut nested)) => {
                    nested.source = None;
                    nested.overridden.clear();
                    Some(ComponentRole::Instance(nested))
                }
                _ => None,
            };
            item.frame = item.frame.map(|frame| if frame == id { instance.main } else { mirrors.get(&frame).copied().unwrap_or(frame) });
            item.group = item.group.map(|group| mirrors.get(&group).copied().unwrap_or(group));
            if let ItemKind::Frame(data) = &mut item.kind {
                data.children = std::mem::take(&mut data.children)
                    .into_iter()
                    .map(|(child, layout)| (mirrors.get(&child).copied().unwrap_or(child), layout))
                    .collect();
            }
            restored.push(item);
        }
        if let ItemKind::Frame(data) = &mut main.kind {
            data.children = std::mem::take(&mut data.children)
                .into_iter()
                .map(|(child, layout)| (mirrors.get(&child).copied().unwrap_or(child), layout))
                .collect();
        }
        self.doc.next_id = self.doc.next_id.max(instance.main + 1);
        let position = self.doc.items.len();
        self.doc.items.insert(position, main);
        self.doc.items.extend(restored);
        // The instance is the main now: nothing of it is an override.
        for part in &parts {
            if let Some(item) = self.doc.item_mut(*part) {
                watch::overridden_mut(item).clear();
            }
        }
        if let Some(item) = self.doc.item_mut(id)
            && let Some(ComponentRole::Instance(inner)) = &mut item.component
        {
            inner.overridden.clear();
        }
        Ok(())
    }

    /// Binds a node of a main to a component property, creates the property from the node, or unbinds it.
    pub(in super::super) fn property_bind(&mut self, op: &PropertyBindOp) -> Result<()> {
        let id = self.resolve(&op.node)?;
        let tree = Tree::of(self.doc);
        let Some(main) = self.ancestor_main(&tree, id).or_else(|| self.doc.item(id).filter(|item| components::is_main(item)).map(|item| item.id)) else {
            return Err(format!("node {id} is not inside a main component"));
        };
        let Some(path) = tree.path(self.doc, main, id) else {
            return Err("a property binds to a layer inside the main, not to the main itself".into());
        };
        let (holder, mains) = self.property_home(&tree, main)?;
        let mut definitions = self.doc.item(holder).map(own_definitions).unwrap_or_default();
        let kind = match op.field {
            BindField::Text => PropertyKind::Text,
            BindField::Visible => PropertyKind::Boolean,
            BindField::Swap => PropertyKind::InstanceSwap,
        };
        if op.unbind {
            let before = definitions.len();
            definitions.retain(|definition| !(definition.target == path && definition.kind == kind));
            if definitions.len() == before {
                return Err(format!("node {id} is not bound to a {kind:?} property").to_lowercase());
            }
        } else {
            let node = self.doc.item(id).expect("resolved");
            let default = match kind {
                PropertyKind::Boolean => PropertyValue::Bool(!node.is_hidden),
                PropertyKind::Text => match &node.kind {
                    ItemKind::Text { text, .. } => PropertyValue::Text(crate::richtext::plain_text(text)),
                    _ => return Err("only a text node can bind a text property".into()),
                },
                PropertyKind::InstanceSwap => match components::instance(node) {
                    Some(nested) => PropertyValue::Component(nested.main),
                    None => return Err("only a nested instance can bind an instance-swap property".into()),
                },
            };
            match definitions.iter_mut().find(|definition| definition.name == op.property) {
                Some(existing) => {
                    if existing.kind != kind {
                        return Err(format!("property `{}` is not a {kind:?} property", op.property).to_lowercase());
                    }
                    existing.target = path;
                }
                None => definitions.push(ComponentProperty::new(op.property.trim().to_owned(), kind, path, default)),
            }
        }
        check_definitions(self.doc, &tree, &mains, &definitions)?;
        self.store_definitions(holder, definitions);
        Ok(())
    }
}

/// The node an instance's part or nested instance mirrors, and whether it is an instance root (whose source is its
/// main).
fn push_source(item: &crate::model::Item) -> Option<(Id, bool)> {
    match item.component.as_ref()? {
        ComponentRole::Part(part) => Some((part.source, false)),
        ComponentRole::Instance(inner) => match inner.source {
            Some(source) => Some((source, false)),
            None => Some((inner.main, true)),
        },
        ComponentRole::Main(_) | ComponentRole::Set(_) => None,
    }
}

