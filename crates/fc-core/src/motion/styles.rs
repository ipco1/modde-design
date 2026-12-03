//! Animation styles (spec MO15): presets that write ordinary keys on a node, relative to its Design values, so
//! "slide in from the left" works on any node wherever it is. Several styles in one call play together (a
//! compound style, MO15.1.1). Applying a style only writes keys (MO15.3 option A): nothing remembers the preset.

use super::composition::Property;
use super::easing::EasingPreset;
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
/// How far a rotate style turns without an `angle` (degrees).
// ponytail: a quarter turn reads clearly at 400 ms; After Effects' and Figma Motion's presets differ.
pub const DEFAULT_ANGLE: f32 = 90.0;
/// How blurry a blur style starts (or ends, for an exit) without a `blur` (pixels).
// ponytail: 12 px softens a card without hiding what it is.
pub const DEFAULT_BLUR: f32 = 12.0;
/// Where a bounce style pops from (or to, for an exit) without a `scale`, × the design size. Lower than
/// `DEFAULT_SCALE`: the bounce's overshoot needs room to show.
// ponytail: half size with `spring_bouncy`; the owner may prefer a drop along a side.
pub const DEFAULT_BOUNCE_SCALE: f32 = 0.5;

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
    /// From `angle` degrees off (clockwise when negative) → the Design rotation.
    RotateIn,
    /// The Design rotation → `angle` degrees.
    RotateOut,
    /// Pops from `scale` (default half the size) → as designed, overshooting like a spring.
    BounceIn,
    /// As designed → `scale` (default half the size).
    BounceOut,
    /// From `blur` pixels of blur → sharp (as designed).
    BlurIn,
    /// Sharp (as designed) → `blur` pixels of blur.
    BlurOut,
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

impl Side {
    pub const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

    pub fn label(self) -> &'static str {
        match self {
            Side::Left => "the left",
            Side::Right => "the right",
            Side::Top => "above",
            Side::Bottom => "below",
        }
    }
}

/// How far a style goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub side: Side,
    pub distance: f32,
    pub scale: f32,
    /// Degrees a rotate style turns.
    pub angle: f32,
    /// Pixels of blur a blur style starts from or ends at.
    pub blur: f32,
}

impl Default for Reach {
    fn default() -> Self {
        Reach {
            side: Side::default(),
            distance: DEFAULT_DISTANCE,
            scale: DEFAULT_SCALE,
            angle: DEFAULT_ANGLE,
            blur: DEFAULT_BLUR,
        }
    }
}

/// One property a style moves, from one value to another.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub property: Property,
    pub from: f32,
    pub to: f32,
}

impl AnimationStyle {
    /// The six styles that bring a node in, with the matching exit next to each.
    pub const PAIRS: [(AnimationStyle, AnimationStyle); 6] = [
        (AnimationStyle::FadeIn, AnimationStyle::FadeOut),
        (AnimationStyle::SlideIn, AnimationStyle::SlideOut),
        (AnimationStyle::ScaleIn, AnimationStyle::ScaleOut),
        (AnimationStyle::RotateIn, AnimationStyle::RotateOut),
        (AnimationStyle::BounceIn, AnimationStyle::BounceOut),
        (AnimationStyle::BlurIn, AnimationStyle::BlurOut),
    ];

    /// Whether the style takes the node away (it belongs at the end of the composition).
    pub fn is_exit(self) -> bool {
        matches!(
            self,
            AnimationStyle::FadeOut
                | AnimationStyle::SlideOut
                | AnimationStyle::ScaleOut
                | AnimationStyle::RotateOut
                | AnimationStyle::BounceOut
                | AnimationStyle::BlurOut
        )
    }

    /// The exit that undoes this entrance, or the entrance of this exit.
    pub fn opposite(self) -> AnimationStyle {
        AnimationStyle::PAIRS
            .into_iter()
            .find_map(|(entrance, exit)| match self {
                _ if self == entrance => Some(exit),
                _ if self == exit => Some(entrance),
                _ => None,
            })
            .unwrap_or(self)
    }

    pub fn name(self) -> &'static str {
        match self {
            AnimationStyle::FadeIn => "fade_in",
            AnimationStyle::FadeOut => "fade_out",
            AnimationStyle::SlideIn => "slide_in",
            AnimationStyle::SlideOut => "slide_out",
            AnimationStyle::ScaleIn => "scale_in",
            AnimationStyle::ScaleOut => "scale_out",
            AnimationStyle::RotateIn => "rotate_in",
            AnimationStyle::RotateOut => "rotate_out",
            AnimationStyle::BounceIn => "bounce_in",
            AnimationStyle::BounceOut => "bounce_out",
            AnimationStyle::BlurIn => "blur_in",
            AnimationStyle::BlurOut => "blur_out",
        }
    }

    /// The easing a style uses when the caller gives none: entrances slow down as they arrive, exits speed up as
    /// they leave, and a bounce entrance springs.
    pub fn default_easing(self) -> EasingPreset {
        match self {
            AnimationStyle::BounceIn => EasingPreset::SpringBouncy,
            style if style.is_exit() => EasingPreset::EaseIn,
            _ => EasingPreset::EaseOut,
        }
    }

    /// Where a scale or bounce style starts (or ends) without a `scale`, × the design size.
    pub fn default_scale(self) -> f32 {
        match self {
            AnimationStyle::BounceIn | AnimationStyle::BounceOut => DEFAULT_BOUNCE_SCALE,
            _ => DEFAULT_SCALE,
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
            // A turn comes in from `-angle`, so a positive angle arrives clockwise.
            AnimationStyle::RotateIn => (Property::Rotation, -reach.angle, 0.0),
            AnimationStyle::RotateOut => (Property::Rotation, 0.0, reach.angle),
            AnimationStyle::BounceIn => (Property::Scale, reach.scale, 1.0),
            AnimationStyle::BounceOut => (Property::Scale, 1.0, reach.scale),
            AnimationStyle::BlurIn => (Property::Blur, reach.blur, 0.0),
            AnimationStyle::BlurOut => (Property::Blur, 0.0, reach.blur),
        };
        Change { property, from, to }
    }
}
