//! Property groups in the layer rows (MO9.2): opening a layer lists its groups (Transform, Size, Appearance, Fill, Stroke),
//! and opening a group lists every property in it, animated or not, each with its key diamond. A group that holds
//! animation starts open, so what moves is still in view as soon as a layer opens; the user's own choice wins.
//!
//! The groups follow the spec's table (MO9.1): position, scale, rotation, the anchor and the per-axis scale are
//! Transform; width and height Size; opacity, corner radius and blur Appearance; the fill colour Fill. Which rows
//! are open is view state, as the carets.

use fc_core::Id;
use fc_core::motion::composition::{Property, TimeLayer};
use std::collections::HashMap;

/// A group of a layer's properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PropertyGroup {
    Transform,
    Size,
    Appearance,
    Fill,
    /// The first stroke's colour, opacity and weight.
    Stroke,
    /// Trim path (MO17.2).
    Path,
    /// Gradient angle and image fill scale (MO17.4).
    Gradient,
}

impl PropertyGroup {
    pub const ALL: [PropertyGroup; 7] = [
        PropertyGroup::Transform,
        PropertyGroup::Size,
        PropertyGroup::Appearance,
        PropertyGroup::Fill,
        PropertyGroup::Stroke,
        PropertyGroup::Path,
        PropertyGroup::Gradient,
    ];

    pub fn label(self) -> &'static str {
        match self {
            PropertyGroup::Transform => "Transform",
            PropertyGroup::Size => "Size",
            PropertyGroup::Appearance => "Appearance",
            PropertyGroup::Fill => "Fill",
            PropertyGroup::Stroke => "Stroke",
            PropertyGroup::Path => "Trim path",
            PropertyGroup::Gradient => "Gradient",
        }
    }

    // ponytail: the anchor and the per-axis scale sit in Transform and blur in Appearance, since the spec's table
    // (MO9.1) predates them; without a place here a key on them would have no row.
    /// Every property of the group, in the panel's order.
    pub fn properties(self) -> &'static [Property] {
        match self {
            PropertyGroup::Transform => &[
                Property::X,
                Property::Y,
                Property::Scale,
                Property::Rotation,
                Property::AnchorX,
                Property::AnchorY,
                Property::ScaleX,
                Property::ScaleY,
            ],
            PropertyGroup::Size => &[Property::Width, Property::Height],
            PropertyGroup::Appearance => &[Property::Opacity, Property::Visibility, Property::Radius, Property::Blur],
            PropertyGroup::Fill => &[Property::Fill],
            PropertyGroup::Stroke => &[Property::StrokeColor, Property::StrokeOpacity, Property::StrokeWidth],
            PropertyGroup::Path => &[Property::TrimStart, Property::TrimEnd, Property::TrimOffset],
            PropertyGroup::Gradient => &[Property::GradientAngle, Property::ImageScale],
        }
    }

    /// Whether any property of the group has keys on `layer`.
    pub fn is_animated(self, layer: Option<&TimeLayer>) -> bool {
        let Some(layer) = layer else { return false };
        self.properties().iter().any(|property| layer.track(*property).is_some_and(|track| !track.keys.is_empty()))
    }
}

/// Which groups the user opened (`true`) or closed (`false`), by layer. A group missing here is open when it holds
/// animation.
pub type GroupChoices = HashMap<(Id, PropertyGroup), bool>;

/// Whether `group` of `node` shows its properties.
pub fn is_open(choices: &GroupChoices, node: Id, group: PropertyGroup, layer: Option<&TimeLayer>) -> bool {
    choices.get(&(node, group)).copied().unwrap_or_else(|| group.is_animated(layer))
}

/// Ctrl+` (MO9.2.3): opens every property group of `nodes` (each layer opens too, and a reveal such as P or U gives
/// way to the groups), or closes them all when they are all open already.
pub fn toggle_expand_all(timeline: &mut super::TimelineState, nodes: &[Id]) {
    let is_open = |node: &Id| {
        timeline.expanded.contains(node)
            && !timeline.revealed.contains_key(node)
            && PropertyGroup::ALL.iter().all(|group| timeline.groups.get(&(*node, *group)) == Some(&true))
    };
    let is_all_open = !nodes.is_empty() && nodes.iter().all(is_open);
    for node in nodes {
        timeline.revealed.remove(node);
        for group in PropertyGroup::ALL {
            if is_all_open {
                // Back to the default: open only when the group holds animation.
                timeline.groups.remove(&(*node, group));
            } else {
                timeline.groups.insert((*node, group), true);
            }
        }
        if is_all_open {
            timeline.expanded.remove(node);
        } else {
            timeline.expanded.insert(*node);
        }
    }
}
