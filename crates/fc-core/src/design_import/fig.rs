//! Figma files (I7.1). A `.fig` is a "fig-kiwi" container, either bare or as `canvas.fig` inside a zip next to an
//! `images/` folder (the form current Figma saves):
//!
//! ```text
//! "fig-kiwi", u32 version (little endian), then chunks of (u32 length, bytes):
//!   chunk 0: the kiwi schema, deflate-raw          chunk 1: the message of nodes, deflate-raw
//! ```
//!
//! [`super::kiwi`] decodes the message generically, so this module only looks things up by the names of Figma's
//! public schema (`nodeChanges`, `guid`, `parentIndex`, `transform`, `fillPaints`, `textData`…). Those names come from
//! the schema Figma publishes; they are not checked against a real file here, and a field that is missing or of
//! another shape is treated as absent, never guessed. What the reader can't make sense of is refused or dropped and
//! listed: zstd-compressed data ([`ImportError::Unsupported`]), FigJam boards, gradients (their first colour is
//! kept), vector outlines whose commands don't parse, and everything in `build.rs`'s table of drops.
//!
//! Nodes are a flat list; `parentIndex` gives each node's parent and its place among the siblings (a string that
//! sorts in stacking order). A node's `transform` is a 2x3 matrix into its parent's space, so a rotated node's
//! translation is not its box's corner: the box is found through its centre, and the angle becomes a fixup.

use super::build::{
    Ctx, Look, clean_family, clip_text, finite, is_mirrored, is_wanted, no_pages, node as new_spec, page_name, path_node,
    place_path, rgba, set_box, weight_of,
};
use super::kiwi::{Schema, Value};
use super::package::Package;
use super::{Converted, ImportError, ImportFormat, ImportedPage, MAX_DEPTH, MAX_ENTRY_BYTES, MAX_PAGES};
use crate::design_tree::spec::{BoolValue, ColorValue, NumberValue, TextGrowth};
use crate::design_tree::{NodeProps, NodeRef, NodeSpec, NodeType};
use crate::math::{V2, v2};
use crate::model::{PathPoint, Rgba};
use crate::paint::{Effect, EffectKind, Fill, FillKind, ImageFit, Shadow};
use crate::typography::{TextAlign, VerticalAlign};
use crate::vector::MAX_POINTS;
use std::collections::HashMap;
use std::io::Read;

pub(super) const MAGIC: &[u8] = b"fig-kiwi";
pub(super) const JAM_MAGIC: &[u8] = b"fig-jam";
pub(super) const CANVAS_ENTRY: &str = "canvas.fig";
/// The magic and the version number.
const HEADER_BYTES: usize = 12;
/// Chunks read after the header: the schema and the data are the first two; the rest are ignored.
const MAX_CHUNKS: usize = 8;
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xB5, 0x2F, 0xFD];
/// Most nodes a file may hold.
const MAX_FILE_NODES: usize = 400_000;
/// Name of the message type a file's data is.
const ROOT_MESSAGE: &str = "Message";
/// Text size used when a text node names none (world units).
const DEFAULT_FONT_SIZE: f32 = 14.0;
const MIN_FONT_SIZE: f32 = 1.0;
const MAX_FONT_SIZE: f32 = 1_000.0;
/// Path coordinates past this are not a drawing (world units).
const MAX_PATH_COORDINATE: f32 = 1_000_000.0;
/// Two path points closer than this are the same point (world units).
const SAME_POINT: f32 = 0.01;

// ---------------------------------------------------------------------------------------------------------------
// The container.

/// Reads a `.fig` package (a zip holding `canvas.fig` and `images/`).
pub(super) fn read_package(mut package: Package, only_pages: &[String]) -> Result<Converted, ImportError> {
    let canvas = package.read_entry(CANVAS_ENTRY)?;
    read_bytes(&canvas, Some(package), only_pages)
}

/// Reads the bytes of a fig-kiwi canvas. `package` is where its pictures are, when it came from a zip.
pub(super) fn read_bytes(
    bytes: &[u8],
    package: Option<Package>,
    only_pages: &[String],
) -> Result<Converted, ImportError> {
    let (schema_bytes, data_bytes) = unpack(bytes)?;
    let schema = Schema::decode(&schema_bytes)
        .map_err(|reason| ImportError::Unreadable(format!("the schema is broken: {reason}")))?;
    let message = schema
        .decode_message(ROOT_MESSAGE, &data_bytes)
        .map_err(|reason| ImportError::Unreadable(format!("the data is broken: {reason}")))?;
    convert(&message, package, only_pages)
}

/// The schema and the data of a canvas, inflated.
fn unpack(bytes: &[u8]) -> Result<(Vec<u8>, Vec<u8>), ImportError> {
    let truncated = || ImportError::Unreadable("the file is cut short".into());
    if !bytes.starts_with(MAGIC) {
        return Err(ImportError::NotSupported("the canvas does not start with fig-kiwi".into()));
    }
    let mut rest = bytes.get(HEADER_BYTES..).ok_or_else(truncated)?;
    let mut chunks: Vec<&[u8]> = Vec::new();
    while !rest.is_empty() && chunks.len() < MAX_CHUNKS {
        let length_bytes: [u8; 4] = rest.get(..4).and_then(|head| head.try_into().ok()).ok_or_else(truncated)?;
        let length = u32::from_le_bytes(length_bytes) as usize;
        let body = rest.get(4..).and_then(|after| after.get(..length)).ok_or_else(truncated)?;
        chunks.push(body);
        rest = &rest[4 + length..];
    }
    let (Some(schema_chunk), Some(data_chunk)) = (chunks.first(), chunks.get(1)) else {
        return Err(ImportError::Unreadable("the canvas has no schema or no data".into()));
    };
    Ok((inflate(schema_chunk, "schema")?, inflate(data_chunk, "data")?))
}

/// One chunk, deflate-raw, up to [`MAX_ENTRY_BYTES`]. Newer files may use zstd, which this build doesn't read.
fn inflate(chunk: &[u8], what: &str) -> Result<Vec<u8>, ImportError> {
    if chunk.starts_with(&ZSTD_MAGIC) {
        return Err(ImportError::Unsupported(format!(
            "the {what} of this .fig is compressed with zstd, which this build can't read yet"
        )));
    }
    let mut inflated = Vec::new();
    flate2::read::DeflateDecoder::new(chunk)
        .take(MAX_ENTRY_BYTES + 1)
        .read_to_end(&mut inflated)
        .map_err(|error| ImportError::Unreadable(format!("the {what} does not inflate: {error}")))?;
    if inflated.len() as u64 > MAX_ENTRY_BYTES {
        return Err(ImportError::TooLarge(format!("the {what} is over {} MB inflated", MAX_ENTRY_BYTES / 1_000_000)));
    }
    Ok(inflated)
}

// ---------------------------------------------------------------------------------------------------------------
// The node tree.

type Guid = (u64, u64);

fn guid_of(value: Option<&Value>) -> Option<Guid> {
    let value = value?;
    Some((value.get("sessionID")?.as_u64()?, value.get("localID")?.as_u64()?))
}

/// The nodes of a message, with each node's children in stacking order.
struct Tree<'a> {
    nodes: &'a [Value],
    children: HashMap<Guid, Vec<usize>>,
}

impl<'a> Tree<'a> {
    fn build(nodes: &'a [Value]) -> Tree<'a> {
        let mut ordered: HashMap<Guid, Vec<(&str, usize)>> = HashMap::new();
        for (index, node) in nodes.iter().enumerate() {
            if node.get("phase").and_then(Value::as_str) == Some("REMOVED") {
                continue;
            }
            let Some(parent) = node.get("parentIndex") else { continue };
            let Some(parent_guid) = guid_of(parent.get("guid")) else { continue };
            let position = parent.get("position").and_then(Value::as_str).unwrap_or("");
            ordered.entry(parent_guid).or_default().push((position, index));
        }
        let mut children: HashMap<Guid, Vec<usize>> = HashMap::new();
        for (guid, mut siblings) in ordered {
            // Positions are strings that sort in stacking order; equal ones keep the file's order.
            siblings.sort();
            children.insert(guid, siblings.into_iter().map(|(_, index)| index).collect());
        }
        Tree { nodes, children }
    }

    fn children_of(&self, index: usize) -> Vec<usize> {
        let guid = guid_of(self.nodes[index].get("guid"));
        guid.and_then(|guid| self.children.get(&guid)).cloned().unwrap_or_default()
    }
}

fn text_of<'a>(node: &'a Value, name: &str) -> &'a str {
    node.get(name).and_then(Value::as_str).unwrap_or("")
}

fn list(value: Option<&Value>) -> &[Value] {
    match value {
        Some(value) => value.as_array(),
        None => &[],
    }
}

fn number_of(node: &Value, name: &str) -> Option<f32> {
    node.get(name).and_then(Value::as_f32)
}

/// A colour from Figma's `{r, g, b, a}` in 0..=1.
fn color_of(value: &Value) -> Rgba {
    let channel = |name: &str, default: f32| value.get(name).and_then(Value::as_f32).unwrap_or(default);
    rgba(channel("r", 0.0), channel("g", 0.0), channel("b", 0.0), channel("a", 1.0))
}

fn convert(message: &Value, package: Option<Package>, only_pages: &[String]) -> Result<Converted, ImportError> {
    let nodes = message.get("nodeChanges").map(Value::as_array).unwrap_or(&[]);
    if nodes.len() > MAX_FILE_NODES {
        return Err(ImportError::TooLarge(format!("the file has more than {MAX_FILE_NODES} nodes")));
    }
    let tree = Tree::build(nodes);
    let document = nodes
        .iter()
        .position(|node| text_of(node, "type") == "DOCUMENT")
        .ok_or_else(|| ImportError::Unreadable("the file has no document node".into()))?;
    let blobs = message.get("blobs").map(Value::as_array).unwrap_or(&[]);
    let mut figma = Figma { tree, blobs, ctx: Ctx::new(), package };

    let mut names = Vec::new();
    let mut pages = Vec::new();
    for canvas in figma.tree.children_of(document) {
        let node = &nodes[canvas];
        if text_of(node, "type") != "CANVAS" {
            continue;
        }
        if node.get("internalOnly").and_then(Value::as_bool) == Some(true) {
            figma.ctx.notes.add("internal canvases (components of libraries)");
            continue;
        }
        if names.len() >= MAX_PAGES {
            figma.ctx.notes.add("pages over the limit");
            continue;
        }
        let index = names.len();
        let name = text_of(node, "name").to_owned();
        names.push(name.clone());
        if !is_wanted(only_pages, &name) {
            continue;
        }
        let scope = Scope { offset: V2::ZERO, depth: 0 };
        let mut page_nodes = Vec::new();
        for child in figma.tree.children_of(canvas) {
            figma.ctx.begin_layer();
            figma.convert(child, &scope, &mut page_nodes);
        }
        pages.push(ImportedPage { name: page_name(&name, index), nodes: page_nodes, fixups: figma.ctx.take_fixups() });
    }
    if pages.is_empty() {
        return Err(no_pages(only_pages, &names));
    }
    Ok(Converted { format: ImportFormat::Figma, pages, dropped: figma.ctx.notes.lines() })
}

// ---------------------------------------------------------------------------------------------------------------
// Layers.

struct Figma<'a> {
    tree: Tree<'a>,
    blobs: &'a [Value],
    ctx: Ctx,
    package: Option<Package>,
}

/// Where a layer's children are measured from: the nearest frame's origin, or the page's.
struct Scope {
    offset: V2,
    depth: usize,
}

/// A layer's box in the nearest frame's space.
struct Placement {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

/// A node's size and its matrix into its parent's space.
struct Geometry {
    width: f32,
    height: f32,
    /// m00, m01, m02, m10, m11, m12: x' = m00 x + m01 y + m02, y' = m10 x + m11 y + m12.
    matrix: [f32; 6],
}

impl Geometry {
    fn of(node: &Value) -> Option<Geometry> {
        let size = node.get("size")?;
        let width = finite(size.get("x")?.as_f32()?);
        let height = finite(size.get("y")?.as_f32()?);
        let transform = node.get("transform");
        let element = |name: &str, default: f32| {
            let found = transform.and_then(|matrix| matrix.get(name)).and_then(Value::as_f32);
            finite(found.unwrap_or(default))
        };
        let matrix = [
            element("m00", 1.0),
            element("m01", 0.0),
            element("m02", 0.0),
            element("m10", 0.0),
            element("m11", 1.0),
            element("m12", 0.0),
        ];
        Some(Geometry { width, height, matrix })
    }

    /// A point of the node's own space in its parent's.
    fn to_parent(&self, point: V2) -> V2 {
        let [m00, m01, m02, m10, m11, m12] = self.matrix;
        v2(m00 * point.x + m01 * point.y + m02, m10 * point.x + m11 * point.y + m12)
    }

    /// Clockwise degrees on screen, as Design's rotation.
    fn angle_degrees(&self) -> f32 {
        finite(self.matrix[3].atan2(self.matrix[0]).to_degrees())
    }

    fn is_flipped(&self) -> bool {
        let [m00, m01, _, m10, m11, _] = self.matrix;
        m00 * m11 - m01 * m10 < 0.0
    }

    /// The unrotated box with the node's centre, in the nearest frame's space.
    fn placement(&self, offset: V2) -> Placement {
        let centre = self.to_parent(v2(self.width * 0.5, self.height * 0.5));
        Placement {
            x: centre.x - self.width * 0.5 + offset.x,
            y: centre.y - self.height * 0.5 + offset.y,
            width: self.width,
            height: self.height,
        }
    }

    /// Where the node's own origin is in its parent's space.
    fn origin(&self) -> V2 {
        v2(self.matrix[2], self.matrix[5])
    }
}

/// The corner of the unrotated box and the angle of a node of this size and matrix (tests).
#[cfg(test)]
pub(super) fn geometry_for_tests(width: f32, height: f32, matrix: [f32; 6]) -> (f32, f32, f32) {
    let geometry = Geometry { width, height, matrix };
    let placement = geometry.placement(V2::ZERO);
    (placement.x, placement.y, geometry.angle_degrees())
}

/// The key a component and its instances share.
fn component_key(guid: Guid) -> String {
    format!("sym-{}-{}", guid.0, guid.1)
}

fn base_props(node: &Value, placement: &Placement) -> NodeProps {
    let mut props = NodeProps::default();
    set_box(&mut props, placement.x, placement.y, placement.width, placement.height);
    if node.get("visible").and_then(Value::as_bool) == Some(false) {
        props.visible = Some(BoolValue::Bool(false));
    }
    props
}

impl Figma<'_> {
    fn convert(&mut self, index: usize, scope: &Scope, out: &mut Vec<NodeSpec>) {
        let nodes = self.tree.nodes;
        let node = &nodes[index];
        let kind = text_of(node, "type");
        let is_known = matches!(
            kind,
            "FRAME" | "SYMBOL" | "SECTION" | "GROUP" | "RECTANGLE" | "ROUNDED_RECTANGLE" | "ELLIPSE" | "TEXT"
                | "INSTANCE" | "VECTOR" | "STAR" | "REGULAR_POLYGON" | "BOOLEAN_OPERATION" | "LINE"
        );
        if !is_known {
            self.ctx.notes.add(&format!("{kind} layers"));
            return;
        }
        if scope.depth > MAX_DEPTH {
            self.ctx.notes.add("layers nested deeper than the limit");
            return;
        }
        let Some(geometry) = Geometry::of(node) else {
            self.ctx.notes.add("layers without a size");
            return;
        };
        if !self.ctx.take_node() {
            return;
        }
        match kind {
            "FRAME" | "SYMBOL" | "SECTION" => self.convert_frame(index, kind, &geometry, scope, out),
            "GROUP" => self.convert_group(index, &geometry, scope, out),
            "RECTANGLE" | "ROUNDED_RECTANGLE" | "ELLIPSE" => self.convert_shape(index, kind, &geometry, scope, out),
            "TEXT" => self.convert_text(index, &geometry, scope, out),
            "INSTANCE" => self.convert_instance(index, &geometry, scope, out),
            _ => self.convert_vector(index, kind, &geometry, scope, out),
        }
    }

    fn convert_children(&mut self, index: usize, scope: &Scope) -> Vec<NodeSpec> {
        let mut children = Vec::new();
        for child in self.tree.children_of(index) {
            self.convert(child, scope, &mut children);
        }
        children
    }

    /// A frame, a component (`SYMBOL`) or a section.
    fn convert_frame(
        &mut self, index: usize, kind: &str, geometry: &Geometry, scope: &Scope, out: &mut Vec<NodeSpec>,
    ) {
        let nodes = self.tree.nodes;
        let node = &nodes[index];
        if geometry.angle_degrees().abs() > 0.01 {
            self.ctx.notes.add("rotated frames (rotation dropped)");
        }
        let placement = geometry.placement(scope.offset);
        let mut props = base_props(node, &placement);
        if kind != "SECTION" {
            let mut look = self.look_of(node);
            look.radii = Some(corner_radii(node));
            look.apply_to(&mut props);
            props.clip = Some(node.get("frameMaskDisabled").and_then(Value::as_bool) != Some(true));
        }
        let child_scope = Scope { offset: V2::ZERO, depth: scope.depth + 1 };
        let children = self.convert_children(index, &child_scope);
        let node_type = match kind {
            "SYMBOL" => NodeType::Component,
            "SECTION" => NodeType::Section,
            _ => NodeType::Frame,
        };
        let mut spec = new_spec(node_type, text_of(node, "name"), props);
        if kind == "SYMBOL" {
            spec.key = guid_of(node.get("guid")).map(component_key);
        }
        spec.children = children;
        out.push(spec);
    }

    fn convert_group(&mut self, index: usize, geometry: &Geometry, scope: &Scope, out: &mut Vec<NodeSpec>) {
        let nodes = self.tree.nodes;
        let node = &nodes[index];
        if geometry.angle_degrees().abs() > 0.01 {
            self.ctx.notes.add("rotated groups (rotation dropped)");
        }
        let child_scope = Scope { offset: scope.offset + geometry.origin(), depth: scope.depth + 1 };
        let children = self.convert_children(index, &child_scope);
        if children.is_empty() {
            return;
        }
        let mut props = NodeProps::default();
        if node.get("visible").and_then(Value::as_bool) == Some(false) {
            props.visible = Some(BoolValue::Bool(false));
        }
        let mut spec = new_spec(NodeType::Group, text_of(node, "name"), props);
        spec.children = children;
        out.push(spec);
    }

    fn convert_shape(
        &mut self, index: usize, kind: &str, geometry: &Geometry, scope: &Scope, out: &mut Vec<NodeSpec>,
    ) {
        let nodes = self.tree.nodes;
        let node = &nodes[index];
        if geometry.is_flipped() {
            self.ctx.notes.add("flipped layers (drawn unflipped)");
        }
        let placement = geometry.placement(scope.offset);
        let mut props = base_props(node, &placement);
        let mut look = self.look_of(node);
        if kind == "ELLIPSE" {
            if is_partial_arc(node) {
                self.ctx.notes.add("ellipse arcs and rings (drawn as full ellipses)");
            }
        } else {
            look.radii = Some(corner_radii(node));
        }
        look.apply_to(&mut props);
        let node_type = if kind == "ELLIPSE" { NodeType::Ellipse } else { NodeType::Rect };
        let mut spec = new_spec(node_type, text_of(node, "name"), props);
        self.ctx.rotate(&mut spec, geometry.angle_degrees());
        out.push(spec);
    }

    fn convert_text(&mut self, index: usize, geometry: &Geometry, scope: &Scope, out: &mut Vec<NodeSpec>) {
        let nodes = self.tree.nodes;
        let node = &nodes[index];
        let data = node.get("textData");
        let characters = data.and_then(|data| data.get("characters")).and_then(Value::as_str).unwrap_or("");
        if characters.is_empty() {
            self.ctx.notes.add("text layers without readable text");
            return;
        }
        if !list(data.and_then(|data| data.get("styleOverrideTable"))).is_empty() {
            self.ctx.notes.add("text spans with their own style (the base style is used)");
        }
        if geometry.is_flipped() {
            self.ctx.notes.add("flipped layers (drawn unflipped)");
        }
        let size = match number_of(node, "fontSize") {
            Some(size) if size > 0.0 => size.clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
            _ => DEFAULT_FONT_SIZE,
        };
        let font = node.get("fontName");
        let family = font.and_then(|font| font.get("family")).and_then(Value::as_str).unwrap_or("");
        let style = font.and_then(|font| font.get("style")).and_then(Value::as_str).unwrap_or("");
        let text_align = match text_of(node, "textAlignHorizontal") {
            "CENTER" => TextAlign::Center,
            "RIGHT" => TextAlign::Right,
            "JUSTIFIED" => TextAlign::Justify,
            _ => TextAlign::Left,
        };
        let vertical_align = match text_of(node, "textAlignVertical") {
            "CENTER" => VerticalAlign::Middle,
            "BOTTOM" => VerticalAlign::Bottom,
            _ => VerticalAlign::Top,
        };
        let look = self.look_of(node);
        let solid = look.fills.iter().find_map(|fill| match &fill.kind {
            FillKind::Solid { color } => Some(*color),
            FillKind::Linear { .. } | FillKind::Radial { .. } | FillKind::Angular { .. } | FillKind::Image { .. } => None,
        });
        let color = solid.unwrap_or(Rgba::rgb(0, 0, 0));

        let placement = geometry.placement(scope.offset);
        let mut props = base_props(node, &placement);
        props.text = Some(clip_text(characters, &mut self.ctx.notes));
        props.font_size = Some(NumberValue::Number(size));
        let family = clean_family(family);
        if !family.is_empty() {
            props.font_family = Some(family);
        }
        props.font_weight = Some(weight_of(style));
        props.line_height = unit_value(node.get("lineHeight"), size, UnitMeaning::Ratio);
        props.letter_spacing = unit_value(node.get("letterSpacing"), size, UnitMeaning::Pixels);
        props.text_align = Some(text_align);
        props.vertical_align = Some(vertical_align);
        props.color = Some(ColorValue::Rgba(color.0));
        // `textAutoResize`: the box grows with its text in both directions, in height only, or not at all.
        props.text_growth = Some(match text_of(node, "textAutoResize") {
            "WIDTH_AND_HEIGHT" => {
                props.width = None;
                props.height = None;
                TextGrowth::Auto
            }
            "HEIGHT" => {
                props.height = None;
                TextGrowth::FixedWidth
            }
            _ => TextGrowth::FixedSize,
        });
        props.opacity = look.opacity.filter(|opacity| *opacity < 0.999);
        if !look.effects.is_empty() {
            props.effects = Some(look.effects);
        }
        let mut spec = new_spec(NodeType::Text, text_of(node, "name"), props);
        self.ctx.rotate(&mut spec, geometry.angle_degrees());
        out.push(spec);
    }

    /// An instance of a component. The apply step links it to its main, or empties it when the main isn't here.
    fn convert_instance(&mut self, index: usize, geometry: &Geometry, scope: &Scope, out: &mut Vec<NodeSpec>) {
        let nodes = self.tree.nodes;
        let node = &nodes[index];
        let data = node.get("symbolData");
        let Some(guid) = guid_of(data.and_then(|data| data.get("symbolID"))) else {
            self.ctx.notes.add("instances without a component");
            return;
        };
        if !list(data.and_then(|data| data.get("symbolOverrides"))).is_empty() {
            self.ctx.notes.add("instance overrides (the instance shows its main as it is)");
        }
        if geometry.angle_degrees().abs() > 0.01 {
            self.ctx.notes.add("rotated instances (rotation dropped)");
        }
        let placement = geometry.placement(scope.offset);
        let mut props = base_props(node, &placement);
        props.opacity = number_of(node, "opacity").filter(|opacity| *opacity < 0.999).map(|opacity| opacity.max(0.0));
        let mut spec = new_spec(NodeType::Instance, text_of(node, "name"), props);
        spec.component.component = Some(NodeRef::Key(component_key(guid)));
        out.push(spec);
    }

    /// A vector, star, polygon, boolean shape or line, as a pen path.
    fn convert_vector(
        &mut self, index: usize, kind: &str, geometry: &Geometry, scope: &Scope, out: &mut Vec<NodeSpec>,
    ) {
        let nodes = self.tree.nodes;
        let node = &nodes[index];
        let mut look = self.look_of(node);
        let (points, closed) = if kind == "LINE" {
            let end = PathPoint { p: v2(geometry.width, 0.0), handle: V2::ZERO };
            (vec![PathPoint { p: V2::ZERO, handle: V2::ZERO }, end], false)
        } else {
            match self.outline_of(node, geometry) {
                Some(outline) => outline,
                None => {
                    self.ctx.notes.add("vector shapes without a readable outline");
                    return;
                }
            }
        };
        if !closed {
            // An open path has no inside to fill.
            look.fills.clear();
        }
        if geometry.is_flipped() {
            self.ctx.notes.add("flipped layers (drawn unflipped)");
        }
        let offset = scope.offset;
        let Some(placed) = place_path(points, closed, |local| geometry.to_parent(local) + offset) else {
            self.ctx.notes.add("paths that could not be drawn");
            return;
        };
        out.push(path_node(&mut self.ctx, text_of(node, "name"), placed, look, geometry.angle_degrees()));
    }

    /// The first contour of a node's fill geometry, in the node's own space.
    fn outline_of(&mut self, node: &Value, geometry: &Geometry) -> Option<(Vec<PathPoint>, bool)> {
        let geometries = list(node.get("fillGeometry"));
        let blob_index = usize::try_from(geometries.first()?.get("commandsBlob")?.as_u64()?).ok()?;
        let bytes = self.blobs.get(blob_index)?.get("bytes")?.as_bytes()?;
        let parsed = parse_path(bytes, geometry).ok()?;
        if geometries.len() > 1 || parsed.has_more_contours {
            self.ctx.notes.add("extra contours of vector shapes (only the first is kept)");
        }
        if parsed.is_approximated {
            self.ctx.notes.add("curves with unequal handles (drawn with mirrored handles)");
        }
        Some((parsed.points, parsed.closed))
    }

    // -----------------------------------------------------------------------------------------------------------
    // Looks.

    fn look_of(&mut self, node: &Value) -> Look {
        let mut look = Look::default();
        for paint in list(node.get("fillPaints")) {
            if let Some(fill) = self.fill_of(paint) {
                look.fills.push(fill);
            }
        }
        let weight = number_of(node, "strokeWeight").unwrap_or(0.0);
        if weight > 0.0 {
            let stroke = list(node.get("strokePaints")).iter().find_map(solid_color);
            if let Some(color) = stroke {
                look.stroke = Some((color, finite(weight)));
            }
            if text_of(node, "strokeAlign") == "OUTSIDE" {
                self.ctx.notes.add("borders outside the shape (drawn centred)");
            }
        }
        for effect in list(node.get("effects")) {
            if let Some(made) = self.effect_of(effect) {
                look.effects.push(made);
            }
        }
        look.opacity = number_of(node, "opacity").map(|opacity| opacity.clamp(0.0, 1.0));
        look.limit();
        look
    }

    fn fill_of(&mut self, paint: &Value) -> Option<Fill> {
        if paint.get("visible").and_then(Value::as_bool) == Some(false) {
            return None;
        }
        let opacity = number_of(paint, "opacity").unwrap_or(1.0).clamp(0.0, 1.0);
        let kind = match text_of(paint, "type") {
            "SOLID" => FillKind::Solid { color: color_of(paint.get("color")?) },
            "IMAGE" => {
                let asset = self.picture(paint)?;
                let fit = match text_of(paint, "imageScaleMode") {
                    "FIT" => ImageFit::Fit,
                    "TILE" => ImageFit::Tile,
                    _ => ImageFit::Fill,
                };
                FillKind::Image { asset, fit, scale: 1.0 }
            }
            gradient if gradient.starts_with("GRADIENT") => {
                // ponytail: a gradient's transform matrix isn't read; its first colour stands for it. Linear and
                // radial gradients map onto `FillKind` once the matrix is checked against a real file.
                self.ctx.notes.add("gradient fills (their first colour is used)");
                let first = list(paint.get("stops")).first()?;
                FillKind::Solid { color: color_of(first.get("color")?) }
            }
            other => {
                self.ctx.notes.add(&format!("fills of type {other}"));
                return None;
            }
        };
        Some(Fill { kind, opacity, is_visible: true })
    }

    /// The picture an image paint names, copied into the project.
    fn picture(&mut self, paint: &Value) -> Option<crate::assets::AssetId> {
        let hash = paint.get("image").and_then(|image| image.get("hash")).and_then(Value::as_bytes)?;
        let name = format!("images/{}", hex(hash));
        match self.package.as_mut() {
            Some(package) => package.picture(&name, &mut self.ctx.notes),
            None => {
                self.ctx.notes.add("pictures (a .fig without its images folder has none)");
                None
            }
        }
    }

    fn effect_of(&mut self, effect: &Value) -> Option<Effect> {
        if effect.get("visible").and_then(Value::as_bool) == Some(false) {
            return None;
        }
        let radius = finite(number_of(effect, "radius").unwrap_or(0.0)).max(0.0);
        let shadow = || Shadow {
            offset: match effect.get("offset") {
                Some(offset) => v2(
                    finite(number_of(offset, "x").unwrap_or(0.0)),
                    finite(number_of(offset, "y").unwrap_or(0.0)),
                ),
                None => V2::ZERO,
            },
            blur: radius,
            spread: finite(number_of(effect, "spread").unwrap_or(0.0)),
            color: effect.get("color").map_or(Rgba([0, 0, 0, 64]), color_of),
            variable: None,
        };
        let kind = match text_of(effect, "type") {
            "DROP_SHADOW" => EffectKind::DropShadow(shadow()),
            "INNER_SHADOW" => EffectKind::InnerShadow(shadow()),
            "FOREGROUND_BLUR" => EffectKind::LayerBlur { radius },
            "BACKGROUND_BLUR" => EffectKind::BackgroundBlur { radius },
            other => {
                self.ctx.notes.add(&format!("effects of type {other}"));
                return None;
            }
        };
        Some(Effect { kind, is_visible: true })
    }
}

/// Whether an ellipse is an arc or a ring: `arcData` always exists, and a full ellipse has a full sweep and no hole.
fn is_partial_arc(node: &Value) -> bool {
    let Some(arc) = node.get("arcData") else { return false };
    let start = number_of(arc, "startingAngle").unwrap_or(0.0);
    let end = number_of(arc, "endingAngle").unwrap_or(std::f32::consts::TAU);
    let hole = number_of(arc, "innerRadius").unwrap_or(0.0);
    hole > 0.001 || (((end - start).abs()) - std::f32::consts::TAU).abs() > 0.01
}

/// The corner radii of a rectangle or frame: each corner's own, else the single `cornerRadius`.
fn corner_radii(node: &Value) -> [f32; 4] {
    let all = number_of(node, "cornerRadius").unwrap_or(0.0);
    let corner = |name: &str| number_of(node, name).unwrap_or(all);
    [
        corner("rectangleTopLeftCornerRadius"),
        corner("rectangleTopRightCornerRadius"),
        corner("rectangleBottomRightCornerRadius"),
        corner("rectangleBottomLeftCornerRadius"),
    ]
}

/// The colour of a visible solid paint, with the paint's opacity folded into its alpha.
fn solid_color(paint: &Value) -> Option<Rgba> {
    if paint.get("visible").and_then(Value::as_bool) == Some(false) || text_of(paint, "type") != "SOLID" {
        return None;
    }
    let color = color_of(paint.get("color")?);
    let opacity = number_of(paint, "opacity").unwrap_or(1.0).clamp(0.0, 1.0);
    Some(Rgba([color.0[0], color.0[1], color.0[2], (f32::from(color.0[3]) * opacity).round() as u8]))
}

/// What a `{value, units}` number means for the property that reads it.
#[derive(Clone, Copy)]
enum UnitMeaning {
    /// A multiple of the font size (a line height).
    Ratio,
    /// World units (a letter spacing).
    Pixels,
}

/// A line height or letter spacing from Figma's `{value, units: PIXELS | PERCENT | RAW}`.
fn unit_value(value: Option<&Value>, font_size: f32, meaning: UnitMeaning) -> Option<f32> {
    let value = value?;
    let amount = finite(number_of(value, "value")?);
    let result = match (text_of(value, "units"), meaning) {
        ("PIXELS", UnitMeaning::Ratio) => amount / font_size,
        ("PIXELS", UnitMeaning::Pixels) => amount,
        ("PERCENT", UnitMeaning::Ratio) => amount / 100.0,
        ("PERCENT", UnitMeaning::Pixels) => amount / 100.0 * font_size,
        // A raw line height is already a multiple; a raw spacing is taken as pixels.
        (_, UnitMeaning::Ratio | UnitMeaning::Pixels) => amount,
    };
    Some(result)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

// ---------------------------------------------------------------------------------------------------------------
// Path commands.

/// A contour read from a `commandsBlob`.
struct ParsedPath {
    points: Vec<PathPoint>,
    closed: bool,
    /// The blob drew more than one contour; only the first is kept.
    has_more_contours: bool,
    /// Some point's two handles differ, and the path keeps one (mirrored).
    is_approximated: bool,
}

/// An anchor while a path is read: the incoming handle is kept to tell whether it mirrors the outgoing one.
struct Anchor {
    p: V2,
    outgoing: V2,
    incoming: V2,
}

/// Reads path commands: byte 0 closes, 1 moves to (x, y), 2 draws a line to (x, y), 3 a quadratic curve
/// (control, end), 4 a cubic curve (two controls, end); every number is a little-endian f32. Anything else, or
/// bytes that end inside a command, or a point that isn't a drawing, refuses the whole blob.
// ponytail: the command numbers are from memory of Figma's blobs (0 close, 1 move, 2 line, 3 quadratic, 4 cubic), not
// checked against a real file; a wrong number fails the length or range checks for most paths and drops the shape.
fn parse_path(bytes: &[u8], geometry: &Geometry) -> Result<ParsedPath, &'static str> {
    let mut at = 0usize;
    let mut anchors: Vec<Anchor> = Vec::new();
    let mut closed = false;
    let mut has_more_contours = false;
    let read_point = |at: &mut usize| -> Result<V2, &'static str> {
        let end = at.checked_add(8).ok_or("a path is cut short")?;
        let chunk = bytes.get(*at..end).ok_or("a path is cut short")?;
        *at = end;
        let x = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let y = f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
        let limit = MAX_PATH_COORDINATE.min((geometry.width + geometry.height) * 100.0 + 10_000.0);
        if !x.is_finite() || !y.is_finite() || x.abs() > limit || y.abs() > limit {
            return Err("a path point is not a drawing");
        }
        Ok(v2(x, y))
    };
    while at < bytes.len() {
        let command = bytes[at];
        at += 1;
        match command {
            0 => {
                if anchors.is_empty() {
                    return Err("a path closes before it starts");
                }
                closed = true;
            }
            1 => {
                if !anchors.is_empty() {
                    has_more_contours = true;
                    break;
                }
                let p = read_point(&mut at)?;
                anchors.push(Anchor { p, outgoing: V2::ZERO, incoming: V2::ZERO });
            }
            2 => {
                let p = read_point(&mut at)?;
                if closed || anchors.is_empty() {
                    return Err("a path draws outside a contour");
                }
                anchors.push(Anchor { p, outgoing: V2::ZERO, incoming: V2::ZERO });
            }
            3 | 4 => {
                let first = read_point(&mut at)?;
                let (control_1, control_2, p) = if command == 3 {
                    let p = read_point(&mut at)?;
                    let from = anchors.last().ok_or("a curve starts a path")?.p;
                    // A quadratic curve as the cubic with the same shape.
                    (from + (first - from) * (2.0 / 3.0), p + (first - p) * (2.0 / 3.0), p)
                } else {
                    let second = read_point(&mut at)?;
                    (first, second, read_point(&mut at)?)
                };
                if closed {
                    return Err("a path draws outside a contour");
                }
                let last = anchors.last_mut().ok_or("a curve starts a path")?;
                last.outgoing = control_1 - last.p;
                anchors.push(Anchor { p, outgoing: V2::ZERO, incoming: control_2 - p });
            }
            _ => return Err("a path has an unknown command"),
        }
        if anchors.len() > MAX_POINTS {
            return Err("a path has too many points");
        }
    }
    if closed && anchors.len() > 2 {
        // A contour that ends where it began closes on its first point instead of repeating it.
        let first = anchors[0].p;
        if let Some(last) = anchors.last() {
            if (last.p - first).length() < SAME_POINT {
                let incoming = last.incoming;
                anchors.pop();
                anchors[0].incoming = incoming;
            }
        }
    }
    if anchors.len() < 2 {
        return Err("a path has fewer than two points");
    }
    let is_approximated = anchors.iter().any(|anchor| !is_mirrored(anchor.outgoing, anchor.incoming));
    let points = anchors.into_iter().map(|anchor| PathPoint { p: anchor.p, handle: anchor.outgoing }).collect();
    Ok(ParsedPath { points, closed, has_more_contours, is_approximated })
}
