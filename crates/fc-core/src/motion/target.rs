//! Which composition and which nodes a Motion operation means.
//!
//! A composition is named by its frame: an id, a layer path (`"Customers"`; when a path matches several nodes, the
//! one top-level frame or main component among them) or the key the frame got in `design_apply` (`"@screen"`).
//! A frame that can hold a composition is a top-level frame, or a main component anywhere (its animation plays in
//! every instance, `components.rs`).
//!
//! Nodes are named the same way, inside the composition's frame, and one name may stand for several nodes: a path
//! with `*` (`"Summary/*"` is every card of the summary strip), or a key several nodes share. They come in layer
//! order (back to front, which is first to last in auto layout), the order a stagger follows.

use crate::design_tree::{self, NodeRef, find};
use crate::model::{Document, Id, ItemKind};
use std::collections::HashSet;

/// Most nodes one operation names, so a `"**"` on a huge board can't stall the call.
pub const MAX_NODES: usize = 5_000;

/// The composition frame (a top-level Design frame or a main component) `reference` names.
pub fn frame(doc: &Document, reference: &NodeRef) -> Result<Id, String> {
    let candidates = match reference {
        NodeRef::Id(id) => vec![*id],
        NodeRef::Key(text) => match text.strip_prefix('@') {
            Some(key) => doc.items.iter().filter(|item| item.key.as_deref() == Some(key)).map(|item| item.id).collect(),
            None => find::by_path(doc, text, None),
        },
    };
    let frames: Vec<Id> = candidates.iter().copied().filter(|id| is_composition_frame(doc, *id)).collect();
    match (frames.as_slice(), candidates.as_slice()) {
        ([frame], _) => Ok(*frame),
        ([], []) => Err(match reference {
            NodeRef::Id(id) => format!("node {id} does not exist on this board"),
            NodeRef::Key(text) => format!("no node matches `{text}`; design_read lists the frames"),
        }),
        ([], [one]) => Err(format!(
            "node {one} is not a top-level frame or a main component; only those can be a composition (nested \
             frames animate inside theirs)"
        )),
        ([], _) => Err(format!("`{}` names no top-level frame or main component", describe(reference))),
        (many, _) => {
            Err(format!("`{}` names {} frames that can be compositions; use an id", describe(reference), many.len()))
        }
    }
}

fn describe(reference: &NodeRef) -> String {
    match reference {
        NodeRef::Id(id) => id.to_string(),
        NodeRef::Key(text) => text.clone(),
    }
}

/// Whether `id` can hold a composition: a frame on the board itself, or a main component.
pub fn is_composition_frame(doc: &Document, id: Id) -> bool {
    is_top_level_frame(doc, id) || doc.item(id).is_some_and(crate::components::is_main)
}

/// Whether `id` is a frame on the board itself (not inside another frame or group, not in a wall).
pub fn is_top_level_frame(doc: &Document, id: Id) -> bool {
    doc.item(id).is_some_and(|item| {
        matches!(item.kind, ItemKind::Frame(_)) && item.parent.is_none() && design_tree::tree_parent(item).is_none()
    })
}

/// The nodes `references` name inside `frame` (the frame itself included), each once, in layer order within each
/// reference.
pub fn nodes(doc: &Document, frame: Id, references: &[NodeRef]) -> Result<Vec<Id>, String> {
    if references.is_empty() {
        return Err("name at least one node in `nodes`".into());
    }
    let inside: HashSet<Id> = design_tree::subtree(doc, frame).into_iter().collect();
    let mut found = Vec::new();
    let mut is_taken = HashSet::new();
    for reference in references {
        let named = named_nodes(doc, frame, &inside, reference)?;
        for id in named {
            if is_taken.insert(id) {
                found.push(id);
            }
        }
        if found.len() > MAX_NODES {
            return Err(format!("one operation takes at most {MAX_NODES} nodes"));
        }
    }
    Ok(found)
}

fn named_nodes(doc: &Document, frame: Id, inside: &HashSet<Id>, reference: &NodeRef) -> Result<Vec<Id>, String> {
    let named: Vec<Id> = match reference {
        NodeRef::Id(id) => {
            if doc.item(*id).is_none() {
                return Err(format!("node {id} does not exist on this board"));
            }
            if !inside.contains(id) {
                return Err(format!("node {id} is not inside the composition's frame {frame}"));
            }
            return Ok(vec![*id]);
        }
        NodeRef::Key(text) => match text.strip_prefix('@') {
            Some(key) => doc
                .items
                .iter()
                .filter(|item| inside.contains(&item.id) && item.key.as_deref() == Some(key))
                .map(|item| item.id)
                .collect(),
            None => find::by_path(doc, text, Some(&[frame])),
        },
    };
    if named.is_empty() {
        let text = describe(reference);
        return Err(format!("no node inside frame {frame} matches `{text}`; timeline_read or design_read lists paths"));
    }
    Ok(named)
}
