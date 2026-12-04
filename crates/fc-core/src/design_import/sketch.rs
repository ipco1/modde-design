//! Sketch files (I7.2). A `.sketch` is a zip: `document.json` lists the pages, `pages/<id>.json` holds each page's
//! layers, and `images/<hash>.<ext>` the pictures. The JSON is read into typed structs; a layer that doesn't parse
//! is dropped and counted, and every field a layer may lack has a default, so one odd layer never loses a page.
//!
//! Coordinates: a layer's `frame` is in its parent's space. Design wants a node's position from its frame (or the
//! page), and groups don't move that origin, so a group's offset is carried down to its children (`Scope::offset`).
//! A rotated layer keeps its unrotated frame and is turned about its centre afterwards (`Ctx::rotate`); Sketch's
//! angle runs counter-clockwise, Design's clockwise.

use super::build::{
    Ctx, Look, Notes, clip_text, finite, font_from_postscript, is_mirrored, is_wanted, no_pages, node, page_name, path_node,
    place_path, rgba, set_box,
};
use super::package::Package;
use super::{Converted, ImportError, ImportFormat, ImportedPage, MAX_DEPTH, MAX_PAGES};
use crate::design_tree::spec::{BoolValue, ColorValue, NumberValue, TextGrowth};
use crate::design_tree::{NodeProps, NodeRef, NodeSpec, NodeType};
use crate::math::{V2, v2};
use crate::model::{PathPoint, Rgba};
use crate::paint::{Effect, EffectKind, Fill, FillKind, GradientStop, ImageFit, MAX_STOPS, Shadow};
use crate::typography::{TextAlign, VerticalAlign};
use serde::Deserialize;
use serde_json::Value;

pub(super) const DOCUMENT_ENTRY: &str = "document.json";
/// Text size used when a text layer names no font (world units).
const DEFAULT_FONT_SIZE: f32 = 14.0;
/// Sizes a text layer's font may have (world units).
const MIN_FONT_SIZE: f32 = 1.0;
const MAX_FONT_SIZE: f32 = 1_000.0;

// ---------------------------------------------------------------------------------------------------------------
// The file, as typed structs. Every field has a default; the ones holding lists or objects fall back to it when the
// file stores something else there.

/// A field that falls back to its default when the file stores something of another type there (`null`, a number).
fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned + Default,
{
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct DocumentFile {
    #[serde(deserialize_with = "lenient")]
    pages: Vec<PageReference>,
    #[serde(rename = "foreignSymbols", deserialize_with = "lenient")]
    foreign_symbols: Vec<Value>,
    #[serde(rename = "layerStyles", deserialize_with = "lenient")]
    layer_styles: SharedStyles,
    #[serde(rename = "layerTextStyles", deserialize_with = "lenient")]
    layer_text_styles: SharedStyles,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SharedStyles {
    #[serde(deserialize_with = "lenient")]
    objects: Vec<Value>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PageReference {
    #[serde(rename = "_ref")]
    reference: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PageFile {
    name: String,
    #[serde(deserialize_with = "lenient")]
    layers: Vec<Value>,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(default)]
struct SketchFrame {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default)]
struct SketchColor {
    red: f32,
    green: f32,
    blue: f32,
    alpha: f32,
}

impl Default for SketchColor {
    fn default() -> Self {
        SketchColor { red: 0.0, green: 0.0, blue: 0.0, alpha: 1.0 }
    }
}

impl SketchColor {
    fn rgba(&self) -> Rgba {
        rgba(self.red, self.green, self.blue, self.alpha)
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct FileReference {
    #[serde(rename = "_ref")]
    reference: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchContext {
    opacity: Option<f32>,
    #[serde(rename = "blendMode")]
    blend_mode: i32,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchStop {
    position: f32,
    color: SketchColor,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchGradient {
    #[serde(rename = "gradientType")]
    gradient_type: i32,
    from: String,
    to: String,
    #[serde(deserialize_with = "lenient")]
    stops: Vec<SketchStop>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchFill {
    #[serde(rename = "isEnabled")]
    is_enabled: Option<bool>,
    color: SketchColor,
    #[serde(rename = "fillType")]
    fill_type: i32,
    gradient: Option<SketchGradient>,
    image: Option<FileReference>,
    #[serde(rename = "patternFillType")]
    pattern_fill_type: i32,
    #[serde(rename = "contextSettings")]
    context_settings: Option<SketchContext>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchBorder {
    #[serde(rename = "isEnabled")]
    is_enabled: Option<bool>,
    color: SketchColor,
    thickness: f32,
    position: i32,
    #[serde(rename = "fillType")]
    fill_type: i32,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchShadow {
    #[serde(rename = "isEnabled")]
    is_enabled: Option<bool>,
    #[serde(rename = "blurRadius")]
    blur_radius: f32,
    color: SketchColor,
    #[serde(rename = "offsetX")]
    offset_x: f32,
    #[serde(rename = "offsetY")]
    offset_y: f32,
    spread: f32,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchBlur {
    #[serde(rename = "isEnabled")]
    is_enabled: Option<bool>,
    #[serde(rename = "type")]
    kind: i32,
    radius: f32,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchStyle {
    #[serde(deserialize_with = "lenient")]
    fills: Vec<SketchFill>,
    #[serde(deserialize_with = "lenient")]
    borders: Vec<SketchBorder>,
    #[serde(deserialize_with = "lenient")]
    shadows: Vec<SketchShadow>,
    #[serde(rename = "innerShadows", deserialize_with = "lenient")]
    inner_shadows: Vec<SketchShadow>,
    blur: Option<SketchBlur>,
    #[serde(rename = "contextSettings")]
    context_settings: Option<SketchContext>,
    #[serde(rename = "textStyle")]
    text_style: Option<SketchTextStyle>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchTextStyle {
    #[serde(rename = "encodedAttributes")]
    encoded_attributes: Option<TextAttributes>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct FontAttribute {
    attributes: FontDescriptor,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct FontDescriptor {
    name: String,
    size: f32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct ParagraphStyle {
    alignment: i32,
    #[serde(rename = "maximumLineHeight")]
    maximum_line_height: f32,
    #[serde(rename = "minimumLineHeight")]
    minimum_line_height: f32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct TextAttributes {
    #[serde(rename = "MSAttributedStringFontAttribute")]
    font: Option<FontAttribute>,
    #[serde(rename = "MSAttributedStringColorAttribute")]
    color: Option<SketchColor>,
    #[serde(rename = "NSColor")]
    ns_color: Option<SketchColor>,
    kerning: Option<f32>,
    #[serde(rename = "NSKern")]
    ns_kern: Option<f32>,
    #[serde(rename = "paragraphStyle")]
    paragraph: Option<ParagraphStyle>,
    #[serde(rename = "NSParagraphStyle")]
    ns_paragraph: Option<ParagraphStyle>,
    #[serde(rename = "MSAttributedStringTextTransformAttribute")]
    transform: Option<i32>,
    #[serde(rename = "textStyleVerticalAlignmentKey")]
    vertical_alignment: Option<i32>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct TextRun {
    attributes: TextAttributes,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AttributedString {
    string: String,
    #[serde(deserialize_with = "lenient")]
    attributes: Vec<TextRun>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchPoint {
    point: String,
    #[serde(rename = "curveFrom")]
    curve_from: String,
    #[serde(rename = "curveTo")]
    curve_to: String,
    #[serde(rename = "hasCurveFrom")]
    has_curve_from: bool,
    #[serde(rename = "hasCurveTo")]
    has_curve_to: bool,
    #[serde(rename = "cornerRadius")]
    corner_radius: f32,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SketchLayer {
    #[serde(rename = "_class")]
    class: String,
    name: String,
    #[serde(deserialize_with = "lenient")]
    frame: SketchFrame,
    #[serde(rename = "isVisible")]
    is_visible: Option<bool>,
    rotation: f32,
    #[serde(rename = "isFlippedHorizontal")]
    is_flipped_horizontal: bool,
    #[serde(rename = "isFlippedVertical")]
    is_flipped_vertical: bool,
    #[serde(deserialize_with = "lenient")]
    style: SketchStyle,
    /// Child layers stay JSON until their turn, so one that doesn't parse costs only itself.
    #[serde(deserialize_with = "lenient")]
    layers: Vec<Value>,
    #[serde(deserialize_with = "lenient")]
    points: Vec<SketchPoint>,
    #[serde(rename = "isClosed")]
    is_closed: Option<bool>,
    #[serde(rename = "fixedRadius")]
    fixed_radius: f32,
    #[serde(rename = "hasBackgroundColor")]
    has_background_color: bool,
    #[serde(rename = "backgroundColor")]
    background_color: Option<SketchColor>,
    #[serde(rename = "symbolID")]
    symbol_id: String,
    #[serde(rename = "attributedString")]
    attributed_string: Option<AttributedString>,
    #[serde(rename = "textBehaviour")]
    text_behaviour: i32,
    image: Option<FileReference>,
    #[serde(rename = "booleanOperation")]
    boolean_operation: i32,
    #[serde(rename = "overrideValues", deserialize_with = "lenient")]
    override_values: Vec<Value>,
    #[serde(rename = "hasClippingMask")]
    has_clipping_mask: bool,
}

// ---------------------------------------------------------------------------------------------------------------
// Pages.

/// Reads a Sketch package into Design pages.
pub(super) fn read(mut package: Package, only_pages: &[String]) -> Result<Converted, ImportError> {
    let bytes = package.read_entry(DOCUMENT_ENTRY)?;
    let document: DocumentFile = serde_json::from_slice(&bytes)
        .map_err(|error| ImportError::Unreadable(format!("{DOCUMENT_ENTRY}: {error}")))?;
    let mut ctx = Ctx::new();
    ctx.notes.add_many("symbols from libraries (not kept)", document.foreign_symbols.len());
    ctx.notes.add_many("shared layer styles (not kept)", document.layer_styles.objects.len());
    ctx.notes.add_many("shared text styles (not kept)", document.layer_text_styles.objects.len());
    ctx.notes.add_many("pages over the limit", document.pages.len().saturating_sub(MAX_PAGES));

    let mut names = Vec::new();
    let mut pages = Vec::new();
    let mut first_error = None;
    for reference in document.pages.iter().take(MAX_PAGES) {
        let entry = format!("{}.json", reference.reference);
        let page = package.read_entry(&entry).and_then(|bytes| {
            serde_json::from_slice::<PageFile>(&bytes)
                .map_err(|error| ImportError::Unreadable(format!("{entry}: {error}")))
        });
        let page = match page {
            Ok(page) => page,
            Err(error) => {
                ctx.notes.add("pages that could not be read");
                first_error.get_or_insert(error);
                continue;
            }
        };
        let index = names.len();
        names.push(page.name.clone());
        if !is_wanted(only_pages, &page.name) {
            continue;
        }
        let nodes = convert_page(&mut ctx, &mut package, page.layers);
        pages.push(ImportedPage { name: page_name(&page.name, index), nodes, fixups: ctx.take_fixups() });
    }
    if pages.is_empty() {
        return Err(first_error.unwrap_or_else(|| no_pages(only_pages, &names)));
    }
    Ok(Converted { format: ImportFormat::Sketch, pages, dropped: ctx.notes.lines() })
}

fn convert_page(ctx: &mut Ctx, package: &mut Package, layers: Vec<Value>) -> Vec<NodeSpec> {
    let scope = Scope { offset: V2::ZERO, depth: 0, inherited: None };
    let mut nodes = Vec::new();
    for layer in layers {
        ctx.begin_layer();
        convert_layer(ctx, package, layer, &scope, &mut nodes);
    }
    nodes
}

// ---------------------------------------------------------------------------------------------------------------
// Layers.

/// Where a layer's children are measured from, and what they inherit.
struct Scope<'a> {
    /// Where the parent's origin is, from the nearest frame (or the page): groups don't move it in Design, so their
    /// own offset is added for their children.
    offset: V2,
    depth: usize,
    /// The look of the shape group the layer is in: its shapes are drawn with the group's fills and borders.
    inherited: Option<&'a Look>,
}

/// A layer's box in the nearest frame's space.
struct Placement {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Clone, Copy)]
enum Kind {
    Frame,
    Group,
    ShapeGroup,
    Rectangle,
    Oval,
    Path,
    Text,
    Bitmap,
    Instance,
    Other,
}

fn kind_of(class: &str) -> Kind {
    match class {
        "artboard" | "symbolMaster" => Kind::Frame,
        "group" => Kind::Group,
        "shapeGroup" => Kind::ShapeGroup,
        "rectangle" => Kind::Rectangle,
        "oval" => Kind::Oval,
        "shapePath" | "triangle" | "star" | "polygon" => Kind::Path,
        "text" => Kind::Text,
        "bitmap" => Kind::Bitmap,
        "symbolInstance" => Kind::Instance,
        _ => Kind::Other,
    }
}

fn convert_layer(ctx: &mut Ctx, package: &mut Package, value: Value, scope: &Scope, out: &mut Vec<NodeSpec>) {
    if scope.depth > MAX_DEPTH {
        ctx.notes.add("layers nested deeper than the limit");
        return;
    }
    let layer: SketchLayer = match serde_json::from_value(value) {
        Ok(layer) => layer,
        Err(_) => {
            ctx.notes.add("layers that could not be read");
            return;
        }
    };
    let kind = kind_of(&layer.class);
    if matches!(kind, Kind::Other) {
        ctx.notes.add(&format!("{} layers", layer.class));
        return;
    }
    if layer.has_clipping_mask {
        ctx.notes.add("clipping masks (the layers they cut show whole)");
        return;
    }
    if !ctx.take_node() {
        return;
    }
    let placement = Placement {
        x: layer.frame.x + scope.offset.x,
        y: layer.frame.y + scope.offset.y,
        width: layer.frame.width,
        height: layer.frame.height,
    };
    match kind {
        Kind::Frame => convert_frame(ctx, package, layer, &placement, scope, out),
        Kind::Group => convert_group(ctx, package, layer, &placement, scope, out),
        Kind::ShapeGroup => convert_group(ctx, package, layer, &placement, scope, out),
        Kind::Rectangle | Kind::Oval | Kind::Path => convert_shape(ctx, package, layer, kind, &placement, scope, out),
        Kind::Text => convert_text(ctx, package, layer, &placement, out),
        Kind::Bitmap => convert_bitmap(ctx, package, layer, &placement, out),
        Kind::Instance => convert_instance(ctx, package, layer, &placement, out),
        Kind::Other => {}
    }
}

/// The key a symbol's main component and its instances share.
fn symbol_key(symbol_id: &str) -> Option<String> {
    let id: String = symbol_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(64).collect();
    if id.is_empty() { None } else { Some(format!("sym-{}", id.to_lowercase())) }
}

/// Position, size and visibility.
fn base_props(layer: &SketchLayer, placement: &Placement) -> NodeProps {
    let mut props = NodeProps::default();
    set_box(&mut props, placement.x, placement.y, placement.width, placement.height);
    if layer.is_visible == Some(false) {
        props.visible = Some(BoolValue::Bool(false));
    }
    props
}

/// The angle Design turns a layer by (clockwise degrees); Sketch's runs counter-clockwise.
fn turn(layer: &SketchLayer) -> f32 {
    -finite(layer.rotation)
}

fn note_flips(ctx: &mut Ctx, layer: &SketchLayer) {
    if layer.is_flipped_horizontal || layer.is_flipped_vertical {
        ctx.notes.add("flipped layers (drawn unflipped)");
    }
}

/// An artboard or a symbol master. Its background colour is its fill; its own fills are not used by Sketch.
fn convert_frame(
    ctx: &mut Ctx, package: &mut Package, layer: SketchLayer, placement: &Placement, scope: &Scope,
    out: &mut Vec<NodeSpec>,
) {
    let mut look = style_look(ctx, package, &layer.style, Take::Everything);
    look.fills.clear();
    if let (true, Some(color)) = (layer.has_background_color, layer.background_color) {
        look.fills.push(Fill::solid(color.rgba()));
    }
    let mut props = base_props(&layer, placement);
    look.apply_to(&mut props);
    props.clip = Some(true);
    let child_scope = Scope { offset: V2::ZERO, depth: scope.depth + 1, inherited: None };
    let mut children = Vec::new();
    for child in layer.layers {
        convert_layer(ctx, package, child, &child_scope, &mut children);
    }
    let is_master = layer.class == "symbolMaster";
    let node_type = if is_master { NodeType::Component } else { NodeType::Frame };
    let mut spec = node(node_type, &layer.name, props);
    if is_master {
        spec.key = symbol_key(&layer.symbol_id);
    }
    spec.children = children;
    out.push(spec);
}

/// A group, or a shape group (shapes drawn with the group's own fills and borders).
fn convert_group(
    ctx: &mut Ctx, package: &mut Package, layer: SketchLayer, placement: &Placement, scope: &Scope,
    out: &mut Vec<NodeSpec>,
) {
    let is_shape_group = layer.class == "shapeGroup";
    let own_look = if is_shape_group { Some(style_look(ctx, package, &layer.style, Take::Everything)) } else { None };
    if is_shape_group && layer.boolean_operation >= 0 {
        ctx.notes.add("boolean shape operations (the shapes stay separate)");
    }
    if finite(layer.rotation).abs() > 0.01 {
        ctx.notes.add("rotated groups (rotation dropped)");
    }
    let inherited = own_look.as_ref().or(scope.inherited);
    let child_scope = Scope { offset: v2(placement.x, placement.y), depth: scope.depth + 1, inherited };
    let mut children = Vec::new();
    for child in layer.layers {
        convert_layer(ctx, package, child, &child_scope, &mut children);
    }
    if children.is_empty() {
        return;
    }
    let mut props = NodeProps::default();
    if layer.is_visible == Some(false) {
        props.visible = Some(BoolValue::Bool(false));
    }
    let mut spec = node(NodeType::Group, &layer.name, props);
    spec.children = children;
    out.push(spec);
}

/// A rectangle, an oval or a shape drawn from points.
fn convert_shape(
    ctx: &mut Ctx, package: &mut Package, layer: SketchLayer, kind: Kind, placement: &Placement, scope: &Scope,
    out: &mut Vec<NodeSpec>,
) {
    let mut look = match scope.inherited {
        Some(group_look) => group_look.clone(),
        None => style_look(ctx, package, &layer.style, Take::Everything),
    };
    note_flips(ctx, &layer);
    match kind {
        Kind::Path => {
            let Some(points) = path_points(ctx, &layer, placement) else { return };
            let closed = layer.is_closed.unwrap_or(true);
            if !closed {
                // An open path has no inside to fill.
                look.fills.clear();
            }
            let theta = turn(&layer).to_radians();
            let half = v2(placement.width * 0.5, placement.height * 0.5);
            let centre = v2(placement.x, placement.y) + half;
            let to_parent = |local: V2| centre + (local - half).rotate(theta);
            let Some(placed) = place_path(points, closed, to_parent) else {
                ctx.notes.add("paths that could not be drawn");
                return;
            };
            out.push(path_node(ctx, &layer.name, placed, look, turn(&layer)));
        }
        Kind::Rectangle | Kind::Oval => {
            let mut props = base_props(&layer, placement);
            let node_type = if matches!(kind, Kind::Oval) {
                NodeType::Ellipse
            } else {
                look.radii = Some(rectangle_radii(&layer));
                NodeType::Rect
            };
            look.apply_to(&mut props);
            let mut spec = node(node_type, &layer.name, props);
            ctx.rotate(&mut spec, turn(&layer));
            out.push(spec);
        }
        Kind::Frame | Kind::Group | Kind::ShapeGroup | Kind::Text | Kind::Bitmap | Kind::Instance | Kind::Other => {}
    }
}

/// A rectangle's corner radii: each corner point's own, else the layer's single radius.
fn rectangle_radii(layer: &SketchLayer) -> [f32; 4] {
    let mut radii = [0.0; 4];
    if layer.points.len() == 4 {
        for point in &layer.points {
            let Some((x, y)) = parse_point(&point.point) else { continue };
            // Top left, top right, bottom right, bottom left, by which side of the box centre the corner is on.
            let index = match (x >= 0.5, y >= 0.5) {
                (false, false) => 0,
                (true, false) => 1,
                (true, true) => 2,
                (false, true) => 3,
            };
            radii[index] = finite(point.corner_radius);
        }
    }
    if radii.iter().all(|radius| *radius == 0.0) {
        return [finite(layer.fixed_radius); 4];
    }
    radii
}

/// A path's points in the layer's own space (its frame's top-left is the origin), curves as outgoing handles.
fn path_points(ctx: &mut Ctx, layer: &SketchLayer, placement: &Placement) -> Option<Vec<PathPoint>> {
    let (width, height) = (placement.width, placement.height);
    let local = |(x, y): (f32, f32)| v2(finite(x) * width, finite(y) * height);
    let mut points = Vec::with_capacity(layer.points.len());
    let mut is_approximated = false;
    for point in &layer.points {
        let Some(anchor) = parse_point(&point.point).map(local) else {
            ctx.notes.add("paths with unreadable points");
            return None;
        };
        let handle_of = |is_set: bool, text: &str| -> V2 {
            if !is_set {
                return V2::ZERO;
            }
            parse_point(text).map_or(V2::ZERO, |control| local(control) - anchor)
        };
        let outgoing = handle_of(point.has_curve_from, &point.curve_from);
        let incoming = handle_of(point.has_curve_to, &point.curve_to);
        if !is_mirrored(outgoing, incoming) {
            is_approximated = true;
        }
        points.push(PathPoint { p: anchor, handle: outgoing });
    }
    if is_approximated {
        ctx.notes.add("curves with unequal handles (drawn with mirrored handles)");
    }
    Some(points)
}

/// `"{0.5, 1}"` as a pair of numbers.
fn parse_point(text: &str) -> Option<(f32, f32)> {
    let inner = text.trim().trim_start_matches('{').trim_end_matches('}');
    let (x, y) = inner.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

fn convert_text(
    ctx: &mut Ctx, package: &mut Package, layer: SketchLayer, placement: &Placement, out: &mut Vec<NodeSpec>,
) {
    let Some(attributed) = layer.attributed_string.as_ref().filter(|attributed| !attributed.string.is_empty()) else {
        ctx.notes.add("text layers without readable text");
        return;
    };
    note_flips(ctx, &layer);
    // The first run styles the whole text; Design keeps one style per text here.
    let style_of_layer = layer.style.text_style.as_ref().and_then(|style| style.encoded_attributes.clone());
    let first = match attributed.attributes.first() {
        Some(run) => run.attributes.clone(),
        None => style_of_layer.unwrap_or_default(),
    };
    let signature = |attributes: &TextAttributes| {
        format!("{:?}{:?}", attributes.font, attributes.color.or(attributes.ns_color))
    };
    let first_signature = signature(&first);
    if attributed.attributes.iter().skip(1).any(|run| signature(&run.attributes) != first_signature) {
        ctx.notes.add("text spans with their own style (the first span's style is used)");
    }

    let font = first.font.as_ref().map(|font| &font.attributes);
    let size = match font {
        Some(font) if font.size > 0.0 => finite(font.size).clamp(MIN_FONT_SIZE, MAX_FONT_SIZE),
        _ => DEFAULT_FONT_SIZE,
    };
    let (family, weight) = match font {
        Some(font) => font_from_postscript(&font.name),
        None => (String::new(), 400),
    };
    let color = first.color.or(first.ns_color).map_or(Rgba::rgb(0, 0, 0), |color| color.rgba());
    let paragraph = first.paragraph.as_ref().or(first.ns_paragraph.as_ref());
    let text_align = match paragraph.map_or(0, |paragraph| paragraph.alignment) {
        1 => TextAlign::Right,
        2 => TextAlign::Center,
        3 => TextAlign::Justify,
        _ => TextAlign::Left,
    };
    let line_height = paragraph.and_then(|paragraph| {
        let height = if paragraph.maximum_line_height > 0.0 {
            paragraph.maximum_line_height
        } else {
            paragraph.minimum_line_height
        };
        if height > 0.0 { Some(finite(height) / size) } else { None }
    });
    let string = match first.transform {
        Some(1) => attributed.string.to_uppercase(),
        Some(2) => attributed.string.to_lowercase(),
        _ => attributed.string.clone(),
    };
    let string = clip_text(&string, &mut ctx.notes);

    let mut props = base_props(&layer, placement);
    props.text = Some(string);
    props.font_size = Some(NumberValue::Number(size));
    if !family.is_empty() {
        props.font_family = Some(family);
    }
    props.font_weight = Some(weight);
    props.line_height = line_height;
    props.letter_spacing = first.kerning.or(first.ns_kern).map(finite);
    props.text_align = Some(text_align);
    props.vertical_align = Some(match first.vertical_alignment {
        Some(1) => VerticalAlign::Middle,
        Some(2) => VerticalAlign::Bottom,
        _ => VerticalAlign::Top,
    });
    props.color = Some(ColorValue::Rgba(color.0));
    // Sketch's behaviours: 0 grows with its text, 1 has a fixed width, 2 a fixed size.
    props.text_growth = Some(match layer.text_behaviour {
        0 => {
            props.width = None;
            props.height = None;
            TextGrowth::Auto
        }
        1 => {
            props.height = None;
            TextGrowth::FixedWidth
        }
        _ => TextGrowth::FixedSize,
    });
    let look = style_look(ctx, package, &layer.style, Take::EffectsOnly);
    props.opacity = look.opacity.filter(|opacity| *opacity < 0.999);
    if !look.effects.is_empty() {
        props.effects = Some(look.effects);
    }
    let mut spec = node(NodeType::Text, &layer.name, props);
    ctx.rotate(&mut spec, turn(&layer));
    out.push(spec);
}

fn convert_bitmap(
    ctx: &mut Ctx, package: &mut Package, layer: SketchLayer, placement: &Placement, out: &mut Vec<NodeSpec>,
) {
    let Some(reference) = layer.image.as_ref().map(|image| image.reference.clone()) else {
        ctx.notes.add("pictures that could not be read");
        return;
    };
    let Some(asset) = package.picture(&reference, &mut ctx.notes) else { return };
    note_flips(ctx, &layer);
    let mut look = style_look(ctx, package, &layer.style, Take::Everything);
    look.fills.clear();
    let mut props = base_props(&layer, placement);
    look.apply_to(&mut props);
    props.asset = Some(asset);
    let mut spec = node(NodeType::Image, &layer.name, props);
    ctx.rotate(&mut spec, turn(&layer));
    out.push(spec);
}

/// An instance of a symbol. Its overrides are dropped; the apply step links it to its main (or empties it).
fn convert_instance(
    ctx: &mut Ctx, package: &mut Package, layer: SketchLayer, placement: &Placement, out: &mut Vec<NodeSpec>,
) {
    let Some(key) = symbol_key(&layer.symbol_id) else {
        ctx.notes.add("symbol instances without a symbol");
        return;
    };
    ctx.notes.add_many("symbol overrides (the instance shows its main as it is)", layer.override_values.len().min(1));
    if finite(layer.rotation).abs() > 0.01 {
        ctx.notes.add("rotated symbol instances (rotation dropped)");
    }
    let look = style_look(ctx, package, &layer.style, Take::EffectsOnly);
    let mut props = base_props(&layer, placement);
    props.opacity = look.opacity.filter(|opacity| *opacity < 0.999);
    let mut spec = node(NodeType::Instance, &layer.name, props);
    spec.component.component = Some(NodeRef::Key(key));
    out.push(spec);
}

// ---------------------------------------------------------------------------------------------------------------
// Styles.

/// How much of a style to read: a text or an instance has no fills or borders of its own.
#[derive(Clone, Copy)]
enum Take {
    Everything,
    EffectsOnly,
}

fn style_look(ctx: &mut Ctx, package: &mut Package, style: &SketchStyle, take: Take) -> Look {
    let mut look = Look::default();
    if matches!(take, Take::Everything) {
        for fill in style.fills.iter().filter(|fill| fill.is_enabled.unwrap_or(true)) {
            if let Some(made) = fill_of(&mut ctx.notes, package, fill) {
                look.fills.push(made);
            }
        }
        let mut borders = style.borders.iter().filter(|border| border.is_enabled.unwrap_or(true));
        if let Some(border) = borders.next() {
            if border.thickness > 0.0 {
                look.stroke = Some((border.color.rgba(), finite(border.thickness)));
            }
            if border.position == 2 {
                ctx.notes.add("borders outside the shape (drawn centred)");
            }
            if border.fill_type != 0 {
                ctx.notes.add("gradient borders (their first colour is used)");
            }
        }
        ctx.notes.add_many("extra borders (only the first is kept)", borders.count());
    }
    for shadow in style.shadows.iter().filter(|shadow| shadow.is_enabled.unwrap_or(true)) {
        look.effects.push(Effect { kind: EffectKind::DropShadow(shadow_of(shadow)), is_visible: true });
    }
    for shadow in style.inner_shadows.iter().filter(|shadow| shadow.is_enabled.unwrap_or(true)) {
        look.effects.push(Effect { kind: EffectKind::InnerShadow(shadow_of(shadow)), is_visible: true });
    }
    if let Some(blur) = style.blur.as_ref().filter(|blur| blur.is_enabled.unwrap_or(false)) {
        let radius = finite(blur.radius).max(0.0);
        match blur.kind {
            0 => look.effects.push(Effect { kind: EffectKind::LayerBlur { radius }, is_visible: true }),
            3 => look.effects.push(Effect { kind: EffectKind::BackgroundBlur { radius }, is_visible: true }),
            _ => ctx.notes.add("motion and zoom blurs"),
        }
    }
    if let Some(context) = &style.context_settings {
        look.opacity = context.opacity.map(|opacity| finite(opacity).clamp(0.0, 1.0));
        if context.blend_mode != 0 {
            ctx.notes.add("blend modes (drawn normal)");
        }
    }
    look.limit();
    look
}

fn shadow_of(shadow: &SketchShadow) -> Shadow {
    Shadow {
        offset: v2(finite(shadow.offset_x), finite(shadow.offset_y)),
        blur: finite(shadow.blur_radius).max(0.0),
        spread: finite(shadow.spread),
        color: shadow.color.rgba(),
        variable: None,
    }
}

fn fill_of(notes: &mut Notes, package: &mut Package, fill: &SketchFill) -> Option<Fill> {
    let opacity = fill.context_settings.as_ref().and_then(|context| context.opacity).unwrap_or(1.0);
    let kind = match fill.fill_type {
        0 => FillKind::Solid { color: fill.color.rgba() },
        1 => match fill.gradient.as_ref().and_then(gradient_of) {
            Some(kind) => kind,
            None => {
                notes.add("gradients that could not be read");
                return None;
            }
        },
        4 => {
            let reference = fill.image.as_ref().map(|image| image.reference.clone())?;
            let asset = package.picture(&reference, notes)?;
            // Sketch's pattern types: 0 tile, 1 fill, 2 stretch, 3 fit.
            let fit = match fill.pattern_fill_type {
                0 => ImageFit::Tile,
                3 => ImageFit::Fit,
                _ => ImageFit::Fill,
            };
            FillKind::Image { asset, fit, scale: 1.0 }
        }
        other => {
            notes.add(&format!("fills of type {other}"));
            return None;
        }
    };
    Some(Fill { kind, opacity: finite(opacity).clamp(0.0, 1.0), is_visible: true })
}

fn gradient_of(gradient: &SketchGradient) -> Option<FillKind> {
    let mut stops: Vec<GradientStop> = gradient
        .stops
        .iter()
        .map(|stop| GradientStop::new(finite(stop.position).clamp(0.0, 1.0), stop.color.rgba()))
        .collect();
    if stops.len() < 2 {
        return None;
    }
    stops.truncate(MAX_STOPS);
    stops.sort_by(|a, b| a.at.total_cmp(&b.at));
    match gradient.gradient_type {
        0 => {
            let (from_x, from_y) = parse_point(&gradient.from)?;
            let (to_x, to_y) = parse_point(&gradient.to)?;
            let angle_degrees = finite((to_y - from_y).atan2(to_x - from_x).to_degrees());
            Some(FillKind::Linear { angle_degrees, stops })
        }
        1 => Some(FillKind::Radial { stops }),
        // ponytail: Sketch's angular gradient is taken to start at 12 o'clock like CSS (-90 degrees here); check it
        // against a real file.
        _ => Some(FillKind::Angular { angle_degrees: -90.0, stops }),
    }
}
