//! Motion's edits as one command, `motion_apply`: many operations, one undo step, all or nothing (the shape of
//! `design_apply`). Each operation is also a tool of its own (`composition_create`, `keys_set`, …) that sends a
//! `motion_apply` with that one operation, so the timeline's gestures and the agents' tools are the same command
//! (MCP parity): drawing a composition from the frames browser is `composition_create`, the ◆ button and edits at
//! the playhead are `keys_set`, dragging keys is `keys_move`, Delete is `keys_remove`, Ctrl+V is `keys_paste`, the
//! easing menu and F9 are `keys_interpolation_set`, dragging a layer's bar or its ends is `layer_timing_update`.
//!
//! Operations run in order on a copy of the board's compositions; the first that fails stops the call with an
//! error naming it (`op 2 (keys_set): opacity keys go from 0 to 1, not 2`) and nothing changes. An operation
//! without `composition` works on the composition the previous operation used, else the board's only one.
//!
//! Times are composition milliseconds; key values are relative to Design (`composition.rs`).

mod duplicate;
mod hold;
mod anchor;
mod frame_size;
mod keys;
mod links;
mod looks;
mod saved_styles;
mod grid;
mod layers;
mod markers;
mod nest;
mod path_draw;
mod precompose;
mod queue;
mod reverse;
mod split;
mod switches;
mod transition;

pub use grid::TimeGridSet;
pub use anchor::LayerAnchorSet;
pub use keys::MAX_SCALE_FACTOR;
pub use path_draw::{DEFAULT_PEN_STEP_MS, DrawnPoint, MotionPathDraw};
pub use links::{LinkRemove, LinkSet};
pub use looks::{ShapeKeySet, ShapeKeysRemove, ShapePointInput, StopInput, StopsKeySet, StopsKeysRemove};
pub use saved_styles::{SavedStyleApply, SavedStyleDelete, SavedStyleDetach, SavedStyleSave};
pub use markers::{MarkerAdd, MarkerDelete, MarkerUpdate, WorkAreaSet};
pub use precompose::precompose_refusal;
pub use queue::{
    RenderQueueDuplicate, RenderQueueMove, RenderQueueUpdate, RenderTemplateDefault, RenderTemplateDelete,
    RenderTemplateSave,
};
pub use switches::{refuse_matte, refuse_parent};

use super::composition::{Composition, DimensionPair, Property, Repeat};
use super::easing::{Easing, Interpolation};
use super::timing::{DurationValue, EasingValue};
use super::output::{self, ExportFormat, RenderItem};
use super::styles::{AnimationStyle, Side};
use super::target;
use super::velocity::{HandleMode, Velocity};
use crate::command::{CommandError, Outcome};
use crate::design_tree::NodeRef;
use crate::design_tree::spec::ColorValue;
use crate::model::Document;
use crate::trash::PlacedComposition;
use crate::variables::Palette;
use std::borrow::Cow;
use std::collections::BTreeMap;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most operations one call takes.
pub const MAX_OPS: usize = 1_000;
/// Longest composition name (characters).
pub const MAX_NAME_CHARS: usize = 200;

/// Motion edits (Motion mode: the frames browser, the timeline, the properties panel's keys and easing).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum MotionCommand {
    Apply(MotionApply),
}

impl MotionCommand {
    pub fn board(&self) -> BoardId {
        match self {
            MotionCommand::Apply(apply) => apply.board,
        }
    }

    /// Whether the command changes Design nodes too (`composition_nest` places instances), so the board's
    /// follow-ups (instance sync, auto layout) run after it like after a Design edit.
    pub fn edits_design(&self) -> bool {
        let MotionCommand::Apply(apply) = self;
        apply.ops.iter().any(|op| match op {
            MotionOp::CompositionNest(_)
            | MotionOp::LayersPrecompose(_)
            | MotionOp::LayersDuplicate(_)
            | MotionOp::LayersSplit(_) => true,
            MotionOp::CompositionUpdate(update) => update.width.is_some() || update.height.is_some(),
            _ => false,
        })
    }
}

/// Animates a Design frame in one call: make the frame a composition, animate nodes with styles (fade, slide,
/// scale) or keys, stagger and sequence them, move keys, change their easing. One undo step; if one operation
/// fails nothing changes and the error names it. Times are milliseconds of composition time; key values are
/// relative to the design (x/y/width/height/radius/rotation are added, 0 = as designed; scale and opacity
/// multiply, 1 = as designed; fill is a colour), so you never compute a coordinate. Nodes are ids, layer paths
/// (`"Summary/*"` names every card of the strip, in layer order) or `"@key"`. Then `composition_frame_render` to
/// look. A frame may have several compositions (`"Intro"`, `"Hover"`): name them in `composition`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MotionApply {
    pub board: BoardId,
    /// The operations, applied in order.
    pub ops: Vec<MotionOp>,
}

/// One edit of `motion_apply`; each is also a tool of the same name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum MotionOp {
    CompositionCreate(CompositionCreate),
    CompositionUpdate(CompositionUpdate),
    CompositionDelete(CompositionDelete),
    CompositionDuplicate(CompositionDuplicate),
    CompositionNest(CompositionNest),
    /// Also accepted as `animate`.
    #[serde(alias = "animate")]
    AnimationStyleApply(AnimationStyleApply),
    KeysSet(KeysSet),
    KeysMove(KeysMove),
    KeysScale(KeysScale),
    KeysRemove(KeysRemove),
    KeysReverse(KeysReverse),
    KeysPaste(KeysPaste),
    KeysInterpolationSet(KeysInterpolationSet),
    KeysLengthSet(KeysLengthSet),
    KeysQuantize(KeysQuantize),
    MotionPathSet(MotionPathSet),
    MotionPathDraw(MotionPathDraw),
    VariantTransition(VariantTransition),
    LayerTimingUpdate(LayerTimingUpdate),
    LayerUpdate(LayerUpdate),
    LayerAnchorSet(LayerAnchorSet),
    LayersStagger(LayersStagger),
    LayersSequence(LayersSequence),
    LayersDuplicate(LayersDuplicate),
    LayersSplit(LayersSplit),
    LayersPrecompose(LayersPrecompose),
    RenderQueueAdd(RenderQueueAdd),
    RenderQueueRemove(RenderQueueRemove),
    RenderQueueUpdate(RenderQueueUpdate),
    RenderQueueMove(RenderQueueMove),
    RenderQueueDuplicate(RenderQueueDuplicate),
    RenderTemplateSave(RenderTemplateSave),
    RenderTemplateDelete(RenderTemplateDelete),
    RenderTemplateDefault(RenderTemplateDefault),
    MarkerAdd(MarkerAdd),
    MarkerUpdate(MarkerUpdate),
    MarkerDelete(MarkerDelete),
    WorkAreaSet(WorkAreaSet),
    TimeGridSet(TimeGridSet),
    ShapeKeySet(ShapeKeySet),
    ShapeKeysRemove(ShapeKeysRemove),
    StopsKeySet(StopsKeySet),
    StopsKeysRemove(StopsKeysRemove),
    LinkSet(LinkSet),
    LinkRemove(LinkRemove),
    SavedStyleSave(SavedStyleSave),
    SavedStyleApply(SavedStyleApply),
    SavedStyleDelete(SavedStyleDelete),
    SavedStyleDetach(SavedStyleDetach),
}

impl MotionOp {
    /// The operation's name, which is also its tool's.
    pub fn name(&self) -> &'static str {
        match self {
            MotionOp::CompositionCreate(_) => "composition_create",
            MotionOp::CompositionUpdate(_) => "composition_update",
            MotionOp::CompositionDelete(_) => "composition_delete",
            MotionOp::CompositionDuplicate(_) => "composition_duplicate",
            MotionOp::CompositionNest(_) => "composition_nest",
            MotionOp::AnimationStyleApply(_) => "animation_style_apply",
            MotionOp::KeysSet(_) => "keys_set",
            MotionOp::KeysMove(_) => "keys_move",
            MotionOp::KeysScale(_) => "keys_scale",
            MotionOp::KeysRemove(_) => "keys_remove",
            MotionOp::KeysReverse(_) => "keys_reverse",
            MotionOp::KeysPaste(_) => "keys_paste",
            MotionOp::KeysInterpolationSet(_) => "keys_interpolation_set",
            MotionOp::KeysLengthSet(_) => "keys_length_set",
            MotionOp::KeysQuantize(_) => "keys_quantize",
            MotionOp::MotionPathSet(_) => "motion_path_set",
            MotionOp::MotionPathDraw(_) => "motion_path_draw",
            MotionOp::VariantTransition(_) => "variant_transition",
            MotionOp::LayerTimingUpdate(_) => "layer_timing_update",
            MotionOp::LayerUpdate(_) => "layer_update",
            MotionOp::LayerAnchorSet(_) => "layer_anchor_set",
            MotionOp::LayersStagger(_) => "layers_stagger",
            MotionOp::LayersSequence(_) => "layers_sequence",
            MotionOp::LayersDuplicate(_) => "layers_duplicate",
            MotionOp::LayersSplit(_) => "layers_split",
            MotionOp::LayersPrecompose(_) => "layers_precompose",
            MotionOp::RenderQueueAdd(_) => "render_queue_add",
            MotionOp::RenderQueueRemove(_) => "render_queue_remove",
            MotionOp::RenderQueueUpdate(_) => "render_queue_update",
            MotionOp::RenderQueueMove(_) => "render_queue_move",
            MotionOp::RenderQueueDuplicate(_) => "render_queue_duplicate",
            MotionOp::RenderTemplateSave(_) => "render_template_save",
            MotionOp::RenderTemplateDelete(_) => "render_template_delete",
            MotionOp::RenderTemplateDefault(_) => "render_template_default",
            MotionOp::MarkerAdd(_) => "marker_add",
            MotionOp::MarkerUpdate(_) => "marker_update",
            MotionOp::MarkerDelete(_) => "marker_delete",
            MotionOp::WorkAreaSet(_) => "work_area_set",
            MotionOp::TimeGridSet(_) => "time_grid_set",
            MotionOp::ShapeKeySet(_) => "shape_key_set",
            MotionOp::ShapeKeysRemove(_) => "shape_keys_remove",
            MotionOp::StopsKeySet(_) => "stops_key_set",
            MotionOp::StopsKeysRemove(_) => "stops_keys_remove",
            MotionOp::LinkSet(_) => "link_set",
            MotionOp::LinkRemove(_) => "link_remove",
            MotionOp::SavedStyleSave(_) => "saved_style_save",
            MotionOp::SavedStyleApply(_) => "saved_style_apply",
            MotionOp::SavedStyleDelete(_) => "saved_style_delete",
            MotionOp::SavedStyleDetach(_) => "saved_style_detach",
        }
    }
}

// ------------------------------------------------------------------ compositions

/// Makes a top-level Design frame a composition (Motion: "Animate" on a frame in the frames browser, Ctrl+N), or
/// gives a frame that already has one another named animation (the browser's "New composition" on the frame,
/// MO1.3: a button's *Intro*, *Hover* and *Outro*). Its size is the frame's. The frame's first composition is its
/// default (the one it opens with and the Draft card plays); `composition_update` `is_default` changes that.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionCreate {
    /// The frame: an id, its layer name or path, or `"@key"`.
    pub frame: NodeRef,
    /// Unique among the frame's compositions. Default: the frame's name; required when the frame already has a
    /// composition.
    #[serde(default)]
    pub name: Option<String>,
    /// The new composition's id, if the caller picks it (unused on the board; only for a frame that already has
    /// a composition, since a frame's first one is known by the frame's id). Default: the next free one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<crate::Id>,
    /// Default 2000.
    #[serde(default)]
    pub duration_ms: Option<f32>,
    /// Frames per second, 1–240. Default 60.
    #[serde(default)]
    pub fps: Option<f32>,
    /// Painted under the frame in renders (`#hex`). Default: none.
    #[serde(default)]
    pub background: Option<ColorValue>,
    /// `once`, `loop` (default) or `ping_pong`.
    #[serde(default)]
    pub repeat: Option<Repeat>,
}

/// Changes a composition's settings (Motion: the output section, Ctrl+K; the browser's Rename and "Set as
/// default"). Changing the duration moves no key (keys past the end are kept, not shown).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionUpdate {
    /// Its name (`"Hover"`), its frame (the frame's default composition), or `"Frame/Name"`. Default: the
    /// composition the previous operation used, else the board's only one.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// A new name, unique among the frame's compositions.
    #[serde(default)]
    pub name: Option<String>,
    /// `true` makes it its frame's default composition (MO1.3.2): the one the frame opens with, the Draft card
    /// plays, instances and nests of the frame play, and the frame's own name or id means.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_default: bool,
    /// The new length. Keys don't move: past the end they are kept, not shown.
    #[serde(default)]
    pub duration_ms: Option<f32>,
    /// Makes the composition this much longer (negative: shorter) instead of giving `duration_ms`: 500 adds a
    /// half-second hold on the last frame.
    #[serde(default)]
    pub extend_ms: Option<f32>,
    /// `true`: the length becomes where the content ends (the last key, layer out point or nested composition;
    /// MO1.4.3, the output section's "Fit to content"), instead of `duration_ms` or `extend_ms`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fit_to_content: bool,
    #[serde(default)]
    pub fps: Option<f32>,
    /// `null` clears it.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub background: Option<Option<ColorValue>>,
    /// Preview speed in the Motion viewer (MO1.4, MO5.5): 0.1–4 either way, negative plays backwards; renders and
    /// exports stay real time.
    #[serde(default)]
    pub speed: Option<f32>,
    /// The poster frame (MO1.4): the instant its Draft card and the browser show when it isn't playing, in ms
    /// from the start (0 to the length).
    #[serde(default)]
    pub poster_ms: Option<f32>,
    #[serde(default)]
    pub repeat: Option<Repeat>,
    /// The format it renders to by default: `mp4` (H.264), `gif` or `png_sequence`.
    #[serde(default)]
    pub format: Option<ExportFormat>,
    /// The resolution it renders at by default, × the frame's size (0.25–4).
    #[serde(default)]
    pub scale: Option<f32>,
    /// An exact size it renders at by default, `{"width": 1080, "height": 1080, "mode": "fit" | "crop"}`, instead
    /// of `scale` (MO22.3). `null` clears it.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub fixed_size: Option<Option<output::FixedSize>>,
    /// What it renders by default (MO22.1): `"whole"`, `"work_area"`, `{"from_marker": …, "to_marker": …}` or
    /// `{"start_ms": 600, "end_ms": 1800}`. Queue items and exports start from it.
    #[serde(default)]
    pub range: Option<super::markers::RangeInput>,
    /// The composition's motion blur switch (MO18.1; the timeline's switch above the layers): `true` blurs the
    /// layers whose own `has_motion_blur` is on (`layer_update`), in the viewer and in renders; `false` draws
    /// everything sharp.
    #[serde(default)]
    pub has_motion_blur: Option<bool>,
    /// Motion blur's shutter angle in degrees, 0–720 (default 180: the shutter is open half a frame; 0 blurs
    /// nothing).
    #[serde(default)]
    pub shutter_angle: Option<f32>,
    /// Where the shutter opens, in degrees from the frame's instant, -360 to 360 (default -90, which centres a
    /// 180° shutter on the frame).
    #[serde(default)]
    pub shutter_phase: Option<f32>,
    /// Instants a render draws per blurred frame, 2–64 (default 16). More is smoother and slower; the viewer
    /// previews with fewer.
    #[serde(default)]
    pub blur_samples: Option<u32>,
    /// The composition's width in pixels (MO1.4). It is the Design frame's width, so this resizes the frame: what
    /// is inside follows its constraints or auto layout, and Design shows the new size.
    #[serde(default)]
    pub width: Option<f32>,
    /// The composition's height in pixels; see `width`.
    #[serde(default)]
    pub height: Option<f32>,
}

/// Puts other compositions inside this one, as AE's precomps (Motion: drag a composition from the browser onto
/// the timeline, or its menu's "Nest in the open composition"; MO3.6, MO8.12.1). Each one's frame becomes a main
/// component if it isn't one, and an instance of it goes into this composition's frame: on top, centred, out of
/// any auto layout, named like the frame (so `"Intro"` names it in this composition's later operations). Its
/// layer here is the nested bar: it starts at `start_ms` and lasts the nested composition's length; move it with
/// `layers_sequence` / `layer_timing_update` `shift_ms`, trim it with `in_ms` / `out_ms`, stretch it with
/// `component_duration_ms` (the bar's end follows). The nested composition plays at its own time inside the bar,
/// and its keys stay on it: editing them changes every place it is nested. Several are stacked at `start_ms`;
/// `layers_sequence` plays them one after another. A composition can't go inside itself or inside one nested in
/// it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionNest {
    /// The composition they go into (its frame). Default: the one the previous operation used.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// The compositions to nest, in order: names such as `"Intro"` (a frame's other composition, `"Button/Outro"`,
    /// plays that one), frames (their default composition), ids or `"@key"`.
    pub nested: Vec<NodeRef>,
    /// Composition time where each nested bar starts. Default 0 (the app: the playhead).
    #[serde(default)]
    pub start_ms: Option<f32>,
}

/// Deletes a composition with its layers, keys, markers and settings; the frame stays as designed. It goes to the
/// project trash (`trash_list`, then `trash_restore` puts it back with the same id), and render queue items that
/// point at it show "Composition missing" until then. When it was its frame's default, the frame's next
/// composition becomes the default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionDelete {
    pub composition: NodeRef,
}

/// Copies a composition with its layers, keys and settings under another name, on the same frame (MO1.3.1, the
/// browser's "Duplicate" on a composition): start a *Outro* from the *Intro*. The copy comes right after it, so the
/// frame's default stays.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionDuplicate {
    /// The composition to copy. Default: the one the previous operation used, else the board's only one.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// The copy's name, unique among the frame's compositions. Default: the name with " copy" (then " copy 2"…).
    #[serde(default)]
    pub name: Option<String>,
    /// The copy's id, if the caller picks it (unused on the board). Default: the next free one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<crate::Id>,
}

// ------------------------------------------------------------------ styles and keys

/// Animates nodes with styles (Motion: the quick animation menu): `fade_in`, `slide_in`, `scale_in`, `rotate_in`,
/// `bounce_in`, `blur_in` and their `_out` exits; several play together (`["fade_in", "slide_in"]`). With
/// `stagger_ms` each next node starts that much later. Writes ordinary keys relative to each node's design, so the
/// last frame of an entrance is the design itself. Where it starts: `start_ms`, or `anchor` (each node's in or out
/// point), or `chain` (right after what the node's keys already do): the quick animation menu's "In", "Out" and
/// "Both" are `anchor` calls, one or two in a `motion_apply`. A second style on a property that a first one keyed
/// replaces the keys at the same instants.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AnimationStyleApply {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    /// One style or several together.
    pub style: StyleList,
    /// Where a slide comes from or goes to: `left`, `right`, `top`, `bottom` (default: a rise from below).
    #[serde(default)]
    pub side: Option<Side>,
    /// How far a slide travels, in pixels. Default 24.
    #[serde(default)]
    pub distance: Option<f32>,
    /// Where `scale_in` starts and `scale_out` ends, × the design size. Default 0.9.
    #[serde(default)]
    pub scale: Option<f32>,
    /// How far `rotate_in` and `rotate_out` turn, in degrees: positive arrives clockwise (a negative angle turns the
    /// other way). Default 90.
    #[serde(default)]
    pub angle: Option<f32>,
    /// How blurry `blur_in` starts and `blur_out` ends, in pixels added to the design's blur. Default 12.
    #[serde(default)]
    pub blur: Option<f32>,
    /// When the first node starts. Default: 0 for entrances; exits end with the composition.
    #[serde(default)]
    pub start_ms: Option<f32>,
    /// Instead of `start_ms`: `in_point` starts the style at each node's in point (its layer's, else the start of
    /// the composition); `out_point` ends it at the node's out point (else the end of the composition).
    #[serde(default)]
    pub anchor: Option<LayerPoint>,
    /// `true`: each node's styles start where its own keys end (a second style after the first), and `start_ms`
    /// only places nodes that have no keys yet. Exits chained this way start there too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub chain: bool,
    /// How long each node's animation takes: milliseconds, or a duration variable (`"$fast"`) the keys follow.
    /// Default 400.
    #[serde(default)]
    pub duration_ms: Option<DurationValue>,
    /// How much later each next node starts. Default 0.
    #[serde(default)]
    pub stagger_ms: Option<f32>,
    /// Default `ease_out` for entrances, `ease_in` for exits; an easing variable (`"$smooth"`) binds it.
    #[serde(default)]
    pub easing: Option<EasingValue>,
}

/// A point of a layer's bar a style is placed against.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayerPoint {
    InPoint,
    OutPoint,
}

/// One style, or several that play together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum StyleList {
    One(AnimationStyle),
    Many(Vec<AnimationStyle>),
}

impl Default for StyleList {
    fn default() -> Self {
        StyleList::One(AnimationStyle::FadeIn)
    }
}

impl StyleList {
    pub fn styles(&self) -> &[AnimationStyle] {
        match self {
            StyleList::One(style) => std::slice::from_ref(style),
            StyleList::Many(styles) => styles,
        }
    }
}

/// Sets keys of one property on nodes (Motion: the ◆ button, or changing a value at the playhead). A key at the
/// same instant as an existing one replaces it. With `stagger_ms` each next node gets the keys that much later.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysSet {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    pub property: Property,
    pub keys: Vec<KeyInput>,
    #[serde(default)]
    pub stagger_ms: Option<f32>,
}

/// A key as agents write it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KeyInput {
    /// Composition time (in `keys_paste`: time after `at_ms`).
    pub time_ms: f32,
    /// A number relative to the design, or a colour for `fill` (`#hex`, or a colour variable such as
    /// `"$ink-hover"`, which follows the variable and the frame's mode).
    pub value: ValueInput,
    /// The easing from this key to the next, or an easing variable it follows (`"$smooth"`, a saved easing).
    /// Default: keep what is there (linear for a new key).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing: Option<EasingValue>,
    /// A duration variable (`"$fast"`) the segment from this key to the next lasts: the next key moves to this
    /// key's time plus the variable, and moves again (with the layer's later keys) when the variable changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_ms: Option<String>,
    /// On `x` and `y` keys: this axis's part of the motion path's handle towards the previous key, in pixels from
    /// the key (`motion_path_set` sets both axes at once). Default: keep what is there (straight for a new key).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_in: Option<f32>,
    /// The same towards the next key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_out: Option<f32>,
}

/// A number, or a colour (`#RRGGBB`, `#RRGGBBAA`, `[r, g, b, a]`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ValueInput {
    Number(f32),
    Color(ColorValue),
}

/// Which keys an operation takes: the nodes', of one property or all, between two composition times.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeyPick {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    /// Only this property's keys. Default: every property.
    #[serde(default)]
    pub property: Option<Property>,
    /// Only keys at or after this composition time.
    #[serde(default)]
    pub start_ms: Option<f32>,
    /// Only keys at or before this composition time.
    #[serde(default)]
    pub end_ms: Option<f32>,
}

/// Moves keys in time (Motion: drag selected keys, Alt+arrows). A moved key lands on another one's instant and
/// replaces it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysMove {
    #[serde(flatten)]
    pub pick: KeyPick,
    /// How much later (negative: earlier).
    pub by_ms: f32,
}

/// Stretches or squeezes keys in time (Motion: Alt+drag the first or last of the selected keys, MO10.5.1): every
/// picked key moves away from the anchor by `factor` times its distance, so `factor: 1.5` makes the motion 1.5×
/// slower and its stagger 1.5× wider. Give `duration_ms` instead to set the picked keys' new span (first to last
/// key). A key that lands on another one's instant replaces it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysScale {
    #[serde(flatten)]
    pub pick: KeyPick,
    /// Times longer (0.5 is twice as fast), more than 0 and at most 100.
    #[serde(default)]
    pub factor: Option<f32>,
    /// The picked keys' new span in milliseconds, instead of `factor`.
    #[serde(default)]
    pub duration_ms: Option<f32>,
    /// What stays put: `first_key` (default: the earliest picked key, so the whole selection stretches as one),
    /// `each_layer` (each node's own first picked key: every node keeps its start), or a composition time.
    #[serde(default)]
    pub anchor: Option<ScaleAnchor>,
}

/// What `keys_scale` keeps in place: a named anchor or a composition time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ScaleAnchor {
    At(f32),
    Named(AnchorName),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AnchorName {
    /// The earliest picked key of all.
    FirstKey,
    /// Each node's own earliest picked key.
    EachLayer,
}

/// Deletes keys (Motion: Delete on selected keys; every key of a property removes its animation, MO9.5). A
/// property left with no keys stops being animated and **keeps a value**: it is written into the design, moving
/// what is inside the node as the animation did. By default that is the value of the last key removed (MO10.7);
/// `keep_value_at_ms` gives the instant whose value it keeps instead (the playhead, for "Remove animation").
/// Other compositions of the frame key relative to the design, so they follow the new design value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysRemove {
    #[serde(flatten)]
    pub pick: KeyPick,
    /// Composition time whose value a property with no keys left keeps. Default: its last removed key's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep_value_at_ms: Option<f32>,
}

/// Plays the picked keys backwards in time (Motion: the key menu's "Reverse keys", After Effects' Time-Reverse
/// Keyframes, MO10.5.2): each key moves to its mirror image inside the span from the first to the last picked key,
/// and the two sides of its easing swap (a curve is mirrored), so the motion plays in reverse. The span covers all
/// picked keys, so keys of several properties stay in step. Springs and holds stay as they are; easing variables
/// and length variables on reversed keys are detached.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysReverse {
    #[serde(flatten)]
    pub pick: KeyPick,
    /// Composition time to mirror around instead of the middle of the picked keys' span: several operations that
    /// share it reverse separate picks as one selection (the timeline does this for keys of different properties).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around_ms: Option<f32>,
}

/// Pastes keys copied with `keys_copy` (Motion: Ctrl+V at the playhead). Values are relative, so the motion fits
/// any node.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysPaste {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    /// Composition time of the first pasted key.
    pub at_ms: f32,
    /// What `keys_copy` gave.
    pub tracks: Vec<CopiedTrack>,
    #[serde(default)]
    pub stagger_ms: Option<f32>,
    /// Paste the keys reversed in time (MO10.6.3, Motion's Ctrl+Shift+V): the copied span is mirrored, so the last
    /// copied key lands at `at_ms` and the motion plays backwards, each easing mirrored with it. The first copied
    /// key lands at `at_ms` plus the copied span.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
}

/// One property's keys as `keys_copy` gives them: times from the first copied key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CopiedTrack {
    pub property: Property,
    pub keys: Vec<KeyInput>,
}

/// Changes how values travel from the picked keys (Motion: the easing menu, F9, the keyframe section).
/// `easing` shapes each segment that starts at a picked key; `ease_in` and `ease_out` set one side of the picked
/// keys (`linear`, `hold`, `{"bezier": [x, y]}`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysInterpolationSet {
    #[serde(flatten)]
    pub pick: KeyPick,
    /// An easing, or an easing variable (`"$smooth"`, a saved easing) the segments follow; a plain easing detaches
    /// them from one.
    #[serde(default)]
    pub easing: Option<EasingValue>,
    #[serde(default)]
    pub ease_in: Option<Interpolation>,
    #[serde(default)]
    pub ease_out: Option<Interpolation>,
    /// The speed (units per second) and influence (percent) arriving at each picked key (MO12.3, After Effects'
    /// Keyframe Velocity): it shapes the segment from the key before. A first key has no in side and is skipped.
    #[serde(default)]
    pub velocity_in: Option<Velocity>,
    /// The same leaving each picked key towards the next one; a last key is skipped.
    #[serde(default)]
    pub velocity_out: Option<Velocity>,
    /// `joined`: the other side of each picked key takes the speed of the side set here (the curve stays
    /// continuous) and the key stays joined; `broken`: each side moves alone (MO12.1.2). Without `ease_*` or
    /// `velocity_*` it only changes the mode (joined also makes the key continuous now: the out speed leads).
    #[serde(default)]
    pub handles: Option<HandleMode>,
}

/// Binds how long the segments from the picked keys to their next keys last to a duration variable (Motion: a
/// key's menu "Length ▸", the keyframe section's Length; MO16.3): `"$fast"` moves each next key to the picked
/// key's time plus the variable, and again whenever the variable or the frame's mode changes (the layer's later
/// keys move with it). `null` detaches them: the keys stay where they are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysLengthSet {
    #[serde(flatten)]
    pub pick: KeyPick,
    /// The duration variable, `"$fast"`; `null` detaches.
    #[serde(default)]
    pub length_ms: Option<String>,
}

/// Puts keys on the nearest frame of the composition's fps (MO10.9). Default: every key of the composition.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysQuantize {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// Default: every animated node.
    #[serde(default)]
    pub nodes: Option<Vec<NodeRef>>,
    #[serde(default)]
    pub property: Option<Property>,
}

/// Bends nodes' motion paths (Motion: drag the handles of a key's point on the path in the viewer, MO14.2). A
/// point is an instant where the node has both an `x` and a `y` key; `path_out` is the handle the path leaves it
/// along and `path_in` the one it arrives along, `[dx, dy]` pixels from the point (screen axes: y goes down).
/// `null` makes that side straight (a corner); a side left out stays. Only the path's shape changes: the keys'
/// times, values and easing (how fast the node runs along the path) stay, so a spring still bounces, along the
/// curve. A handle a third of the way to the neighbouring point, in its direction, is the straight line.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MotionPathSet {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    pub points: Vec<PathPointInput>,
}

/// One point of a motion path: the instant of a position key and its handles.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PathPointInput {
    /// Composition time of the point: the node has an `x` and a `y` key there.
    pub time_ms: f32,
    /// `[dx, dy]` pixels: the handle towards the previous point; `null`: straight.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub path_in: Option<Option<[f32; 2]>>,
    /// `[dx, dy]` pixels: the handle towards the next point; `null`: straight.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub path_out: Option<Option<[f32; 2]>>,
}

// ------------------------------------------------------------------ variant transitions

/// Animates a component from one of its variants to others, with keys computed from the variants' own values
/// (Motion: "Transition to variant" in a main component's properties, MO16.2; Figma's "Change to" with smart
/// animate). Name the variants it starts from with `component` (the set: `"Button"`) and `from` (`{"state":
/// "default"}`: every variant of the set with those values, so both `type=primary` and `type=secondary`), or give
/// one main's `composition`. Each step goes to the variant whose values are the one before's with `to` laid over
/// (`{"state": "hover"}`), in `duration_ms` with `easing`, after `delay_ms`. Each main gets a composition if it has
/// none (named after the steps, played once; every instance plays it), long enough for the transition, and keys on
/// every node whose position, size, corner radius, opacity or fill differs between the variants (nodes are paired
/// by their key or layer name). Fills bound to a colour variable stay bound, so modes still work. So the last
/// frame of each step is that variant. What differs but can't animate (text colour, stroke, text, a layer only one
/// variant shows) is listed in the answer's `notes`. Keys already there at those instants are replaced.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct VariantTransition {
    /// The component set (or one main): its name, path, id or `"@key"`. Leave out to use `composition`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<NodeRef>,
    /// With `component`: the variant values the transition starts from; every variant of the set that has them gets
    /// its own transition. Default: every variant.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub from: BTreeMap<String, String>,
    /// Instead of `component`: the variant main it starts from and the composition it goes in (`"Hover"`,
    /// `"Frame/Name"`, or the main's name for its default; a main without a composition gets one). Default: the
    /// composition the previous operation used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composition: Option<NodeRef>,
    /// The composition it goes in: the main's composition of this name, else a new one of this name (a frame holds
    /// several). Default: the main's default composition, or for a main without one a new one named by the variant
    /// values it goes through (`"default → hover → pressed"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Composition time where the first step starts. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<f32>,
    /// The variants it goes to, in order (at most 16).
    pub steps: Vec<TransitionStep>,
}

/// One step of a variant transition.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransitionStep {
    /// The variant values that change (`{"state": "hover"}`); the others stay as in the variant before.
    pub to: BTreeMap<String, String>,
    /// How long the step takes: milliseconds, or a duration variable (`"$fast"`) its keys follow. Default 300
    /// (Figma's smart animate).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<DurationValue>,
    /// Default `ease_out`; an easing variable (`"$smooth"`) binds it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing: Option<EasingValue>,
    /// A hold on the variant before, before this step starts. Default 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delay_ms: Option<f32>,
}

// ------------------------------------------------------------------ layers

/// Changes when nodes show and shift them in time (Motion: drag a layer's bar or its ends, `[` and `]`).
/// `shift_ms` moves the bar with its keys; `in_ms` and `out_ms` trim it (`null`: the composition's start or end).
/// On an instance of an animated component, `shift_ms` also starts the animation it inherits that much later, and
/// `component_duration_ms` gives that animation its own length here (`null`: the main's again). Orient, matte and
/// parent are `layer_update`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerTimingUpdate {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    #[serde(default)]
    pub shift_ms: Option<f32>,
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub in_ms: Option<Option<f32>>,
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub out_ms: Option<Option<f32>>,
    /// Only on instances of an animated component: how long its main's animation lasts in this composition.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub component_duration_ms: Option<Option<f32>>,
    /// Only on instances of an animated component whose main has several compositions: which one it plays here,
    /// by name (`"Hover"`; the properties panel's *Component animation* · Plays); `null`: the main's default.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub main_composition: Option<Option<String>>,
    /// Slips the content inside the bar (MO8.4.4, After Effects' slip edit): the animation an instance of a
    /// component plays (a nested composition) starts this much later (negative: earlier) while the bar, its in and
    /// out points, stays where it is, and the keys the layer holds itself stay at their instants. Only for
    /// instances of an animated component, the layers with a time of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slip_ms: Option<f32>,
}

/// Changes layers' switches (Motion: the layer row's Orient switch, Matte and Parent & Link columns, the
/// properties panel's Layer section).
/// - `orient_along_path: true` turns each node to face where its motion path heads (After Effects' Auto-Orient):
///   draw the node pointing right; rotation keys add to the heading.
/// - `matte: {"source": "@wipe", "mode": "alpha"}` shows each node only where the source's picture is opaque
///   (`alpha_inverted`: where it is clear; `luma` / `luma_inverted`: by its brightness), as After Effects' track
///   matte. The source is animated like any node and isn't drawn itself (`is_source_shown: true` draws it too).
///   `null` removes the matte. Not the node itself, a node it holds or that holds it, or a loop of mattes.
/// - `parent: "@moon"` makes each node follow that node's move, turn and scale (Parent & Link) instead of the
///   frame that holds it in Design; nothing moves at rest, only the parent's animation carries it. `null` unlinks.
///   Not the node itself, a node it holds, or a loop.
/// - `has_motion_blur: true` turns the layer's motion blur switch on (MO8.3.2): while the composition's switch is
///   on too (`composition_update` `has_motion_blur`), the layer is drawn as the average of several instants inside
///   the shutter, so what moves fast smears along its path. Layers with the switch off stay sharp.
/// - `separated_dimensions: ["position"]` shows each node's Position as two rows, X and Y, each with its own keys
///   (After Effects' *Separate Dimensions*; also `scale`, which then shows Scale X and Scale Y; the anchor point
///   never separates and is refused). The pairs left out show as one row with a key for both axes. `[]` unifies them all. It changes how rows and
///   the keys of a row group, never the tracks: the keys of both axes stay as they are, and unifying merges them
///   (an instant with a key on one axis only still shows).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LayerUpdate {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orient_along_path: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_motion_blur: Option<bool>,
    /// Preserve transparency (MO8.8, After Effects' T): `true` draws each node only where the layers below it (the
    /// nodes drawn behind it, in the same frame or group) have something drawn, as a clip with what is under it.
    /// Renders and exports apply it; it has no effect in Design.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preserve_transparency: Option<bool>,
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub matte: Option<Option<MatteInput>>,
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub parent: Option<Option<NodeRef>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separated_dimensions: Option<Vec<DimensionPair>>,
}

/// A track matte as agents write it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MatteInput {
    /// The node whose picture is the matte (inside the composition's frame).
    pub source: NodeRef,
    /// `alpha` (default), `alpha_inverted`, `luma` or `luma_inverted`.
    #[serde(default)]
    pub mode: super::composition::MatteMode,
    /// Draw the source too. Default: it only mattes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_source_shown: bool,
}

/// Offsets nodes in time, each `interval_ms` after the one before, keeping their durations (MO8.5.2): the
/// nodes' animations start at `start_ms` (default: where the first one starts), then one interval apart, in the
/// `order` given. With `easing` the starts are spread along that curve over the same total time
/// (`interval_ms` × (nodes − 1)): `ease_out` bunches them at the end, `ease_in` at the start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayersStagger {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    pub interval_ms: f32,
    #[serde(default)]
    pub start_ms: Option<f32>,
    /// Which node goes first. Default: the order of `nodes`.
    #[serde(default)]
    pub order: Option<StaggerOrder>,
    /// How the starts are spread. Default: evenly. A CSS curve or a preset other than `hold` and the springs.
    #[serde(default)]
    pub easing: Option<Easing>,
}

/// The order a stagger visits nodes in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StaggerOrder {
    /// As `nodes` lists them (the selection's order).
    #[default]
    Selection,
    /// The layers panel top to bottom: the front-most node first.
    TopDown,
    /// The layers panel bottom to top.
    BottomUp,
    /// By position in the viewer, from the left.
    LeftToRight,
    /// By position in the viewer, from the right.
    RightToLeft,
    /// By position in the viewer, from the top.
    TopToBottom,
    /// By position in the viewer, from the bottom.
    BottomToTop,
}

/// Copies layers with their keys and timing (Motion: Ctrl+D, and Ctrl+Alt+V which pastes copied layers at the
/// playhead, MO8.11). Each node is duplicated in Design (with what is inside it, like `items_duplicate`) and its
/// time layer is copied to the duplicate: keys, in and out points, switches and the layers of what is inside. With
/// `at_ms` each copy's animation starts there instead of where the original's does. The copies' ids are in the
/// answer's `items`, one per node, in order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayersDuplicate {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    /// Composition time where each copy starts. Default: where the original does.
    #[serde(default)]
    pub at_ms: Option<f32>,
}

/// Splits layers at a time (Motion: Ctrl+Shift+D at the playhead, MO8.4.6; After Effects' Split Layer). Each node
/// is duplicated in Design, like `layers_duplicate`, and the bar is shared between the two: the original shows until
/// `at_ms`, the copy from there on. Both keep every key where it is, so the animation goes on across the cut. The
/// copies' ids are in the answer's `items`, one per node, in order. `at_ms` must fall inside the layer's bar.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayersSplit {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    /// Composition time of the cut.
    pub at_ms: f32,
}

/// Plays nodes one after another (MO8.5.1): each starts when the one before ends, less `overlap_ms`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayersSequence {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    #[serde(default)]
    pub overlap_ms: Option<f32>,
    #[serde(default)]
    pub start_ms: Option<f32>,
}

/// Turns layers into a composition of their own, as After Effects' Pre-compose (Motion: select layers in the
/// timeline, Ctrl+Shift+C or the layer menu's "Precompose…", MO8.12.2). The nodes (siblings, not the frame itself)
/// move into a new top-level frame, sized to them, without fill or clip, made a main component; an instance of it
/// takes their place: where they were in an auto layout, the same direction, gap and alignment inside, so the
/// frame looks the same. Their tracks move with them: the new frame gets one composition for each composition of
/// this frame, with the same name, length and settings, holding the nodes' layers, and in each of this frame's
/// compositions the instance plays its namesake. So every composition of the frame plays as before. Its outcome
/// names the new frame and the instance; inside this frame the instance is named like the new frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayersPrecompose {
    /// A composition of the frame that holds the nodes (any of its compositions: all of them follow). Default:
    /// the one the previous operation used, else the board's only one.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// The nodes to precompose: siblings inside the frame, in any order (a path with `*` takes several).
    pub nodes: Vec<NodeRef>,
    /// The new frame's name, unique among the board's top-level frames. Default: "Precomp", "Precomp 2"…
    #[serde(default)]
    pub name: Option<String>,
}

// ------------------------------------------------------------------ render queue

/// Puts a composition in the render queue (Motion: Add to queue in the output section, Ctrl+M) with its output
/// settings, or the format and scale given here. The same composition may be queued several times (an MP4 and a
/// GIF). Returns the item's id in `items`. Rendering is `render_queue_render` (or `composition_export` without the
/// queue).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueAdd {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// Default: the composition's format.
    #[serde(default)]
    pub format: Option<ExportFormat>,
    /// Default: the composition's scale.
    #[serde(default)]
    pub scale: Option<f32>,
    /// The new item's id, if the caller picks it (unique in the queue). Default: the next free one.
    #[serde(default)]
    pub id: Option<u64>,
    /// What it renders: `"whole"` (default), `"work_area"`, `{"from_marker": "Intro end", "to_marker": "Loop
    /// end"}` (markers by name or id; the range follows them when they move) or `{"start_ms": 600, "end_ms":
    /// 1800}`. A range is cut from the timeline: one frame per frame of the composition's fps from its start, up
    /// to its end (the end frame too only when the composition plays once).
    #[serde(default)]
    pub range: Option<super::markers::RangeInput>,
    /// Frames per second for this item only (1–240). Default: the composition's.
    #[serde(default)]
    pub fps: Option<f32>,
    /// `best` (default), `good` or `draft`.
    #[serde(default)]
    pub quality: Option<output::Quality>,
    /// An exact size instead of `scale`: `{"width": 1080, "height": 1080, "mode": "fit" | "crop"}`. Default: the
    /// composition's.
    #[serde(default)]
    pub fixed_size: Option<output::FixedSize>,
    /// More output modules: formats written from the same frames, after `format`'s.
    #[serde(default)]
    pub extra_formats: Option<Vec<ExportFormat>>,
    /// A folder inside the project (`renders/ads`). Default: `renders`.
    #[serde(default)]
    pub folder: Option<String>,
    /// The file name without extension, with `{composition}`, `{frame}`, `{format}`, `{width}`, `{height}`, `{size}`,
    /// `{fps}`, `{scale}` and `{date}`. Default: the composition's name.
    #[serde(default)]
    pub name: Option<String>,
    /// `ask` (default), `replace`, `rename` or `skip`: what to do when a file exists.
    #[serde(default)]
    pub overwrite: Option<output::Overwrite>,
    /// The render checkbox. Default: checked.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// Output template to start from. Default: the board's default template.
    #[serde(default)]
    pub template: Option<String>,
    /// Codec, colour and alpha.
    #[serde(default)]
    pub settings: Option<output::EncodeUpdate>,
    /// After a good render: `nothing`, `open_folder` or `import_to_draft`.
    #[serde(default)]
    pub after: Option<output::AfterRender>,
}

/// Takes items out of the render queue (Motion: Delete on a render queue row).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueRemove {
    pub ids: Vec<u64>,
}

// ------------------------------------------------------------------ running

type Result<T> = std::result::Result<T, String>;

/// Applies a Motion command to a board, whose project's variables are `palette` (fill keys may name a colour
/// variable). On error nothing changes. Returns the compositions `composition_delete` took off, for the trash.
pub fn apply(
    doc: &mut Document,
    command: &MotionCommand,
    palette: &Palette,
) -> std::result::Result<(Outcome, Vec<PlacedComposition>), CommandError> {
    let MotionCommand::Apply(apply) = command;
    if apply.ops.is_empty() {
        return Err(CommandError("give at least one operation in `ops`".into()));
    }
    if apply.ops.len() > MAX_OPS {
        return Err(CommandError(format!("one call takes at most {MAX_OPS} operations")));
    }
    let view: &Document = doc;
    let mut run = Run {
        doc: Cow::Borrowed(view),
        board: apply.board,
        palette,
        compositions: view.timeline.compositions.clone(),
        render_queue: view.timeline.render_queue.clone(),
        output_templates: view.timeline.output_templates.clone(),
        default_template: view.timeline.default_template.clone(),
        saved_styles: view.timeline.saved_styles.clone(),
        current: None,
        queued: Vec::new(),
        parts: Vec::new(),
        names: std::collections::BTreeMap::new(),
        notes: Vec::new(),
        deleted: Vec::new(),
    };
    for (index, op) in apply.ops.iter().enumerate() {
        run.op(op).map_err(|error| CommandError(format!("op {} ({}): {error}", index + 1, op.name())))?;
    }
    let Run {
        doc: edited, compositions, render_queue, output_templates, default_template, saved_styles, queued, parts, names,
        notes, deleted, ..
    } = run;
    // `composition_nest` placed instances on a copy of the board; it replaces the board, then the timeline.
    if let Cow::Owned(edited) = edited {
        *doc = edited;
    }
    doc.timeline.compositions = compositions;
    doc.timeline.render_queue = render_queue;
    doc.timeline.output_templates = output_templates;
    doc.timeline.default_template = default_template;
    doc.timeline.saved_styles = saved_styles;
    // New bound keys need the colours a main's instances in other modes play.
    crate::motion::variables::resolve_keys(doc, palette);
    Ok((Outcome { items: queued, parts, names, notes, ..Default::default() }, deleted))
}

/// The operations of one call, on a copy of the board's compositions.
struct Run<'a> {
    /// The board; a copy once an operation changes Design nodes (`composition_nest`).
    doc: Cow<'a, Document>,
    board: BoardId,
    palette: &'a Palette,
    compositions: Vec<Composition>,
    render_queue: Vec<RenderItem>,
    output_templates: Vec<output::OutputTemplate>,
    default_template: Option<String>,
    /// The board's saved animation styles (MO15.4).
    saved_styles: Vec<super::saved_styles::SavedStyle>,
    /// The composition the last operation used.
    current: Option<usize>,
    /// What the answer's `items` lists: render queue items this call added and the copies `layers_duplicate` made.
    queued: Vec<u64>,
    /// Markers this call added.
    parts: Vec<u64>,
    /// Nodes this call made, by name (`composition_nest`'s instances, by their frames' names).
    names: std::collections::BTreeMap<String, crate::Id>,
    /// What the call left undone and why (`Outcome::notes`).
    notes: Vec<String>,
    /// Compositions `composition_delete` took off, each with its place when it went.
    deleted: Vec<PlacedComposition>,
}

impl Run<'_> {
    fn op(&mut self, op: &MotionOp) -> Result<()> {
        match op {
            MotionOp::CompositionCreate(create) => self.composition_create(create),
            MotionOp::CompositionUpdate(update) => self.composition_update(update),
            MotionOp::CompositionDelete(delete) => self.composition_delete(delete),
            MotionOp::CompositionDuplicate(duplicate) => self.composition_duplicate(duplicate),
            MotionOp::CompositionNest(nest) => self.composition_nest(nest),
            MotionOp::AnimationStyleApply(style) => self.animation_style_apply(style),
            MotionOp::KeysSet(set) => self.keys_set(set),
            MotionOp::KeysMove(moved) => self.keys_move(moved),
            MotionOp::KeysScale(scale) => self.keys_scale(scale),
            MotionOp::KeysRemove(remove) => self.keys_remove(remove),
            MotionOp::KeysReverse(reverse) => self.keys_reverse(reverse),
            MotionOp::KeysPaste(paste) => self.keys_paste(paste),
            MotionOp::KeysInterpolationSet(set) => self.keys_interpolation_set(set),
            MotionOp::KeysLengthSet(set) => self.keys_length_set(set),
            MotionOp::KeysQuantize(quantize) => self.keys_quantize(quantize),
            MotionOp::MotionPathSet(path) => self.motion_path_set(path),
            MotionOp::MotionPathDraw(draw) => self.motion_path_draw(draw),
            MotionOp::VariantTransition(transition) => self.variant_transition(transition),
            MotionOp::LayerTimingUpdate(update) => self.layer_timing_update(update),
            MotionOp::LayerUpdate(update) => self.layer_update(update),
            MotionOp::LayerAnchorSet(set) => self.layer_anchor_set(set),
            MotionOp::LayersStagger(stagger) => self.layers_stagger(stagger),
            MotionOp::LayersSequence(sequence) => self.layers_sequence(sequence),
            MotionOp::LayersDuplicate(duplicate) => self.layers_duplicate(duplicate),
            MotionOp::LayersSplit(split) => self.layers_split(split),
            MotionOp::LayersPrecompose(precompose) => self.layers_precompose(precompose),
            MotionOp::RenderQueueAdd(add) => self.render_queue_add(add),
            MotionOp::RenderQueueRemove(remove) => self.render_queue_remove(remove),
            MotionOp::RenderQueueUpdate(update) => self.render_queue_update(update),
            MotionOp::RenderQueueMove(moved) => self.render_queue_move(moved),
            MotionOp::RenderQueueDuplicate(duplicate) => self.render_queue_duplicate(duplicate),
            MotionOp::RenderTemplateSave(save) => self.render_template_save(save),
            MotionOp::RenderTemplateDelete(delete) => self.render_template_delete(delete),
            MotionOp::RenderTemplateDefault(default) => self.render_template_default(default),
            MotionOp::MarkerAdd(add) => self.marker_add(add),
            MotionOp::MarkerUpdate(update) => self.marker_update(update),
            MotionOp::MarkerDelete(delete) => self.marker_delete(delete),
            MotionOp::WorkAreaSet(set) => self.work_area_set(set),
            MotionOp::TimeGridSet(set) => self.time_grid_set(set),
            MotionOp::ShapeKeySet(set) => self.shape_key_set(set),
            MotionOp::ShapeKeysRemove(remove) => self.shape_keys_remove(remove),
            MotionOp::StopsKeySet(set) => self.stops_key_set(set),
            MotionOp::StopsKeysRemove(remove) => self.stops_keys_remove(remove),
            MotionOp::LinkSet(set) => self.link_set(set),
            MotionOp::LinkRemove(remove) => self.link_remove(remove),
            MotionOp::SavedStyleSave(save) => self.saved_style_save(save),
            MotionOp::SavedStyleApply(apply) => self.saved_style_apply(apply),
            MotionOp::SavedStyleDelete(delete) => self.saved_style_delete(delete),
            MotionOp::SavedStyleDetach(detach) => self.saved_style_detach(detach),
        }
    }

    /// The index of the composition `reference` names, or of the one the call is on, else the board's only one.
    fn composition(&mut self, reference: &Option<NodeRef>) -> Result<usize> {
        let index = match reference {
            Some(reference) => target::composition(&self.doc, &self.compositions, reference)?,
            None => match (self.current, self.compositions.len()) {
                (Some(current), _) => current,
                (None, 1) => 0,
                (None, 0) => return Err("this board has no composition; start with composition_create".into()),
                (None, count) => {
                    return Err(format!("this board has {count} compositions; say which in `composition`"));
                }
            },
        };
        self.current = Some(index);
        Ok(index)
    }

    fn render_queue_add(&mut self, add: &RenderQueueAdd) -> Result<()> {
        let index = self.composition(&add.composition)?;
        let composition = &self.compositions[index];
        if self.render_queue.len() >= output::MAX_QUEUE_ITEMS {
            return Err(format!("the render queue holds at most {} items", output::MAX_QUEUE_ITEMS));
        }
        let scale = output::check_scale(add.scale.unwrap_or(composition.output.scale))?;
        let next_free = self.render_queue.iter().map(|item| item.id).max().map_or(1, |id| id.saturating_add(1));
        let id = add.id.unwrap_or(next_free);
        if self.render_queue.iter().any(|item| item.id == id) {
            return Err(format!("render queue item {id} already exists"));
        }
        let format = add.format.unwrap_or(composition.output.format);
        let range = match &add.range {
            Some(range) => range.resolve(composition)?,
            None => composition.output.range,
        };
        let mut item = RenderItem::new(id, composition.id(), format, scale, range);
        item.fixed_size = composition.output.fixed_size;
        // The named template, else the board's default, over the composition's output; what the call names over both.
        let template_name = add.template.as_ref().or(self.default_template.as_ref());
        if let Some(name) = template_name {
            let template = self.template(name)?.clone();
            template.apply_to(&mut item);
            if let Some(format) = add.format {
                item.format = format;
            }
            if add.scale.is_some() {
                item.scale = scale;
            }
        }
        self.render_queue.push(item);
        self.queued.push(id);
        // The settings the call names are an update of the new item, so both check them the same way.
        let settings = RenderQueueUpdate {
            id,
            fps: add.fps.map(Some),
            quality: add.quality,
            fixed_size: add.fixed_size.map(Some),
            extra_formats: add.extra_formats.clone(),
            folder: add.folder.clone().map(Some),
            name: add.name.clone().map(Some),
            overwrite: add.overwrite,
            enabled: add.enabled,
            settings: add.settings,
            after: add.after,
            ..Default::default()
        };
        self.render_queue_update(&settings)
    }

    fn render_queue_remove(&mut self, remove: &RenderQueueRemove) -> Result<()> {
        for id in &remove.ids {
            if !self.render_queue.iter().any(|item| item.id == *id) {
                return Err(format!("render queue item {id} does not exist"));
            }
        }
        self.render_queue.retain(|item| !remove.ids.contains(&item.id));
        Ok(())
    }

    /// The composition's index and the nodes `references` name in it.
    fn nodes(&mut self, composition: &Option<NodeRef>, references: &[NodeRef]) -> Result<(usize, Vec<crate::Id>)> {
        let index = self.composition(composition)?;
        let frame = self.compositions[index].frame;
        let nodes = target::nodes(&self.doc, frame, references)?;
        Ok((index, nodes))
    }
}

impl Run<'_> {
    /// A new composition id: `wanted` if the caller picked one that is free, else the board's next id (so it is
    /// never an item's). Either way the board's counter moves past it.
    fn new_composition_id(&mut self, wanted: Option<crate::Id>) -> Result<crate::Id> {
        let id = match wanted {
            Some(id) => {
                let is_taken = self.doc.item(id).is_some()
                    || self.compositions.iter().any(|composition| composition.id() == id);
                if is_taken || id == 0 {
                    return Err(format!("id {id} is already used on this board"));
                }
                id
            }
            None => self.doc.next_id,
        };
        // ponytail: the counter lives on the board, so a second composition copies the board once in this call
        // (`Cow`); a counter of its own on the timeline avoids it if that ever shows on a heavy board.
        let doc = self.doc.to_mut();
        doc.next_id = doc.next_id.max(id.saturating_add(1));
        Ok(id)
    }
}

/// `time_ms` if it is a usable time.
fn check_time(time_ms: f32, what: &str) -> Result<f32> {
    if !time_ms.is_finite() || time_ms.abs() > super::composition::MAX_TIME_MS {
        return Err(format!("{what} must be a number of milliseconds within ±{}", super::composition::MAX_TIME_MS));
    }
    Ok(time_ms)
}
