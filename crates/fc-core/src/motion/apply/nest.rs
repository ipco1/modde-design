//! `composition_nest`: a composition inside another (MO8.12.1, MO3.6), the way After Effects nests a precomp.
//!
//! A nested composition is an **instance of its frame**: the frame becomes a main component (if it isn't one) and
//! its composition is the animation every instance plays (`motion::instances`). So nothing is copied: the nested
//! scene's keys stay on it, and editing them changes every place it is nested. The instance's time layer in the
//! host is the nested bar: `offset_ms` is where the scene's time 0 sits, `in_ms` and `out_ms` trim the bar, and
//! `component_duration_ms` stretches the scene inside it.

use super::{CompositionNest, Result, Run, check_time};
use crate::components::{self, Tree};
use crate::design_tree::apply::{ComponentCreateOp, ComponentSpec, DesignApply, DesignCommand, DesignOp, InsertOp};
use crate::design_tree::spec::{NodeProps, NodeSpec};
use crate::design_tree::{NodeRef, NodeType};
use crate::model::{Document, Id, Item};
use crate::motion::target;
use std::collections::{HashMap, HashSet};

/// Most compositions one `composition_nest` puts in (a film of a hundred scenes is already a long one).
pub const MAX_NESTED_PER_OP: usize = 100;

impl Run<'_> {
    pub(super) fn composition_nest(&mut self, nest: &CompositionNest) -> Result<()> {
        if nest.nested.is_empty() {
            return Err("name at least one composition in `nested`".into());
        }
        if nest.nested.len() > MAX_NESTED_PER_OP {
            return Err(format!("one composition_nest takes at most {MAX_NESTED_PER_OP} compositions"));
        }
        let host_index = self.composition(&nest.composition)?;
        let host = self.compositions[host_index].frame;
        let start_ms = check_time(nest.start_ms.unwrap_or(0.0), "start_ms")?;
        for reference in &nest.nested {
            let nested_index = target::composition(&self.doc, &self.compositions, reference)?;
            let scene_composition = &self.compositions[nested_index];
            let scene = scene_composition.frame;
            let duration_ms = scene_composition.duration_ms;
            // A frame's other compositions (its "Outro") play when named; its default needs no pick.
            let is_default = self.compositions.iter().position(|composition| composition.frame == scene)
                == Some(nested_index);
            let main_composition = if is_default { None } else { Some(scene_composition.id()) };
            refuse_cycle(&self.doc, host, scene)?;
            let instance = self.place_instance(host, scene)?;
            let layer = self.compositions[host_index].layer_mut(instance);
            layer.main_composition = main_composition;
            layer.offset_ms = start_ms;
            layer.in_ms = Some(start_ms);
            layer.out_ms = Some(start_ms + duration_ms);
            let name = self.doc.item(instance).map(|item| item.name.clone()).unwrap_or_default();
            self.names.insert(name, instance);
        }
        self.current = Some(host_index);
        Ok(())
    }

    /// Makes `scene` a main component if needed and puts an instance of it into `host`'s frame, on top, centred
    /// and out of any auto layout. Returns the instance.
    fn place_instance(&mut self, host: Id, scene: Id) -> Result<Id> {
        let size_of = |id: Id| self.doc.item(id).map(|item| item.transform.size);
        let (Some(host_size), Some(scene_size)) = (size_of(host), size_of(scene)) else {
            return Err(format!("frame {scene} or {host} is gone"));
        };
        // ponytail: centred, as After Effects drops a precomp; a position option comes when a scene needs one.
        let corner = (host_size - scene_size) * 0.5;
        let mut ops = Vec::new();
        if !self.doc.item(scene).is_some_and(components::is_main) {
            let create = ComponentCreateOp {
                node: NodeRef::Id(scene),
                variant: Default::default(),
                property_definitions: Vec::new(),
            };
            ops.push(DesignOp::ComponentCreate(create));
        }
        let props = NodeProps { x: Some(corner.x), y: Some(corner.y), absolute: Some(true), ..NodeProps::default() };
        let node = NodeSpec {
            node_type: NodeType::Instance,
            key: None,
            props,
            children: Vec::new(),
            component: ComponentSpec { component: Some(NodeRef::Id(scene)), ..ComponentSpec::default() },
        };
        ops.push(DesignOp::Insert(InsertOp { parent: Some(NodeRef::Id(host)), index: None, node }));
        let command = DesignCommand::Apply(DesignApply { board: self.board, ops });
        let outcome = crate::design_tree::apply::apply(self.doc.to_mut(), &command, self.palette)
            .map_err(|error| error.0)?;
        outcome.items.first().copied().ok_or_else(|| "the instance wasn't made".to_owned())
    }
}

/// Refuses to nest `scene` into `host` when that would put a composition inside itself: `scene` is `host`, or
/// `scene` already holds `host` (through instances, at any depth).
fn refuse_cycle(doc: &Document, host: Id, scene: Id) -> Result<()> {
    if scene == host {
        return Err(format!("composition {host} can't go inside itself"));
    }
    if holds_instance_of(doc, scene, host) {
        return Err(format!("composition {scene} holds composition {host}, so it can't go inside it"));
    }
    Ok(())
}

/// Whether `root`'s subtree holds an instance of `main`, directly or inside the mains of its instances.
fn holds_instance_of(doc: &Document, root: Id, main: Id) -> bool {
    let tree = Tree::of(doc);
    let items: HashMap<Id, &Item> = doc.items.iter().map(|item| (item.id, item)).collect();
    let mut to_visit = vec![root];
    let mut is_visited = HashSet::new();
    while let Some(id) = to_visit.pop() {
        // A corrupt file's cycle comes back to a main already seen.
        if !is_visited.insert(id) {
            continue;
        }
        for inside in tree.descendants(id) {
            let Some(instance) = items.get(&inside).and_then(|item| components::instance(item)) else { continue };
            if instance.main == main {
                return true;
            }
            to_visit.push(instance.main);
        }
    }
    false
}
