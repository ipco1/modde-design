//! `layer_update`: a layer's switches (Motion: the layer row's Orient switch and its Matte and Parent & Link
//! columns, and the properties panel's Layer section).
//!
//! - **Orient along path** (MO14.3): the node turns to face where its motion path heads.
//! - **Motion blur** (MO8.3.2): the layer's own switch; the composition's is `composition_update`'s.
//! - **Preserve transparency** (MO8.8): the layer draws only where the layers below it do.
//! - **Track matte** (MO8.9): another node's picture shows or hides this node. The source isn't drawn unless the
//!   matte says so. Refused: the node itself, a node that holds it or that it holds in Design, and a loop (A the
//!   matte of B and B the matte of A, at any length).
//! - **Parent** (MO8.10): the node follows another node's move, turn and scale. Linking never moves anything at
//!   rest: values are relative to the design, so both stay where Design puts them and only the parent's
//!   animation carries the child (After Effects' "keep position" at the design). Refused: the node itself, a node
//!   it holds in Design, and a loop of links.

use super::{LayerUpdate, Result, Run};
use crate::design_tree::{self, NodeRef};
use crate::model::Id;
use crate::motion::composition::{Composition, Matte};
use crate::motion::evaluate::MotionTree;
use crate::motion::target;

impl Run<'_> {
    pub(super) fn layer_update(&mut self, update: &LayerUpdate) -> Result<()> {
        let (index, nodes) = self.nodes(&update.composition, &update.nodes)?;
        let has_change = update.orient_along_path.is_some()
            || update.has_motion_blur.is_some()
            || update.preserve_transparency.is_some()
            || update.matte.is_some()
            || update.parent.is_some()
            || update.separated_dimensions.is_some();
        if !has_change {
            return Err("say what changes: orient_along_path, has_motion_blur, preserve_transparency, matte, parent or \
                separated_dimensions"
                .into());
        }
        if let Some(pair) = update.separated_dimensions.iter().flatten().find(|pair| !pair.can_separate()) {
            return Err(format!("{} never separates: it is always one row", pair.name()));
        }
        let frame = self.compositions[index].frame;
        let matte = match &update.matte {
            Some(Some(input)) => {
                let source = self.one_node(frame, &input.source, "matte source")?;
                Some(Some(Matte { source, mode: input.mode, is_source_shown: input.is_source_shown }))
            }
            Some(None) => Some(None),
            None => None,
        };
        let parent = match &update.parent {
            Some(Some(reference)) => Some(Some(self.one_node(frame, reference, "parent")?)),
            Some(None) => Some(None),
            None => None,
        };
        for node in nodes {
            if let Some(Some(matte)) = matte {
                refuse_matte(&self.doc, &self.compositions[index], node, matte.source)?;
            }
            if let Some(Some(parent)) = parent {
                refuse_parent(&self.doc, &self.compositions[index], node, parent)?;
            }
            let layer = self.compositions[index].layer_mut(node);
            if let Some(orient) = update.orient_along_path {
                layer.orient_along_path = orient;
            }
            if let Some(has_motion_blur) = update.has_motion_blur {
                layer.has_motion_blur = has_motion_blur;
            }
            if let Some(preserve) = update.preserve_transparency {
                layer.preserve_transparency = preserve;
            }
            if let Some(matte) = matte {
                layer.matte = matte;
            }
            if let Some(parent) = parent {
                layer.parent = parent;
            }
            if let Some(pairs) = &update.separated_dimensions {
                layer.separated = pairs.clone();
                layer.separated.sort();
                layer.separated.dedup();
            }
        }
        Ok(())
    }

    /// The one node `reference` names inside `frame`.
    pub(super) fn one_node(&self, frame: Id, reference: &NodeRef, what: &str) -> Result<Id> {
        match target::nodes(&self.doc, frame, std::slice::from_ref(reference))?.as_slice() {
            [node] => Ok(*node),
            many => Err(format!("the {what} must be one node; this names {}", many.len())),
        }
    }
}

/// Why `source` can't be the matte of `node`, if it can't (the app greys such rows out and words why itself).
pub fn refuse_matte(doc: &crate::Document, composition: &Composition, node: Id, source: Id) -> Result<()> {
    if source == node {
        return Err(format!("{} can't be its own matte", named(doc, node)));
    }
    if design_tree::subtree(doc, node).contains(&source) {
        let (source, node) = (named(doc, source), named(doc, node));
        return Err(format!("{source} is inside {node}; a matte can't be part of what it mattes"));
    }
    if design_tree::subtree(doc, source).contains(&node) {
        let (source, node) = (named(doc, source), named(doc, node));
        return Err(format!("{node} is inside {source}; a matte can't matte what it holds"));
    }
    let mattes = composition.mattes();
    let mut current = source;
    for _ in 0..=mattes.len() {
        let Some(next) = mattes.get(&current) else { return Ok(()) };
        if next.source == node {
            let (source, node) = (named(doc, source), named(doc, node));
            return Err(format!(
                "{source} is already matted by {node} (or through other mattes); mattes can't make a loop"
            ));
        }
        current = next.source;
    }
    Ok(())
}

/// Why `parent` can't carry `node`, if it can't (the app greys such rows out and words why itself).
pub fn refuse_parent(doc: &crate::Document, composition: &Composition, node: Id, parent: Id) -> Result<()> {
    if parent == node {
        return Err(format!("{} can't be its own parent", named(doc, node)));
    }
    if design_tree::subtree(doc, node).contains(&parent) {
        let (parent, node) = (named(doc, parent), named(doc, node));
        return Err(format!("{parent} is inside {node} in Design; a node can't follow what it holds"));
    }
    // The walk up from the parent stops being an answer once it reaches the node, so the node's own link doesn't
    // matter here.
    let tree = MotionTree::of(doc, composition);
    if tree.chain(parent).any(|ancestor| ancestor == node) {
        let (parent, node) = (named(doc, parent), named(doc, node));
        return Err(format!("{parent} already follows {node}; parents can't make a loop"));
    }
    Ok(())
}

/// A node as a refusal names it: its id and its path in the composition's frame, so an agent knows which one.
fn named(doc: &crate::Document, node: Id) -> String {
    match design_tree::find::path_of(doc, node) {
        Some(path) => format!("node {node} ({path})"),
        None => format!("node {node}"),
    }
}
