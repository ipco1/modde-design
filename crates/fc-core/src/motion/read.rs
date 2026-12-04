//! What the timeline shows, as agents read it (`timeline_read`, `composition_list`, `keys_copy`): compositions,
//! their layers with names and paths, and keys in composition time with the easing of each segment.

use super::apply::{CopiedTrack, KeyInput, ValueInput};
use super::composition::{Composition, Key, KeyValue, Property, Repeat, TimeLayer};
use super::markers::{RenderRange, TimeSpan};
use super::easing::Easing;
use super::timing::EasingValue;
use super::target;
use crate::design_tree::spec::ColorValue;
use crate::design_tree::{self, NodeRef, find};
use crate::model::{Document, Id};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Most layers one read returns; the answer says when it was cut.
pub const MAX_READ_LAYERS: usize = 2_000;

/// Reads a board's compositions with their layers, tracks and keys (Motion: the timeline panel). Key times are
/// composition milliseconds; values are relative to the design (see `motion_apply`); `easing` is the segment
/// from a key to the next.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TimelineRead {
    pub board: BoardId,
    /// Only this composition: its name (`"Hover"`), its frame (the frame's default), or `"Frame/Name"`. Default:
    /// every one on the board.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// Only these nodes' layers (ids, paths such as `"Summary/*"`, or `"@key"`).
    #[serde(default)]
    pub nodes: Option<Vec<NodeRef>>,
    /// Only these properties' tracks.
    #[serde(default)]
    pub properties: Option<Vec<Property>>,
    /// Include every key. Default: on; off gives each layer's start, end and properties only.
    #[serde(default)]
    pub include_keys: Option<bool>,
}

/// Lists a board's compositions: id, frame, name, whether it is its frame's default, duration, fps, layer and key
/// counts, and the output section's format and resolution with what that format can't carry (Motion: the frames
/// browser and the Output section). A frame's compositions come together, its default first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionList {
    pub board: BoardId,
}

/// Copies one node's keys so `keys_paste` can put them on other nodes (Motion: Ctrl+C on keys). Nothing changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysCopy {
    pub board: BoardId,
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// The node to copy from (one).
    pub node: NodeRef,
    #[serde(default)]
    pub properties: Option<Vec<Property>>,
    /// Only keys at or after this composition time.
    #[serde(default)]
    pub start_ms: Option<f32>,
    /// Only keys at or before this composition time.
    #[serde(default)]
    pub end_ms: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TimelineView {
    pub compositions: Vec<CompositionView>,
    /// The board's render queue, in order, each item with the stretch it renders (only in `timeline_read`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub render_queue: Vec<QueueItemView>,
    /// The board's saved output templates (MO22.7), only in `timeline_read`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output_templates: Vec<super::output::OutputTemplate>,
    /// The template "Add to queue" starts from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_template: Option<String>,
    /// The board's saved animation styles (`saved_style_save`, MO15.4), in `timeline_read` and `composition_list`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saved_styles: Vec<super::saved_styles::SavedStyle>,
}

/// A render queue item as the render queue tab shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct QueueItemView {
    pub id: u64,
    /// The composition's frame.
    pub composition: Id,
    pub format: super::output::ExportFormat,
    pub scale: f32,
    pub range: RenderRange,
    /// The render checkbox (MO23.4.1).
    pub enabled: bool,
    /// The frame rate it renders at: its own (`fps_is_own`) or the composition's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fps_is_own: bool,
    pub quality: super::output::Quality,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_size: Option<super::output::FixedSize>,
    /// Every output module's format, the first one `format` (MO23.3).
    pub formats: Vec<super::output::ExportFormat>,
    /// The folder inside the project it writes to.
    pub folder: String,
    /// The file name template; none: the composition's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub overwrite: super::output::Overwrite,
    /// What the range means now ("Between markers Intro end → Loop end").
    pub range_label: String,
    /// The stretch it renders and its frame count, when it can render.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<usize>,
    /// Why it can't render (its composition or a marker is gone, no work area).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Its own motion blur choice; absent: it follows the composition's switch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_motion_blur: Option<bool>,
    /// Codec, colour and alpha settings (MO22.4.2, MO22.5, MO22.6).
    pub settings: super::output::EncodeSettings,
    /// What happens when it renders well (MO23.3.2).
    pub after: super::output::AfterRender,
}

/// A marker in composition time, as the ruler and the layer bars show it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MarkerView {
    pub id: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Composition time (a layer marker's moves with its layer).
    pub time_ms: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub duration_ms: f32,
    pub color: super::markers::MarkerColor,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// For a layer marker: its node and that node's layer path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionView {
    /// What tools and the render queue know it by (its frame's id for a frame's default made first).
    pub id: Id,
    pub frame: Id,
    pub name: String,
    /// Its frame's default composition (MO1.3.2): the one the frame opens with and the Draft card plays.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_default: bool,
    pub duration_ms: f32,
    pub fps: f32,
    /// Frames from 0 to the end.
    pub frame_count: u32,
    pub repeat: Repeat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    /// Preview speed in the Motion viewer; absent: real time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f32>,
    /// The poster frame's instant; absent: the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poster_ms: Option<f32>,
    pub layer_count: usize,
    pub key_count: usize,
    /// Left out of `composition_list`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<LayerView>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_cut: bool,
    /// For a main component's composition (a component's animation): how many instances on the board play it.
    #[serde(default, skip_serializing_if = "is_no_count")]
    pub instance_count: usize,
    /// The instances inside this composition's frame that play their main's animation, read-only here: the keys
    /// live on the main (left out of `composition_list`). A nested composition (`composition_nest`) is one of
    /// these, with its bar (`in_ms`, `out_ms`); the instances inside it follow, at its time, their paths under its
    /// name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instances: Vec<InstancePlayView>,
    /// Composition and layer markers, in time order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<MarkerView>,
    /// The stretch playback stays in and a `"work_area"` render draws; absent: the whole composition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub work_area: Option<TimeSpan>,
    /// Where the app puts keys dragged with the pointer (`time_grid_set`); absent: on every frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_grid: Option<super::snap::TimeGrid>,
    /// The output section (only in `composition_list`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<OutputView>,
    /// Its motion blur switch and shutter (`composition_update`); absent while they are the defaults.
    #[serde(default, skip_serializing_if = "super::blur::MotionBlur::is_default")]
    pub motion_blur: super::blur::MotionBlur,
}

/// How the composition exports by default, and what that format won't carry (spec MO22.4.1), as the Output
/// section lists it before an export.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct OutputView {
    pub format: super::output::ExportFormat,
    pub scale: f32,
    /// Whether that format keeps transparency.
    pub has_alpha: bool,
    /// An exact size instead of `scale` (MO22.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_size: Option<super::output::FixedSize>,
    /// What a render draws by default (MO22.1).
    pub range: RenderRange,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<super::output::CompatibilityNote>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_no_count(count: &usize) -> bool {
    *count == 0
}

/// An instance that plays its main component's animation in a composition.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InstancePlayView {
    pub node: Id,
    pub name: String,
    pub path: String,
    /// The main component whose composition it plays.
    pub main: Id,
    /// That composition's name (the animation's name, such as "Hover"): the main's default, or the one its layer
    /// picks.
    pub animation: String,
    /// When it plays here, in composition time: the instance layer's offset, then the main's length or the
    /// instance's own (`has_own_duration`).
    pub start_ms: f32,
    pub end_ms: f32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_own_duration: bool,
    /// Its bar in this composition: shown from `in_ms` until `out_ms` (a nested composition's trims).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_ms: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_ms: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayerView {
    pub node: Id,
    pub name: String,
    /// The layer names from the top down, which every Motion tool takes as a node.
    pub path: String,
    /// The first key, in composition time (else the in point, else 0).
    pub start_ms: f32,
    /// The last key (else the out point, else the end).
    pub end_ms: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset_ms: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_ms: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub out_ms: Option<f32>,
    /// The animated properties (with `include_keys` off).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<TrackView>,
    /// It turns to face where its motion path heads (`layer_update`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub orient_along_path: bool,
    /// Its motion blur switch (`layer_update`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub has_motion_blur: bool,
    /// Preserve transparency (`layer_update`): drawn only where the layers below are.
    #[serde(default, skip_serializing_if = "is_false")]
    pub preserve_transparency: bool,
    /// Its track matte (`layer_update`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matte: Option<MatteView>,
    /// The node it follows (`layer_update`'s `parent`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<NodeView>,
    /// Its still anchor, pixels from the node's centre (`layer_anchor_set`); left out at the centre.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub anchor_x: f32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub anchor_y: f32,
    /// The pairs shown as two rows, X and Y (`layer_update`'s `separated_dimensions`); the others are one row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub separated_dimensions: Vec<super::composition::DimensionPair>,
    /// Composition times of its shape keys (`shape_key_set`, MO17.1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shape_key_times: Vec<f32>,
    /// Composition times of its gradient stop keys (`stops_key_set`, MO17.4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stop_key_times: Vec<f32>,
    /// The properties that follow another layer's (`link_set`, MO19.1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LinkView>,
    /// The saved styles it follows (`saved_style_apply` with `linked`, MO15.3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style_links: Vec<super::saved_styles::StyleLink>,
}

/// A property that follows another: `property = source_property of source × multiplier + offset`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkView {
    pub property: Property,
    pub source: NodeView,
    pub source_property: Property,
    pub multiplier: f32,
    pub offset: f32,
}

/// A layer's track matte, its source named as tools take it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MatteView {
    pub source: NodeView,
    pub mode: super::composition::MatteMode,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_source_shown: bool,
}

/// A node another layer points at: its id and its path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeView {
    pub node: Id,
    pub path: String,
}

fn node_view(doc: &Document, node: Id) -> NodeView {
    NodeView { node, path: find::path_of(doc, node).unwrap_or_default() }
}

fn is_zero(value: &f32) -> bool {
    *value == 0.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TrackView {
    pub property: Property,
    pub keys: Vec<KeyInput>,
}

/// What `keys_copy` gives: tracks whose key times count from the first copied key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CopiedKeys {
    pub tracks: Vec<CopiedTrack>,
}

/// The timeline `read` asks for.
pub fn timeline(doc: &Document, read: &TimelineRead) -> Result<TimelineView, String> {
    let compositions = chosen(doc, &read.composition)?;
    let mut views = Vec::new();
    for composition in compositions {
        let wanted: Option<HashSet<Id>> = match &read.nodes {
            Some(references) => Some(target::nodes(doc, composition.frame, references)?.into_iter().collect()),
            None => None,
        };
        let mut view = summary(doc, composition);
        view.instances = instance_views(doc, composition);
        for layer in &composition.layers {
            let is_wanted = wanted.as_ref().is_none_or(|wanted| wanted.contains(&layer.node));
            if !is_wanted || doc.item(layer.node).is_none() {
                continue;
            }
            if view.layers.len() >= MAX_READ_LAYERS {
                view.is_cut = true;
                break;
            }
            view.layers.push(layer_view(doc, composition, layer, read));
        }
        views.push(view);
    }
    Ok(TimelineView {
        compositions: views,
        render_queue: queue_views(doc),
        output_templates: doc.timeline.output_templates.clone(),
        default_template: doc.timeline.default_template.clone(),
        saved_styles: doc.timeline.saved_styles.clone(),
    })
}

/// The board's render queue with what each item renders.
pub fn queue_views(doc: &Document) -> Vec<QueueItemView> {
    doc.timeline
        .render_queue
        .iter()
        .map(|item| {
            let composition = doc.timeline.composition_by_id(item.composition);
            let span = match composition {
                Some(composition) => item.range.span(composition).map(|span| (span, composition)),
                None => Err("the composition is missing".to_owned()),
            };
            let (start_ms, end_ms, frames, error) = match span {
                Ok((span, composition)) => {
                    let frames = super::markers::frame_times(composition, span, composition.fps).len();
                    (Some(round(span.start_ms)), Some(round(span.end_ms)), Some(frames), None)
                }
                Err(error) => (None, None, None, Some(error)),
            };
            QueueItemView {
                id: item.id,
                composition: item.composition,
                format: item.format,
                scale: item.scale,
                range: item.range,
                enabled: item.enabled,
                fps: item.fps.or(composition.map(|composition| composition.fps)),
                fps_is_own: item.fps.is_some(),
                quality: item.quality,
                fixed_size: item.fixed_size,
                formats: item.formats(),
                folder: item.folder_or_default().to_owned(),
                name: item.name.clone(),
                overwrite: item.overwrite,
                range_label: item.range.label(composition),
                start_ms,
                end_ms,
                frames,
                error,
                has_motion_blur: item.has_motion_blur,
                settings: item.settings,
                after: item.after,
            }
        })
        .collect()
}

/// Every composition on the board, without layers.
pub fn list(doc: &Document) -> TimelineView {
    TimelineView {
        compositions: doc
            .timeline
            .compositions
            .iter()
            .map(|composition| {
                let format = composition.output.format;
                let output = OutputView {
                    format,
                    scale: composition.output.scale,
                    has_alpha: format.has_alpha(),
                    fixed_size: composition.output.fixed_size,
                    range: composition.output.range,
                    notes: super::output::compatibility(doc, composition, format),
                };
                CompositionView { output: Some(output), ..summary(doc, composition) }
            })
            .collect(),
        render_queue: Vec::new(),
        output_templates: Vec::new(),
        default_template: None,
        saved_styles: doc.timeline.saved_styles.clone(),
    }
}

fn chosen<'a>(doc: &'a Document, reference: &Option<NodeRef>) -> Result<Vec<&'a Composition>, String> {
    let Some(reference) = reference else { return Ok(doc.timeline.compositions.iter().collect()) };
    let index = target::composition(doc, &doc.timeline.compositions, reference)?;
    Ok(vec![&doc.timeline.compositions[index]])
}

/// The instances of animated components inside `composition`, as `timeline_read` lists them.
fn instance_views(doc: &Document, composition: &Composition) -> Vec<InstancePlayView> {
    super::instances::plays(doc, composition)
        .into_iter()
        .take(MAX_READ_LAYERS)
        .map(|play| InstancePlayView {
            node: play.instance,
            name: doc.item(play.instance).map(|item| item.name.clone()).unwrap_or_default(),
            path: find::path_of(doc, play.instance).unwrap_or_default(),
            main: play.main,
            animation: doc.timeline.composition_by_id(play.composition).map(|main| main.name.clone()).unwrap_or_default(),
            start_ms: round(play.start_ms),
            end_ms: round(play.start_ms + play.duration_ms),
            has_own_duration: play.has_own_duration,
            in_ms: composition.layer(play.instance).and_then(|layer| layer.in_ms).map(round),
            out_ms: composition.layer(play.instance).and_then(|layer| layer.out_ms).map(round),
        })
        .collect()
}

fn summary(doc: &Document, composition: &Composition) -> CompositionView {
    let is_main = doc.item(composition.frame).is_some_and(crate::components::is_main);
    let is_default = doc.timeline.composition(composition.frame).is_some_and(|first| first.id() == composition.id());
    CompositionView {
        id: composition.id(),
        frame: composition.frame,
        name: composition.name.clone(),
        is_default,
        duration_ms: composition.duration_ms,
        fps: composition.fps,
        frame_count: composition.frame_count(),
        repeat: composition.repeat,
        background: composition.background.map(design_tree::hex),
        speed: if composition.speed == 1.0 { None } else { Some(composition.speed) },
        poster_ms: if composition.poster_ms == 0.0 { None } else { Some(round(composition.poster_ms)) },
        layer_count: composition.layers.len(),
        key_count: composition.layers.iter().map(TimeLayer::key_count).sum(),
        layers: Vec::new(),
        is_cut: false,
        instance_count: if is_main { super::instances::instance_count(doc, composition.frame) } else { 0 },
        instances: Vec::new(),
        markers: marker_views(doc, composition),
        work_area: composition.work_area.map(|_| composition.play_span()),
        time_grid: Some(composition.time_grid).filter(|grid| !grid.is_default()),
        output: None,
        motion_blur: composition.motion_blur,
    }
}

/// The composition's markers in composition time order.
fn marker_views(doc: &Document, composition: &Composition) -> Vec<MarkerView> {
    let mut views: Vec<MarkerView> = composition
        .markers
        .iter()
        .map(|marker| MarkerView {
            id: marker.id,
            name: marker.name.clone(),
            time_ms: round(composition.marker_time_ms(marker)),
            duration_ms: round(marker.duration_ms),
            color: marker.color,
            note: marker.note.clone(),
            layer: marker.layer,
            layer_path: marker.layer.and_then(|node| find::path_of(doc, node)),
        })
        .collect();
    views.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms).then(a.id.cmp(&b.id)));
    views
}

fn layer_view(doc: &Document, composition: &Composition, layer: &TimeLayer, read: &TimelineRead) -> LayerView {
    let is_wanted = |property: Property| {
        read.properties.as_ref().is_none_or(|wanted| wanted.iter().any(|name| name.covers(property)))
    };
    let tracks: Vec<_> = layer.tracks.iter().filter(|track| is_wanted(track.property)).collect();
    let include_keys = read.include_keys.unwrap_or(true);
    LayerView {
        node: layer.node,
        name: doc.item(layer.node).map(|item| item.name.clone()).unwrap_or_default(),
        path: find::path_of(doc, layer.node).unwrap_or_default(),
        start_ms: round(layer.start_ms()),
        end_ms: round(layer.end_ms(composition.duration_ms)),
        offset_ms: round(layer.offset_ms),
        in_ms: layer.in_ms,
        out_ms: layer.out_ms,
        properties: if include_keys { Vec::new() } else { tracks.iter().map(|track| track.property).collect() },
        tracks: if include_keys {
            tracks
                .iter()
                .map(|track| TrackView { property: track.property, keys: key_views(&track.keys, layer.offset_ms) })
                .collect()
        } else {
            Vec::new()
        },
        orient_along_path: layer.orient_along_path,
        has_motion_blur: layer.has_motion_blur,
        preserve_transparency: layer.preserve_transparency,
        matte: layer.matte.map(|matte| MatteView {
            source: node_view(doc, matte.source),
            mode: matte.mode,
            is_source_shown: matte.is_source_shown,
        }),
        parent: layer.parent.map(|parent| node_view(doc, parent)),
        anchor_x: layer.anchor_x,
        anchor_y: layer.anchor_y,
        shape_key_times: layer.shape_keys.iter().map(|key| round(key.time_ms + layer.offset_ms)).collect(),
        stop_key_times: layer.stop_keys.iter().map(|key| round(key.time_ms + layer.offset_ms)).collect(),
        links: layer
            .links
            .iter()
            .map(|link| LinkView {
                property: link.property,
                source: node_view(doc, link.source),
                source_property: link.source_property,
                multiplier: link.multiplier,
                offset: link.offset,
            })
            .collect(),
        style_links: layer.style_links.clone(),
        separated_dimensions: layer.separated.clone(),
    }
}

/// Keys as agents write them, `offset_ms` later; the last key has no easing.
pub(crate) fn key_views(keys: &[Key], offset_ms: f32) -> Vec<KeyInput> {
    keys.iter()
        .enumerate()
        .map(|(index, key)| KeyInput {
            time_ms: round(key.time_ms + offset_ms),
            value: value_view(key),
            easing: keys.get(index + 1).map(|next| easing_view(key, next)),
            length_ms: key.length_variable.as_ref().map(|name| format!("${name}")),
            path_in: key.path_in.map(round_value),
            path_out: key.path_out.map(round_value),
        })
        .collect()
}

/// A segment's easing as agents write it: the variable it follows (`"$smooth"`), else its curve.
fn easing_view(key: &Key, next: &Key) -> EasingValue {
    match &key.easing_variable {
        Some(name) => EasingValue::Variable(format!("${name}")),
        None => EasingValue::Easing(Easing::of_sides(key.ease_out, next.ease_in)),
    }
}

/// A key's value as agents write it: a number, a `#hex` colour, or the `$variable` a fill key names.
fn value_view(key: &Key) -> ValueInput {
    if let Some(variable) = &key.variable {
        return ValueInput::Color(ColorValue::Text(format!("${variable}")));
    }
    match key.value {
        KeyValue::Number(number) => ValueInput::Number(round_value(number)),
        KeyValue::Color(color) => ValueInput::Color(ColorValue::Text(design_tree::hex(color))),
    }
}

/// Four decimals of a key's number, so float noise doesn't fill the answer.
fn round_value(number: f32) -> f32 {
    (number * 10_000.0).round() / 10_000.0
}

/// Two decimals of a millisecond, so float noise doesn't fill the answer.
fn round(time_ms: f32) -> f32 {
    (time_ms * 100.0).round() / 100.0
}

/// The keys `copy` asks for, timed from the first one.
pub fn copy(doc: &Document, copy: &KeysCopy) -> Result<CopiedKeys, String> {
    let compositions = match &copy.composition {
        Some(_) => chosen(doc, &copy.composition)?,
        None => doc.timeline.compositions.iter().collect(),
    };
    let mut found = None;
    for composition in compositions {
        let Ok(nodes) = target::nodes(doc, composition.frame, std::slice::from_ref(&copy.node)) else { continue };
        if let [node] = nodes.as_slice() {
            found = composition.layer(*node);
            break;
        }
        return Err("`node` names several nodes; copy from one".into());
    }
    let Some(layer) = found else { return Err("that node has no keys in a composition".into()) };
    let is_in_range = |time_ms: f32| {
        copy.start_ms.is_none_or(|start| time_ms >= start) && copy.end_ms.is_none_or(|end| time_ms <= end)
    };
    let mut tracks: Vec<CopiedTrack> = Vec::new();
    for track in &layer.tracks {
        let is_wanted =
            copy.properties.as_ref().is_none_or(|wanted| wanted.iter().any(|name| name.covers(track.property)));
        let keys: Vec<Key> =
            track.keys.iter().filter(|key| is_in_range(key.time_ms + layer.offset_ms)).cloned().collect();
        if is_wanted && !keys.is_empty() {
            tracks.push(CopiedTrack { property: track.property, keys: key_views(&keys, layer.offset_ms) });
        }
    }
    let first = tracks.iter().flat_map(|track| track.keys.iter().map(|key| key.time_ms)).fold(f32::INFINITY, f32::min);
    for key in tracks.iter_mut().flat_map(|track| track.keys.iter_mut()) {
        key.time_ms = round(key.time_ms - first);
    }
    if tracks.is_empty() {
        return Err("no keys to copy there".into());
    }
    Ok(CopiedKeys { tracks })
}
