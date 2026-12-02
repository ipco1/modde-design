//! Which composition and which nodes a Motion operation means.
//!
//! A composition is named by its own name (`"Hover"`), by its frame (an id, a layer path such as `"Customers"`, or
//! the key the frame got in `design_apply`, `"@screen"`), which means the frame's default composition, or by both
//! (`"Button/Hover"`) when two frames have compositions of the same name ([`composition`]). When a frame path
//! matches several nodes, the one top-level frame or main component among them is meant.
//! A frame that can hold a composition is a top-level frame, or a main component anywhere (its animation plays in
//! every instance, `components.rs`).
//!
//! Nodes are named the same way, inside the composition's frame, and one name may stand for several nodes: a path
//! with `*` (`"Summary/*"` is every card of the summary strip), or a key several nodes share. They come in layer
//! order (back to front, which is first to last in auto layout), the order a stagger follows.

use super::composition::Composition;
use crate::design_tree::{self, NodeRef, find};
use crate::model::{Document, Id, ItemKind};
use std::collections::HashSet;

/// Most nodes one operation names, so a `"**"` on a huge board can't stall the call.
pub const MAX_NODES: usize = 5_000;

/// The index in `compositions` (the board's, or a call's working copy of them) of the composition `reference`
/// names:
/// - an id: the composition with that id (`Composition::id`), else the default composition of the frame with it;
/// - `"@key"`: the default composition of the frame with that design key;
/// - a name: the composition with that name (`"Hover"`), else the default composition of the frame that name or
///   path names (`"Button"`), else `"Frame/Name"`: the composition `Name` of frame `Frame` (`"Button/Hover"`, for
///   when two frames each have a *Hover*).
pub fn composition(doc: &Document, compositions: &[Composition], reference: &NodeRef) -> Result<usize, String> {
    let default_of = |frame: Id| {
        let found = compositions.iter().position(|composition| composition.frame == frame);
        found.ok_or_else(|| format!("frame {frame} has no composition; make one with composition_create"))
    };
    let text = match reference {
        NodeRef::Id(id) => {
            if let Some(index) = compositions.iter().position(|composition| composition.id == Some(*id)) {
                return Ok(index);
            }
            return default_of(frame(doc, reference)?);
        }
        NodeRef::Key(text) if text.starts_with('@') => return default_of(frame(doc, reference)?),
        NodeRef::Key(text) => text,
    };
    let named: Vec<usize> = (0..compositions.len()).filter(|index| compositions[*index].name == *text).collect();
    match named.as_slice() {
        [index] => return Ok(*index),
        [] => {}
        many => {
            let choices: Vec<String> = many.iter().map(|index| qualified_name(doc, &compositions[*index])).collect();
            return Err(format!("`{text}` names {} compositions; say which: {}", many.len(), choices.join(", ")));
        }
    }
    let frame_error = match frame(doc, reference) {
        Ok(frame) => return default_of(frame),
        Err(error) => error,
    };
    let Some((frame_text, name)) = text.rsplit_once('/') else { return Err(frame_error) };
    let Ok(frame) = frame(doc, &NodeRef::Key(frame_text.to_owned())) else { return Err(frame_error) };
    let found = compositions.iter().position(|composition| composition.frame == frame && composition.name == name);
    found.ok_or_else(|| {
        let names: Vec<&str> = compositions
            .iter()
            .filter(|composition| composition.frame == frame)
            .map(|composition| composition.name.as_str())
            .collect();
        format!("frame `{frame_text}` has no composition named `{name}`; its compositions: {}", names.join(", "))
    })
}

/// `"Frame/Name"`, the name that tells a composition from another frame's composition of the same name.
pub fn qualified_name(doc: &Document, composition: &Composition) -> String {
    let frame_name = doc.item(composition.frame).map(|item| item.name.as_str()).unwrap_or_default();
    format!("{frame_name}/{}", composition.name)
}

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
