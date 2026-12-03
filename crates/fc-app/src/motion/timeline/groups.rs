//! Property groups in the layer rows (MO9.2): opening a layer lists its groups (Transform, Size, Appearance, Fill),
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
}

impl PropertyGroup {
    pub const ALL: [PropertyGroup; 4] =
        [PropertyGroup::Transform, PropertyGroup::Size, PropertyGroup::Appearance, PropertyGroup::Fill];

    pub fn label(self) -> &'static str {
        match self {
            PropertyGroup::Transform => "Transform",
            PropertyGroup::Size => "Size",
            PropertyGroup::Appearance => "Appearance",
            PropertyGroup::Fill => "Fill",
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
            PropertyGroup::Appearance => &[Property::Opacity, Property::Radius, Property::Blur],
            PropertyGroup::Fill => &[Property::Fill],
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
