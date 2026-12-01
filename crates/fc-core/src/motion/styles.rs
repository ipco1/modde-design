//! Animation styles (spec MO15): presets that write ordinary keys on a node, relative to its Design values, so
//! "slide in from the left" works on any node wherever it is. Several styles in one call play together (a
//! compound style, MO15.1.1). Applying a style only writes keys (MO15.3 option A): nothing remembers the preset.

use super::composition::Property;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How far a slide travels without a `distance` (pixels).
// ponytail: 24 px and 0.9 are common UI motion values (Material's and Figma Motion's are close); tune with the
// owner.
pub const DEFAULT_DISTANCE: f32 = 24.0;
/// Where a scale style starts (or ends, for an exit) without a `scale`.
pub const DEFAULT_SCALE: f32 = 0.9;
/// How long a style takes without a `duration_ms`.
pub const DEFAULT_DURATION_MS: f32 = 400.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnimationStyle {
    /// Opacity 0 → as designed.
    FadeIn,
    /// As designed → opacity 0.
    FadeOut,
    /// From `distance` pixels towards `side` → the Design position.
    SlideIn,
    /// The Design position → `distance` pixels towards `side`.
    SlideOut,
    /// From `scale` × the Design size → as designed.
    ScaleIn,
    /// As designed → `scale` × the Design size.
    ScaleOut,
}

/// The side a slide comes from (`slide_in`) or leaves to (`slide_out`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
    Top,
    /// From below: a rise.
    #[default]
    Bottom,
}

/// How far a style goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub side: Side,
    pub distance: f32,
    pub scale: f32,
}

/// One property a style moves, from one value to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub property: Property,
    pub from: f32,
    pub to: f32,
}

impl AnimationStyle {
    /// Whether the style takes the node away (it belongs at the end of the composition).
    pub fn is_exit(self) -> bool {
        matches!(self, AnimationStyle::FadeOut | AnimationStyle::SlideOut | AnimationStyle::ScaleOut)
    }

    pub fn name(self) -> &'static str {
        match self {
            AnimationStyle::FadeIn => "fade_in",
            AnimationStyle::FadeOut => "fade_out",
            AnimationStyle::SlideIn => "slide_in",
            AnimationStyle::SlideOut => "slide_out",
            AnimationStyle::ScaleIn => "scale_in",
            AnimationStyle::ScaleOut => "scale_out",
        }
    }

    /// The property the style moves, and from where to where.
    pub fn change(self, reach: Reach) -> Change {
        let (property, away) = match reach.side {
            Side::Left => (Property::X, -reach.distance),
            Side::Right => (Property::X, reach.distance),
            Side::Top => (Property::Y, -reach.distance),
            Side::Bottom => (Property::Y, reach.distance),
        };
        let (property, from, to) = match self {
            AnimationStyle::FadeIn => (Property::Opacity, 0.0, 1.0),
            AnimationStyle::FadeOut => (Property::Opacity, 1.0, 0.0),
            AnimationStyle::SlideIn => (property, away, 0.0),
            AnimationStyle::SlideOut => (property, 0.0, away),
            AnimationStyle::ScaleIn => (Property::Scale, reach.scale, 1.0),
            AnimationStyle::ScaleOut => (Property::Scale, 1.0, reach.scale),
        };
        Change { property, from, to }
    }
}
