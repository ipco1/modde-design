//! The Motion tools: animate a Design frame with `motion_apply` (many operations, one undo step) or the tool of
//! one operation (`composition_create`, `animation_style_apply`, `keys_set`, …, each the same command with one
//! operation), read the timeline with `timeline_read`, `composition_list` and `keys_copy`, and look at instants
//! with `composition_frame_render` (PNGs as MCP images). `motion_guide` explains the workflow.
//!
//! The model and the evaluation live in `fc_core::motion`; reads and renders work live (the app's board) and
//! offline (the project on disk) alike.

use super::{Desc, Tool, parse, to_json};
use crate::Server;
use fc_core::command::Command;
use fc_core::design_tree::NodeRef;
use fc_core::motion::apply::{
    AnimationStyleApply, CompositionCreate, CompositionDelete, CompositionDuplicate, CompositionNest,
    CompositionUpdate, KeysInterpolationSet, KeysLengthSet, KeysMove, KeysPaste, KeysQuantize, KeysRemove, KeysReverse,
    KeysScale, KeysSet, LayerAnchorSet, LayerTimingUpdate, LayerUpdate, LayersDuplicate, LayersPrecompose,
    LayersSequence, LayersSplit, LayersStagger, MarkerAdd, MarkerDelete, MarkerUpdate, MotionPathDraw, MotionPathSet, RenderQueueAdd,
    RenderQueueDuplicate, RenderQueueMove, RenderQueueRemove, RenderQueueUpdate, RenderTemplateDefault,
    RenderTemplateDelete, RenderTemplateSave, TimeGridSet, VariantTransition, WorkAreaSet,
};
use fc_core::motion::apply::{
    LinkRemove, LinkSet, SavedStyleApply, SavedStyleDelete, SavedStyleDetach, SavedStyleSave, ShapeKeySet,
    ShapeKeysRemove, StopsKeySet, StopsKeysRemove,
};
use fc_core::motion::read::{self, CompositionList, KeysCopy, TimelineRead, TimelineView};
use fc_core::motion::pose_read::{self, PoseRead};
use fc_core::motion::velocity::{self, KeysVelocityRead};
use fc_core::motion::{MotionApply, MotionCommand, MotionOp, evaluate, target};
use fc_core::{BoardId, Id};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Scale of a frame render without one: one pixel per world unit.
const DEFAULT_RENDER_SCALE: f32 = 1.0;
/// Most instants one `composition_frame_render` draws (12 PNGs of a 1440 × 1024 screen are ~3 MB of base64).
const MAX_RENDER_TIMES: usize = 12;

/// One operation's tool: `{board, ...the operation's fields}` sent as a `motion_apply` with that operation.
macro_rules! op_tool {
    ($name:literal, $op:ident) => {
        Tool {
            name: $name,
            desc: Desc::Schema(concat!("Applies `", $name, "`.")),
            schema: on_board::<$op>,
            run: |server, args| {
                let call = parse::<OnBoard<$op>>(args)?;
                run_ops(server, call.board, vec![MotionOp::$op(call.op)])
            },
        }
    };
}

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "motion_apply",
            desc: Desc::Schema("Animates a Design frame in one call."),
            schema: || schemars::schema_for!(MotionApply),
            run: motion_apply,
        },
        op_tool!("composition_create", CompositionCreate),
        op_tool!("composition_update", CompositionUpdate),
        op_tool!("composition_delete", CompositionDelete),
        op_tool!("composition_duplicate", CompositionDuplicate),
        op_tool!("composition_nest", CompositionNest),
        op_tool!("animation_style_apply", AnimationStyleApply),
        op_tool!("keys_set", KeysSet),
        op_tool!("keys_move", KeysMove),
        op_tool!("keys_scale", KeysScale),
        op_tool!("keys_remove", KeysRemove),
        op_tool!("keys_reverse", KeysReverse),
        op_tool!("keys_paste", KeysPaste),
        op_tool!("keys_interpolation_set", KeysInterpolationSet),
        op_tool!("keys_length_set", KeysLengthSet),
        op_tool!("keys_quantize", KeysQuantize),
        op_tool!("motion_path_set", MotionPathSet),
        op_tool!("motion_path_draw", MotionPathDraw),
        op_tool!("variant_transition", VariantTransition),
        op_tool!("layer_timing_update", LayerTimingUpdate),
        op_tool!("layer_update", LayerUpdate),
        op_tool!("layer_anchor_set", LayerAnchorSet),
        op_tool!("layers_stagger", LayersStagger),
        op_tool!("layers_sequence", LayersSequence),
        op_tool!("layers_duplicate", LayersDuplicate),
        op_tool!("layers_split", LayersSplit),
        op_tool!("layers_precompose", LayersPrecompose),
        op_tool!("render_queue_add", RenderQueueAdd),
        op_tool!("render_queue_remove", RenderQueueRemove),
        op_tool!("render_queue_update", RenderQueueUpdate),
        op_tool!("render_queue_move", RenderQueueMove),
        op_tool!("render_queue_duplicate", RenderQueueDuplicate),
        op_tool!("render_template_save", RenderTemplateSave),
        op_tool!("render_template_delete", RenderTemplateDelete),
        op_tool!("render_template_default", RenderTemplateDefault),
        op_tool!("marker_add", MarkerAdd),
        op_tool!("marker_update", MarkerUpdate),
        op_tool!("marker_delete", MarkerDelete),
        op_tool!("work_area_set", WorkAreaSet),
        op_tool!("time_grid_set", TimeGridSet),
        op_tool!("shape_key_set", ShapeKeySet),
        op_tool!("shape_keys_remove", ShapeKeysRemove),
        op_tool!("stops_key_set", StopsKeySet),
        op_tool!("stops_keys_remove", StopsKeysRemove),
        op_tool!("link_set", LinkSet),
        op_tool!("link_remove", LinkRemove),
        op_tool!("saved_style_save", SavedStyleSave),
        op_tool!("saved_style_apply", SavedStyleApply),
        op_tool!("saved_style_delete", SavedStyleDelete),
        op_tool!("saved_style_detach", SavedStyleDetach),
        Tool {
            name: "timeline_read",
            desc: Desc::Schema("Reads a board's compositions, layers and keys."),
            schema: || schemars::schema_for!(TimelineRead),
            run: timeline_read,
        },
        Tool {
            name: "composition_list",
            desc: Desc::Schema("Lists a board's compositions."),
            schema: || schemars::schema_for!(CompositionList),
            run: composition_list,
        },
        Tool {
            name: "keys_copy",
            desc: Desc::Schema("Copies a node's keys for keys_paste."),
            schema: || schemars::schema_for!(KeysCopy),
            run: keys_copy,
        },
        Tool {
            name: "keys_velocity_read",
            desc: Desc::Schema("Reads keys' speed, influence and CSS easing."),
            schema: || schemars::schema_for!(KeysVelocityRead),
            run: keys_velocity_read,
        },
        Tool {
            name: "composition_pose_read",
            desc: Desc::Schema("Reads where nodes are at instants of a composition."),
            schema: || schemars::schema_for!(PoseRead),
            run: composition_pose_read,
        },
        Tool {
            name: "composition_frame_render",
            desc: Desc::Schema("Renders instants of a composition to PNG images."),
            schema: || schemars::schema_for!(FrameRender),
            run: composition_frame_render,
        },
        Tool {
            name: "motion_guide",
            desc: Desc::Hand(
                "Explains how to animate a Design frame with the Motion tools: a composition, styles with a \
                 stagger or keys relative to the design, easing, then composition_frame_render to look. Read it \
                 once first.",
            ),
            schema: || schemars::schema_for!(super::NoArgs),
            run: |_, _| Ok(json!({ "guide": GUIDE })),
        },
    ]
}

/// MCP tool name of a Motion command: a call with one operation is that operation's tool.
pub(super) fn tool_name(cmd: &MotionCommand) -> &'static str {
    match cmd {
        MotionCommand::Apply(apply) => match apply.ops.as_slice() {
            [op] => op.name(),
            _ => "motion_apply",
        },
    }
}

/// An operation's arguments with the board it works on.
#[derive(Deserialize)]
struct OnBoard<T> {
    board: BoardId,
    #[serde(flatten)]
    op: T,
}

/// The schema of an operation's arguments plus `board`.
fn on_board<T: JsonSchema>() -> schemars::Schema {
    let mut schema = schemars::schema_for!(T);
    if let Some(object) = schema.as_object_mut() {
        let properties = object.entry("properties").or_insert_with(|| json!({}));
        if let Some(properties) = properties.as_object_mut() {
            properties.insert("board".into(), json!({ "type": "integer", "format": "uint64", "minimum": 0 }));
        }
        let required = object.entry("required").or_insert_with(|| json!([]));
        if let Some(required) = required.as_array_mut() {
            required.insert(0, json!("board"));
        }
    }
    schema
}

// ------------------------------------------------------------------ motion_apply

/// What a Motion edit answers: the board's compositions with each layer's start, end and properties, so the
/// agent sees the timing it made without another read.
#[derive(Serialize)]
struct Applied {
    #[serde(flatten)]
    timeline: TimelineView,
    /// What the call made: the render queue items `render_queue_add` queued and the copies `layers_duplicate` made.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    items: Vec<Id>,
    /// What the call left undone and why (a variant transition's differences no property animates).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<String>,
}

fn motion_apply(server: &mut Server, args: Value) -> Result<Value, String> {
    let apply = parse::<MotionApply>(args)?;
    let board = apply.board;
    run_ops(server, board, apply.ops)
}

fn run_ops(server: &mut Server, board: BoardId, ops: Vec<MotionOp>) -> Result<Value, String> {
    let command = Command::Motion(MotionCommand::Apply(MotionApply { board, ops }));
    let outcome = server.apply(command)?;
    let (doc, _) = server.board_doc(board)?;
    let read = TimelineRead { board, include_keys: Some(false), ..Default::default() };
    to_json(Applied { timeline: read::timeline(&doc, &read)?, items: outcome.items, notes: outcome.notes })
}

// ------------------------------------------------------------------ reads

fn timeline_read(server: &mut Server, args: Value) -> Result<Value, String> {
    let read = parse::<TimelineRead>(args)?;
    let (doc, _) = server.board_doc(read.board)?;
    to_json(read::timeline(&doc, &read)?)
}

fn composition_list(server: &mut Server, args: Value) -> Result<Value, String> {
    let list = parse::<CompositionList>(args)?;
    let (doc, _) = server.board_doc(list.board)?;
    to_json(read::list(&doc))
}

fn composition_pose_read(server: &mut Server, args: Value) -> Result<Value, String> {
    let read = parse::<PoseRead>(args)?;
    let (doc, _) = server.board_doc(read.board)?;
    to_json(pose_read::poses(&doc, &read)?)
}

fn keys_velocity_read(server: &mut Server, args: Value) -> Result<Value, String> {
    let read = parse::<KeysVelocityRead>(args)?;
    let (doc, _) = server.board_doc(read.board)?;
    to_json(json!({ "keys": velocity::read(&doc, &read)? }))
}

fn keys_copy(server: &mut Server, args: Value) -> Result<Value, String> {
    let copy = parse::<KeysCopy>(args)?;
    let (doc, _) = server.board_doc(copy.board)?;
    to_json(read::copy(&doc, &copy)?)
}

// ------------------------------------------------------------------ composition_frame_render

/// Renders a composition at instants as PNG images you can look at (Motion: the viewer at the playhead). Each
/// picture is the frame's box at that composition time; content that slides out of it is cut, as in the video.
/// Returns one MCP image per instant, with its frame number and whether it shows the static design (every
/// animated node as designed). `compositions` renders several at once (a button's Intro, Hover and Outro), each at
/// `time_ms` or at its own start, middle and end; the answer then lists them in `renders`. `save_to` also writes
/// the files. Nothing on the board changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FrameRender {
    pub board: BoardId,
    /// The composition: its name (`"Hover"`), its frame (the frame's default), or `"Frame/Name"`. Default: the
    /// board's only one.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// Several compositions instead of `composition`, named the same way, in order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compositions: Option<Vec<NodeRef>>,
    /// One instant or several, in composition milliseconds (at most 12 pictures in all). Default: each
    /// composition's start, middle and end.
    #[serde(default)]
    pub time_ms: Option<Times>,
    /// Pixels per world unit, 0.05–4. Default 1.
    #[serde(default)]
    pub scale: Option<f32>,
    /// Also write the PNGs: an absolute path ending in `.png`; with several instants each file gets `-<time>ms`
    /// before the extension, and with `compositions` each also gets `-<frame>-<composition>` before that.
    #[serde(default)]
    pub save_to: Option<String>,
}

/// One time or a list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Times {
    One(f32),
    Many(Vec<f32>),
}

/// The instants of one composition.
#[derive(Serialize)]
struct Rendered {
    /// The composition's id (`composition_list`).
    composition: Id,
    frame: Id,
    name: String,
    frames: Vec<RenderedFrame>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    skipped: Vec<fc_core::export::svg::SkippedItem>,
}

/// What `composition_frame_render` answers for one composition: its instants, with the images.
#[derive(Serialize)]
struct RenderedOne {
    #[serde(flatten)]
    rendered: Rendered,
    /// Turned into MCP image blocks by `tool_result`, in the order of `frames`.
    #[serde(rename = "_mcp_images")]
    images: Vec<crate::McpImage>,
}

/// What it answers for `compositions`: each one's instants, the images in the same order.
#[derive(Serialize)]
struct RenderedMany {
    renders: Vec<Rendered>,
    #[serde(rename = "_mcp_images")]
    images: Vec<crate::McpImage>,
}

#[derive(Serialize)]
struct RenderedFrame {
    time_ms: f32,
    /// The frame number at the composition's fps.
    frame: u32,
    width: u32,
    height: u32,
    /// Every animated node is as designed at this instant.
    is_static_design: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    saved_to: Option<String>,
}

fn composition_frame_render(server: &mut Server, args: Value) -> Result<Value, String> {
    let render = parse::<FrameRender>(args)?;
    let save_to = render.save_to.as_deref().map(super::design_tree::check_png_path).transpose()?;
    crate::fonts::register_board(server, render.board);
    let (doc, _) = server.board_doc(render.board)?;
    let compositions = match (&render.composition, &render.compositions) {
        (Some(_), Some(_)) => return Err("give `composition` or `compositions`, not both".into()),
        (_, Some(references)) if references.is_empty() => return Err("name at least one in `compositions`".into()),
        (_, Some(references)) => {
            references.iter().map(|reference| chosen_composition(&doc, &Some(reference.clone()))).collect()
        }
        (one, None) => chosen_composition(&doc, one).map(|composition| vec![composition]),
    }?;
    let times_of = |composition: &fc_core::motion::Composition| match &render.time_ms {
        Some(Times::One(time)) => vec![*time],
        Some(Times::Many(times)) => times.clone(),
        None => vec![0.0, composition.duration_ms * 0.5, composition.duration_ms],
    };
    let picture_count: usize = compositions.iter().map(|composition| times_of(composition).len()).sum();
    if compositions.iter().any(|composition| times_of(composition).is_empty()) || picture_count > MAX_RENDER_TIMES {
        return Err(format!("give 1 to {MAX_RENDER_TIMES} instants in all"));
    }
    let scale = render.scale.unwrap_or(DEFAULT_RENDER_SCALE);
    let is_many = render.compositions.is_some();
    let mut renders = Vec::new();
    let mut images = Vec::new();
    for composition in compositions {
        let times = times_of(composition);
        let target = save_to.as_ref().map(|path| {
            let stem = fc_core::motion::output::file_stem(&target::qualified_name(&doc, composition));
            let path = if is_many { with_suffix(path, &stem) } else { path.clone() };
            SaveTarget { path, count: times.len() }
        });
        let look = Look { doc: &doc, composition, times: &times, scale, save_to: target.as_ref() };
        let (rendered, mut pictures) = render_instants(server, &look)?;
        renders.push(rendered);
        images.append(&mut pictures);
    }
    if is_many {
        return to_json(RenderedMany { renders, images });
    }
    let rendered = renders.pop().ok_or("nothing was rendered")?;
    to_json(RenderedOne { rendered, images })
}

/// One composition's instants to draw.
struct Look<'a> {
    doc: &'a fc_core::Document,
    composition: &'a fc_core::motion::Composition,
    times: &'a [f32],
    scale: f32,
    save_to: Option<&'a SaveTarget>,
}

/// Where its PNGs go, and how many instants share the path.
struct SaveTarget {
    path: std::path::PathBuf,
    count: usize,
}

/// `path` with `-<suffix>` before its extension.
fn with_suffix(path: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("frame");
    path.with_file_name(format!("{stem}-{suffix}.png"))
}

/// Draws `look`'s instants: their descriptions and their images.
fn render_instants(server: &Server, look: &Look) -> Result<(Rendered, Vec<crate::McpImage>), String> {
    let composition = look.composition;
    let frame = look.doc.item(composition.frame).ok_or("the composition's frame is gone")?;
    let framing = fc_core::export::svg::Framing {
        area: Some(frame.transform.aabb()),
        background: composition.background,
        mattes: evaluate::mattes(look.doc, composition),
        keeps_transparency: evaluate::keeps_transparency(look.doc, composition),
    };
    let assets_dir = fc_core::project::assets_dir(server.root());
    let read_asset = |id: &str| std::fs::read(fc_core::assets::asset_path(&assets_dir, id)).ok();
    let mut frames = Vec::new();
    let mut images = Vec::new();
    let mut skipped = Vec::new();
    for &time_ms in look.times {
        // A composition with motion blur on is pictured blurred, as its render draws it.
        let blurred =
            fc_render::blur::still(look.doc, composition, time_ms, look.scale, &framing, &read_asset)?;
        let (png, skipped_items) = match blurred {
            Some(still) => (still.png, still.skipped),
            None => {
                let posed =
                    evaluate::frame_at(look.doc, composition.id(), time_ms).map_err(|error| error.to_string())?;
                let export =
                    fc_core::export::svg::export_framed(&posed, &[composition.frame], &read_asset, framing.clone())
                        .map_err(|error| error.to_string())?;
                (fc_render::png(&export.svg, export.size, look.scale)?, export.skipped)
            }
        };
        let saved_to = match look.save_to {
            Some(target) => Some(write_png(&target.path, time_ms, target.count, &png.bytes)?),
            None => None,
        };
        let clamped = time_ms.clamp(0.0, composition.duration_ms);
        frames.push(RenderedFrame {
            time_ms: clamped,
            frame: (clamped * composition.fps / 1_000.0).round() as u32,
            width: png.width,
            height: png.height,
            // A track matte hides part of the design even when every node is at rest.
            is_static_design: framing.mattes.is_empty()
                && evaluate::pose_at(look.doc, composition, time_ms).is_at_rest(),
            saved_to,
        });
        images.push(crate::McpImage { data: crate::base64::encode(&png.bytes), mime_type: "image/png".into() });
        skipped = skipped_items;
    }
    let rendered = Rendered {
        composition: composition.id(),
        frame: composition.frame,
        name: composition.name.clone(),
        frames,
        skipped,
    };
    Ok((rendered, images))
}

/// The composition `reference` names (a name, a frame, `"Frame/Name"`, an id), or the board's only one.
pub(super) fn chosen_composition<'a>(
    doc: &'a fc_core::Document,
    reference: &Option<NodeRef>,
) -> Result<&'a fc_core::motion::Composition, String> {
    let compositions = &doc.timeline.compositions;
    match reference {
        Some(reference) => Ok(&compositions[target::composition(doc, compositions, reference)?]),
        None => match compositions.as_slice() {
            [only] => Ok(only),
            [] => Err("this board has no composition; start with composition_create".into()),
            _ => Err("this board has several compositions; say which in `composition`".into()),
        },
    }
}

/// Writes one PNG; with several instants the time goes before the extension (`shot-1000ms.png`).
fn write_png(path: &std::path::Path, time_ms: f32, count: usize, bytes: &[u8]) -> Result<String, String> {
    let path = if count > 1 {
        let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("frame");
        path.with_file_name(format!("{stem}-{}ms.png", time_ms.round()))
    } else {
        path.to_path_buf()
    };
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| format!("can't create {}: {error}", folder.display()))?;
    }
    std::fs::write(&path, bytes).map_err(|error| format!("can't write {}: {error}", path.display()))?;
    Ok(path.display().to_string())
}

// ------------------------------------------------------------------ the guide

/// The workflow `motion_guide` explains (also summed up in the server's `instructions`).
pub const GUIDE: &str = r##"# Animating with Frankencanvas (Motion)

Motion animates a Design frame: the frame becomes a **composition** (duration, fps, repeat), its nodes get
**keys** on a timeline, and `composition_frame_render` shows any instant as a PNG. Build the screen first with
the Design tools (`design_guide`).

## Values are relative to the design: never compute a coordinate
- `x`, `y`, `width`, `height`, `radius`: pixels added to the design value (0 = as designed).
- `scale_x`, `scale_y`: times the design size along the node's own axes; `anchor_x`, `anchor_y`: pixels added to
  the layer's still anchor (see "Anchor point" below).
- `scale` is shorthand for `scale_x` and `scale_y` together: `keys_set`, `keys_remove` and the other key tools accept it
  and work on both axes, and `timeline_read` lists the keys as `scale_x` and `scale_y`. There is no proportional
  track, and `link_set` takes `scale_x` or `scale_y`, not `scale`.
- `rotation`: degrees added. `opacity`: times the design value (1 = as designed).
- `fill`: a colour (`#2563EB`).
So "slide in from 24 px left" is `x: -24 → 0` on any node, and an entrance's last key is the design itself.

## Nodes
Ids, layer paths or keys, inside the composition's frame. One path may name several nodes: `"Summary/*"` is every
card of the strip, in layer order (first in auto layout first), the order a stagger follows. `"@sidebar"` is the
node whose design key is `sidebar`. `timeline_read` and `design_read` give paths.

## One call: motion_apply (one undo step, all or nothing)
```json
{"board": B, "ops": [
 {"op": "composition_create", "frame": "@screen", "duration_ms": 2000, "fps": 30},
 {"op": "animate", "nodes": ["@sidebar"], "style": ["fade_in", "slide_in"], "side": "left", "distance": 24,
  "duration_ms": 500, "easing": "ease_out"},
 {"op": "animate", "nodes": ["Summary/*"], "style": ["fade_in", "slide_in"], "side": "bottom", "distance": 12,
  "start_ms": 300, "duration_ms": 500, "stagger_ms": 100}
]}
```
- Operations without `composition` use the one the operation before used (or the board's only one).
- Styles (`animate`, also `animation_style_apply`): `fade_in`, `slide_in`, `scale_in`, `rotate_in`, `bounce_in`,
  `blur_in` and `fade_out`, `slide_out`, `scale_out`, `rotate_out`, `bounce_out`, `blur_out`; a list plays
  together. `side` (`left`, `right`, `top`, `bottom`), `distance` (px, default 24), `scale` (default 0.9; 0.5 for
  a bounce), `angle` (degrees a rotate turns, default 90, negative the other way), `blur` (px, default 12),
  `start_ms` (default 0; exits end with the composition), `duration_ms` (default 400), `stagger_ms` (each next
  node that much later), `easing` (default `ease_out` in, `ease_in` out, `spring_bouncy` for `bounce_in`).
  Where it goes: `anchor: "in_point"` starts it at each node's in point, `"out_point"` ends it at the out point
  (an in and out together are two `animate` operations, one with each anchor), and `chain: true` starts each
  node's style where its keys already end (a second style after the first).
- Keys by hand: `{"op": "keys_set", "nodes": [...], "property": "rotation", "keys": [{"time_ms": 0, "value": -8,
  "easing": "ease_out"}, {"time_ms": 600, "value": 0}], "stagger_ms": 80}`. `easing` on a key shapes the segment
  to the next key.
- Easing: `linear`, `ease`, `ease_in`, `ease_out`, `ease_in_out`, `ease_out_back` (overshoot), `hold`, a CSS
  curve `[x1, y1, x2, y2]`, or a spring. `keys_interpolation_set` changes it later (`easing`, or one side with
  `ease_in` / `ease_out`: `linear`, `hold`, `{"bezier": [x, y]}`, `{"spring": {"bounce": 0.5}}`).
- Speed and influence (After Effects' Keyframe Velocity): `keys_interpolation_set` `velocity_in` / `velocity_out`
  `{"speed": 600, "influence": 40}` (units per second, percent of the segment; a position is in pixels, a negative
  speed falls) shape the side from the key's segments; `handles` `"joined"` gives the other side the same speed (a
  continuous curve), `"broken"` lets each side move alone. `keys_velocity_read` gives each key's speeds, whether it
  is broken, and `css_to_next` (`cubic-bezier(...)`, `steps(4, end)`) to paste into a stylesheet. A staircase is
  the easing `{"steps": {"count": 4, "start": false}}`.
- Springs: `"spring"` (one small overshoot), `"spring_bouncy"` (bounces about twice) or
  `{"spring": {"bounce": 0.4}}` (0 = no overshoot … 0.9). Figma Motion's time-based spring: the time to the next
  key is the spring's length, and it has settled exactly on the next key's value when that key comes. Put it on
  every property that should bounce (`x` and `y` for a move).

- Timing: `keys_move` (`by_ms`), `keys_scale` (`factor: 1.5` is 1.5× slower, around the first picked key;
  `anchor: "each_layer"` keeps every node's start; `duration_ms` sets the span), `keys_remove`, `keys_quantize` (snap to frames), `layer_timing_update`
  (`shift_ms`, `in_ms`, `out_ms`: the node shows only in between), `layers_stagger` (`interval_ms`),
  `layers_sequence` (one after another, `overlap_ms`). Keys picks take `property`, `start_ms`, `end_ms`.
  `layers_stagger` also takes `order` (`selection`, `top_down`, `bottom_up`, `left_to_right`, `right_to_left`,
  `top_to_bottom`, `bottom_to_top`) and an `easing` that spreads the starts over the same total time.
- `keys_remove` leaves a property that has no keys left with a value: the last removed key's, or what it showed
  at `keep_value_at_ms` (the playhead, for "Remove animation"); it is written into the design, moving what is
  inside the node. `keys_reverse` plays the picked keys backwards (times mirrored, easing sides swapped).
  `layers_duplicate` copies layers with their keys and what is inside (Ctrl+D); `at_ms` starts the copies there
  (paste at the playhead). Deleting a layer is `items_delete`: its keys wait in the trash for `trash_restore`.
  `layers_split` (`at_ms`) cuts layers in two at a time (Ctrl+Shift+D at the playhead): the node shows until
  `at_ms`, its copy (in the answer's `items`) from there, and the keys stay where they are. `layer_timing_update`
  `slip_ms` moves what a nested composition plays inside its bar without moving the bar. `keys_paste`
  `reversed: true` pastes the copied keys backwards in time (Ctrl+Shift+V). `layer_update`
  `preserve_transparency: true` draws a layer only where the layers behind it are (After Effects' T).
  `visibility` is a property like `opacity` for `keys_set` (1 shows, 0 hides the node and what is inside it); its
  keys always hold: nothing happens between two keys.
- `composition_update` changes `duration_ms`, or `extend_ms` (500 adds a half-second hold at the end), or
  `fit_to_content: true` (the length becomes where the last key, out point or nested composition ends). Its other
  settings (MO1.4): `fps`, `repeat`, `background` (`null`: transparent), `speed` (the viewer's preview speed,
  0.1–4 either way, negative plays backwards; renders stay real time) and `poster_ms` (the still its Draft card
  and the browser show).

## Several scenes: compositions inside a composition (precomps)
Animate each scene as its own frame and composition, then make a frame for the film and nest them:
```json
{"board": B, "ops": [
 {"op": "composition_create", "frame": "Film", "fps": 30},
 {"op": "composition_nest", "nested": ["Intro", "Screen", "Outro"]},
 {"op": "layers_sequence", "nodes": ["Intro", "Screen", "Outro"]},
 {"op": "composition_update", "fit_to_content": true}]}
```
A nested composition is an instance of its frame (the frame becomes a main component), centred in the film,
named like the frame: `"Intro"` names it inside the film, and as a `composition` it still names the scene. Its
layer is its bar: it starts at `start_ms` (default 0) and lasts the scene's length; `layers_sequence` chains bars,
`layer_timing_update` moves (`shift_ms`), trims (`in_ms`, `out_ms`: the content doesn't move) and stretches
(`component_duration_ms`; the bar's end follows) it. Outside its bar the scene is hidden. The scene plays at its
own time inside the bar, with the instances inside it, and its keys stay on it: edit them with
`"composition": "Intro"` and every film that holds it follows. Keys the film puts on `"Intro"` (a fade between
scenes) lie over the scene's. A composition can't go inside itself or one it holds. `timeline_read` of the film
lists each nested scene in `instances` with its `start_ms`, `end_ms`, `in_ms` and `out_ms`;
`composition_export` of the film plays them all.

## Several animations on one frame (a button's Intro, Hover and Outro)
A frame can hold several named compositions, like Rive's timelines on an artboard: each has its own keys,
length and settings, on the same nodes and design. `composition_create` with a new `name` adds one; operations
after it in the call work on it.
```json
{"board": B, "ops": [
 {"op": "composition_create", "frame": "Button", "name": "Intro", "duration_ms": 600},
 {"op": "animate", "nodes": ["Button/*"], "style": ["fade_in", "slide_in"], "stagger_ms": 100},
 {"op": "composition_create", "frame": "Button", "name": "Hover", "duration_ms": 200},
 {"op": "keys_set", "nodes": ["Button"], "property": "scale", "keys": [{"time_ms": 0, "value": 1},
  {"time_ms": 200, "value": 1.04}]},
 {"op": "composition_duplicate", "composition": "Intro", "name": "Outro"}]}
```
- Name a composition by its name (`"Hover"`), by its frame (`"Button"` means the frame's **default**: its first
  composition, the one the frame opens with, the Draft card plays and instances and nests play), or by both
  (`"Button/Hover"`) when two frames have a *Hover*. A bare name that several frames share is refused with the
  choices.
- `composition_duplicate` copies keys and settings under a new name (default "<name> copy").
  `composition_update` renames (`name`) and `is_default: true` makes it the frame's default.
- With several compositions on the board, say which in `composition` (or let the previous operation's carry on).
- `composition_nest` of `"Button/Outro"` nests that one; an instance plays its main's default unless
  `layer_timing_update` `main_composition: "Hover"` picks another for it.
- `composition_list` gives each one's `id`, `frame`, `name` and `is_default`.
- `composition_delete` moves a composition (layers, keys, markers, settings) to the project trash; the frame
  stays. `trash_list` shows it as `Composition “Hover” of “Button”` and `trash_restore` puts it back with the
  same id while its frame exists. Deleting the frame trashes its compositions with it.

## Precompose (turn layers into a scene of their own)
`layers_precompose` (After Effects' Ctrl+Shift+C): `{"op": "layers_precompose", "composition": "Button",
"nodes": ["Button/Icon", "Button/Label"], "name": "Content"}`. The nodes (siblings, any composition of their frame)
move into a new top-level frame *Content*, a main component without fill or clip, and an instance of it takes their
place: in an auto layout at their place in the flow (the new frame lays them out with the same direction, gap and
alignment), elsewhere on their box. Their keys move too: *Content* gets one composition for each of the frame's
compositions, with the same names and lengths, and in each one the instance plays its namesake. So every
composition looks exactly as before. Afterwards `"Intro"` names two compositions: write `"Button/Intro"` and
`"Content/Intro"`. Inside the button, the instance is `"Button/Content"`. Not in a wrap or grid layout, a
space-between row, nor for nodes that fill their frame.

## Motion paths (a curved move)
`x` and `y` keys at the same instants make a path; it is straight until you bend it:
`{"op": "motion_path_set", "nodes": ["@card"], "points": [{"time_ms": 0, "path_out": [0, -240]},
{"time_ms": 900, "path_in": [-160, 0]}]}`. `path_out` is the handle the path leaves a point along, `path_in` the
one it arrives along, `[dx, dy]` pixels from the point (y goes down), like a pen tool's handles; `null` makes a
side straight. Only the shape changes: the easing still says how fast the node runs along it, so a spring bounces
along the curve, past the end in the direction the path arrives. A handle a third of the way to the next point is
straight. `timeline_read` shows each axis's part as `path_in` / `path_out` on the `x` and `y` keys.

Draw a whole path in one call, as the Motion pen does (a click per point): `{"op": "motion_path_draw", "nodes":
["@card"], "start_ms": 0, "step_ms": 400, "points": [{"x": 200, "y": 300}, {"x": 520, "y": 180, "path_out": [80, 0]}]}`.
Points are world coordinates the node's centre goes through (never offsets); the call writes the `x` and `y` keys
and replaces the node's old ones.

## Follow a curve, facing forward (paper plane, After Effects' Auto-Orient)
Bend the path with `motion_path_set`, then `{"op": "layer_update", "nodes": ["@plane"], "orient_along_path": true}`:
the node turns to face where its path heads. Draw it pointing right (a `paper-plane-right` icon); rotation keys
add to the heading (a roll). With `x` and `y` keys at the same instants and the same easing, a bent path is run at
an even speed along its length: `linear` covers the same distance every frame, an easing speeds up and slows down
along the curve. `composition_pose_read` (`time_ms: [...]`) gives each node's centre and rotation at instants.

## Anchor point, squash and stretch, and the composition's size
- A node scales and turns around its **anchor** (the centre unless you move it). `{"op": "layer_anchor_set",
  "nodes": ["@door"], "x": 420, "y": 200}` puts it where the frame's pixel (420, 200) is (the numbers
  `composition_pose_read` gives for a centre); `"is_centered": true` puts it back. By default the node stays where
  it shows at `at_ms` (default 0): where it is scaled or turned there, an `x` and `y` key makes up for the new
  pivot (After Effects' Pan Behind), so set the anchor before you animate when you can. `keeps_in_place: false`
  moves only the anchor. `anchor_x` and `anchor_y` keys (pixels, added to the layer's still anchor, `timeline_read`
  shows it as `anchor_x` / `anchor_y`) animate it, and then `layer_anchor_set` writes a key at `at_ms`.
- `scale_x` and `scale_y` keys (1 = as designed) scale along the node's own axes, around the anchor: equal values
  scale the node and what is inside it, different ones squash and stretch.
- `composition_update` `width` and `height` change the composition's pixel size, which is its Design frame's: the
  frame is resized and what is inside follows its constraints or auto layout.

## Track mattes and parents (a logo reveal)
- `{"op": "layer_update", "nodes": ["@wordmark"], "matte": {"source": "@wipe", "mode": "alpha"}}`: the wordmark
  shows only where the wipe is opaque; animate the wipe like any node (`x: -400 → 0` slides the reveal across).
  Modes: `alpha`, `alpha_inverted`, `luma`, `luma_inverted`. The source is not drawn itself
  (`is_source_shown: true` draws it). `null` removes it.
- `{"op": "layer_update", "nodes": ["@star", "@bat"], "parent": "@moon"}`: they follow the moon's move, turn and
  scale (Parent & Link), wherever they sit in Design; nothing jumps, only the parent's animation carries them.
  Their own keys still apply. `null` unlinks.
- No loops (A mattes B and B mattes A; A follows B and B follows A), no node with itself or what it holds.
  `timeline_read` shows `orient_along_path`, `matte` and `parent` on each layer.

## Position, scale and anchor as one row, or two
The app shows Position (`x`, `y`), the per-axis scale (`scale_x`, `scale_y`) and the Anchor Point (`anchor_x`,
`anchor_y`) as one row with two values and one key per instant for both axes. That is a view of the same per-axis
tracks: `keys_set` still takes one property at a time, so key both axes at the instants you want, and a key on one
axis only is fine. `{"op": "layer_update", "nodes": ["@card"], "separated_dimensions": ["position"]}` shows the
card's Position as an X row and a Y row instead (After Effects' Separate Dimensions; also `scale`, which then shows
Scale X and Scale Y; the anchor point never separates and is refused); `[]` joins them all again. `timeline_read` lists the separated pairs as `separated_dimensions` on a layer.

## Motion blur
Two switches, as in After Effects: the layer's, `{"op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true}`,
and the composition's, `{"op": "composition_update", "has_motion_blur": true}`. With both on, a render (MP4, GIF,
WebM, PNG sequence) and `composition_frame_render` draw the layer as the average of `blur_samples` instants (2 to 64,
16 by default) inside the shutter: `shutter_angle` degrees of a frame (0 to 720, 180 by default) opening at
`shutter_phase` (-360 to 360; -90 centres a 180° shutter on the frame). Layers with their switch off stay sharp, and
a blurred layer that doesn't move costs nothing extra. `render_queue_update` `has_motion_blur` (`true`, `false`, or
`null` to follow the composition) overrides the composition's switch for one queue item. Lottie files don't carry
blur. `timeline_read` shows the switches and the shutter.

## Animated components (a hover every instance plays)
A main component can be a composition too: `composition_create` with the main as `frame` (a variant inside a
set works: `"Button/state=default, type=primary"`). Its keys are its animation ("Hover"); it plays once. Every
instance inside any other composition plays it, nothing to copy: change the main's keys or length and every
instance follows. An instance's own timing is its layer in that composition: `layer_timing_update` `shift_ms`
starts it later, `component_duration_ms` gives it its own length. Fill keys take colour variables
(`"$ink-hover"`), so a hover goes to its token, in each instance's own mode (an instance in a dark frame plays the
dark hover). `timeline_read` lists the instances that play (`instances`).

## Project timing: duration and easing variables (change once, every animation follows)
Make them with `variables_set` (`kind`: `duration`, milliseconds, or `easing`: `ease_out`,
`cubic-bezier(0.2, 0, 0, 1)`, `spring(0.3)`), in a collection with modes if you want a reduced-motion mode:
`{"collections": [{"name": "motion", "modes": ["standard", "reduced"]}], "variables": [{"name": "fast", "kind":
"duration", "collection": "motion", "values": {"standard": 150, "reduced": 0}}, {"name": "smooth", "kind": "easing",
"collection": "motion", "value": "cubic-bezier(0.2, 0, 0, 1)"}]}`. Bind them where you'd write a number or a curve:
- a key: `{"time_ms": 0, "value": 0, "easing": "$smooth", "length_ms": "$fast"}`: the segment to the next key
  takes the curve and lasts `fast` (the next key moves there; the layer's later keys move with it);
- `animate` and `variant_transition` steps: `"duration_ms": "$fast"`, `"easing": "$smooth"`;
- existing keys: `keys_interpolation_set` `"easing": "$smooth"` (a plain easing detaches), `keys_length_set`
  `"length_ms": "$fast"` (`null` detaches).
Then one `variables_set` changes every bound animation: segments get the new length or curve, a composition that
ended with its last key still does (a 150 ms hover becomes 200 ms), and a frame in another mode plays that mode's
values. `timeline_read` shows `"easing": "$smooth"` and `"length_ms": "$fast"` on bound keys. Dragging a bound key
by itself is undone by the binding: detach first. A plain easing may be written the variables' way too
(`"cubic-bezier(0.2, 0, 0, 1)"`, `"spring(0.3)"`, `"ease-out"`), the same as `[0.2, 0, 0, 1]`.

## Variant transitions (default → hover → pressed, keys from the variants)
`{"op": "variant_transition", "component": "Button", "from": {"state": "default"}, "steps": [{"to": {"state":
"hover"}, "duration_ms": 150, "easing": "ease_out"}, {"to": {"state": "pressed"}, "duration_ms": 100}]}` gives
every variant of the set with `from`'s values (here the primary and the secondary default) a composition (named
`"default → hover → pressed"`, played once, as long as the steps; every instance plays it) and keys computed from
the variants themselves: each step ends exactly on the variant whose values are the one before's with `to` laid
over (the primary default goes to the primary hover). Position, size, radius, opacity and fill are keyed; fills
stay bound to their colour variables. You type no value. What differs and can't animate (text colour, stroke,
words) is listed in `notes` and stays as in the start variant. A step takes `delay_ms` (a hold before it); step
length defaults to 300 ms with `ease_out`. The keys go in the main's default composition; `name` picks the main's
composition of that name (made when it has none, since a frame holds several: `"name": "Hover in"`). Without
`component`, `composition` names one variant main's composition (`"Hover in"`, or the main for its default).
- `keys_copy` (read) + `keys_paste` (`at_ms`) reuse a motion on other nodes.
Each operation is also a tool of the same name with `board`.

## Look (1 call)
`composition_frame_render` with `time_ms: [0, 1000, 2000]` returns one PNG per instant (default: start, middle,
end) and says which frames show the static design (`is_static_design`). `compositions: ["Button/Intro",
"Button/Hover", "Button/Outro"]` looks at several in one call, each at its own start, middle and end (12 pictures
at most). `timeline_read` lists layers with
`start_ms`, `end_ms` and keys (filter with `nodes`, `properties`; `include_keys: false` for a summary).

## Export (1 call)
`composition_export` with `formats`: `mp4`, `gif`, `png_sequence`, and for the web `webm` (VP9 with an alpha
channel) and `lottie` (JSON for lottie-web and other players). For a see-through animation give the frame no fill
(`design_apply` `{"op": "update", "node": "<the frame's name or id>", "fill": "none"}`) and no composition
`background`; MP4 and GIF show white there. Each file comes back with `has_alpha` and `notes`: what its format
can't carry (in Lottie, texts, icons and images are pictures inside the file; fill keys on them don't play).
`composition_list` shows the same notes for the composition's own format before any export. `frame_send_to_draft`
puts a playing card on the mood board.

## Markers, the work area and a render range
Mark instants by name, then use the names: `{"op": "marker_add", "name": "Intro end", "time_ms": 600}`
(`duration_ms` makes a span, `color`, `note`, `layer` puts it on a node's bar so it moves with it); `marker_update`
and `marker_delete` take `"marker": "Intro end"` (or its id). The work area is the stretch the app plays and loops:
`{"op": "work_area_set", "from_marker": "Intro end", "to_marker": "Loop end"}` (or `start_ms` / `end_ms`, a span
marker as `marker`, `clear: true`). A render renders the whole composition unless given a `range`:
`render_queue_add` / `render_queue_update` / `composition_export` take `"work_area"`,
`{"from_marker": "Intro end", "to_marker": "Loop end"}` or `{"start_ms": 600, "end_ms": 1800}`. A range is cut from
the timeline: one frame per frame from its start up to its end (1200 ms at 30 fps is 36 frames; the end frame too
only for a composition that plays once), so a looping GIF of the range loops seamlessly. A Lottie file of a range
starts at its start and carries the markers inside it (lottie-web plays a marker by name). `timeline_read` shows
`markers`, `work_area` and the `render_queue` with each item's range and frame count.
```json
{"board": B, "ops": [
 {"op": "marker_add", "name": "Intro end", "time_ms": 600},
 {"op": "marker_add", "name": "Loop end", "time_ms": 1800},
 {"op": "work_area_set", "from_marker": "Intro end", "to_marker": "Loop end"},
 {"op": "render_queue_add", "format": "gif", "range": {"from_marker": "Intro end", "to_marker": "Loop end"}}]}
```
then `render_queue_render`.

## The render queue
Each item starts from its composition's output (`composition_update` `format`, `scale`, `fixed_size`, `range`) and
may change them: `render_queue_update` takes `enabled` (the checkbox: `render_queue_render` skips unchecked items),
`fps` (1–240, `null` = the composition's), `quality` (`best`, `good`, `draft`), `fixed_size`
(`{"width": 1080, "height": 1080, "mode": "fit" | "crop"}` instead of `scale`, up to 4× with `scale: 4`),
`extra_formats` (more output modules, drawn once with the first: `["gif"]`), `folder` (inside the project, such as
`renders/ads`), `name` (a template: `{composition}-{size}`, also `{frame}`, `{format}`, `{width}`, `{height}`, `{fps}`
(the item's own), `{scale}`, `{date}`) and `overwrite` (`ask` default, `replace`, `rename` keeps both, `skip`). `render_queue_move`
(`id`, `before`) reorders; `render_queue_duplicate` copies items with their settings (how a done item renders again).
More formats: `mov` (ProRes 4444 with alpha, for video editors), `apng` and `webp` (animated, with alpha). Codec,
colour and alpha go in `settings` of `render_queue_add` / `render_queue_update`: `bitrate_kbps` and `keyframe_every`
(MP4, WebM), `gif_colors`, `gif_dither` (`bayer`, `floyd_steinberg`, `none`) and `loops` (GIF, APNG, WebP; 0 is
forever), `colour` (`srgb`, `display_p3`, `rec709`) and `range` (`limited`, `full`) for MP4, WebM and MOV, and `alpha`
(`false` paints the background instead of keeping transparency). `after` is what happens when it renders well:
`nothing`, `open_folder` (the app) or `import_to_draft` (the first video, GIF, APNG or WebP becomes a card on the
Draft board above, reported on the item as `draft_item`). A render whose ffmpeg lacks an encoder skips that format
with an `encoder_missing` note on its file. Save how an item renders with `render_template_save` (`name`, `item`,
`is_default`), start items from it with `template` on `render_queue_add` / `render_queue_update` (a default template
is used by every `render_queue_add`), list them in `timeline_read` and remove one with `render_template_delete`;
`render_template_default` (no `name`) goes back to the composition's output. `render_queue_log` reads an item's log
(dates, settings, files, warnings, errors) or clears it.
`render_queue_render` works on its own thread and answers with each item's state, frames, elapsed and estimated time
and files: for a long render call it with `wait_seconds: 0` and follow with `render_queue_status`;
`render_queue_pause` and `render_queue_stop` steer it. An `ask` item whose file exists says `needs_decision`: give
`on_exists` or set its `overwrite`.

## The timeline's gestures as operations
Every pointer gesture of the timeline is operations you can send: dragging keys is `keys_move` (`by_ms`), typing a
key's time is a `keys_move` by the difference, stretching a bar's end with Alt+drag is `keys_scale` (`factor`,
`anchor` the fixed end as a time) followed by `layer_timing_update` (`in_ms` or `out_ms`) in one `motion_apply`,
and dragging a layer row to reorder or nest it is `design_move`. The pointer snaps to frames and to the playhead,
keys, layer ends and markers; `time_grid_set` chooses the frame step (`{"frames": 5}`) or turns the grid off
(`"off"`). Operations never round: give the exact times you want.

## Shapes, gradients, trim, links and saved styles
- **Trim path** is three properties of a stroked path, rectangle, ellipse or polygon, per cent of its length:
  `trim_start` (0), `trim_end` (100) and `trim_offset` (0; wraps round a closed outline). Draw a line in:
  `keys_set` `trim_end` `[{"time_ms": 0, "value": 0}, {"time_ms": 800, "value": 100}]`. A fully trimmed outline hides
  the node.
- **Morph**: `shape_key_set` keys a node's shape (`points`, or `from` another node's design shape, or its own); two
  shape keys morph point by point, and different point counts are resampled to 64 points. `shape_keys_remove`.
- **Gradients**: `stops_key_set` keys the stops of the node's first visible gradient fill (`stops`: `[{"at": 0,
  "color": "#F25B02"}, {"at": 1, "color": "#B71A43"}]`); `gradient_angle` (degrees added to the design's angle) and
  `image_scale` (× the design's scale of the first image fill) are properties for `keys_set`. `stops_keys_remove`.
  The image fill has no position in the model, so only its scale animates.
- **Stroke**: `stroke_color` (a colour), `stroke_opacity` (× the stroke's opacity, 0–1) and `stroke_width` (pixels added
  to its weight) are properties for `keys_set`. They act on the node's first painted stroke (its own, else the bottom
  one of `paint_update` `strokes`); the Lottie export leaves them out and says so.
- **Links (pick whip)**: `link_set` makes `property` of `node` follow `source_property` of `source` × `multiplier` +
  `offset` (`{"node": "Shadow", "property": "opacity", "source": "Card", "source_property": "scale_x"}`). Loops are
  refused, a linked property takes no keys, and `link_remove` breaks the link leaving the value at `time_ms` as a
  key (`keep: false`: nothing). `timeline_read` lists a layer's `links`.
- **Saved styles**: `saved_style_save` turns a node's keys (`start_ms`/`end_ms`, `properties`) into a named style of
  the board; `saved_style_apply` puts it on nodes (`start_ms`, `stagger_ms`), `linked: true` keeps them following it:
  saving again with `replace: true` rewrites the keys of every linked layer. `saved_style_detach` stops following,
  `saved_style_delete` removes the style. `timeline_read` lists `saved_styles` and each layer's `style_links`.

Call `history_checkpoint` when the request is done: everything since the last one undoes as one step.
"##;
