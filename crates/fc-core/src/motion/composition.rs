//! A composition: a Design frame with time (spec MO1, §1.1). It holds the frame's animated nodes as time layers,
//! each with its timing (MO8.4) and its property tracks (MO9), and each track its keys (MO10).
//!
//! **Values are relative to Design** (spec MO15.2, 0.4.5): a node's `x`, `y`, `width`, `height`, `rotation` and
//! `radius` keys are added to its Design value (0 = as designed), `scale` and `opacity` keys multiply it (1 = as
//! designed), and `fill` keys are colours. So "slide in from 24 px to the left" is the same keys on any node, no key
//! repeats a coordinate, and the end of an entrance shows the design exactly.
//!
//! **Anchor and axis scale** (MO2.1.4, MO9.1). A node turns and scales around its *anchor*: a point in pixels from
//! its centre, in the node's own axes (0, 0 = the centre, as designed). A layer holds a still anchor
//! (`TimeLayer::anchor_x`, `anchor_y`) and `anchor_x` / `anchor_y` keys add to it. `scale_x` and `scale_y` keys
//! multiply the node's size along its own axes on top of `scale`'s uniform factor, so a node can be squashed.
//!
//! **Time.** Composition time runs from 0 to `duration_ms`. A layer's keys are stored in *layer time*: composition
//! time minus the layer's `offset_ms`, so moving a layer's bar (MO8.4.1, `layers_stagger`) shifts every key at once.
//! Keys and layers may sit before 0 or after the end (spec §1.3): they are kept, and only what is inside renders.
//!
//! **Motion paths** (MO14.2). `x` and `y` are tracks of their own, and a position key may carry its share of a
//! spatial handle: `path_out` (how the path leaves the key) and `path_in` (how it arrives), in pixels of its own
//! axis from the key's value. Between two keys a track then follows the cubic bezier from its value through
//! `value + path_out` and `next value + next path_in` to the next value; with the same instants on `x` and `y` the
//! two tracks draw that bezier in 2D. A missing handle is a third of the way along the straight line, so keys
//! without handles move in a straight line exactly as before. The easing still says how fast the node runs along
//! the path, so the path's shape and its timing are edited apart (MO14.2's rule). An easing that overshoots (a
//! spring) carries the node past the key along the path's arrival direction. Where both axes share a segment's
//! instants and easing and the segment has a handle, the node runs along the 2D curve at an even speed by arc
//! length (`spatial.rs`), After Effects' way; the per-axis curve here is the fallback for axes keyed apart.
//!
//! **Layer switches** (MO14.3, MO8.9, MO8.10). A layer may turn to face where its path heads
//! (`orient_along_path`, on top of its rotation keys), use another layer as a track matte (`matte`), and follow
//! another layer's move, turn and scale (`parent`) instead of what holds it in Design.

use super::easing::{self, Interpolation};
use crate::model::{Id, Rgba};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Duration of a new composition without one (spec §1.2, Figma Motion's default).
pub const DEFAULT_DURATION_MS: f32 = 2_000.0;
/// Frames per second of a new composition without one (spec §1.2, Rive's default).
pub const DEFAULT_FPS: f32 = 60.0;
/// Longest composition (one hour): Motion is for short pieces, and a cap keeps a bad call from asking for a
/// million frames.
pub const MAX_DURATION_MS: f32 = 3_600_000.0;
/// Frame rates a composition accepts.
pub const MIN_FPS: f32 = 1.0;
pub const MAX_FPS: f32 = 240.0;
/// Farthest a key or a layer point may sit from the composition's start, either way (keys outside the range are
/// kept, spec §1.3).
pub const MAX_TIME_MS: f32 = 2.0 * MAX_DURATION_MS;
/// Most keys one track holds (an hour at 120 fps is 432 000; nobody keys every frame of that by hand).
pub const MAX_KEYS_PER_TRACK: usize = 10_000;
/// Fastest preview playback either way (MO5.5): 4× forwards, or backwards at `-MAX_SPEED`.
pub const MAX_SPEED: f32 = 4.0;
/// Slowest preview playback either way (MO5.5): a tenth of real time.
pub const MIN_SPEED: f32 = 0.1;

/// A Design frame with time.
///
/// **Several per frame** (MO1.3, Rive's timelines on one artboard): a button's *Intro*, *Hover* and *Outro* share
/// the frame's nodes and design values, and each has its own layers, keys, length and settings. Their names are
/// unique within the frame. The frame's **default** composition (MO1.3.2) is the first of its compositions in the
/// board's list: the one the frame opens with, the Draft card plays, an instance of the frame plays unless its layer
/// picks another (`TimeLayer::main_composition`), and the one a frame's id or name means in every Motion tool.
///
/// **Identity.** A composition is known by [`Composition::id`]: its own id, or its frame's id for the frame's
/// default composition when that one has none (every file made before frames had several). Only the default can
/// lack an id of its own: making another the default gives the old one an id first (`composition_update`
/// `is_default`), so a frame's id always names its default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Composition {
    /// Its own id, unique on the board and never an item's id; `None` only on a frame's default composition, which
    /// is then known by its frame's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<Id>,
    /// The top-level Design frame it animates. Its size is the composition's size.
    pub frame: Id,
    /// Unique among the frame's compositions.
    pub name: String,
    pub duration_ms: f32,
    pub fps: f32,
    /// Painted under the frame in renders; `None`: transparent where the frame has no fill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<Rgba>,
    /// How fast the Motion viewer previews it (MO1.4, MO5.5): 1 is real time, 0.5 half speed, negative plays
    /// backwards. Renders and exports always run in real time.
    #[serde(default = "real_time", skip_serializing_if = "is_real_time")]
    pub speed: f32,
    /// The instant that stands for it when it isn't playing (MO1.4 "poster frame"): the still of its Draft card
    /// and of the browser's thumbnail. Clamped into the composition.
    #[serde(default, skip_serializing_if = "is_start")]
    pub poster_ms: f32,
    #[serde(default)]
    pub repeat: Repeat,
    /// How it renders by default (format and resolution, the output section).
    #[serde(default, skip_serializing_if = "super::output::Output::is_default")]
    pub output: super::output::Output,
    /// The animated nodes, in the order they were first animated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<TimeLayer>,
    /// On a main component's composition: the colours its variable-bound fill keys take in instances that see
    /// other modes than the main (an instance in a dark frame). Derived, written again with the keys' own colours
    /// (`motion::variables::resolve_keys`); only the colours that differ from the keys' are kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instance_colors: Vec<InstanceColor>,
    /// Composition and layer markers (MO13.1, `markers.rs`), in the order they were added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<super::markers::Marker>,
    /// The stretch playback stays in and a render can use (MO13.2); `None`: the whole composition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_area: Option<super::markers::TimeSpan>,
    /// The composition's motion blur switch and shutter (MO18, `blur.rs`).
    #[serde(default, skip_serializing_if = "super::blur::MotionBlur::is_default")]
    pub motion_blur: super::blur::MotionBlur,
    /// Where keys, bars and the playhead land when the app places them with the pointer (MO13.4, `snap.rs`).
    #[serde(default, skip_serializing_if = "super::snap::TimeGrid::is_default")]
    pub time_grid: super::snap::TimeGrid,
}

/// A fill variable's colour in one instance of an animated main (see `Composition::instance_colors`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InstanceColor {
    pub instance: Id,
    /// The variable's name, without the `$`.
    pub variable: String,
    pub color: Rgba,
}

/// What playback does at the end (MO5.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    /// Stop on the last frame.
    Once,
    /// Start again.
    #[default]
    Loop,
    /// Play backwards, then forwards again.
    PingPong,
}

/// A Design node's timing and tracks in a composition (spec §1.1 "time layer").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TimeLayer {
    pub node: Id,
    /// How much later than its stored key times the layer plays (moving its bar changes it).
    #[serde(default)]
    pub offset_ms: f32,
    /// When the layer appears, in composition time; `None`: from the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_ms: Option<f32>,
    /// When it disappears, in composition time; `None`: at the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_ms: Option<f32>,
    /// For an instance of an animated component: how long its main's animation lasts here; `None`: as long as
    /// the main's (`instances.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component_duration_ms: Option<f32>,
    /// For an instance of an animated component: which of its main's compositions it plays here (a composition
    /// id); `None`, or one that no longer exists: the main's default. A precomposed frame's instance plays the
    /// composition named like the one it sits in (`layers_precompose`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main_composition: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<PropertyTrack>,
    /// Turns the node to face where its motion path heads (MO14.3, After Effects' Auto-Orient): the path's
    /// direction in degrees is added to its rotation, so a node drawn pointing right flies nose first and rotation
    /// keys turn it on top of that.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub orient_along_path: bool,
    /// Another node of the composition whose picture shows or hides this node and what is inside it (MO8.9).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matte: Option<Matte>,
    /// The node whose move, turn and scale this node follows (MO8.10, Parent & Link), in place of the frame or
    /// group that holds it in Design; its place in the Design tree doesn't change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
    /// The layer's motion blur switch (MO8.3.2): while the composition's switch is on too, the layer is drawn as
    /// the average of several instants inside the shutter (`blur.rs`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_motion_blur: bool,
    /// Preserve transparency (MO8.8, After Effects' T): the layer is drawn only where the layers below it have
    /// something drawn. Motion only: Design nodes have no such switch.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub preserve_transparency: bool,
    /// The still anchor (MO2.1.4): pixels from the node's centre, along its own axes, that scale and rotation
    /// pivot on while `anchor_x` keys don't move it. 0 = the centre, as designed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub anchor_x: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub anchor_y: f32,
    /// The path's shape at instants (MO17.1, morph): between two keys the points and handles are interpolated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shape_keys: Vec<super::looks::ShapeKey>,
    /// The first gradient fill's stops at instants (MO17.4): colours and positions are interpolated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stop_keys: Vec<super::looks::StopsKey>,
    /// Properties that follow another layer's property instead of having keys (MO19.1, pick whip).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<super::links::PropertyLink>,
    /// The saved animation styles this layer was given linked, which rewrite their keys when they change
    /// (MO15.3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style_links: Vec<super::saved_styles::StyleLink>,
    /// The pairs this layer shows as two rows (X and Y) instead of one with two values (MO9.4); the others are
    /// unified, one key at an instant for both axes. View state of the layer: tracks are per axis either way.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub separated: Vec<DimensionPair>,
}

/// A track matte (MO8.9): the source node's picture decides where the matted node shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Matte {
    pub source: Id,
    pub mode: MatteMode,
    /// The source is drawn too; by default a node used as a matte only masks (After Effects hides it).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_source_shown: bool,
}

/// What part of the matte source's picture shows the matted node.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MatteMode {
    /// Where the source is opaque.
    #[default]
    Alpha,
    /// Where the source is clear.
    AlphaInverted,
    /// Where the source is bright (black and clear hide).
    Luma,
    /// Where the source is dark or clear.
    LumaInverted,
}

impl MatteMode {
    pub const ALL: [MatteMode; 4] =
        [MatteMode::Alpha, MatteMode::AlphaInverted, MatteMode::Luma, MatteMode::LumaInverted];

    /// The name the app shows (After Effects' menu).
    pub fn label(self) -> &'static str {
        match self {
            MatteMode::Alpha => "Alpha",
            MatteMode::AlphaInverted => "Alpha inverted",
            MatteMode::Luma => "Luma",
            MatteMode::LumaInverted => "Luma inverted",
        }
    }

    pub fn is_inverted(self) -> bool {
        matches!(self, MatteMode::AlphaInverted | MatteMode::LumaInverted)
    }

    pub fn uses_luma(self) -> bool {
        matches!(self, MatteMode::Luma | MatteMode::LumaInverted)
    }
}

/// A property a composition can animate on a Design node (spec MO9.1, P0), and how its keys read.
///
/// Draft's item keys use [`super::Prop`] instead, with absolute world values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Property {
    /// Pixels right of the Design position (0 = as designed); what is inside the node moves with it.
    X,
    /// Pixels below the Design position (0 = as designed).
    Y,
    /// Shorthand for `scale_x` and `scale_y` together (1 = as designed). Tools accept it and write both axes; no
    /// track holds it, and files that did are rewritten when they load (`legacy_scale.rs`).
    Scale,
    /// Degrees clockwise, around the node's centre (0 = as designed).
    Rotation,
    /// Times the Design opacity, 0–1 (1 = as designed); what is inside the node fades with it.
    Opacity,
    /// Pixels added to the Design width, around the centre (0 = as designed). What is inside isn't laid out again.
    Width,
    /// Pixels added to the Design height (0 = as designed).
    Height,
    /// Pixels added to the corner radius of a frame or rectangle (0 = as designed).
    Radius,
    /// The fill colour (`#RRGGBB` or `#RRGGBBAA`), in place of the Design fill.
    Fill,
    /// Pixels added to the node's layer blur (0 = as designed, sharp when the design has no blur).
    Blur,
    /// Pixels added to the layer's still anchor along the node's own x axis (0 = at the still anchor, the centre
    /// unless `layer_anchor_set` moved it): the point scale and rotation pivot on (MO2.1.4).
    AnchorX,
    /// The same along the node's own y axis.
    AnchorY,
    /// Times the Design width, around the anchor (1 = as designed).
    ScaleX,
    /// Times the Design height, around the anchor (1 = as designed).
    ScaleY,
    /// Trim path (MO17.2): where the drawn stretch of a stroked path starts, per cent of its length (0 = its
    /// start). Works on paths, rectangles, ellipses and polygons.
    TrimStart,
    /// Where the drawn stretch ends, per cent of the path's length (100 = its end).
    TrimEnd,
    /// Slides the drawn stretch along the path, per cent of its length (it wraps round a closed path).
    TrimOffset,
    /// Degrees added to the angle of the first linear or angular gradient fill (0 = as designed; MO17.4).
    GradientAngle,
    /// Times the scale of the first image fill (1 = as designed; MO17.4).
    ImageScale,
    /// Whether the node shows: 1 shows it as designed, 0 hides it with what is inside it (MO9.1.1, Rive's discrete
    /// property). Its keys always hold: the value stays until the next key, with nothing in between.
    Visibility,
    /// The colour of the node's first stroke (`#RRGGBB` or `#RRGGBBAA`), in place of the Design stroke colour.
    StrokeColor,
    /// Times the opacity of the node's first stroke, 0–1 (1 = as designed).
    StrokeOpacity,
    /// Pixels added to the weight of the node's first stroke (0 = as designed); never below a hairline of 0.
    StrokeWidth,
}

impl Property {
    pub const ALL: [Property; 22] = [
        Property::X,
        Property::Y,
        Property::Rotation,
        Property::Opacity,
        Property::Width,
        Property::Height,
        Property::Radius,
        Property::Fill,
        Property::Blur,
        Property::AnchorX,
        Property::AnchorY,
        Property::ScaleX,
        Property::ScaleY,
        Property::TrimStart,
        Property::TrimEnd,
        Property::TrimOffset,
        Property::GradientAngle,
        Property::ImageScale,
        Property::Visibility,
        Property::StrokeColor,
        Property::StrokeOpacity,
        Property::StrokeWidth,
    ];

    /// The properties whose keys this one's stand for: `scale_x` and `scale_y` for the proportional `scale`, else
    /// the property itself. Tracks only ever hold the expanded ones.
    pub fn axes(self) -> &'static [Property] {
        match self {
            Property::Scale => &[Property::ScaleX, Property::ScaleY],
            Property::X => &[Property::X],
            Property::Y => &[Property::Y],
            Property::Rotation => &[Property::Rotation],
            Property::Opacity => &[Property::Opacity],
            Property::Width => &[Property::Width],
            Property::Height => &[Property::Height],
            Property::Radius => &[Property::Radius],
            Property::Fill => &[Property::Fill],
            Property::Blur => &[Property::Blur],
            Property::AnchorX => &[Property::AnchorX],
            Property::AnchorY => &[Property::AnchorY],
            Property::ScaleX => &[Property::ScaleX],
            Property::ScaleY => &[Property::ScaleY],
            Property::TrimStart => &[Property::TrimStart],
            Property::TrimEnd => &[Property::TrimEnd],
            Property::TrimOffset => &[Property::TrimOffset],
            Property::GradientAngle => &[Property::GradientAngle],
            Property::ImageScale => &[Property::ImageScale],
            Property::Visibility => &[Property::Visibility],
            Property::StrokeColor => &[Property::StrokeColor],
            Property::StrokeOpacity => &[Property::StrokeOpacity],
            Property::StrokeWidth => &[Property::StrokeWidth],
        }
    }

    /// Whether a key of `track` belongs to a request for this property: the property itself, or either axis of
    /// the proportional `scale`.
    pub fn covers(self, track: Property) -> bool {
        self.axes().contains(&track)
    }

    /// The number that shows the node as designed; `None` for `fill` and `stroke_color`, whose keys are colours of
    /// their own.
    pub fn identity(self) -> Option<f32> {
        match self {
            Property::Scale | Property::Opacity | Property::ScaleX | Property::ScaleY | Property::ImageScale
            | Property::Visibility | Property::StrokeOpacity => Some(1.0),
            Property::TrimEnd => Some(100.0),
            Property::TrimStart | Property::TrimOffset | Property::GradientAngle => Some(0.0),
            Property::X
            | Property::Y
            | Property::Rotation
            | Property::Width
            | Property::Height
            | Property::Radius
            | Property::Blur
            | Property::AnchorX
            | Property::AnchorY
            | Property::StrokeWidth => Some(0.0),
            Property::Fill | Property::StrokeColor => None,
        }
    }

    pub fn takes_color(self) -> bool {
        matches!(self, Property::Fill | Property::StrokeColor)
    }

    /// The values a key of this property accepts, or why `value` is not one of them.
    pub fn check(self, value: &KeyValue) -> Result<(), String> {
        let number = match (self.takes_color(), value) {
            (true, KeyValue::Color(_)) => return Ok(()),
            (true, KeyValue::Number(_)) => {
                return Err(format!("{} keys take a colour such as \"#2563EB\"", self.name()));
            }
            (false, KeyValue::Color(_)) => return Err(format!("{} keys take a number", self.name())),
            (false, KeyValue::Number(number)) => *number,
        };
        if !number.is_finite() {
            return Err(format!("a {} key must be a number", self.name()));
        }
        let Some((min, max)) = self.limits() else { return Ok(()) };
        if number < min || number > max {
            return Err(format!("{} keys go from {min} to {max}, not {number}", self.name()));
        }
        Ok(())
    }

    /// `number` brought into the range a key of this property takes (`limits`), for the screens that drag or type a
    /// value: a refusal per frame of a drag would be noise. A number that isn't finite becomes the identity. The
    /// tools don't clamp, they refuse (`check`).
    pub fn clamp(self, number: f32) -> f32 {
        let Some((min, max)) = self.limits() else { return number };
        if number.is_finite() { number.clamp(min, max) } else { self.identity().unwrap_or(0.0) }
    }

    /// The range a key's number may take; `None` for `fill`, whose keys are colours.
    pub fn limits(self) -> Option<(f32, f32)> {
        Some(match self {
            Property::Opacity | Property::Visibility | Property::StrokeOpacity => (0.0, 1.0),
            Property::Scale | Property::ScaleX | Property::ScaleY => (0.0, MAX_SCALE),
            Property::ImageScale => (crate::paint::MIN_IMAGE_SCALE, crate::paint::MAX_IMAGE_SCALE),
            Property::Rotation | Property::GradientAngle => (-MAX_ROTATION_DEGREES, MAX_ROTATION_DEGREES),
            Property::TrimStart | Property::TrimEnd => (0.0, 100.0),
            Property::TrimOffset => (-MAX_TRIM_OFFSET, MAX_TRIM_OFFSET),
            Property::X
            | Property::Y
            | Property::Width
            | Property::Height
            | Property::Radius
            | Property::AnchorX
            | Property::AnchorY => (-MAX_OFFSET, MAX_OFFSET),
            // A stroke only grows from its design weight up to the widest one Design takes, or shrinks to nothing.
            Property::StrokeWidth => (-crate::paint::MAX_SIDE_WIDTH, crate::paint::MAX_SIDE_WIDTH),
            // A blur only adds to the design's: a negative key would be sharper than sharp.
            Property::Blur => (0.0, crate::paint::MAX_BLUR),
            Property::Fill | Property::StrokeColor => return None,
        })
    }

    /// The name agents use (`x`, `opacity`).
    pub fn name(self) -> &'static str {
        match self {
            Property::X => "x",
            Property::Y => "y",
            Property::Scale => "scale",
            Property::Rotation => "rotation",
            Property::Opacity => "opacity",
            Property::Width => "width",
            Property::Height => "height",
            Property::Radius => "radius",
            Property::Fill => "fill",
            Property::Blur => "blur",
            Property::AnchorX => "anchor_x",
            Property::AnchorY => "anchor_y",
            Property::ScaleX => "scale_x",
            Property::ScaleY => "scale_y",
            Property::TrimStart => "trim_start",
            Property::TrimEnd => "trim_end",
            Property::TrimOffset => "trim_offset",
            Property::GradientAngle => "gradient_angle",
            Property::ImageScale => "image_scale",
            Property::Visibility => "visibility",
            Property::StrokeColor => "stroke_color",
            Property::StrokeOpacity => "stroke_opacity",
            Property::StrokeWidth => "stroke_width",
        }
    }
}

/// Farthest a trim path offset key reaches, per cent of the path (ten laps).
pub const MAX_TRIM_OFFSET: f32 = 1_000.0;

/// A pair of properties After Effects shows as one row with two values: they share one key diamond until the layer
/// separates the pair (MO9.4). The tracks stay one per axis in the model; a pair only decides how rows and key
/// edits group them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DimensionPair {
    /// `x` and `y`.
    Position,
    /// `scale_x` and `scale_y`: the one Scale row.
    Scale,
    /// `anchor_x` and `anchor_y`.
    Anchor,
}

impl DimensionPair {
    pub const ALL: [DimensionPair; 3] = [DimensionPair::Position, DimensionPair::Scale, DimensionPair::Anchor];

    /// The horizontal and the vertical property.
    pub fn properties(self) -> [Property; 2] {
        match self {
            DimensionPair::Position => [Property::X, Property::Y],
            DimensionPair::Scale => [Property::ScaleX, Property::ScaleY],
            DimensionPair::Anchor => [Property::AnchorX, Property::AnchorY],
        }
    }

    /// The pair `property` is half of.
    pub fn of(property: Property) -> Option<DimensionPair> {
        DimensionPair::ALL.into_iter().find(|pair| pair.properties().contains(&property))
    }

    /// Whether a layer may show this pair as two rows. The anchor point never does (After Effects keeps it one).
    pub fn can_separate(self) -> bool {
        self != DimensionPair::Anchor
    }

    /// The name agents use in `separated_dimensions` (`position`).
    pub fn name(self) -> &'static str {
        match self {
            DimensionPair::Position => "position",
            DimensionPair::Scale => "scale",
            DimensionPair::Anchor => "anchor",
        }
    }
}

/// Largest scale factor a key holds.
pub const MAX_SCALE: f32 = 100.0;
/// Most turns a rotation key holds either way (100 turns).
pub const MAX_ROTATION_DEGREES: f32 = 36_000.0;
/// Farthest an offset key reaches, in pixels (the design tree's coordinate cap).
pub const MAX_OFFSET: f32 = 1_000_000.0;

/// One animated property of a node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PropertyTrack {
    pub property: Property,
    /// Sorted by time, never two at the same instant.
    pub keys: Vec<Key>,
}

/// A value at an instant (spec MO10), with how the value leaves it and arrives at it (MO11.1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Key {
    /// Layer time.
    pub time_ms: f32,
    pub value: KeyValue,
    /// How the value arrives here from the key before.
    #[serde(default, skip_serializing_if = "Interpolation::is_linear")]
    pub ease_in: Interpolation,
    /// How the value leaves here towards the key after.
    #[serde(default, skip_serializing_if = "Interpolation::is_linear")]
    pub ease_out: Interpolation,
    /// For a fill key: the colour variable it shows (`ink-hover`, without the `$`). `value` holds its colour in the
    /// composition frame's mode, written again whenever variables or modes change (`motion::variables`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variable: Option<String>,
    /// For an `x` or `y` key: this axis's part of the motion path's handle towards the previous key, in pixels
    /// from the key's value; `None`: straight (a third of the way to the previous key).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_in: Option<f32>,
    /// The same towards the next key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_out: Option<f32>,
    /// The easing variable (`smooth`, without the `$`) the segment from this key to the next follows; `ease_out`
    /// here and `ease_in` on the next key hold its curve, written again when it changes (`motion::timing`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing_variable: Option<String>,
    /// The duration variable (`fast`) the segment from this key to the next lasts; the next keys move when it
    /// changes (`motion::timing`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_variable: Option<String>,
    /// The key's handles are broken (MO12.1.2): each side moves alone. Default: joined, editing one side gives the
    /// other the same speed (`motion::velocity`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_broken: bool,
}

impl Key {
    /// A key with linear sides and a straight path.
    pub fn new(time_ms: f32, value: KeyValue) -> Self {
        Key {
            time_ms,
            value,
            ease_in: Interpolation::Linear,
            ease_out: Interpolation::Linear,
            variable: None,
            path_in: None,
            path_out: None,
            easing_variable: None,
            length_variable: None,
            is_broken: false,
        }
    }
}

/// A key's value: a number, or a colour for `fill`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum KeyValue {
    Number(f32),
    Color(Rgba),
}

/// Two keys closer than this are at the same instant (a quarter of a frame at 240 fps).
pub const SAME_INSTANT_MS: f32 = 1.0;

impl PropertyTrack {
    /// The value at layer time `time_ms`: the first key's before it, the last key's after it.
    pub fn sample(&self, time_ms: f32) -> Option<KeyValue> {
        let first = self.keys.first()?;
        if time_ms <= first.time_ms {
            return Some(first.value);
        }
        let after = self.keys.partition_point(|key| key.time_ms <= time_ms);
        let (Some(from), Some(to)) = (self.keys.get(after.wrapping_sub(1)), self.keys.get(after)) else {
            return self.keys.last().map(|key| key.value);
        };
        // A discrete property holds its value until the next key (MO9.1.1): nothing is in between.
        if self.property == Property::Visibility {
            return Some(from.value);
        }
        let span = to.time_ms - from.time_ms;
        let fraction = if span > 0.0 { (time_ms - from.time_ms) / span } else { 1.0 };
        let progress = easing::progress(from.ease_out, to.ease_in, fraction);
        if let (KeyValue::Number(start), KeyValue::Number(end)) = (from.value, to.value)
            && (from.path_out.is_some() || to.path_in.is_some())
        {
            let third = (end - start) / 3.0;
            let leave = start + from.path_out.unwrap_or(third);
            let arrive = end + to.path_in.unwrap_or(-third);
            return Some(KeyValue::Number(along_path(start, leave, arrive, end, progress)));
        }
        Some(mix(from.value, to.value, progress))
    }

    /// The index of the key at `time_ms` (within [`SAME_INSTANT_MS`]).
    pub fn key_at(&self, time_ms: f32) -> Option<usize> {
        self.keys.iter().position(|key| (key.time_ms - time_ms).abs() < SAME_INSTANT_MS)
    }

    /// Puts a key in time order; one already at that instant is replaced (spec MO10.1).
    pub fn insert(&mut self, key: Key) {
        if let Some(index) = self.key_at(key.time_ms) {
            self.keys[index] = key;
            return;
        }
        let index = self.keys.partition_point(|existing| existing.time_ms < key.time_ms);
        self.keys.insert(index, key);
    }
}

/// One axis of a motion path's bezier from `start` (handle `leave`) to `end` (handle `arrive`) at `progress`.
/// Outside 0–1 (an overshooting easing) it goes on in a straight line along the end's tangent, so a spring swings
/// past the key the way the path arrives instead of along the curve's wild continuation.
pub fn along_path(start: f32, leave: f32, arrive: f32, end: f32, progress: f32) -> f32 {
    if progress > 1.0 {
        return end + (end - arrive) * 3.0 * (progress - 1.0);
    }
    if progress < 0.0 {
        return start + (leave - start) * 3.0 * progress;
    }
    let rest = 1.0 - progress;
    rest * rest * rest * start
        + 3.0 * rest * rest * progress * leave
        + 3.0 * rest * progress * progress * arrive
        + progress * progress * progress * end
}

/// `from` moved `progress` of the way to `to` (beyond it when an easing overshoots).
fn mix(from: KeyValue, to: KeyValue, progress: f32) -> KeyValue {
    match (from, to) {
        (KeyValue::Number(a), KeyValue::Number(b)) => KeyValue::Number(a + (b - a) * progress),
        (KeyValue::Color(a), KeyValue::Color(b)) => {
            let channel = |index: usize| {
                let start = f32::from(a.0[index]);
                let end = f32::from(b.0[index]);
                (start + (end - start) * progress).round().clamp(0.0, 255.0) as u8
            };
            KeyValue::Color(Rgba([channel(0), channel(1), channel(2), channel(3)]))
        }
        // A track holds one kind of value (`Property::check`); a mixed pair from a hand-edited file holds.
        _ => from,
    }
}

impl TimeLayer {
    pub fn new(node: Id) -> Self {
        TimeLayer {
            node,
            offset_ms: 0.0,
            in_ms: None,
            out_ms: None,
            component_duration_ms: None,
            main_composition: None,
            tracks: Vec::new(),
            orient_along_path: false,
            matte: None,
            parent: None,
            has_motion_blur: false,
            preserve_transparency: false,
            anchor_x: 0.0,
            anchor_y: 0.0,
            shape_keys: Vec::new(),
            stop_keys: Vec::new(),
            links: Vec::new(),
            style_links: Vec::new(),
            separated: Vec::new(),
        }
    }

    /// Whether `property` follows another layer's property (so it takes no keys).
    pub fn is_linked(&self, property: Property) -> bool {
        self.links.iter().any(|link| link.property == property)
    }

    /// Whether `pair` shows as two rows on this layer.
    pub fn is_separated(&self, pair: DimensionPair) -> bool {
        pair.can_separate() && self.separated.contains(&pair)
    }

    pub fn track(&self, property: Property) -> Option<&PropertyTrack> {
        self.tracks.iter().find(|track| track.property == property)
    }

    /// The track of `property`, made empty if the layer has none.
    pub fn track_mut(&mut self, property: Property) -> &mut PropertyTrack {
        let index = match self.tracks.iter().position(|track| track.property == property) {
            Some(index) => index,
            None => {
                self.tracks.push(PropertyTrack { property, keys: Vec::new() });
                self.tracks.len() - 1
            }
        };
        &mut self.tracks[index]
    }

    /// The first and last key, in composition time; `None` without keys.
    pub fn key_span(&self) -> Option<(f32, f32)> {
        let times = self.tracks.iter().flat_map(|track| track.keys.iter().map(|key| key.time_ms));
        let first = times.clone().fold(f32::INFINITY, f32::min);
        let last = times.fold(f32::NEG_INFINITY, f32::max);
        if first > last {
            return None;
        }
        Some((first + self.offset_ms, last + self.offset_ms))
    }

    /// Where the layer's animation starts in composition time: its first key, else its in point, else 0.
    pub fn start_ms(&self) -> f32 {
        match self.key_span() {
            Some((first, _)) => first,
            None => self.in_ms.unwrap_or(0.0),
        }
    }

    /// Where it ends: its last key, else its out point, else `duration_ms`.
    pub fn end_ms(&self, duration_ms: f32) -> f32 {
        match self.key_span() {
            Some((_, last)) => last,
            None => self.out_ms.unwrap_or(duration_ms),
        }
    }

    /// The layer's place in time as `layers_sequence` chains it: its bar when both its in and out points are set
    /// (a nested composition, a trimmed layer), else its animation's start and end.
    pub fn span(&self, duration_ms: f32) -> (f32, f32) {
        match (self.in_ms, self.out_ms) {
            (Some(in_ms), Some(out_ms)) => (in_ms, out_ms),
            _ => (self.start_ms(), self.end_ms(duration_ms)),
        }
    }

    /// Moves the layer's bar: its keys, in point and out point (MO8.4.1).
    pub fn shift(&mut self, delta_ms: f32) {
        self.offset_ms += delta_ms;
        if let Some(in_ms) = &mut self.in_ms {
            *in_ms += delta_ms;
        }
        if let Some(out_ms) = &mut self.out_ms {
            *out_ms += delta_ms;
        }
    }

    /// Whether the layer is drawn at composition time `time_ms` (MO8.4).
    pub fn is_shown_at(&self, time_ms: f32) -> bool {
        let has_begun = self.in_ms.is_none_or(|in_ms| time_ms >= in_ms);
        let has_ended = self.out_ms.is_some_and(|out_ms| time_ms >= out_ms);
        has_begun && !has_ended
    }

    pub fn key_count(&self) -> usize {
        self.tracks.iter().map(|track| track.keys.len()).sum()
    }
}

impl Composition {
    pub fn new(frame: Id, name: String) -> Self {
        Composition {
            id: None,
            frame,
            name,
            duration_ms: DEFAULT_DURATION_MS,
            fps: DEFAULT_FPS,
            background: None,
            repeat: Repeat::default(),
            output: super::output::Output::default(),
            layers: Vec::new(),
            speed: 1.0,
            poster_ms: 0.0,
            instance_colors: Vec::new(),
            markers: Vec::new(),
            work_area: None,
            motion_blur: super::blur::MotionBlur::default(),
            time_grid: super::snap::TimeGrid::default(),
        }
    }

    /// The id tools, tabs and the render queue know it by: its own, or its frame's.
    pub fn id(&self) -> Id {
        self.id.unwrap_or(self.frame)
    }

    /// The colour fill variable `variable` takes in `instance`, when it differs from the one the keys hold.
    pub fn instance_color(&self, instance: Id, variable: &str) -> Option<Rgba> {
        self.instance_colors
            .iter()
            .find(|entry| entry.instance == instance && entry.variable == variable)
            .map(|entry| entry.color)
    }

    /// The track mattes of its layers, by matted node (a node's last layer with one wins).
    pub fn mattes(&self) -> std::collections::BTreeMap<Id, Matte> {
        self.layers.iter().filter_map(|layer| Some((layer.node, layer.matte?))).collect()
    }

    pub fn layer(&self, node: Id) -> Option<&TimeLayer> {
        self.layers.iter().find(|layer| layer.node == node)
    }

    /// The layer of `node`, made (with no keys) if the composition has none.
    pub fn layer_mut(&mut self, node: Id) -> &mut TimeLayer {
        let index = match self.layers.iter().position(|layer| layer.node == node) {
            Some(index) => index,
            None => {
                self.layers.push(TimeLayer::new(node));
                self.layers.len() - 1
            }
        };
        &mut self.layers[index]
    }

    /// Length of one frame.
    pub fn frame_ms(&self) -> f32 {
        1_000.0 / self.fps
    }

    /// Frames in the composition (the last instant, `duration_ms`, is frame `frame_count`).
    pub fn frame_count(&self) -> u32 {
        (self.duration_ms * self.fps / 1_000.0).round() as u32
    }

    /// `time_ms` on the nearest frame (MO10.9).
    pub fn snap(&self, time_ms: f32) -> f32 {
        (time_ms * self.fps / 1_000.0).round() * 1_000.0 / self.fps
    }

    /// The composition time shown `elapsed_ms` after playback started, after the repeat mode (MO5.4).
    pub fn time_at(&self, elapsed_ms: f32) -> f32 {
        let duration = self.duration_ms;
        if duration <= 0.0 || elapsed_ms <= 0.0 {
            return 0.0;
        }
        match self.repeat {
            Repeat::Once => elapsed_ms.min(duration),
            Repeat::Loop => elapsed_ms % duration,
            Repeat::PingPong => {
                let cycle = elapsed_ms % (2.0 * duration);
                if cycle <= duration { cycle } else { 2.0 * duration - cycle }
            }
        }
    }
}

fn real_time() -> f32 {
    1.0
}

fn is_real_time(speed: &f32) -> bool {
    *speed == 1.0
}

fn is_start(time_ms: &f32) -> bool {
    *time_ms == 0.0
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

impl Composition {
    /// The poster frame's instant inside the composition (`poster_ms` clamped to 0..duration).
    pub fn poster_time(&self) -> f32 {
        self.poster_ms.clamp(0.0, self.duration_ms)
    }
}

/// A preview speed (MO5.5): `MIN_SPEED`–`MAX_SPEED` either way, never 0.
pub fn check_speed(speed: f32) -> Result<f32, String> {
    let magnitude = speed.abs();
    if !speed.is_finite() || !(MIN_SPEED..=MAX_SPEED).contains(&magnitude) {
        let range = format!("{MIN_SPEED} to {MAX_SPEED} either way (negative plays backwards)");
        return Err(format!("speed goes from {range}, not {speed}"));
    }
    Ok(speed)
}
