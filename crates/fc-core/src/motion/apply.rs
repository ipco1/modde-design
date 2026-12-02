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

mod keys;
mod layers;
mod nest;
mod transition;

pub use keys::MAX_SCALE_FACTOR;

use super::composition::{Composition, Property, Repeat};
use super::easing::Interpolation;
use super::timing::{DurationValue, EasingValue};
use super::output::{self, ExportFormat, RenderItem};
use super::styles::{AnimationStyle, Side};
use super::target;
use crate::command::{CommandError, Outcome};
use crate::design_tree::NodeRef;
use crate::design_tree::spec::ColorValue;
use crate::model::Document;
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
        apply.ops.iter().any(|op| matches!(op, MotionOp::CompositionNest(_)))
    }
}

/// Animates a Design frame in one call: make the frame a composition, animate nodes with styles (fade, slide,
/// scale) or keys, stagger and sequence them, move keys, change their easing. One undo step; if one operation
/// fails nothing changes and the error names it. Times are milliseconds of composition time; key values are
/// relative to the design (x/y/width/height/radius/rotation are added, 0 = as designed; scale and opacity
/// multiply, 1 = as designed; fill is a colour), so you never compute a coordinate. Nodes are ids, layer paths
/// (`"Summary/*"` names every card of the strip, in layer order) or `"@key"`. Then `composition_frame_render` to
/// look.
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
    CompositionNest(CompositionNest),
    /// Also accepted as `animate`.
    #[serde(alias = "animate")]
    AnimationStyleApply(AnimationStyleApply),
    KeysSet(KeysSet),
    KeysMove(KeysMove),
    KeysScale(KeysScale),
    KeysRemove(KeysRemove),
    KeysPaste(KeysPaste),
    KeysInterpolationSet(KeysInterpolationSet),
    KeysLengthSet(KeysLengthSet),
    KeysQuantize(KeysQuantize),
    MotionPathSet(MotionPathSet),
    VariantTransition(VariantTransition),
    LayerTimingUpdate(LayerTimingUpdate),
    LayersStagger(LayersStagger),
    LayersSequence(LayersSequence),
    RenderQueueAdd(RenderQueueAdd),
    RenderQueueRemove(RenderQueueRemove),
}

impl MotionOp {
    /// The operation's name, which is also its tool's.
    pub fn name(&self) -> &'static str {
        match self {
            MotionOp::CompositionCreate(_) => "composition_create",
            MotionOp::CompositionUpdate(_) => "composition_update",
            MotionOp::CompositionDelete(_) => "composition_delete",
            MotionOp::CompositionNest(_) => "composition_nest",
            MotionOp::AnimationStyleApply(_) => "animation_style_apply",
            MotionOp::KeysSet(_) => "keys_set",
            MotionOp::KeysMove(_) => "keys_move",
            MotionOp::KeysScale(_) => "keys_scale",
            MotionOp::KeysRemove(_) => "keys_remove",
            MotionOp::KeysPaste(_) => "keys_paste",
            MotionOp::KeysInterpolationSet(_) => "keys_interpolation_set",
            MotionOp::KeysLengthSet(_) => "keys_length_set",
            MotionOp::KeysQuantize(_) => "keys_quantize",
            MotionOp::MotionPathSet(_) => "motion_path_set",
            MotionOp::VariantTransition(_) => "variant_transition",
            MotionOp::LayerTimingUpdate(_) => "layer_timing_update",
            MotionOp::LayersStagger(_) => "layers_stagger",
            MotionOp::LayersSequence(_) => "layers_sequence",
            MotionOp::RenderQueueAdd(_) => "render_queue_add",
            MotionOp::RenderQueueRemove(_) => "render_queue_remove",
        }
    }
}

// ------------------------------------------------------------------ compositions

/// Makes a top-level Design frame a composition (Motion: "Animate" on a frame in the frames browser, Ctrl+N).
/// Its size is the frame's. One composition per frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionCreate {
    /// The frame: an id, its layer name or path, or `"@key"`.
    pub frame: NodeRef,
    /// Default: the frame's name.
    #[serde(default)]
    pub name: Option<String>,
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

/// Changes a composition's settings (Motion: the output section, Ctrl+K). Changing the duration moves no key
/// (keys past the end are kept, not shown).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionUpdate {
    /// Its frame. Default: the composition the previous operation used, else the board's only one.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    #[serde(default)]
    pub name: Option<String>,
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
    #[serde(default)]
    pub repeat: Option<Repeat>,
    /// The format it renders to by default: `mp4` (H.264), `gif` or `png_sequence`.
    #[serde(default)]
    pub format: Option<ExportFormat>,
    /// The resolution it renders at by default, × the frame's size (0.25–4).
    #[serde(default)]
    pub scale: Option<f32>,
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
    /// The compositions to nest, by their frames (names such as `"Intro"`, ids or `"@key"`), in order.
    pub nested: Vec<NodeRef>,
    /// Composition time where each nested bar starts. Default 0 (the app: the playhead).
    #[serde(default)]
    pub start_ms: Option<f32>,
}

/// Deletes a composition with its layers and keys; the frame stays as designed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionDelete {
    pub composition: NodeRef,
}

// ------------------------------------------------------------------ styles and keys

/// Animates nodes with styles (Motion: the quick animation menu): `fade_in`, `slide_in`, `scale_in` and their
/// `_out` exits; several play together (`["fade_in", "slide_in"]`). With `stagger_ms` each next node starts that
/// much later. Writes ordinary keys relative to each node's design, so the last frame of an entrance is the
/// design itself.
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
    /// When the first node starts. Default: 0 for entrances; exits end with the composition.
    #[serde(default)]
    pub start_ms: Option<f32>,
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

/// Deletes keys (Motion: Delete on selected keys; every key of a property removes its animation, MO9.5).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysRemove {
    #[serde(flatten)]
    pub pick: KeyPick,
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
    /// Instead of `component`: the variant main it starts from (its frame; it gets a composition if it has none).
    /// Default: the composition the previous operation used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composition: Option<NodeRef>,
    /// The name of a composition made for a main without one. Default: the variant values it goes through
    /// (`"default → hover → pressed"`).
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
/// `component_duration_ms` gives that animation its own length here (`null`: the main's again).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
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
}

/// Offsets nodes in time, each `interval_ms` after the one before, keeping their durations (MO8.5.2): the
/// nodes' animations start at `start_ms` (default: where the first one starts), then one interval apart.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayersStagger {
    #[serde(default)]
    pub composition: Option<NodeRef>,
    pub nodes: Vec<NodeRef>,
    pub interval_ms: f32,
    #[serde(default)]
    pub start_ms: Option<f32>,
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
}

/// Takes items out of the render queue (Motion: Delete on a render queue row).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueRemove {
    pub ids: Vec<u64>,
}

// ------------------------------------------------------------------ running

type Result<T> = std::result::Result<T, String>;

/// Applies a Motion command to a board, whose project's variables are `palette` (fill keys may name a colour
/// variable). On error nothing changes.
pub fn apply(
    doc: &mut Document,
    command: &MotionCommand,
    palette: &Palette,
) -> std::result::Result<Outcome, CommandError> {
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
        current: None,
        queued: Vec::new(),
        names: std::collections::BTreeMap::new(),
        notes: Vec::new(),
    };
    for (index, op) in apply.ops.iter().enumerate() {
        run.op(op).map_err(|error| CommandError(format!("op {} ({}): {error}", index + 1, op.name())))?;
    }
    let Run { doc: edited, compositions, render_queue, queued, names, notes, .. } = run;
    // `composition_nest` placed instances on a copy of the board; it replaces the board, then the timeline.
    if let Cow::Owned(edited) = edited {
        *doc = edited;
    }
    doc.timeline.compositions = compositions;
    doc.timeline.render_queue = render_queue;
    // New bound keys need the colours a main's instances in other modes play.
    crate::motion::variables::resolve_keys(doc, palette);
    Ok(Outcome { items: queued, names, notes, ..Default::default() })
}

/// The operations of one call, on a copy of the board's compositions.
struct Run<'a> {
    /// The board; a copy once an operation changes Design nodes (`composition_nest`).
    doc: Cow<'a, Document>,
    board: BoardId,
    palette: &'a Palette,
    compositions: Vec<Composition>,
    render_queue: Vec<RenderItem>,
    /// The composition the last operation used.
    current: Option<usize>,
    /// Render queue items this call added.
    queued: Vec<u64>,
    /// Nodes this call made, by name (`composition_nest`'s instances, by their frames' names).
    names: std::collections::BTreeMap<String, crate::Id>,
    /// What the call left undone and why (`Outcome::notes`).
    notes: Vec<String>,
}

impl Run<'_> {
    fn op(&mut self, op: &MotionOp) -> Result<()> {
        match op {
            MotionOp::CompositionCreate(create) => self.composition_create(create),
            MotionOp::CompositionUpdate(update) => self.composition_update(update),
            MotionOp::CompositionDelete(delete) => self.composition_delete(delete),
            MotionOp::CompositionNest(nest) => self.composition_nest(nest),
            MotionOp::AnimationStyleApply(style) => self.animation_style_apply(style),
            MotionOp::KeysSet(set) => self.keys_set(set),
            MotionOp::KeysMove(moved) => self.keys_move(moved),
            MotionOp::KeysScale(scale) => self.keys_scale(scale),
            MotionOp::KeysRemove(remove) => self.keys_remove(remove),
            MotionOp::KeysPaste(paste) => self.keys_paste(paste),
            MotionOp::KeysInterpolationSet(set) => self.keys_interpolation_set(set),
            MotionOp::KeysLengthSet(set) => self.keys_length_set(set),
            MotionOp::KeysQuantize(quantize) => self.keys_quantize(quantize),
            MotionOp::MotionPathSet(path) => self.motion_path_set(path),
            MotionOp::VariantTransition(transition) => self.variant_transition(transition),
            MotionOp::LayerTimingUpdate(update) => self.layer_timing_update(update),
            MotionOp::LayersStagger(stagger) => self.layers_stagger(stagger),
            MotionOp::LayersSequence(sequence) => self.layers_sequence(sequence),
            MotionOp::RenderQueueAdd(add) => self.render_queue_add(add),
            MotionOp::RenderQueueRemove(remove) => self.render_queue_remove(remove),
        }
    }

    /// The index of the composition `reference` names, or of the one the call is on, else the board's only one.
    fn composition(&mut self, reference: &Option<NodeRef>) -> Result<usize> {
        let index = match reference {
            Some(reference) => {
                let frame = target::frame(&self.doc, reference)?;
                let found = self.compositions.iter().position(|composition| composition.frame == frame);
                found.ok_or_else(|| format!("frame {frame} has no composition; make one with composition_create"))?
            }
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
        self.render_queue.push(RenderItem { id, composition: composition.frame, format, scale });
        self.queued.push(id);
        Ok(())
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

/// `time_ms` if it is a usable time.
fn check_time(time_ms: f32, what: &str) -> Result<f32> {
    if !time_ms.is_finite() || time_ms.abs() > super::composition::MAX_TIME_MS {
        return Err(format!("{what} must be a number of milliseconds within ±{}", super::composition::MAX_TIME_MS));
    }
    Ok(time_ms)
}
