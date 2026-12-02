//! `layer_update`: a layer's switches (Motion: the layer row's Orient switch and its Matte and Parent & Link
//! columns, and the properties panel's Layer section).
//!
//! - **Orient along path** (MO14.3): the node turns to face where its motion path heads.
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
        let has_change = update.orient_along_path.is_some() || update.matte.is_some() || update.parent.is_some();
        if !has_change {
            return Err("say what changes: orient_along_path, matte or parent".into());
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
            if let Some(matte) = matte {
                layer.matte = matte;
            }
            if let Some(parent) = parent {
                layer.parent = parent;
            }
        }
        Ok(())
    }

    /// The one node `reference` names inside `frame`.
    fn one_node(&self, frame: Id, reference: &NodeRef, what: &str) -> Result<Id> {
        match target::nodes(&self.doc, frame, std::slice::from_ref(reference))?.as_slice() {
            [node] => Ok(*node),
            many => Err(format!("the {what} must be one node; this names {}", many.len())),
        }
    }
}

/// Why `source` can't be the matte of `node`, if it can't (the app greys such rows out with this reason).
pub fn refuse_matte(doc: &crate::Document, composition: &Composition, node: Id, source: Id) -> Result<()> {
    if source == node {
        return Err(format!("node {node} can't be its own matte"));
    }
    if design_tree::subtree(doc, node).contains(&source) {
        return Err(format!("node {source} is inside node {node}; a matte can't be part of what it mattes"));
    }
    if design_tree::subtree(doc, source).contains(&node) {
        return Err(format!("node {node} is inside node {source}; a matte can't matte what it holds"));
    }
    let mattes = composition.mattes();
    let mut current = source;
    for _ in 0..=mattes.len() {
        let Some(next) = mattes.get(&current) else { return Ok(()) };
        if next.source == node {
            return Err(format!(
                "node {source} is already matted by node {node} (or through other mattes); mattes can't make a loop"
            ));
        }
        current = next.source;
    }
    Ok(())
}

/// Why `parent` can't carry `node`, if it can't (the app greys such rows out with this reason).
pub fn refuse_parent(doc: &crate::Document, composition: &Composition, node: Id, parent: Id) -> Result<()> {
    if parent == node {
        return Err(format!("node {node} can't be its own parent"));
    }
    if design_tree::subtree(doc, node).contains(&parent) {
        return Err(format!("node {parent} is inside node {node} in Design; a node can't follow what it holds"));
    }
    // The walk up from the parent stops being an answer once it reaches the node, so the node's own link doesn't
    // matter here.
    let tree = MotionTree::of(doc, composition);
    if tree.chain(parent).any(|ancestor| ancestor == node) {
        return Err(format!("node {parent} already follows node {node}; parents can't make a loop"));
    }
    Ok(())
}
