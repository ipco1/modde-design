//! Design placement for a clipboard snapshot, with one preflight for all destinations.

pub mod properties;
#[cfg(test)]
mod tests;

use super::{Clip, OutsideWall};
use crate::author::Stamp;
use crate::command::{CommandError, Outcome};
use crate::components::{self, ComponentRole};
use crate::design_tree::{NodeType, node_type, tree_parent};
use crate::kinds::frame::{self, Adoption};
use crate::{BoardId, BoardKind, Document, Id, Item, ItemKind, V2, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const MAX_PASTED_ITEMS: usize = 2_000;
const MAX_TARGETS: usize = 100;

/// Pastes one clipboard snapshot on a Design board. All destinations succeed or none change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignPaste {
    pub board: BoardId,
    /// Board the clipboard snapshot came from, as component IDs are board-local.
    pub source_board: BoardId,
    /// Get this snapshot with `items_copy`.
    pub clip: Clip,
    pub placement: Placement,
}

/// The menu choice or the context supplied by the normal Paste shortcut.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Placement {
    /// Center in a selected frame, or at the viewport center on the canvas.
    Auto { viewport_center: V2, selected: Vec<Id> },
    /// Center at the clicked point, in the topmost frame there if applicable.
    Here { at: V2 },
    /// Center one copy over the bounds of the selection.
    Over { items: Vec<Id> },
    /// Insert one copy inside each selected frame.
    IntoFrames { frames: Vec<Id> },
    /// Replace each target in place with one copy of the same single-root clip.
    Replace { items: Vec<Id> },
}

impl DesignPaste {
    pub(crate) fn replacement_targets(&self) -> &[Id] {
        match &self.placement {
            Placement::Replace { items } => items,
            _ => &[],
        }
    }
}

struct Destination {
    at: V2,
    frame: Option<Id>,
    replacement: Option<Id>,
    is_absolute: bool,
    removed: Vec<Id>,
}

pub(crate) fn paste(ws: &mut Workspace, paste: &DesignPaste, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let doc = design_doc(ws, paste.board)?;
    if paste.clip.items.len() > MAX_PASTED_ITEMS {
        return Err(error("the clip contains too many items"));
    }
    let clip = super::super::checked_clip(ws, paste.board, &paste.clip, stamp, true)?;
    let source: HashMap<_, _> = clip.items.iter().map(|item| (item.id, item)).collect();
    let roots = check_source(doc, paste, &source)?;
    let center = clip.center().ok_or_else(|| error("nothing to paste"))?;
    let targets = destinations(doc, &paste.placement, &roots)?;
    if roots.iter().any(|id| node_type(&source[id].kind) == NodeType::Slice)
        && targets.iter().any(|target| target.frame.is_some())
    {
        return Err(error("slices must stay on the page, not inside a layer"));
    }
    if let Some(&root) = roots.first() {
        check_preview_references(ws, paste.board, &targets, source[&root])?;
    }
    if targets.len() * clip.items.len() > MAX_PASTED_ITEMS {
        return Err(error("too many items in one paste"));
    }
    for target in &targets {
        let offset = target.at - center;
        if !is_finite(offset) || clip.items.iter().any(|item| !is_finite(item.transform.pos + offset)) {
            return Err(error("paste needs a finite position"));
        }
    }
    // Into another project, the variables and text styles the layers are bound to come along by name.
    let bound = clip.items.iter().filter_map(|item| item.tokens.as_ref());
    crate::variables::carry::carry(ws, paste.source_board, paste.board, bound);
    let palette = crate::variables::Palette::of(ws, paste.board);
    let doc = super::super::doc_mut(ws, paste.board)?;
    let before = crate::auto_layout::Before::note(doc);
    let watch = components::watch::Watch::start(doc, &[], true);
    let root_ids: HashSet<_> = roots.iter().copied().collect();
    let mut outcome = Outcome::default();
    for target in targets {
        paste_at(doc, &clip, &root_ids, center, target, &mut outcome);
    }
    finish(doc, &palette, before, watch, &outcome.items)?;
    Ok(outcome)
}

fn check_source(
    doc: &Document, paste: &DesignPaste, source: &HashMap<Id, &Item>,
) -> Result<Vec<Id>, CommandError> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();
    let existing: HashMap<_, _> = doc.items.iter().map(|item| (item.id, item)).collect();
    for item in &paste.clip.items {
        if !source.contains_key(&item.id) || node_type(&item.kind) == NodeType::Other || item.parent.is_some() {
            return Err(error("Design paste only accepts Design layers"));
        }
        let transform = &item.transform;
        if !transform.rotation.is_finite() || !(transform.scale.is_finite() && transform.scale > 0.0)
            || !(0.0..=1.0).contains(&transform.opacity)
        {
            return Err(error(format!("layer {} has an invalid transform", item.id)));
        }
        let parent = tree_parent(item).filter(|id| source.contains_key(id));
        if let Some(parent) = parent {
            if !seen.contains(&parent) {
                return Err(error("a copied layer must come after its container"));
            }
            let container = &source[&parent].kind;
            if node_type(&item.kind) == NodeType::Slice
                || !(frame::is_frame(container) || matches!(container, ItemKind::Group(_)))
            {
                return Err(error("the copied layers contain an invalid parent"));
            }
        } else {
            roots.push(item.id);
        }
        seen.insert(item.id);
        match &item.component {
            Some(ComponentRole::Instance(instance)) => {
                let main = source.get(&instance.main).copied().or_else(|| {
                    if paste.source_board == paste.board { existing.get(&instance.main).copied() } else { None }
                });
                if !main.is_some_and(components::is_main) {
                    return Err(error("copy the main component too when pasting on another Design board"));
                }
            }
            Some(ComponentRole::Part(_)) if parent.is_none() => {
                return Err(error("copy the instance instead of an individual instance part"));
            }
            _ => {}
        }
    }
    Ok(roots)
}

fn destinations(doc: &Document, placement: &Placement, roots: &[Id]) -> Result<Vec<Destination>, CommandError> {
    let empty = HashSet::new();
    let new = |at, frame, is_absolute| Destination { at, frame, replacement: None, is_absolute, removed: Vec::new() };
    match placement {
        Placement::Auto { viewport_center, selected } => {
            let selected = checked_targets(doc, selected)?;
            // ponytail: selected frames take precedence; otherwise center in the viewport, in the selected
            // layer's enclosing frame only when that center is actually inside it.
            if !selected.is_empty() && selected.iter().all(|item| frame::is_frame(&item.kind)) {
                return selected.into_iter().map(|item| in_frame(doc, item)).collect();
            }
            let frame = selected.first().and_then(|item| item.frame).filter(|frame| {
                selected.iter().all(|item| item.frame == Some(*frame))
                    && doc.item(*frame).is_some_and(|item| item.transform.aabb().contains(*viewport_center))
            });
            check_parent(doc, frame)?;
            Ok(vec![new(*viewport_center, frame, false)])
        }
        Placement::Here { at } => {
            let frame = frame::frame_at(doc, *at, &empty);
            check_parent(doc, frame)?;
            Ok(vec![new(*at, frame, true)])
        }
        Placement::IntoFrames { frames } => nonempty(doc, frames)?.into_iter().map(|item| in_frame(doc, item)).collect(),
        Placement::Over { items } => {
            let items = nonempty(doc, items)?;
            let first = items[0];
            let bounds = items.iter().skip(1).fold(first.transform.aabb(), |bounds, item| {
                let item = item.transform.aabb();
                crate::Aabb { min: bounds.min.min(item.min), max: bounds.max.max(item.max) }
            });
            // ponytail: overlay the shared bounding box, without replacing anything or entering a selected frame.
            let frame = first.frame.filter(|frame| items.iter().all(|item| item.frame == Some(*frame)));
            check_parent(doc, frame)?;
            Ok(vec![new((bounds.min + bounds.max) * 0.5, frame, true)])
        }
        Placement::Replace { items } => {
            if roots.len() != 1 {
                return Err(error("paste to replace needs exactly one copied root layer"));
            }
            let tree = components::Tree::of(doc);
            let targets = nonempty(doc, items)?.into_iter().map(|item| replacement(doc, &tree, item))
                .collect::<Result<Vec<_>, _>>()?;
            if targets.iter().flat_map(|target| &target.removed).any(|id| items.contains(id)) {
                return Err(error("cannot replace a parent and its descendant together"));
            }
            Ok(targets)
        }
    }
}

fn checked_targets<'a>(doc: &'a Document, ids: &[Id]) -> Result<Vec<&'a Item>, CommandError> {
    if ids.len() > MAX_TARGETS {
        return Err(error("too many clipboard destinations"));
    }
    let mut seen = HashSet::new();
    ids.iter().map(|id| {
        if !seen.insert(*id) {
            return Err(error("the same clipboard destination was given twice"));
        }
        doc.item(*id).ok_or_else(|| error(format!("layer {id} does not exist")))
    }).collect()
}

fn nonempty<'a>(doc: &'a Document, ids: &[Id]) -> Result<Vec<&'a Item>, CommandError> {
    if ids.is_empty() {
        return Err(error("select at least one layer first"));
    }
    checked_targets(doc, ids)
}

fn check_parent(doc: &Document, parent: Option<Id>) -> Result<(), CommandError> {
    let mut next = parent;
    let mut seen = HashSet::new();
    // Inside an instance's slot the content is the instance's own, so the instance around it is not in the way.
    let mut is_in_slot = false;
    while let Some(id) = next {
        let item = doc.item(id).ok_or_else(|| error("the paste container is missing"))?;
        is_in_slot |= components::is_slot_part(item);
        if !seen.insert(id) || item.is_locked || item.is_hidden
            || (!is_in_slot && matches!(item.component, Some(ComponentRole::Instance(_) | ComponentRole::Part(_))))
        {
            return Err(error(format!("cannot paste into layer {id}: its container is locked, hidden or an instance")));
        }
        next = tree_parent(item);
    }
    Ok(())
}

fn in_frame(doc: &Document, item: &Item) -> Result<Destination, CommandError> {
    if !frame::is_frame(&item.kind) {
        return Err(error(format!("layer {} is not a frame", item.id)));
    }
    check_parent(doc, Some(item.id))?;
    Ok(Destination {
        at: item.transform.pos, frame: Some(item.id), replacement: None, is_absolute: false, removed: Vec::new(),
    })
}

fn replacement(doc: &Document, tree: &components::Tree, item: &Item) -> Result<Destination, CommandError> {
    check_parent(doc, Some(item.id))?;
    if item.component.is_some() || item.parent.is_some() || node_type(&item.kind) == NodeType::Other {
        return Err(error(format!("layer {} cannot be replaced in place", item.id)));
    }
    let removed = tree.descendants(item.id);
    check_replaced_subtree(doc, item.id, &removed)?;
    Ok(Destination {
        at: item.transform.pos, frame: item.frame, replacement: Some(item.id), is_absolute: false, removed,
    })
}

fn check_replaced_subtree(doc: &Document, root: Id, removed: &[Id]) -> Result<(), CommandError> {
    let removed: HashSet<_> = removed.iter().copied().collect();
    if removed.len() > MAX_PASTED_ITEMS {
        return Err(error("replacement would remove too many layers"));
    }
    // ponytail: replace ordinary subtrees, but refuse edits that would orphan references to their descendants.
    // The target itself keeps its ID, link endpoints and stack slot.
    let protected = doc.items.iter().any(|item| {
        (removed.contains(&item.id) && (item.is_locked || item.component.is_some()))
            || matches!(&item.kind, ItemKind::Drawing(drawing)
                if drawing.attached_to.is_some_and(|id| removed.contains(&id)))
    });
    let linked = doc.links.iter().any(|link| {
        let is_removed = |id: Option<Id>| id.is_some_and(|id| removed.contains(&id));
        is_removed(link.from.item_id()) != is_removed(link.to.item_id())
    });
    let animated = doc.timeline.compositions.iter().any(|composition| {
        composition.frame == root || removed.contains(&composition.frame)
            || composition.layers.iter().any(|layer| removed.contains(&layer.node))
    });
    if protected || linked || animated {
        return Err(error("cannot replace a subtree with locked layers, components, external links or Motion data"));
    }
    Ok(())
}

fn check_preview_references(
    ws: &Workspace, board: BoardId, targets: &[Destination], source: &Item,
) -> Result<(), CommandError> {
    let replaced: HashSet<_> = targets.iter().flat_map(|target| {
        target.removed.iter().copied().chain(target.replacement.filter(|_| !frame::is_artboard(&source.kind)))
    }).collect();
    if !replaced.is_empty() && ws.boards.values().flat_map(|board| &board.doc.items).any(|item| {
        matches!(&item.kind, ItemKind::FramePreview(preview)
            if preview.board == board && replaced.contains(&preview.frame))
    }) {
        return Err(error("replacement would remove a frame linked in Draft"));
    }
    Ok(())
}

fn paste_at(
    doc: &mut Document, clip: &Clip, roots: &HashSet<Id>, center: V2,
    target: Destination, outcome: &mut Outcome,
) {
    if !target.removed.is_empty() {
        doc.remove(&target.removed);
    }
    let replacement = target.replacement.and_then(|id| {
        let index = doc.items.iter().position(|item| item.id == id)?;
        let source = clip.items.iter().find(|item| roots.contains(&item.id))?;
        Some((source.id, index))
    });
    let mapped = replacement.map(|(source, index)| (source, doc.items[index].id));
    if let Some((source, id)) = mapped {
        let replaced_props: HashSet<_> = clip.tracks.iter().filter(|track| track.item == source)
            .map(|track| track.prop).collect();
        doc.timeline.tracks.retain(|track| track.item != id || !replaced_props.contains(&track.prop));
    }
    let start = doc.items.len();
    let (items, links) = clip.paste_mapped(doc, target.at - center, OutsideWall::Leave, mapped);
    for (source, item) in clip.items.iter().zip(&mut doc.items[start..]) {
        if roots.contains(&source.id) || item.group.is_some() && item.frame.is_none() {
            item.frame = target.frame;
        }
    }
    // ponytail: spatial paste ignores auto layout so the pasted layers stay at the requested world point.
    if target.is_absolute
        && let Some(parent) = target.frame.and_then(|id| doc.item_mut(id))
        && let ItemKind::Frame(frame) = &mut parent.kind
        && frame.layout.is_some()
    {
        for (source, id) in clip.items.iter().zip(&items) {
            if roots.contains(&source.id) {
                frame.children.entry(*id).or_default().is_absolute = true;
            }
        }
    }
    if let Some((source, index)) = replacement {
        let inserted = clip.items.iter().position(|item| item.id == source).expect("preflight found root");
        let mut item = doc.items.remove(start + inserted);
        let old = &doc.items[index];
        item.group = old.group;
        item.key = old.key.clone();
        item.created = old.created.clone();
        item.transform.pos = old.transform.pos;
        doc.items[index] = item;
    }
    outcome.items.extend(items.into_iter().filter(|id| Some(*id) != target.replacement));
    outcome.links.extend(links);
}

pub(super) fn design_doc(ws: &Workspace, board: BoardId) -> Result<&Document, CommandError> {
    match ws.board(board) {
        Some(board) if board.kind == BoardKind::Design => Ok(&board.doc),
        _ => Err(error(format!("board {board} is not a Design board"))),
    }
}

pub(super) fn finish(
    doc: &mut Document, palette: &crate::variables::Palette, before: crate::auto_layout::Before,
    watch: Option<components::watch::Watch>, created: &[Id],
) -> Result<(), CommandError> {
    crate::variables::resolve(doc, palette);
    if let Some(watch) = watch {
        let dirty = watch.finish(doc, created)?;
        crate::design_tree::apply::sync_components(doc, &dirty);
    }
    before.reflow(doc, Adoption::Explicit);
    crate::design_tree::apply::place_component_parts(doc);
    crate::variables::resolve(doc, palette);
    Ok(())
}

fn error(message: impl Into<String>) -> CommandError {
    CommandError(message.into())
}

fn is_finite(point: V2) -> bool {
    point.x.is_finite() && point.y.is_finite()
}
