//! The Lottie layers of a sampled tree.
//!
//! - **Placement.** Every layer carries its node's placement in the file's space (position, rotation, scale)
//!   baked per frame; nothing is parented, so what moves a node's content (a frame moving its children) is
//!   already in each child's samples.
//! - **Opacity.** A node that fades (its opacity is below 1 or it is hidden at some frame) and has content becomes
//!   a precomposition: its own layers and its content's, faded as one picture by the precomposition layer, as a
//!   frame's `<g opacity>` fades its content. Other nodes multiply their ancestors' opacity into their own.
//! - **Clips.** A clipping frame or a mask group puts a mask on every layer drawn inside it, its outline carried
//!   into that layer's space at each frame (still when they move together).
//! - **Track mattes.** A matte layer (`td`) right above each matted layer (`tt`); a matted node with content is a
//!   precomposition so the matte covers it whole (`mattes.rs`).
//! - **Paint order.** The tree's order is bottom first; Lottie lists the top layer first.

use super::bake::{self, Samples, Shape};
use super::format::{self, Asset, Layer, Mask, Property, ShapeItem};
use super::geometry::{self, Affine};
use super::poses::{Pose, Poses};
use super::tree::{Clip, Drawing, Node, Outline, Tree};
use crate::math::V2;
use crate::model::{ItemKind, Rgba};
use crate::paint::{FillKind, StrokeCap, StrokeJoin, StrokeLayer};
use std::collections::HashMap;

/// Differences smaller than these are the same value: a hundredth of a pixel or a degree, a hundredth of a
/// percent, a thousandth of a colour channel.
const PLACE_TOLERANCE: f64 = 0.01;
const COLOR_TOLERANCE: f64 = 0.001;
/// How far (world units) the composition's frame may sit from the file's centre and still be the file's box.
const FILE_BOX_SLACK: f32 = 0.5;
/// A stroke's miter limit (SVG's default).
const MITER_LIMIT: f32 = 4.0;

/// A picture a layer shows: its asset id and size (world units).
#[derive(Clone, Debug)]
pub(super) struct Picture {
    pub asset: String,
    pub width: u32,
    pub height: u32,
}

/// Everything the layers need.
pub(super) struct Context<'t, 'a> {
    pub tree: &'t Tree<'a>,
    pub poses: &'t Poses,
    /// The picture of each node drawn as one, by node index.
    pub pictures: &'t HashMap<usize, Picture>,
    pub mattes: &'t super::mattes::FileMattes,
    /// Frames in the file (the last sampled frame's number).
    pub last_frame: f32,
    /// The file's size.
    pub width: u32,
    pub height: u32,
}

/// What goes into one layer list (the file's, or a precomposition's).
enum Entry {
    Drawn(usize),
    Precomposition(usize),
}

impl Context<'_, '_> {
    /// The file's layers (top first) and the precomposition assets they use.
    pub fn layers(&self) -> (Vec<Layer>, Vec<Asset>) {
        let fades: Vec<bool> = (0..self.tree.nodes.len())
            .map(|node| {
                let is_matted = self.mattes.by_target.contains_key(&node);
                self.tree.nodes[node].has_children && (is_matted || self.poses.fades(node))
            })
            .collect();
        let container = |node: Option<usize>| -> Option<usize> {
            let mut current = node;
            while let Some(index) = current {
                if fades[index] {
                    return Some(index);
                }
                current = self.tree.nodes[index].parent;
            }
            None
        };
        // Each list in paint order, keyed by the fading node it belongs to (`None`: the file itself).
        let mut lists: Vec<(Option<usize>, Vec<Entry>)> = vec![(None, Vec::new())];
        let mut list_of: HashMap<Option<usize>, usize> = HashMap::from([(None, 0)]);
        for (node, data) in self.tree.nodes.iter().enumerate() {
            if fades[node] {
                let outer = container(data.parent);
                lists[list_of[&outer]].1.push(Entry::Precomposition(node));
                list_of.insert(Some(node), lists.len());
                lists.push((Some(node), Vec::new()));
            }
            if is_drawn(&data.drawing) && !self.mattes.hidden_sources.contains(&node) {
                lists[list_of[&container(Some(node))]].1.push(Entry::Drawn(node));
            }
        }
        let mut assets = Vec::new();
        let mut top = Vec::new();
        for (owner, entries) in lists {
            let layers = self.list(&entries, &container);
            match owner {
                None => top = layers,
                Some(node) => assets.push(Asset::Precomposition(format::PrecompositionAsset {
                    id: precomposition_id(self.tree.nodes[node].item.id),
                    nm: self.tree.nodes[node].item.name.clone(),
                    layers,
                })),
            }
        }
        (top, assets)
    }

    fn list(&self, entries: &[Entry], container: &dyn Fn(Option<usize>) -> Option<usize>) -> Vec<Layer> {
        let mut layers: Vec<Layer> = Vec::with_capacity(entries.len());
        for entry in entries.iter().rev() {
            let (node, layer) = match entry {
                Entry::Drawn(node) => (*node, self.drawn(*node, next_index(&layers), container(Some(*node)))),
                Entry::Precomposition(node) => {
                    let stop = container(self.tree.nodes[*node].parent);
                    (*node, Some(self.precomposition(*node, next_index(&layers), stop)))
                }
            };
            let Some(mut layer) = layer else { continue };
            // A matted node's own drawing inside its precomposition is matted by the precomposition layer.
            let is_matted_here = matches!(entry, Entry::Precomposition(_)) || !self.tree.nodes[node].has_children;
            if let Some(matte) = self.mattes.by_target.get(&node).filter(|_| is_matted_here)
                && let Some(mut source) = self.matte_layer(matte.source, next_index(&layers))
            {
                source.td = Some(1);
                layers.push(source);
                layer.ind = next_index(&layers);
                layer.tt = Some(super::mattes::track_type(matte.mode));
            }
            layers.push(layer);
        }
        layers
    }

    /// The source of a matte as a layer of its own, faded only by itself and clipped by nothing (as the SVG's
    /// mask reads it).
    fn matte_layer(&self, source: usize, index: u32) -> Option<Layer> {
        let mut layer = self.drawn(source, index, self.tree.nodes[source].parent)?;
        layer.masks.clear();
        layer.has_mask = false;
        Some(layer)
    }

    /// The layer of a fading node's content: a precomposition at the file's own size and place.
    fn precomposition(&self, node: usize, index: u32, stop: Option<usize>) -> Layer {
        let item = self.tree.nodes[node].item;
        let transform = still_transform(self.opacity(node, stop));
        let mut layer = self.layer(format::PRECOMPOSITION_LAYER, index, &item.name, transform);
        layer.ref_id = Some(precomposition_id(item.id));
        layer.w = Some(self.width);
        layer.h = Some(self.height);
        layer
    }

    /// A node's own layer: shapes or a picture, with its clips. `None` for what isn't drawn.
    fn drawn(&self, node: usize, index: u32, stop: Option<usize>) -> Option<Layer> {
        let data = &self.tree.nodes[node];
        let opacity = self.opacity(node, stop);
        let mut layer = match &data.drawing {
            Drawing::Vector(outline) => {
                let transform = self.transform(node, [0.0, 0.0], Sizing::Shapes, opacity);
                let mut layer = self.layer(format::SHAPE_LAYER, index, &data.item.name, transform);
                layer.shapes = Some(vec![self.shapes(node, *outline)]);
                layer
            }
            Drawing::Picture(_) => {
                let picture = self.pictures.get(&node)?;
                let anchor = [f64::from(picture.width) * 0.5, f64::from(picture.height) * 0.5];
                let sizing = Sizing::Picture { rest: data.item.transform.size };
                let transform = self.transform(node, anchor, sizing, opacity);
                let mut layer = self.layer(format::IMAGE_LAYER, index, &data.item.name, transform);
                layer.ref_id = Some(picture.asset.clone());
                layer
            }
            Drawing::Nothing | Drawing::MaskShape | Drawing::LeftOut(_) => return None,
        };
        layer.bm = blend_mode(data);
        layer.masks = self.masks(node);
        layer.has_mask = !layer.masks.is_empty();
        Some(layer)
    }

    /// The composition's background colour, a solid under everything.
    pub fn background(&self, color: Rgba, index: u32) -> Layer {
        let [red, green, blue, alpha] = color.0;
        let opacity = Property::number(f64::from(alpha) / 255.0 * 100.0);
        let mut layer = self.layer(format::SOLID_LAYER, index, "Background", still_transform(opacity));
        layer.sc = Some(format!("#{red:02x}{green:02x}{blue:02x}"));
        layer.sw = Some(self.width);
        layer.sh = Some(self.height);
        layer
    }

    fn layer(&self, kind: u8, index: u32, name: &str, ks: format::Transform) -> Layer {
        Layer {
            ty: kind,
            ind: index,
            nm: name.to_owned(),
            ip: 0.0,
            // One frame past the end, so the last frame (the composition's end) still shows every layer.
            op: self.last_frame + 1.0,
            st: 0.0,
            sr: 1.0,
            ddd: 0,
            ao: 0,
            bm: 0,
            ks,
            has_mask: false,
            masks: Vec::new(),
            ref_id: None,
            w: None,
            h: None,
            sc: None,
            sw: None,
            sh: None,
            shapes: None,
            tt: None,
            td: None,
        }
    }

    fn opacity(&self, node: usize, stop: Option<usize>) -> Property {
        self.poses.opacity_samples(self.tree, node, stop).property(Shape::Number, PLACE_TOLERANCE)
    }

    /// The node's placement at every frame.
    fn transform(&self, node: usize, anchor: [f64; 2], sizing: Sizing, opacity: Property) -> format::Transform {
        let position = self.poses.samples(node, |pose| vec![bake::round(pose.center.x), bake::round(pose.center.y)]);
        let rotation = self.poses.samples(node, |pose| vec![bake::round(pose.rotation_degrees)]);
        let scale = self.poses.samples(node, |pose| {
            let [x, y] = layer_scale(pose, sizing);
            vec![(x * 100_000.0).round() / 1_000.0, (y * 100_000.0).round() / 1_000.0]
        });
        format::Transform {
            a: Property::vector(anchor.to_vec()),
            p: position.property(Shape::Numbers, PLACE_TOLERANCE),
            s: scale.property(Shape::Numbers, PLACE_TOLERANCE),
            r: rotation.property(Shape::Number, PLACE_TOLERANCE),
            o: opacity,
        }
    }

    /// The node's map from its layer space to the file's, at `frame` (what masks are carried back through).
    fn layer_placement(&self, node: usize, frame: usize) -> Affine {
        let pose = &self.poses.frames[frame][node];
        let data = &self.tree.nodes[node];
        let center = [f64::from(pose.center.x), f64::from(pose.center.y)];
        let rotation = f64::from(pose.rotation_degrees);
        match (&data.drawing, self.pictures.get(&node)) {
            (Drawing::Picture(_), Some(picture)) => {
                let scale = layer_scale(pose, Sizing::Picture { rest: data.item.transform.size });
                let anchor = [f64::from(picture.width) * 0.5, f64::from(picture.height) * 0.5];
                Affine::placement(center, rotation, scale, anchor)
            }
            _ => pose.placement(),
        }
    }

    /// One group with the node's outline, its stroke and fills (top first) and a still group transform.
    fn shapes(&self, node: usize, outline: Outline) -> ShapeItem {
        let data = &self.tree.nodes[node];
        let item = data.item;
        let mut items = vec![self.outline_shape(node, outline)];
        // Lottie draws the first shape of a group on top, so the strokes go top first.
        let painted: Vec<StrokeLayer> = crate::paint::strokes(item).collect();
        items.extend(painted.into_iter().rev().map(|layer| stroke(data, layer)));
        let is_closed = outline != Outline::Path { is_closed: false };
        if is_closed {
            let solid_fills = item.paint.iter().flat_map(|paint| paint.fills.iter()).filter(|fill| fill.is_visible);
            let mut layered: Vec<ShapeItem> = solid_fills
                .filter_map(|fill| match fill.kind {
                    FillKind::Solid { color } => Some(still_fill(color, fill.opacity)),
                    FillKind::Linear { .. }
                    | FillKind::Radial { .. }
                    | FillKind::Angular { .. }
                    | FillKind::Image { .. } => None,
                })
                .collect();
            layered.reverse();
            items.extend(layered);
            let colors = self.poses.samples(node, |pose| color(pose.fill).to_vec());
            let is_never_painted = colors.is_still(COLOR_TOLERANCE) && item.style.fill.0[3] == 0;
            if !is_never_painted {
                items.push(self.fill(node));
            }
        }
        items.push(still_group_transform());
        ShapeItem::Group { nm: item.name.clone(), it: items }
    }

    /// The item's own fill (`style.fill`, what fill keys change), the bottom one.
    fn fill(&self, node: usize) -> ShapeItem {
        let rgb = self.poses.samples(node, |pose| color(pose.fill)[..3].to_vec());
        let alpha = self.poses.samples(node, |pose| vec![color(pose.fill)[3] * 100.0]);
        ShapeItem::Fill {
            nm: "Fill".into(),
            c: rgb.property(Shape::Numbers, COLOR_TOLERANCE),
            o: alpha.property(Shape::Number, PLACE_TOLERANCE),
            r: 1,
        }
    }

    fn outline_shape(&self, node: usize, outline: Outline) -> ShapeItem {
        let item = self.tree.nodes[node].item;
        let center = Property::vector(vec![0.0, 0.0]);
        let size = || self.poses.samples(node, |pose| vec![bake::round(pose.size.x), bake::round(pose.size.y)]);
        match outline {
            Outline::Rect => {
                let radius = self.poses.samples(node, |pose| {
                    let half = pose.size.x.min(pose.size.y).max(0.0) * 0.5;
                    vec![bake::round(pose.radius.clamp(0.0, half))]
                });
                ShapeItem::Rectangle {
                    nm: "Box".into(),
                    p: center,
                    s: size().property(Shape::Numbers, PLACE_TOLERANCE),
                    r: radius.property(Shape::Number, PLACE_TOLERANCE),
                }
            }
            Outline::Ellipse => ShapeItem::Ellipse {
                nm: "Ellipse".into(),
                p: center,
                s: size().property(Shape::Numbers, PLACE_TOLERANCE),
            },
            Outline::Polygon | Outline::Path { .. } => {
                let path = |pose: &Pose| node_outline(item, outline, pose);
                let first = path(&self.poses.frames[0][node]);
                let shape = Shape::Path { count: first.v.len(), is_closed: first.c };
                let samples = self.poses.samples(node, |pose| bake::flatten(&path(pose)));
                ShapeItem::Path { nm: "Path".into(), ks: samples.property(shape, PLACE_TOLERANCE) }
            }
        }
    }

    /// A mask for every clip around `node`, outer first; the frame's own box is left out when it is the file's.
    fn masks(&self, node: usize) -> Vec<Mask> {
        let clips: Vec<usize> = self
            .tree
            .ancestors(node)
            .filter(|ancestor| self.tree.nodes[*ancestor].clip.is_some() && !self.is_file_box(*ancestor))
            .collect();
        let mut masks = Vec::new();
        for (position, holder) in clips.iter().rev().enumerate() {
            let Some(clip) = self.tree.nodes[*holder].clip else { continue };
            let first = self.clip_path(node, *holder, clip, 0);
            let shape = Shape::Path { count: first.v.len(), is_closed: true };
            let mut samples = Samples::default();
            for frame in 0..self.poses.frames.len() {
                samples.push(bake::flatten(&self.clip_path(node, *holder, clip, frame)), false);
            }
            masks.push(Mask {
                nm: format!("Clip of {}", self.tree.nodes[*holder].item.name),
                mode: if position == 0 { "a" } else { "i" },
                inv: false,
                pt: samples.property(shape, PLACE_TOLERANCE),
                o: Property::number(100.0),
                x: Property::number(0.0),
            });
        }
        masks
    }

    /// The outline `holder` clips with, at `frame`, in `node`'s layer space.
    fn clip_path(&self, node: usize, holder: usize, clip: Clip, frame: usize) -> format::Bezier {
        let poses = &self.poses.frames[frame];
        let (shape_node, local) = match clip {
            Clip::FrameBox => (holder, geometry::rounded_rect(poses[holder].size, poses[holder].radius)),
            Clip::Shape { node: member, outline } => {
                (member, node_outline(self.tree.nodes[member].item, outline, &poses[member]))
            }
        };
        let in_file = poses[shape_node].placement().path(&local);
        let to_layer = self.layer_placement(node, frame).inverse();
        let in_layer = to_layer.map(|inverse| inverse.path(&in_file)).unwrap_or(in_file);
        round_path(&in_layer)
    }

    /// Whether `node` is the composition's frame clipping exactly the file's box at every frame (the player
    /// already cuts there).
    fn is_file_box(&self, node: usize) -> bool {
        let rest = self.tree.nodes[node].item.transform.size;
        let file_center = crate::math::v2(self.width as f32, self.height as f32) * 0.5;
        let is_box = |pose: &Pose| {
            let offset = pose.center - file_center;
            let is_in_place = offset.x.abs() < FILE_BOX_SLACK && offset.y.abs() < FILE_BOX_SLACK;
            is_in_place && pose.rotation_degrees == 0.0 && pose.scale == 1.0 && pose.size == rest && pose.radius <= 0.0
        };
        self.tree.nodes[node].parent.is_none() && self.poses.frames.iter().all(|poses| is_box(&poses[node]))
    }
}

/// How a layer's drawing follows its node's size.
#[derive(Clone, Copy, Debug)]
enum Sizing {
    /// Shapes are drawn at the posed size themselves.
    Shapes,
    /// A picture is drawn at the node's rest size and stretched as the size changes.
    Picture { rest: V2 },
}

/// A layer's scale (as a fraction) at `pose`.
fn layer_scale(pose: &Pose, sizing: Sizing) -> [f64; 2] {
    let scale = f64::from(pose.scale);
    match sizing {
        Sizing::Shapes => [scale, scale],
        Sizing::Picture { rest } => [scale * stretch(pose.size.x, rest.x), scale * stretch(pose.size.y, rest.y)],
    }
}

/// How much a length grew from its rest value (1 when the rest length is 0).
fn stretch(posed: f32, rest: f32) -> f64 {
    if rest > 0.0 { f64::from(posed) / f64::from(rest) } else { 1.0 }
}

pub(super) fn is_drawn(drawing: &Drawing) -> bool {
    matches!(drawing, Drawing::Vector(_) | Drawing::Picture(_))
}

fn precomposition_id(item: crate::model::Id) -> String {
    format!("comp_{item}")
}

/// A transform that only fades.
fn still_transform(opacity: Property) -> format::Transform {
    format::Transform {
        a: Property::vector(vec![0.0, 0.0]),
        p: Property::vector(vec![0.0, 0.0]),
        s: Property::vector(vec![100.0, 100.0]),
        r: Property::number(0.0),
        o: opacity,
    }
}

fn still_group_transform() -> ShapeItem {
    ShapeItem::GroupTransform {
        nm: "Transform".into(),
        a: Property::vector(vec![0.0, 0.0]),
        p: Property::vector(vec![0.0, 0.0]),
        s: Property::vector(vec![100.0, 100.0]),
        r: Property::number(0.0),
        o: Property::number(100.0),
    }
}

/// An outline in the node's local space at its pose (a polygon's corners follow its size).
fn node_outline(item: &crate::model::Item, outline: Outline, pose: &Pose) -> format::Bezier {
    match (outline, &item.kind) {
        (Outline::Polygon, ItemKind::Polygon(polygon)) => geometry::polygon(&polygon.outline(pose.size)),
        (Outline::Path { is_closed }, ItemKind::Path { points, .. }) => geometry::pen_path(points, is_closed),
        (Outline::Ellipse, _) => geometry::ellipse(pose.size),
        (Outline::Rect | Outline::Polygon | Outline::Path { .. }, _) => geometry::rounded_rect(pose.size, pose.radius),
    }
}

fn round_path(path: &format::Bezier) -> format::Bezier {
    let round = |list: &[[f64; 2]]| -> Vec<[f64; 2]> {
        list.iter().map(|[x, y]| [(x * 1_000.0).round() / 1_000.0, (y * 1_000.0).round() / 1_000.0]).collect()
    };
    format::Bezier { c: path.c, v: round(&path.v), i: round(&path.i), o: round(&path.o) }
}

/// A colour as RGBA fractions, rounded to a thousandth.
fn color(color: Rgba) -> [f64; 4] {
    color.0.map(|channel| (f64::from(channel) / 255.0 * 1_000.0).round() / 1_000.0)
}

fn still_fill(fill: Rgba, opacity: f32) -> ShapeItem {
    let [red, green, blue, alpha] = color(fill);
    ShapeItem::Fill {
        nm: "Fill".into(),
        c: Property::vector(vec![red, green, blue]),
        o: Property::number(alpha * f64::from(opacity.clamp(0.0, 1.0)) * 100.0),
        r: 1,
    }
}

fn stroke(node: &Node<'_>, layer: StrokeLayer) -> ShapeItem {
    let item = node.item;
    let [red, green, blue, alpha] = color(layer.color);
    let style = item.paint.as_ref().map(|paint| paint.stroke.clone()).unwrap_or_default();
    let cap = match style.cap {
        StrokeCap::Butt => 1,
        StrokeCap::Round => 2,
        StrokeCap::Square => 3,
    };
    let join = match style.join {
        StrokeJoin::Miter => 1,
        StrokeJoin::Round => 2,
        StrokeJoin::Bevel => 3,
    };
    let dashes = style
        .dashes
        .iter()
        .enumerate()
        .map(|(index, length)| {
            let is_dash = index % 2 == 0;
            format::Dash {
                n: if is_dash { "d" } else { "g" },
                nm: if is_dash { "dash" } else { "gap" },
                v: Property::number(bake::round(*length)),
            }
        })
        .collect();
    ShapeItem::Stroke {
        nm: "Stroke".into(),
        c: Property::vector(vec![red, green, blue]),
        o: Property::number(alpha * 100.0),
        w: Property::number(bake::round(layer.width)),
        lc: cap,
        lj: join,
        ml: MITER_LIMIT,
        d: dashes,
    }
}

/// Lottie's blend modes are numbered in Design's order (`paint::BlendMode::ALL`).
fn blend_mode(node: &Node<'_>) -> u8 {
    let Some(paint) = &node.item.paint else { return 0 };
    let position = crate::paint::BlendMode::ALL.iter().position(|mode| *mode == paint.blend).unwrap_or(0);
    u8::try_from(position).unwrap_or(0)
}

/// The index the next layer of a list gets (1 first).
fn next_index(layers: &[Layer]) -> u32 {
    u32::try_from(layers.len() + 1).unwrap_or(u32::MAX)
}
