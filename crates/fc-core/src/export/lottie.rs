//! Lottie export (spec MO22.4): a composition as a Lottie JSON file that web and app players (lottie-web and the
//! others) play, with transparency wherever the composition has no background and nothing is drawn.
//!
//! **Motion is baked, not translated.** The file's frames are sampled from the evaluator (`poses.rs`): each layer's
//! position, rotation, scale, opacity, size, corner radius and fill get one key per frame where they change, and
//! keys on a straight line are dropped (`bake.rs`). So every easing, and anything else that changes how a frame
//! looks at an instant, plays the same in the file without the exporter knowing about it.
//!
//! **What maps** (`tree.rs` decides, `layers.rs` writes):
//! - rectangles and frames (with their corner radius), ellipses, polygons and stars, pen paths: shape layers with
//!   their solid fills (stacked), fill keys and a centred stroke (caps, joins, dashes); blend modes;
//! - a frame that clips its content, and a mask group: masks on the layers inside;
//! - a frame or group that fades: a precomposition, so its content fades as one picture as in Motion;
//! - track mattes: Lottie's `tt` / `td`, when the source is one shape or picture (`mattes.rs`);
//! - parents and orientation along a path: baked into each layer's placement like any other motion;
//! - texts, icons, images (a GIF's first frame) and shapes with gradients, image fills, effects or an inside or
//!   outside stroke: pictures inside the file (PNG), drawn by the caller from [`crate::export::svg::item_picture`],
//!   moved, turned, scaled and faded like any layer. Fill and corner keys on them don't play.
//! - left out: videos and cards with no picture.
//!
//! [`check`] lists those notes before an export, from the same decisions; [`export`] returns them with the file.
//! This module only builds JSON: drawing the pictures is the caller's (`fc-render`), and so is writing the file.

mod bake;
mod format;
mod geometry;
mod layers;
mod mattes;
mod poses;
mod tree;

use crate::command::CommandError;
use crate::export::svg::{self, ItemPicture};
use crate::model::{Document, Id};
use crate::motion::composition::{Composition, Property, Repeat};
use crate::motion::markers::TimeSpan;
use crate::motion::output::{CompatibilityNote, NoteTopic};
use std::collections::{BTreeMap, HashMap};
use tree::{Drawing, PictureKind, Tree};

/// Most node-frames one export samples (nodes × frames): 500 nodes over 66 s at 60 fps. Every sample keeps a
/// node's pose until the keys are baked, about 50 bytes each, so the cap holds an export near 100 MB.
// ponytail: samples are kept whole before baking; bake while sampling if longer exports are needed.
pub const MAX_SAMPLES: usize = 2_000_000;

/// A Lottie file and what it couldn't carry.
#[derive(Clone, Debug)]
pub struct LottieExport {
    pub json: String,
    pub notes: Vec<CompatibilityNote>,
    /// Frames in the file and layers drawn (shapes and pictures, inside precompositions too).
    pub frame_count: u32,
    pub layer_count: usize,
    /// Pictures embedded (the same picture used twice is embedded once).
    pub picture_count: usize,
}

/// The Lottie file of composition `composition` (`Composition::id`; a frame's id names its default). `read_asset`
/// gives image files (asset id → bytes);
/// `draw_picture` turns an item's SVG picture into PNG bytes (its size is the picture's in world units; the
/// caller picks the pixel density). An item whose picture can't be drawn is left out and noted.
pub fn export(
    doc: &Document,
    composition: Id,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    draw_picture: &mut dyn FnMut(&ItemPicture) -> Result<Vec<u8>, String>,
) -> Result<LottieExport, CommandError> {
    export_range(doc, composition, None, read_asset, draw_picture)
}

/// The Lottie file of the stretch `span` of composition `composition` (`Composition::id`; `None`: all of it,
/// MO23.2): the file's frame 0 is the span's start and it ends at the span's end. The composition markers inside the
/// span become the file's `markers` (name, frame and duration in frames), which players such as lottie-web play by
/// name.
pub fn export_range(
    doc: &Document,
    composition: Id,
    span: Option<TimeSpan>,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    draw_picture: &mut dyn FnMut(&ItemPicture) -> Result<Vec<u8>, String>,
) -> Result<LottieExport, CommandError> {
    let Some(composition) = doc.timeline.composition_by_id(composition) else {
        let message = format!("{composition} names no composition; make one with composition_create");
        return Err(CommandError(message));
    };
    let frame = composition.frame;
    if !crate::projection::Scopes::new(doc).selected_roots(doc, &[frame]).is_empty() {
        return Err(CommandError("Lottie does not support Design 3D projection; render a Design PNG instead".into()));
    }
    let span = span.unwrap_or(TimeSpan { start_ms: 0.0, end_ms: composition.duration_ms });
    let Some(root) = doc.item(frame) else { return Err(CommandError(format!("frame {frame} is gone"))) };
    let Some(tree) = Tree::new(doc, frame) else { return Err(CommandError(format!("frame {frame} is gone"))) };
    let times = poses::frame_times(composition, span);
    let samples = tree.nodes.len().saturating_mul(times.len());
    if samples > MAX_SAMPLES {
        return Err(CommandError(format!(
            "a Lottie export samples at most {MAX_SAMPLES} layer-frames; this one needs {samples} (shorten it or \
             lower its fps)"
        )));
    }
    let area = root.transform.aabb();
    let size = area.max - area.min;
    let poses = poses::sample(doc, composition, &tree, &times, area);
    let file_mattes = mattes::FileMattes::new(&tree, &crate::motion::evaluate::mattes(doc, composition));
    let mut notes = check_tree(&tree, composition, &file_mattes);
    let mut assets = Vec::new();
    let pictures = draw_pictures(&tree, read_asset, draw_picture, &mut assets, &mut notes);
    let width = size.x.round().max(1.0) as u32;
    let height = size.y.round().max(1.0) as u32;
    let last_frame = times.len().saturating_sub(1) as f32;
    let context = layers::Context {
        tree: &tree,
        poses: &poses,
        pictures: &pictures,
        mattes: &file_mattes,
        last_frame,
        width,
        height,
    };
    let (mut top, precompositions) = context.layers();
    if let Some(background) = composition.background {
        let index = u32::try_from(top.len() + 1).unwrap_or(u32::MAX);
        top.push(context.background(background, index));
    }
    let picture_count = assets.len();
    assets.extend(precompositions);
    let layer_count = tree.nodes.iter().filter(|node| layers::is_drawn(&node.drawing)).count();
    let animation = format::Animation {
        v: format::VERSION,
        fr: composition.fps,
        ip: 0.0,
        op: last_frame,
        w: width,
        h: height,
        nm: composition.name.clone(),
        ddd: 0,
        assets,
        layers: top,
        markers: file_markers(composition, span),
        meta: format::Meta { g: "Frankencanvas" },
    };
    let json = serde_json::to_string(&animation).expect("a Lottie animation is always serializable");
    let frame_count = u32::try_from(times.len().saturating_sub(1)).unwrap_or(u32::MAX);
    Ok(LottieExport { json, notes, frame_count, layer_count, picture_count })
}

/// The composition markers inside `span`, in frames of the file (its frame 0 is the span's start), in time order.
fn file_markers(composition: &Composition, span: TimeSpan) -> Vec<format::Marker> {
    let frame_ms = composition.frame_ms();
    let mut markers: Vec<(f32, &crate::motion::markers::Marker)> = composition
        .markers
        .iter()
        .filter(|marker| marker.layer.is_none())
        .map(|marker| (composition.marker_time_ms(marker), marker))
        .filter(|(time_ms, _)| *time_ms >= span.start_ms && *time_ms <= span.end_ms)
        .collect();
    markers.sort_by(|a, b| a.0.total_cmp(&b.0));
    markers
        .into_iter()
        .map(|(time_ms, marker)| format::Marker {
            tm: ((time_ms - span.start_ms) / frame_ms).round(),
            cm: marker.name.clone(),
            dr: (marker.duration_ms / frame_ms).round(),
        })
        .collect()
}

/// What a Lottie export of `composition` won't carry as Motion shows it (MO22.4.1), without drawing anything.
pub fn check(doc: &Document, composition: &Composition) -> Vec<CompatibilityNote> {
    match Tree::new(doc, composition.frame) {
        Some(tree) => {
            let file_mattes = mattes::FileMattes::new(&tree, &crate::motion::evaluate::mattes(doc, composition));
            check_tree(&tree, composition, &file_mattes)
        }
        None => Vec::new(),
    }
}

fn check_tree(tree: &Tree<'_>, composition: &Composition, file_mattes: &mattes::FileMattes) -> Vec<CompatibilityNote> {
    let mut by_kind: BTreeMap<NoteTopic, Vec<Id>> = BTreeMap::new();
    let mut left_out: BTreeMap<String, Vec<Id>> = BTreeMap::new();
    let mut has_gif = false;
    for node in &tree.nodes {
        let topic = match &node.drawing {
            Drawing::Picture(PictureKind::Text) => NoteTopic::TextAsPicture,
            Drawing::Picture(PictureKind::Icon) => NoteTopic::IconAsPicture,
            Drawing::Picture(PictureKind::Image) => NoteTopic::ImageAsPicture,
            Drawing::Picture(PictureKind::Gif) => {
                has_gif = true;
                NoteTopic::ImageAsPicture
            }
            Drawing::Picture(PictureKind::Paint) => NoteTopic::PaintAsPicture,
            Drawing::LeftOut(reason) => {
                left_out.entry(reason.clone()).or_default().push(node.item.id);
                continue;
            }
            Drawing::Vector(_) | Drawing::Nothing | Drawing::MaskShape => continue,
        };
        by_kind.entry(topic).or_default().push(node.item.id);
    }
    let keyed = keys_on_pictures(tree, composition);
    if !keyed.is_empty() {
        by_kind.insert(NoteTopic::KeysOnPicture, keyed);
    }
    let mut notes: Vec<CompatibilityNote> =
        by_kind.into_iter().map(|(topic, items)| note(topic, &items, has_gif)).collect();
    for (reason, items) in left_out {
        notes.push(CompatibilityNote::about(NoteTopic::LeftOut, format!("Left out: {reason}."), &items));
    }
    if !file_mattes.left_out.is_empty() {
        let count = file_mattes.left_out.len();
        let text = format!(
            "{count} layers show without their track matte: Lottie's matte is one layer, and their source holds \
             other layers or isn't drawn as one shape."
        );
        notes.push(CompatibilityNote::about(NoteTopic::MatteLeftOut, text, &file_mattes.left_out));
    }
    if composition.repeat == Repeat::Once {
        notes.push(CompatibilityNote::whole(
            NoteTopic::PlaysOnce,
            "A Lottie file doesn't say how often it plays: players loop it unless the page asks for one play \
             (lottie-web: `loop: false`).",
        ));
    }
    notes
}

fn note(topic: NoteTopic, items: &[Id], has_gif: bool) -> CompatibilityNote {
    let count = items.len();
    let text = match topic {
        NoteTopic::TextAsPicture => format!(
            "{count} text layers are pictures inside the file: they look and move the same, but a Lottie editor \
             can't edit their words and they blur past twice their size."
        ),
        NoteTopic::IconAsPicture => format!("{count} icons are pictures inside the file."),
        NoteTopic::ImageAsPicture if has_gif => {
            format!("{count} images are pictures inside the file; a GIF shows its first frame only.")
        }
        NoteTopic::ImageAsPicture => format!("{count} images are pictures inside the file."),
        NoteTopic::PaintAsPicture => format!(
            "{count} layers with gradients, image fills, shadows, blur or an inside or outside stroke are \
             pictures inside the file (Lottie shapes can't paint them)."
        ),
        NoteTopic::KeysOnPicture => {
            format!("Fill and corner radius keys on {count} layers drawn as pictures don't play; they move and fade.")
        }
        NoteTopic::NoTransparency
        | NoteTopic::SafariTransparency
        | NoteTopic::LeftOut
        | NoteTopic::PlaysOnce
        | NoteTopic::MatteLeftOut
        | NoteTopic::MotionBlurLeftOut
        | NoteTopic::ColourNotTagged
        | NoteTopic::EncoderMissing
        | NoteTopic::PreserveTransparencyLeftOut => String::new(),
    };
    CompatibilityNote::about(topic, text, items)
}

/// Picture layers (icons and shapes) that have fill or corner keys, which a picture can't play. A text's fill
/// keys change nothing in Motion either, so they aren't listed.
fn keys_on_pictures(tree: &Tree<'_>, composition: &Composition) -> Vec<Id> {
    let keyed: HashMap<Id, bool> = composition
        .layers
        .iter()
        .map(|layer| {
            // Trim, gradient and image keys and shape and stop keys change the picture too (MO17).
            let has_paint_keys = !layer.shape_keys.is_empty()
                || !layer.stop_keys.is_empty()
                || layer.tracks.iter().any(|track| {
                    let is_paint = matches!(
                        track.property,
                        Property::Fill
                            | Property::Radius
                            | Property::TrimStart
                            | Property::TrimEnd
                            | Property::TrimOffset
                            | Property::GradientAngle
                            | Property::ImageScale
                            | Property::StrokeColor
                            | Property::StrokeOpacity
                            | Property::StrokeWidth
                    );
                    is_paint && !track.keys.is_empty()
                });
            (layer.node, has_paint_keys)
        })
        .collect();
    tree.nodes
        .iter()
        .filter(|node| matches!(node.drawing, Drawing::Picture(PictureKind::Icon | PictureKind::Paint)))
        .filter(|node| keyed.get(&node.item.id).copied().unwrap_or(false))
        .map(|node| node.item.id)
        .collect()
}

/// Draws every picture layer once (the same picture twice is one asset), adding the assets; a picture that can't
/// be drawn becomes a left-out note.
fn draw_pictures(
    tree: &Tree<'_>,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    draw_picture: &mut dyn FnMut(&ItemPicture) -> Result<Vec<u8>, String>,
    assets: &mut Vec<format::Asset>,
    notes: &mut Vec<CompatibilityNote>,
) -> HashMap<usize, layers::Picture> {
    let mut pictures = HashMap::new();
    let mut by_svg: HashMap<String, layers::Picture> = HashMap::new();
    let mut failed: BTreeMap<String, Vec<Id>> = BTreeMap::new();
    for (index, node) in tree.nodes.iter().enumerate() {
        if !matches!(node.drawing, Drawing::Picture(_)) {
            continue;
        }
        let drawn = svg::item_picture(node.item, read_asset).and_then(|picture| {
            if let Some(known) = by_svg.get(&picture.svg) {
                return Ok(known.clone());
            }
            let png = draw_picture(&picture)?;
            let asset = layers::Picture {
                asset: format!("image_{}", by_svg.len()),
                width: picture.size.x as u32,
                height: picture.size.y as u32,
            };
            assets.push(format::Asset::Image(format::ImageAsset {
                id: asset.asset.clone(),
                w: asset.width,
                h: asset.height,
                u: "",
                p: format!("data:image/png;base64,{}", svg::base64(&png)),
                e: 1,
            }));
            by_svg.insert(picture.svg, asset.clone());
            Ok(asset)
        });
        match drawn {
            Ok(picture) => {
                pictures.insert(index, picture);
            }
            Err(reason) => failed.entry(reason).or_default().push(node.item.id),
        }
    }
    for (reason, items) in failed {
        notes.push(CompatibilityNote::about(NoteTopic::LeftOut, format!("Left out: {reason}."), &items));
    }
    pictures
}

#[cfg(test)]
mod tests;
