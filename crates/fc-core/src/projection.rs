//! Design's planar 3D effects. Positive Z faces the viewer, X points right, Y points down.

mod geometry;
pub use geometry::{Camera, Plane, Space};

#[cfg(test)]
mod tests;

use crate::command::CommandError;
use crate::design_tree::tree_parent;
use crate::{Document, Id, Item, ItemKind, MediaKind, V2, v2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NestedDepth {
    #[default]
    Preserve,
    Flatten,
}

/// 3D overrides on top of the existing 2D placement. Absent distance means orthographic projection.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Projection {
    pub rotation_x_deg: f32,
    pub rotation_y_deg: f32,
    /// Translation toward the camera, in world units.
    pub z: f32,
    /// Fraction of the box from its top left, [0, 1] on each axis.
    pub pivot: V2,
    /// Perspective camera distance in world units, centered on the scene root's pivot.
    pub distance: Option<f32>,
    /// Depth inheritance of a frame or group.
    pub nested: NestedDepth,
}

// ponytail: numeric guardrails for this software renderer, not defaults imported from another editor.
pub const MAX_ROTATION_DEG: f32 = 360.0;
pub const MAX_DEPTH: f32 = 10_000.0;
pub const MIN_DISTANCE: f32 = 16.0;
pub const MAX_DISTANCE: f32 = 100_000.0;

impl Default for Projection {
    fn default() -> Self {
        Self {
            rotation_x_deg: 0.0,
            rotation_y_deg: 0.0,
            z: 0.0,
            pivot: v2(0.5, 0.5),
            distance: None,
            nested: NestedDepth::Preserve,
        }
    }
}

impl Projection {
    pub fn validate(self) -> Result<(), CommandError> {
        if [self.rotation_x_deg, self.rotation_y_deg]
            .into_iter()
            .any(|angle| !(-MAX_ROTATION_DEG..=MAX_ROTATION_DEG).contains(&angle))
        {
            return Err(CommandError("3D rotation must be between −360° and 360°".into()));
        }
        if !(-MAX_DEPTH..=MAX_DEPTH).contains(&self.z) {
            return Err(CommandError("3D Z position must be between −10000 and 10000".into()));
        }
        if !(0.0..=1.0).contains(&self.pivot.x) || !(0.0..=1.0).contains(&self.pivot.y) {
            return Err(CommandError("3D pivot coordinates must be between 0 and 1".into()));
        }
        if self.distance.is_some_and(|distance| !(MIN_DISTANCE..=MAX_DISTANCE).contains(&distance)) {
            return Err(CommandError("perspective distance must be between 16 and 100000".into()));
        }
        Ok(())
    }

    pub fn pivot_world(self, item: &Item) -> V2 {
        item.transform.local_to_world(v2(
            (self.pivot.x - 0.5) * item.transform.size.x,
            (self.pivot.y - 0.5) * item.transform.size.y,
        ))
    }
}

pub fn is_container(item: &Item) -> bool {
    matches!(item.kind, ItemKind::Frame(_) | ItemKind::Group(_))
}

pub fn supports(item: &Item) -> bool {
    matches!(
        item.kind,
        ItemKind::Rect { .. }
            | ItemKind::Ellipse
            | ItemKind::Polygon(_)
            | ItemKind::Path { .. }
            | ItemKind::Text { .. }
            | ItemKind::Icon(_)
            | ItemKind::Media { media: MediaKind::Image, .. }
    ) || crate::kinds::frame::is_artboard(&item.kind)
        || matches!(&item.kind, ItemKind::Group(group) if !group.is_mask)
}

pub(crate) fn set(item: &mut Item, projection: Option<Projection>) -> Result<(), CommandError> {
    if let Some(projection) = projection {
        projection.validate()?;
        if !supports(item) || item.parent.is_some() {
            return Err(CommandError(format!("{} does not support 3D projection", item.kind.label())));
        }
        if projection.nested == NestedDepth::Flatten && !is_container(item) {
            return Err(CommandError("only a frame or group can flatten nested layers".into()));
        }
    }
    item.projection = projection;
    Ok(())
}

/// Visible affected items and the first projected ancestor that owns their depth context.
/// Empty when the existing 2D path applies. Board order still determines order between contexts.
#[derive(Default)]
pub struct Scopes {
    by_item: HashMap<Id, Id>,
    ancestors: HashSet<Id>,
}

impl Scopes {
    pub fn new(doc: &Document) -> Self {
        if !doc.items.iter().any(|item| item.projection.is_some()) {
            return Self::default();
        }
        let items: HashMap<_, _> = doc.items.iter().map(|item| (item.id, item)).collect();
        let mut by_item = HashMap::new();
        for item in &doc.items {
            let mut current = item;
            let mut root = None;
            for _ in 0..doc.items.len() {
                if current.is_hidden {
                    root = None;
                    break;
                }
                if current.projection.is_some() {
                    root = Some(current.id);
                }
                let Some(parent) = tree_parent(current).and_then(|id| items.get(&id)) else { break };
                current = parent;
            }
            if let Some(root) = root {
                by_item.insert(item.id, root);
            }
        }
        let ancestors = by_item
            .iter()
            .filter_map(|(&id, &root)| (id == root).then_some(id))
            .flat_map(|root| {
                let parent = |id: &Id| items.get(id).and_then(|item| tree_parent(item));
                std::iter::successors(parent(&root), parent).take(doc.items.len())
            })
            .collect();
        Self { by_item, ancestors }
    }

    pub fn root_of(&self, item: Id) -> Option<Id> {
        self.by_item.get(&item).copied()
    }

    pub fn roots(&self) -> impl Iterator<Item = Id> + '_ {
        self.by_item.iter().filter_map(|(&item, &root)| (item == root).then_some(root))
    }

    pub fn is_empty(&self) -> bool {
        self.by_item.is_empty()
    }

    pub fn contains_context(&self, item: Id) -> bool {
        self.root_of(item) == Some(item) || self.ancestors.contains(&item)
    }

    /// Visible contexts touched by an export, including when a selection names an ancestor or a member.
    pub fn selected_roots(&self, doc: &Document, selection: &[Id]) -> HashSet<Id> {
        if self.is_empty() {
            return HashSet::new();
        }
        let items: HashMap<_, _> = doc.items.iter().map(|item| (item.id, item)).collect();
        let selection: HashSet<_> = selection.iter().copied().collect();
        self.roots()
            .filter(|root| {
                std::iter::successors(Some(*root), |id| items.get(id).and_then(|item| tree_parent(item)))
                    .take(doc.items.len())
                    .any(|id| selection.contains(&id))
            })
            .chain(selection.iter().filter_map(|id| self.root_of(*id)))
            .collect()
    }
}
