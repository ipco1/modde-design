//! Read-only Design selection rules shared by the canvas and MCP. Selection itself stays in the live view.

use super::{check_exist, index_by_id};
use crate::command::CommandError;
use crate::components::{self, ComponentRole, Tree};
use crate::design_tree::tree_parent;
use crate::paint::{self, Fill, Paint};
use crate::{BoardId, Document, Id, Item, ItemKind, Transform};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SelectionRule {
    Invert,
    SameFill,
    SameStroke,
    SameFont,
    MatchingObjects,
    MatchingPageObjects,
}

/// Finds what Design's Select submenu would select. Pass the result's `items` to `selection_set` in live mode.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct DesignSelection {
    pub board: BoardId,
    /// Currently selected layers. Property matching takes one reference layer; inversion takes one or more.
    pub items: Vec<Id>,
    pub rule: SelectionRule,
}

impl SelectionRule {
    pub fn applies_to(self, item: &Item) -> bool {
        match self {
            Self::Invert => true,
            Self::SameFill => fill_color(item).is_some(),
            Self::SameStroke => has_stroke(item),
            Self::SameFont => matches!(item.kind, ItemKind::Text { .. }),
            Self::MatchingObjects => is_matchable(item) || components::is_main(item),
            Self::MatchingPageObjects => is_page_matchable(item),
        }
    }
}

/// The first fill as edited in the Design inspector, or the icon's colour.
pub fn fill_color(item: &Item) -> Option<crate::Rgba> {
    (paint::takes_fills(&item.kind) || matches!(item.kind, ItemKind::Icon(_))).then_some(item.style.fill)
}

pub fn has_stroke(item: &Item) -> bool {
    paint::takes_fills(&item.kind) && item.style.stroke_width > 0.0 && item.style.stroke.0[3] > 0
}

/// Returns matching visible layers in board order. Invert considers siblings at each selected parent; property
/// matches stay with the source's siblings. Matching objects inside a component set follow the same relative
/// layer path across its variants, even where their styles or contents differ.
pub fn find(doc: &Document, items: &[Id], rule: SelectionRule) -> Result<Vec<Id>, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, items)?;
    let selected: HashSet<_> = items.iter().copied().collect();
    let Some(first) = items.first() else {
        return Err(CommandError("select at least one layer first".into()));
    };
    let source = &doc.items[index[first]];
    if rule != SelectionRule::Invert && (selected.len() != 1 || !rule.applies_to(source)) {
        return Err(CommandError("select one layer that has this property".into()));
    }
    if rule == SelectionRule::MatchingPageObjects {
        return Ok(page_matches(doc, &index, source));
    }
    if rule == SelectionRule::MatchingObjects {
        if let Some(matches) = variant_matches(doc, &index, source) {
            return Ok(matches);
        }
        if !is_matchable(source) {
            return Err(CommandError("select a leaf layer or a variant in a component set".into()));
        }
    }
    let mut visibility = HashMap::new();
    let parents: HashSet<_> = selected
        .iter()
        .map(|id| &doc.items[index[id]])
        .filter(|item| item.parent.is_none())
        .map(tree_parent)
        .filter(|parent| is_visible_context(doc, &index, &mut visibility, *parent))
        .collect();
    Ok(doc.items.iter().filter(|item| {
        if item.is_hidden || item.parent.is_some() || !parents.contains(&tree_parent(item)) {
            return false;
        }
        match rule {
            SelectionRule::Invert => !selected.contains(&item.id),
            SelectionRule::SameFill => same_fill(source, item),
            SelectionRule::SameStroke => same_stroke(source, item),
            SelectionRule::SameFont => {
                rule.applies_to(item) && font_family(source).eq_ignore_ascii_case(font_family(item))
            }
            SelectionRule::MatchingObjects => matches_object(source, item),
            SelectionRule::MatchingPageObjects => false,
        }
    }).map(|item| item.id).collect())
}

/// Resolves exact sibling steps, not slash-separated paths or ambiguous same-named descendants.
fn variant_matches(doc: &Document, index: &HashMap<Id, usize>, source: &Item) -> Option<Vec<Id>> {
    let mut current = source;
    let mut steps = Vec::new();
    let mut set = None;
    for _ in 0..=crate::kinds::frame::MAX_DEPTH {
        let parent = &doc.items[*index.get(&tree_parent(current)?)?];
        if components::is_main(current) && matches!(parent.component, Some(ComponentRole::Set(_))) {
            set = Some(parent);
            break;
        }
        steps.push(current);
        current = parent;
    }
    let set = set?;
    let mut visible = HashMap::new();
    if set.is_hidden || !is_visible_context(doc, index, &mut visible, tree_parent(set)) {
        return Some(Vec::new());
    }
    let tree = Tree::of(doc);
    let mut matches: HashSet<_> = tree.children_of(set.id).iter()
        .map(|id| &doc.items[index[id]])
        .filter(|main| components::is_main(main) && !main.is_hidden)
        .filter_map(|main| matching_variant_layer(doc, index, &tree, main.id, &steps))
        .collect();
    if !source.is_hidden && is_visible_context(doc, index, &mut visible, tree_parent(source)) {
        matches.insert(source.id);
    }
    Some(doc.items.iter().filter(|item| matches.contains(&item.id)).map(|item| item.id).collect())
}

fn matching_variant_layer(
    doc: &Document,
    index: &HashMap<Id, usize>,
    tree: &Tree,
    mut parent: Id,
    steps: &[&Item],
) -> Option<Id> {
    for step in steps.iter().rev() {
        let mut matches = tree.children_of(parent).iter().copied().filter(|id| {
            let item = &doc.items[index[id]];
            std::mem::discriminant(&item.kind) == std::mem::discriminant(&step.kind)
                && (item.name == step.name || (step.key.is_some() && item.key == step.key))
        });
        parent = matches.next()?;
        if matches.next().is_some() || doc.items[index[&parent]].is_hidden {
            return None;
        }
    }
    Some(parent)
}

/// Memoizes ancestor visibility across all selected contexts, and refuses broken/cyclic parent chains.
fn is_visible_context(
    doc: &Document,
    index: &HashMap<Id, usize>,
    cache: &mut HashMap<Id, bool>,
    mut parent: Option<Id>,
) -> bool {
    let mut path = HashSet::new();
    let visible = loop {
        let Some(id) = parent else { break true };
        if let Some(visible) = cache.get(&id) {
            break *visible;
        }
        let Some(&at) = index.get(&id) else { break false };
        if !path.insert(id) || doc.items[at].is_hidden {
            break false;
        }
        parent = tree_parent(&doc.items[at]);
    };
    cache.extend(path.into_iter().map(|id| (id, visible)));
    visible
}

fn visible_fills(item: &Item) -> impl Iterator<Item = &Fill> {
    item.paint.iter().flat_map(|paint| &paint.fills).filter(|fill| fill.is_visible)
}

fn same_fill(source: &Item, other: &Item) -> bool {
    fill_color(source) == fill_color(other) && visible_fills(source).eq(visible_fills(other))
}

fn same_stroke(source: &Item, other: &Item) -> bool {
    let default = Paint::default();
    let source_stroke = source.paint.as_ref().map_or(&default.stroke, |paint| &paint.stroke);
    let other_stroke = other.paint.as_ref().map_or(&default.stroke, |paint| &paint.stroke);
    has_stroke(other) && source.style.stroke == other.style.stroke
        && source.style.stroke_width == other.style.stroke_width
        && source_stroke == other_stroke
}

fn font_family(item: &Item) -> &str {
    item.typeface.as_ref().and_then(|face| face.family.as_deref()).unwrap_or(crate::text_metrics::DEFAULT_FAMILY)
}

fn is_matchable(item: &Item) -> bool {
    // ponytail: Outside component sets, compare leaf designs by value, not arbitrary container subtrees.
    matches!(item.kind, ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_) |
        ItemKind::Path { .. } | ItemKind::Text { .. } | ItemKind::Icon(_))
}

fn matches_object(source: &Item, other: &Item) -> bool {
    source.kind == other.kind && source.transform.size == other.transform.size
        && source.transform.rotation == other.transform.rotation && source.transform.opacity == other.transform.opacity
        && source.transform.scale == other.transform.scale
        && source.style == other.style && source.paint == other.paint && source.typeface == other.typeface
}

fn is_page_matchable(item: &Item) -> bool {
    item.parent.is_none() && item.component.is_none()
        && (is_matchable(item) || matches!(item.kind, ItemKind::Frame(_) | ItemKind::Group(_)
            | ItemKind::Media { media: crate::MediaKind::Image, .. }))
}

fn page_matches(doc: &Document, index: &HashMap<Id, usize>, source: &Item) -> Vec<Id> {
    let mut visibility = HashMap::new();
    if source.is_hidden || !is_visible_context(doc, index, &mut visibility, tree_parent(source)) {
        return Vec::new();
    }
    let tree = Tree::of(doc);
    doc.items.iter()
        .filter(|item| is_page_matchable(item) && !item.is_hidden)
        .filter(|item| {
            (item.id == source.id || same_subtree(doc, index, &tree, source, item, 0))
                && is_visible_context(doc, index, &mut visibility, tree_parent(item))
        })
        .map(|item| item.id)
        .collect()
}

/// Compare geometry and appearance in stacking order, ignoring the root's placement and all editor names.
fn same_subtree(
    doc: &Document,
    index: &HashMap<Id, usize>,
    tree: &Tree,
    a: &Item,
    b: &Item,
    depth: usize,
) -> bool {
    // ponytail: Exact static subtree matches, not pixel or component-graph equivalence. Variants retain their
    // existing path-based matching action.
    if depth > crate::kinds::frame::MAX_DEPTH
        || !is_page_matchable(a) || !is_page_matchable(b)
        || a.is_hidden != b.is_hidden || a.style != b.style || a.paint != b.paint
        || a.corners != b.corners || a.typeface != b.typeface || a.tokens != b.tokens
        || a.projection != b.projection || a.image != b.image
        || (Transform { pos: b.transform.pos, ..a.transform }) != b.transform
    {
        return false;
    }
    let frames = match (&a.kind, &b.kind) {
        (ItemKind::Frame(a), ItemKind::Frame(b)) => {
            if a.role != b.role || a.clips_content != b.clips_content || a.radius != b.radius
                || a.layout != b.layout || a.variable_mode != b.variable_mode
            {
                return false;
            }
            Some((a, b))
        }
        (a, b) if a == b => None,
        _ => return false,
    };
    let a_children = tree.children_of(a.id);
    let b_children = tree.children_of(b.id);
    a_children.len() == b_children.len()
        && a_children.iter().zip(b_children).all(|(a_id, b_id)| {
            let a_child = &doc.items[index[a_id]];
            let b_child = &doc.items[index[b_id]];
            a_child.transform.pos - a.transform.pos == b_child.transform.pos - b.transform.pos
                && frames.is_none_or(|(a, b)| a.children.get(a_id) == b.children.get(b_id))
                && same_subtree(doc, index, tree, a_child, b_child, depth + 1)
        })
}
