//! SVG export (K1, spec Requirement 5): a selection or a frame as one SVG file whose `viewBox` fits it.
//!
//! What is drawn: rectangles (with their corner radius), ellipses, pen paths (bezier curves kept), text labels as
//! `<text>` (font family, size, weight, colour, italic, line height, letter and paragraph spacing, alignment, case
//! and max lines; Markdown reduced to its words, one `<tspan>` per line, wrapped at the box width with the same
//! metrics layout uses, `text_metrics.rs`), frames (their fill and corner radius, and a clip path around their
//! content when they clip it), Phosphor icons (their paths in the icon's colour), and images: PNG, JPEG, GIF and WebP as
//! `data:` URIs, SVG files inlined as a nested `<svg>` (the stored file was sanitised on import, and `svg::sanitize`
//! refuses embedded SVG data URIs). Every item keeps its position, rotation, scale and opacity, its fill and its
//! stroke. Exporting a frame exports what is inside it (`kinds/frame.rs`).
//!
//! What is left out is reported in [`SvgExport::skipped`]: cards with no SVG form (notes, video, links, board
//! cards, to-dos and the rest) and images whose file is missing. Hidden items, and what is inside a hidden frame,
//! are left out without a word, as they are on the board.
//!
//! The function only reads: assets come through `read_asset`, so this file stays free of file access (the app and
//! `fc-mcp` read `assets/` themselves).
//!
//! Design shapes: polygons and stars as `<polygon>`, groups as `<g>` (a mask group clips its other members to its
//! lowest one with a `<clipPath>`), and an item's design paint (stacked fills, gradients, image fills, stroke
//! position, dashes, caps and joins, shadows, layer blur, blend mode) through `svg/paint.rs`.
//!
//! Background blur (D7.5) has no SVG filter, so a frosted shape gets a blurred copy of what is behind it, clipped to
//! its outline, written right before it (`svg/glass.rs`).
//!
//! Layer blur and blend modes on the canvas (D7.4, D9.2) take pictures made from this export (`svg/layer.rs`).
//!
//! Motion's track mattes (MO8.9) come in through [`Framing::mattes`]: a matted node is drawn inside a `<mask>` made
//! from its source's picture, and the source isn't drawn itself (`svg/matte.rs`). Design exports pass none. A node
//! with Preserve transparency (MO8.8, [`Framing::keeps_transparency`]) is drawn inside a mask of the siblings
//! drawn before it.
//!
//! Writing into a `String` can't fail, so the `fmt::Result` of each `write!` is dropped with `let _`.

mod corners;
pub mod glass;
pub mod layer;
mod matte;
mod paint;

use crate::command::CommandError;
use crate::kinds::frame;
use crate::corners::CornerRadii;
use crate::math::{Aabb, V2, v2};
use crate::model::{Document, Id, Item, ItemKind, PathPoint, Rgba, Transform};
use crate::assets::MediaKind;
use crate::typography::{TextAlign, TextResize, VerticalAlign};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;

/// Most items one export takes, so a bad call can't stall the board.
pub const MAX_ITEMS: usize = 10_000;
/// The biggest SVG an export writes. Embedded photos are what makes a file big; 64 MB holds dozens of them.
pub const MAX_SVG_BYTES: usize = 64 * 1024 * 1024;
/// Text line height, as a multiple of the font size: the app's body text (20 px lines at 14 px).
const LINE_HEIGHT: f32 = 1.43;
/// Where the first baseline sits under the top of a text box, as a multiple of the font size (Inter's ascent).
const FIRST_BASELINE: f32 = 0.97;
/// The family written when a label has none: the app font, then any sans-serif.
const DEFAULT_FAMILY: &str = "Inter, sans-serif";

/// The SVG of an export and what it left out.
#[derive(Clone, Debug, PartialEq)]
pub struct SvgExport {
    pub svg: String,
    /// The drawing's size in user units (world units): the `width` and `height` of the root.
    pub size: V2,
    pub skipped: Vec<SkippedItem>,
}

/// A precomposited 3D context at its position in the ordinary 2D draw tree.
pub struct ProjectionPicture {
    pub bounds: Aabb,
    pub png: Vec<u8>,
}

/// An item the export left out, and why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SkippedItem {
    pub item: Id,
    /// The item's kind, as the app names it ("Note", "Video").
    pub kind: String,
    pub reason: String,
}

/// The SVG of `items` on `doc` (frames bring their content along), reading image files through `read_asset`
/// (asset id → bytes). Refuses an empty list, an unknown id, and a selection with nothing that SVG can draw.
pub fn export(
    doc: &Document,
    items: &[Id],
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<SvgExport, CommandError> {
    if let [id] = items
        && let Some(slice) = doc.item(*id)
        && matches!(&slice.kind, ItemKind::Frame(frame) if frame.role == frame::FrameRole::Slice)
    {
        let area = slice.transform.aabb();
        let artwork: Vec<_> = doc.items.iter().filter(|item| {
            !matches!(&item.kind, ItemKind::Frame(frame) if !frame.role.is_artboard())
        }).map(|item| item.id).collect();
        return export_framed(doc, &artwork, read_asset, Framing { area: Some(area), ..Framing::default() });
    }
    export_framed(doc, items, read_asset, Framing::default())
}

/// The page an export is drawn on: by default the box around what is drawn, on nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Framing {
    /// Draw exactly this world box (a composition's frame): what sticks out is cut, a gap stays empty.
    pub area: Option<Aabb>,
    /// Paint this colour under everything.
    pub background: Option<Rgba>,
    /// A composition's track mattes, by matted node (`motion::evaluate::mattes`).
    pub mattes: std::collections::BTreeMap<Id, crate::motion::composition::Matte>,
    /// The nodes that keep the transparency below them (`motion::evaluate::keeps_transparency`): each is drawn only
    /// where the siblings behind it are.
    pub keeps_transparency: std::collections::BTreeSet<Id>,
}

/// [`export`] on the page `framing` gives (Motion's frame renders: the frame's box, whatever slides out of it).
pub fn export_framed(
    doc: &Document,
    items: &[Id],
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    framing: Framing,
) -> Result<SvgExport, CommandError> {
    if !crate::projection::Scopes::new(doc).selected_roots(doc, items).is_empty() {
        return Err(CommandError("SVG cannot represent Design 3D projection; export a PNG instead".into()));
    }
    export_inner(doc, items, read_asset, framing, &HashMap::new(), true)
}

/// Wrap projected pictures and unaffected 2D layers in the same draw tree, for rasterization only.
pub fn export_raster(
    doc: &Document,
    items: &[Id],
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    pictures: &HashMap<Id, ProjectionPicture>,
) -> Result<SvgExport, CommandError> {
    export_inner(doc, items, read_asset, Framing::default(), pictures, true)
}

fn export_inner(
    doc: &Document,
    items: &[Id],
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    framing: Framing,
    pictures: &HashMap<Id, ProjectionPicture>,
    with_glass: bool,
) -> Result<SvgExport, CommandError> {
    if items.is_empty() {
        return Err(CommandError("pick at least one item to export".into()));
    }
    if items.len() > MAX_ITEMS {
        return Err(CommandError(format!("an export takes at most {MAX_ITEMS} items")));
    }
    let known: HashSet<Id> = doc.items.iter().map(|item| item.id).collect();
    if let Some(missing) = items.iter().find(|id| !known.contains(id)) {
        return Err(CommandError(format!("item {missing} does not exist on this board")));
    }
    let parents = with_groups(doc, frame::parents(doc));
    let chosen = with_frame_contents(doc, &parents, items);
    let chosen: Vec<Id> = chosen.into_iter().collect();
    let chosen: HashSet<Id> = crate::kinds::group::with_members(doc, &chosen).into_iter().collect();
    let mut skipped = Vec::new();
    let mut shapes: Vec<Shape<'_>> = Vec::new();
    for item in doc.items.iter().filter(|item| chosen.contains(&item.id)) {
        if is_hidden(doc, &parents, item) {
            continue;
        }
        if matches!(&item.kind, ItemKind::Frame(frame) if !frame.role.is_artboard()) {
            continue;
        }
        if let Some(picture) = pictures.get(&item.id) {
            shapes.push(Shape { item, body: Body::Rect { radii: Default::default() }, painted: None, projection: Some(picture) });
            continue;
        }
        if !pictures.is_empty() && ancestor_has_picture(&parents, pictures, item.id) {
            continue;
        }
        match Shape::of(item, read_asset) {
            Ok(shape) => shapes.push(shape),
            Err(reason) => skipped.push(SkippedItem { item: item.id, kind: item.kind.label().to_owned(), reason }),
        }
    }
    if shapes.is_empty() {
        return Err(CommandError(nothing_drawable(&skipped)));
    }
    let exported: HashSet<Id> = shapes.iter().map(|shape| shape.item.id).collect();
    let holders = exported_holders(&parents, &exported);
    let bounds = framing.area.unwrap_or_else(|| drawing_bounds(&shapes, &holders));
    let size = bounds.max - bounds.min;
    let mut svg = String::new();
    let _ = write!(
        svg,
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink""#,
            r#" width="{}" height="{}" viewBox="{} {} {} {}">"#
        ),
        num(size.x),
        num(size.y),
        num(bounds.min.x),
        num(bounds.min.y),
        num(size.x),
        num(size.y),
    );
    if let Some(background) = framing.background {
        let _ = write!(
            svg,
            r#"<rect x="{}" y="{}" width="{}" height="{}"{}/>"#,
            num(bounds.min.x),
            num(bounds.min.y),
            num(size.x),
            num(size.y),
            color_attribute("fill", background),
        );
    }
    let glass = if with_glass {
        glass_layers(doc, &parents, &shapes, &exported, read_asset, &mut skipped)
    } else {
        HashMap::new()
    };
    let tree = Tree::new(&shapes, &holders, (&framing.mattes, &framing.keeps_transparency), bounds, glass);
    tree.write_siblings(&mut svg, &tree.roots);
    svg.push_str("</svg>");
    if svg.len() > MAX_SVG_BYTES {
        return Err(CommandError(format!("the SVG would be over {} MB", MAX_SVG_BYTES / (1024 * 1024))));
    }
    Ok(SvgExport { svg, size, skipped })
}

/// Most bytes of glass layers one export writes: each copies the items behind a frosted shape, images included.
const MAX_GLASS_BYTES: usize = MAX_SVG_BYTES / 4;

/// The glass layer of every frosted shape in the export, by item (`svg/glass.rs`). A layer that would take the
/// export past [`MAX_GLASS_BYTES`] is left out and reported.
fn glass_layers(
    doc: &Document,
    parents: &HashMap<Id, Id>,
    shapes: &[Shape<'_>],
    exported: &HashSet<Id>,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    skipped: &mut Vec<SkippedItem>,
) -> HashMap<Id, String> {
    let is_exported = |item: &Item| exported.contains(&item.id);
    let mut layers = HashMap::new();
    let mut bytes = 0;
    for shape in shapes.iter().filter(|shape| shape.projection.is_none()) {
        let Some(glass) = glass::behind(doc, parents, shape.item, &is_exported) else { continue };
        let Some(layer) = glass.layer(read_asset) else { continue };
        if bytes + layer.len() > MAX_GLASS_BYTES {
            let reason = "its background blur was left out: the pictures behind it make the SVG too big".to_owned();
            skipped.push(SkippedItem { item: shape.item.id, kind: shape.item.kind.label().to_owned(), reason });
            continue;
        }
        bytes += layer.len();
        layers.insert(shape.item.id, layer);
    }
    layers
}

fn ancestor_has_picture(parents: &HashMap<Id, Id>, pictures: &HashMap<Id, ProjectionPicture>, id: Id) -> bool {
    std::iter::successors(parents.get(&id).copied(), |id| parents.get(id).copied())
        .take(parents.len())
        .any(|id| pictures.contains_key(&id))
}

/// The frame or group each item is drawn inside, as the export nests them (Lottie's export follows the same tree).
pub fn drawing_parents(doc: &Document) -> HashMap<Id, Id> {
    with_groups(doc, frame::parents(doc))
}

/// The frame each item is inside, with a group member's group in place of its frame: a member is written inside
/// its group's `<g>`, and the group inside the frame.
fn with_groups(doc: &Document, mut parents: HashMap<Id, Id>) -> HashMap<Id, Id> {
    for item in &doc.items {
        if let Some(group) = item.group {
            parents.insert(item.id, group);
        }
    }
    parents
}

/// The refusal when nothing can be drawn, naming what was left out.
fn nothing_drawable(skipped: &[SkippedItem]) -> String {
    if skipped.is_empty() {
        return "every picked item is hidden".into();
    }
    let kinds: Vec<&str> = skipped.iter().map(|item| item.kind.as_str()).collect();
    format!("nothing to export: SVG can't draw {}", kinds.join(", "))
}

/// The picked items plus everything inside the picked frames.
fn with_frame_contents(doc: &Document, parents: &HashMap<Id, Id>, items: &[Id]) -> HashSet<Id> {
    let mut chosen: HashSet<Id> = items.iter().copied().collect();
    let is_chosen_frame = |item: &&Item| chosen.contains(&item.id) && frame::is_frame(&item.kind);
    let frames: Vec<Id> = doc.items.iter().filter(is_chosen_frame).map(|item| item.id).collect();
    for item in &doc.items {
        if frames.iter().any(|frame| frame::is_inside(parents, item.id, *frame)) {
            chosen.insert(item.id);
        }
    }
    chosen
}

/// Whether the item, or a frame around it, is hidden.
fn is_hidden(doc: &Document, parents: &HashMap<Id, Id>, item: &Item) -> bool {
    if item.is_hidden {
        return true;
    }
    let mut current = item.id;
    while let Some(parent) = parents.get(&current) {
        if doc.item(*parent).is_some_and(|frame| frame.is_hidden) {
            return true;
        }
        current = *parent;
    }
    false
}

/// One item drawn on its own, as an SVG of its box.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemPicture {
    pub svg: String,
    /// The picture's size (world units, whole numbers): the item's box with room for its stroke and effects.
    pub size: V2,
}

/// Room around a picture for anything a stroke or effect draws past the box edge (world units).
const PICTURE_MARGIN: f32 = 2.0;

/// The item alone, at rest and in its own space: its fill, stroke, text, picture and effects, without its
/// position, rotation, scale, opacity or what is inside it (a frame's content). The item's centre is the picture's
/// centre. For formats that can't draw the item themselves (Lottie draws texts, icons and images this way).
pub fn item_picture(item: &Item, read_asset: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<ItemPicture, String> {
    let shape = Shape::of(item, read_asset)?;
    let reach = effect_reach(item) + item.style.stroke_width.max(0.0) + PICTURE_MARGIN;
    let width = (item.transform.size.x.max(0.0) + 2.0 * reach).ceil().max(1.0);
    let height = (item.transform.size.y.max(0.0) + 2.0 * reach).ceil().max(1.0);
    let (effects, effect_defs) = paint::group_effects(item);
    let mut svg = String::new();
    let _ = write!(
        svg,
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink""#,
            r#" width="{}" height="{}" viewBox="{} {} {} {}"><g{}>{}"#
        ),
        num(width),
        num(height),
        num(-width * 0.5),
        num(-height * 0.5),
        num(width),
        num(height),
        effects,
        effect_defs,
    );
    shape.write_element(&mut svg);
    svg.push_str("</g></svg>");
    Ok(ItemPicture { svg, size: v2(width, height) })
}

/// How far past its box an item's shadows and blur reach (world units).
fn effect_reach(item: &Item) -> f32 {
    let Some(design_paint) = &item.paint else { return 0.0 };
    let reach = |effect: &crate::paint::EffectKind| match effect {
        crate::paint::EffectKind::DropShadow(shadow) => {
            shadow.offset.x.abs().max(shadow.offset.y.abs()) + shadow.blur * 1.5 + shadow.spread.max(0.0)
        }
        crate::paint::EffectKind::LayerBlur { radius } => radius * 1.5,
        crate::paint::EffectKind::InnerShadow(_) | crate::paint::EffectKind::BackgroundBlur { .. } => 0.0,
    };
    design_paint.visible_effects().map(reach).fold(0.0, f32::max)
}

/// For every exported item inside an exported frame, the nearest such frame.
fn exported_holders(parents: &HashMap<Id, Id>, exported: &HashSet<Id>) -> HashMap<Id, Id> {
    let mut holders = HashMap::new();
    for id in exported {
        let mut current = *id;
        while let Some(parent) = parents.get(&current) {
            if exported.contains(parent) {
                holders.insert(*id, *parent);
                break;
            }
            current = *parent;
        }
    }
    holders
}

/// The box around everything drawn, strokes included. Content clipped by an exported frame doesn't count.
fn drawing_bounds(shapes: &[Shape<'_>], holders: &HashMap<Id, Id>) -> Aabb {
    let clipping: HashSet<Id> = shapes.iter().filter(|shape| shape.clips()).map(|shape| shape.item.id).collect();
    let mut bounds: Option<Aabb> = None;
    for shape in shapes {
        let is_clipped = holders.get(&shape.item.id).is_some_and(|holder| clipping.contains(holder));
        if is_clipped {
            continue;
        }
        let item_bounds = shape.bounds();
        bounds = Some(match bounds {
            Some(all) => Aabb { min: all.min.min(item_bounds.min), max: all.max.max(item_bounds.max) },
            None => item_bounds,
        });
    }
    bounds.expect("there is at least one shape")
}

/// An item SVG can draw, with what it needs.
struct Shape<'a> {
    item: &'a Item,
    body: Body,
    /// The element drawn with the item's design paint (`svg/paint.rs`), when it has some.
    painted: Option<String>,
    projection: Option<&'a ProjectionPicture>,
}

enum Body {
    Rect { radii: CornerRadii },
    Ellipse,
    Path { d: String, closed: bool },
    Text { lines: Vec<String>, font_size: f32 },
    Frame { clips_content: bool, radii: CornerRadii },
    /// A Phosphor icon: the paths inside its 256 × 256 `viewBox`.
    Icon { content: &'static str },
    /// A polygon or star: its corners as `points`.
    Polygon { points: String },
    /// A group; a mask group's lowest member clips the others.
    Group { is_mask: bool },
    /// A raster image as a `data:` URI.
    Image { href: String },
    /// An SVG file: its `viewBox` and its content.
    Svg { view_box: Option<String>, content: String },
}

impl<'a> Shape<'a> {
    /// The shape of an item, or why SVG can't draw it.
    fn of(item: &'a Item, read_asset: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Shape<'a>, String> {
        let body = match &item.kind {
            ItemKind::Rect { .. } => Body::Rect { radii: crate::corners::radii_of(item) },
            ItemKind::Ellipse => Body::Ellipse,
            ItemKind::Path { points, closed } => Body::Path { d: path_data(points, *closed), closed: *closed },
            ItemKind::Text { font_size, .. } => {
                Body::Text { lines: crate::design_tree::text::lines(item), font_size: *font_size }
            }
            ItemKind::Frame(frame) => {
                Body::Frame { clips_content: frame.clips_content, radii: crate::corners::radii_of(item) }
            }
            ItemKind::Icon(icon) => match crate::kinds::icon::svg_content(&icon.name) {
                Some(content) => Body::Icon { content },
                None => return Err(format!("no Phosphor icon `{}`", icon.name)),
            },
            ItemKind::Polygon(polygon) => {
                let corners: Vec<String> = polygon
                    .outline(item.transform.size)
                    .iter()
                    .map(|corner| format!("{},{}", num(corner.x), num(corner.y)))
                    .collect();
                Body::Polygon { points: corners.join(" ") }
            }
            ItemKind::Group(group) => Body::Group { is_mask: group.is_mask },
            ItemKind::Media { asset, media: MediaKind::Image | MediaKind::Gif } => image_body(asset, read_asset)?,
            ItemKind::Media { media: MediaKind::Video, .. } => return Err("SVG has no video".into()),
            other => return Err(format!("a {} card has no SVG form", other.label().to_lowercase())),
        };
        let mut shape = Shape { item, body, painted: None, projection: None };
        if let (Some(design_paint), Some(geometry)) = (&item.paint, shape.geometry()) {
            let mut painted = String::new();
            paint::write_painted(&mut painted, item, design_paint, &geometry, shape.is_closed(), read_asset);
            shape.painted = Some(painted);
        }
        Ok(shape)
    }

    /// A shape's element with its geometry and without paint or the closing `/>`; `None` for text and images.
    fn geometry(&self) -> Option<String> {
        let size = self.item.transform.size;
        let half = size * 0.5;
        Some(match &self.body {
            Body::Rect { radii } | Body::Frame { radii, .. } => corners::box_element("", size, *radii),
            Body::Ellipse => format!(r#"<ellipse cx="0" cy="0" rx="{}" ry="{}""#, num(half.x), num(half.y)),
            Body::Path { d, .. } => format!(r#"<path d="{d}""#),
            Body::Polygon { points } => format!(r#"<polygon points="{points}""#),
            Body::Text { .. } | Body::Image { .. } | Body::Svg { .. } | Body::Group { .. } | Body::Icon { .. } => {
                return None;
            }
        })
    }

    /// Whether the shape is a closed area (it has a fill).
    fn is_closed(&self) -> bool {
        !matches!(self.body, Body::Path { closed: false, .. })
    }

    fn clips(&self) -> bool {
        matches!(self.body, Body::Frame { clips_content: true, .. })
    }

    /// World bounds, with half the stroke outside the box.
    fn bounds(&self) -> Aabb {
        if let Some(picture) = self.projection {
            return picture.bounds;
        }
        let bounds = self.item.transform.aabb();
        let has_sides = self.item.paint.as_ref().is_some_and(|paint| paint.stroke.sides.is_some());
        // A border with a width per side is inside the box.
        let stroke = if has_stroke(self.item) && !has_sides { self.item.style.stroke_width * 0.5 } else { 0.0 };
        Aabb { min: bounds.min - v2(stroke, stroke), max: bounds.max + v2(stroke, stroke) }
    }

    /// Writes the clip path of an image's rounded corners and returns the attribute that uses it; nothing for an
    /// image with square corners.
    fn rounded_clip(&self, out: &mut String) -> String {
        let radii = crate::corners::radii_of(self.item);
        if radii.is_square() {
            return String::new();
        }
        let id = self.item.id;
        let shape = corners::box_element("", self.item.transform.size, radii);
        let _ = write!(out, r#"<clipPath id="fc-corners-{id}">{shape}/></clipPath>"#);
        format!(r#" clip-path="url(#fc-corners-{id})""#)
    }

    /// The element in the item's local space (centred on 0, 0).
    fn write_element(&self, out: &mut String) {
        let item = self.item;
        let size = item.transform.size;
        let half = size * 0.5;
        if let Some(painted) = &self.painted {
            out.push_str(painted);
            return;
        }
        let paint = paint_attributes(item);
        match &self.body {
            Body::Rect { radii } | Body::Frame { radii, .. } => {
                let _ = write!(out, "{}{paint}/>", corners::box_element("", size, *radii));
            }
            Body::Icon { content } => {
                let side = crate::kinds::icon::VIEW_BOX_SIDE;
                let fill = color_attribute("fill", item.style.fill);
                let _ = write!(
                    out,
                    r#"<svg{} width="{}" height="{}" viewBox="0 0 {side} {side}"{fill}>{content}</svg>"#,
                    box_origin(half),
                    num(size.x),
                    num(size.y),
                );
            }
            Body::Polygon { points } => {
                let _ = write!(out, r#"<polygon points="{points}"{paint}/>"#);
            }
            Body::Group { .. } => {}
            Body::Ellipse => {
                let _ = write!(out, r#"<ellipse cx="0" cy="0" rx="{}" ry="{}"{paint}/>"#, num(half.x), num(half.y));
            }
            Body::Path { d, closed } => {
                let paint = if *closed { paint } else { stroke_only_attributes(item) };
                let _ = write!(out, r#"<path d="{d}"{paint}/>"#);
            }
            Body::Text { lines, font_size } => {
                write_text(out, item, lines, *font_size, &color_attribute("fill", item.style.text_color));
                if let Some(design_paint) = &item.paint {
                    let write = |out: &mut String, fill: &str| write_text(out, item, lines, *font_size, fill);
                    paint::write_text_fills(out, item, design_paint, &write);
                }
            }
            Body::Image { href } => {
                let clip = self.rounded_clip(out);
                let _ = write!(
                    out,
                    r#"<image{} width="{}" height="{}" preserveAspectRatio="none"{clip} href="{href}"/>"#,
                    box_origin(half),
                    num(size.x),
                    num(size.y),
                );
            }
            Body::Svg { view_box, content } => {
                let view_box = view_box.as_ref().map(|view_box| format!(r#" viewBox="{}""#, escape(view_box)));
                let view_box = view_box.unwrap_or_default();
                let clip = self.rounded_clip(out);
                let _ = write!(
                    out,
                    r#"<svg{} width="{}" height="{}"{view_box} preserveAspectRatio="none"{clip}>{content}</svg>"#,
                    box_origin(half),
                    num(size.x),
                    num(size.y),
                );
            }
        }
    }
}

/// `x` and `y` of a box centred on 0, 0.
fn box_origin(half: V2) -> String {
    format!(r#" x="{}" y="{}""#, num(-half.x), num(-half.y))
}

/// The body of an image card: a `data:` URI, or the SVG file inlined.
fn image_body(asset: &str, read_asset: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Body, String> {
    let Some(bytes) = read_asset(asset) else { return Err("its file is missing from the project".into()) };
    let extension = asset.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    let mime = match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => return svg_body(&bytes),
        _ => return Err(format!("SVG viewers can't show .{extension} images")),
    };
    Ok(Body::Image { href: format!("data:{mime};base64,{}", base64(&bytes)) })
}

/// An SVG file's `viewBox` and the markup inside its root, to nest in the export.
fn svg_body(bytes: &[u8]) -> Result<Body, String> {
    // Stored SVGs were sanitised on import; sanitising again costs little and keeps a file edited by hand out.
    let clean = crate::svg::sanitize(bytes).map_err(|error| error.to_string())?;
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let parsed = roxmltree::Document::parse_with_options(&clean, options).map_err(|error| error.to_string())?;
    let root = parsed.root_element();
    let view_box = match (root.attribute("viewBox"), crate::svg::size(&clean)) {
        (Some(view_box), _) => Some(view_box.to_owned()),
        (None, Some([width, height])) => Some(format!("0 0 {} {}", num(width), num(height))),
        (None, None) => None,
    };
    let content = match (root.first_child(), root.last_child()) {
        (Some(first), Some(last)) => clean.get(first.range().start..last.range().end).unwrap_or_default().to_owned(),
        _ => String::new(),
    };
    Ok(Body::Svg { view_box, content })
}

/// The path's `d`: the same segments `Item::path_outline` flattens (a straight line between two corner points,
/// else a cubic curve whose handles mirror at each point).
pub(crate) fn path_data(points: &[PathPoint], closed: bool) -> String {
    let mut d = String::new();
    let Some(first) = points.first() else { return d };
    let _ = write!(d, "M{} {}", num(first.p.x), num(first.p.y));
    let count = points.len();
    let segments = if closed { count } else { count.saturating_sub(1) };
    for index in 0..segments {
        let from = points[index];
        let to = points[(index + 1) % count];
        if from.handle == V2::ZERO && to.handle == V2::ZERO {
            let _ = write!(d, " L{} {}", num(to.p.x), num(to.p.y));
            continue;
        }
        let control_out = from.p + from.handle;
        let control_in = to.p - to.handle;
        let _ = write!(
            d,
            " C{} {} {} {} {} {}",
            num(control_out.x),
            num(control_out.y),
            num(control_in.x),
            num(control_in.y),
            num(to.p.x),
            num(to.p.y)
        );
    }
    if closed {
        d.push_str(" Z");
    }
    d
}

/// A text label as `<text>`, painted with `fill` (a ` fill="…"` attribute, or nothing for a clip path).
fn write_text(out: &mut String, item: &Item, lines: &[String], font_size: f32, fill: &str) {
    let typeface = item.typeface.clone().unwrap_or_default();
    let typography = &typeface.typography;
    let family = typeface.family.map(|family| escape(&family)).unwrap_or_else(|| DEFAULT_FAMILY.to_owned());
    let half = item.transform.size * 0.5;
    let line_height = typography.line_height_percent.map_or(LINE_HEIGHT, |percent| percent / 100.0) * font_size;
    let shown: Vec<String> = match typography.max_lines {
        Some(max) => truncated_lines(lines, max as usize),
        None => lines.to_vec(),
    };
    // Rows with spans in their own size and weight carry their own line height and pieces (`design_tree::text`).
    let mut styled = crate::design_tree::text::styled(item).map(|styled| styled.rows);
    if let Some(rows) = &mut styled {
        rows.truncate(shown.len());
        if lines.len() > shown.len()
            && let Some(piece) = rows.last_mut().and_then(|row| row.pieces.last_mut())
        {
            piece.text.push('…');
        }
    }
    let styled_row = |index: usize| styled.as_ref().and_then(|rows| rows.get(index));
    let row_height = |index: usize| styled_row(index).map_or(line_height, |row| row.line_height);
    let text_height: f32 = (0..shown.len()).map(row_height).sum::<f32>()
        + typography.paragraph_spacing * shown.len().saturating_sub(1) as f32;
    let top = -half.y + vertical_offset(typography, item.transform.size.y, text_height);
    let (anchor, x) = match typography.align {
        TextAlign::Left | TextAlign::Justify => ("start", -half.x),
        TextAlign::Center => ("middle", 0.0),
        TextAlign::Right => ("end", half.x),
    };
    let spacing = typography.letter_spacing_percent / 100.0 * font_size;
    let mut extra = String::new();
    if anchor != "start" {
        let _ = write!(extra, r#" text-anchor="{anchor}""#);
    }
    if spacing != 0.0 {
        let _ = write!(extra, r#" letter-spacing="{}""#, num(spacing));
    }
    if typography.is_italic {
        extra.push_str(r#" font-style="italic""#);
    }
    let _ = write!(
        out,
        r#"<text font-family="{family}" font-size="{}" font-weight="{}"{fill}{extra}>"#,
        num(font_size),
        typeface.weight,
    );
    let mut row_top = top;
    for (index, line) in shown.iter().enumerate() {
        let height = row_height(index);
        let tallest = styled_row(index)
            .map_or(font_size, |row| row.pieces.iter().map(|piece| piece.font_size).fold(font_size, f32::max));
        let first_baseline = tallest * FIRST_BASELINE + (height - tallest * LINE_HEIGHT).max(0.0) * 0.5;
        let baseline = row_top + first_baseline;
        row_top += height + typography.paragraph_spacing;
        let _ = write!(out, r#"<tspan x="{}" y="{}">"#, num(x), num(baseline));
        match styled_row(index) {
            Some(row) => {
                for piece in &row.pieces {
                    write_piece(out, piece, font_size, typeface.weight);
                }
            }
            None => out.push_str(&escape(&crate::typography::apply_case(line, typography.case))),
        }
        out.push_str("</tspan>");
    }
    out.push_str("</text>");
}

/// One span of a row: a `<tspan>` that restates only what differs from the `<text>` it sits in. The words are
/// already cased (`design_tree::text::styled`).
fn write_piece(
    out: &mut String,
    piece: &crate::design_tree::text::StyledPiece,
    label_size: f32,
    label_weight: u16,
) {
    let mut attributes = String::new();
    if piece.font_size != label_size {
        let _ = write!(attributes, r#" font-size="{}""#, num(piece.font_size));
    }
    if piece.weight != label_weight {
        let _ = write!(attributes, r#" font-weight="{}""#, piece.weight);
    }
    if let Some(family) = &piece.family {
        let _ = write!(attributes, r#" font-family="{}""#, escape(family));
    }
    if let Some(spacing) = piece.letter_spacing {
        let _ = write!(attributes, r#" letter-spacing="{}""#, num(spacing));
    }
    if piece.is_italic {
        attributes.push_str(r#" font-style="italic""#);
    }
    match (piece.is_underlined, piece.is_struck) {
        (true, true) => attributes.push_str(r#" text-decoration="underline line-through""#),
        (true, false) => attributes.push_str(r#" text-decoration="underline""#),
        (false, true) => attributes.push_str(r#" text-decoration="line-through""#),
        (false, false) => {}
    }
    if let Some(color) = piece.color {
        attributes.push_str(&color_attribute("fill", color));
    }
    let _ = write!(out, "<tspan{attributes}>{}</tspan>", escape(&piece.text));
}

/// At most `max` lines, the last ending in "…" when lines were cut.
fn truncated_lines(lines: &[String], max: usize) -> Vec<String> {
    let mut shown: Vec<String> = lines.iter().take(max).cloned().collect();
    if lines.len() > max
        && let Some(last) = shown.last_mut()
    {
        last.push('…');
    }
    shown
}

/// How far down a fixed label's box its text starts.
fn vertical_offset(typography: &crate::typography::Typography, box_height: f32, text_height: f32) -> f32 {
    if typography.resize != TextResize::Fixed {
        return 0.0;
    }
    let room = (box_height - text_height).max(0.0);
    match typography.vertical_align {
        VerticalAlign::Top => 0.0,
        VerticalAlign::Middle => room * 0.5,
        VerticalAlign::Bottom => room,
    }
}

/// The items in draw order, each frame with the exported items inside it.
struct Tree<'s, 'a> {
    shapes: HashMap<Id, &'s Shape<'a>>,
    children: HashMap<Id, Vec<Id>>,
    roots: Vec<Id>,
    mattes: matte::Mattes<'s>,
    /// Each frosted shape's blurred copy of what is behind it, written before the shape (`svg/glass.rs`).
    glass: HashMap<Id, String>,
}

impl<'s, 'a> Tree<'s, 'a> {
    fn new(
        shapes: &'s [Shape<'a>],
        holders: &HashMap<Id, Id>,
        mattes: (&'s std::collections::BTreeMap<Id, crate::motion::composition::Matte>, &'s std::collections::BTreeSet<Id>),
        area: Aabb,
        glass: HashMap<Id, String>,
    ) -> Self {
        let mut children: HashMap<Id, Vec<Id>> = HashMap::new();
        let mut roots = Vec::new();
        for shape in shapes {
            match holders.get(&shape.item.id) {
                Some(holder) => children.entry(*holder).or_default().push(shape.item.id),
                None => roots.push(shape.item.id),
            }
        }
        let shapes = shapes.iter().map(|shape| (shape.item.id, shape)).collect();
        Tree { shapes, children, roots, mattes: matte::Mattes::new(mattes.0, mattes.1, area), glass }
    }

    /// Writes an item and what is inside it; a matte source only inside its mattes' masks.
    fn write(&self, out: &mut String, id: Id) {
        if self.mattes.is_hidden_source(id) {
            return;
        }
        self.write_matted(out, id);
    }

    /// Writes an item, inside its track matte's mask when it has one.
    fn write_matted(&self, out: &mut String, id: Id) {
        match self.mattes.of(id) {
            Some(matte) => self.write_with_matte(out, id, matte),
            None => self.write_item(out, id),
        }
    }

    fn write_item(&self, out: &mut String, id: Id) {
        let Some(shape) = self.shapes.get(&id) else { return };
        if let Some(picture) = shape.projection {
            let size = picture.bounds.max - picture.bounds.min;
            let _ = write!(
                out,
                r#"<image x="{}" y="{}" width="{}" height="{}" preserveAspectRatio="none" href="data:image/png;base64,{}"/>"#,
                num(picture.bounds.min.x),
                num(picture.bounds.min.y),
                num(size.x),
                num(size.y),
                base64(&picture.png),
            );
            return;
        }
        if let Some(glass) = self.glass.get(&id) {
            out.push_str(glass);
        }
        let transform = transform_attribute(&shape.item.transform);
        let opacity = opacity_attribute(shape.item.transform.opacity);
        let children = self.children.get(&id);
        let (effects, effect_defs) = paint::group_effects(shape.item);
        if let Body::Group { is_mask } = shape.body {
            self.write_group(out, id, is_mask, &format!("{opacity}{effects}"), &effect_defs);
            return;
        }
        let Body::Frame { clips_content, radii } = shape.body else {
            let _ = write!(out, "<g{transform}{opacity}{effects}>{effect_defs}");
            shape.write_element(out);
            out.push_str("</g>");
            return;
        };
        let _ = write!(out, "<g{opacity}><g{transform}{effects}>{effect_defs}");
        shape.write_element(out);
        out.push_str("</g>");
        let Some(children) = children else {
            out.push_str("</g>");
            return;
        };
        if clips_content {
            let size = shape.item.transform.size;
            let _ = write!(
                out,
                concat!(
                    r#"<clipPath id="fc-clip-{id}">{shape}/></clipPath>"#,
                    r#"<g clip-path="url(#fc-clip-{id})">"#
                ),
                shape = corners::box_element(&transform, size, radii),
                id = id,
            );
        } else {
            out.push_str("<g>");
        }
        self.write_siblings(out, children);
        out.push_str("</g></g>");
    }
}

impl Tree<'_, '_> {
    /// A group's `<g>` and its members. Members are in board space, so the group has no transform of its own. A
    /// mask group's lowest member becomes a clip path for the others and is not drawn.
    fn write_group(&self, out: &mut String, id: Id, is_mask: bool, attributes: &str, defs: &str) {
        let _ = write!(out, "<g{attributes}>{defs}");
        let children = self.children.get(&id).map(Vec::as_slice).unwrap_or_default();
        let mask = children.first().and_then(|first| self.shapes.get(first)).filter(|_| is_mask);
        let mask_geometry = mask.and_then(|mask| mask.geometry().map(|geometry| (mask, geometry)));
        let Some((mask, geometry)) = mask_geometry else {
            self.write_siblings(out, children);
            out.push_str("</g>");
            return;
        };
        out.push_str("<defs>");
        paint::mask_clip(out, id, mask.item, &geometry);
        let _ = write!(out, r#"</defs><g clip-path="url(#fc-mask-{id})">"#);
        self.write_siblings(out, &children[1..]);
        out.push_str("</g></g>");
    }
}

/// `transform="translate(…) rotate(…) scale(…)"` for an item's centre, rotation and scale; parts that change nothing
/// are left out.
fn transform_attribute(transform: &Transform) -> String {
    let mut parts = format!("translate({} {})", num(transform.pos.x), num(transform.pos.y));
    if transform.rotation != 0.0 {
        let _ = write!(parts, " rotate({})", num(transform.rotation.to_degrees()));
    }
    if transform.scale != 1.0 {
        let _ = write!(parts, " scale({})", num(transform.scale));
    }
    format!(r#" transform="{parts}""#)
}

fn opacity_attribute(opacity: f32) -> String {
    if opacity >= 1.0 { String::new() } else { format!(r#" opacity="{}""#, num(opacity.max(0.0))) }
}

fn has_stroke(item: &Item) -> bool {
    item.style.stroke_width > 0.0 && item.style.stroke.0[3] > 0
}

/// Fill and stroke of a shape.
fn paint_attributes(item: &Item) -> String {
    let mut attributes = color_attribute("fill", item.style.fill);
    attributes.push_str(&stroke_attributes(item));
    attributes
}

/// An open path has no fill.
fn stroke_only_attributes(item: &Item) -> String {
    let mut attributes = String::from(r#" fill="none""#);
    attributes.push_str(&stroke_attributes(item));
    attributes
}

fn stroke_attributes(item: &Item) -> String {
    if !has_stroke(item) {
        return String::new();
    }
    let mut attributes = color_attribute("stroke", item.style.stroke);
    let _ = write!(attributes, r#" stroke-width="{}""#, num(item.style.stroke_width));
    attributes
}

/// `fill="#rrggbb"` (or `stroke`), with `fill-opacity` for a see-through colour and `none` for a transparent one.
fn color_attribute(name: &str, color: Rgba) -> String {
    let [red, green, blue, alpha] = color.0;
    if alpha == 0 {
        return format!(r#" {name}="none""#);
    }
    let mut attribute = format!(r##" {name}="#{red:02x}{green:02x}{blue:02x}""##);
    if alpha < 255 {
        let _ = write!(attribute, r#" {name}-opacity="{}""#, num(f32::from(alpha) / 255.0));
    }
    attribute
}

/// A number as SVG wants it: at most two decimals, no trailing zeros, never `-0`.
fn num(value: f32) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded == 0.0 || !rounded.is_finite() {
        return "0".into();
    }
    let text = format!("{rounded:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Text safe inside an element or a double-quoted attribute.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            other if other.is_control() && other != '\t' => {}
            other => escaped.push(other),
        }
    }
    escaped
}

/// Standard base64 with padding, for `data:` URIs.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = chunk.get(1).copied().map_or(0, u32::from);
        let third = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (first << 16) | (second << 8) | third;
        let sextet = |shift: u32| char::from(ALPHABET[((triple >> shift) & 0x3f) as usize]);
        out.push(sextet(18));
        out.push(sextet(12));
        out.push(if chunk.len() > 1 { sextet(6) } else { '=' });
        out.push(if chunk.len() > 2 { sextet(0) } else { '=' });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kinds::Frame;
    use crate::model::Rgba;

    fn no_assets(_: &str) -> Option<Vec<u8>> {
        None
    }

    fn board() -> Document {
        Document::default()
    }

    fn add(doc: &mut Document, kind: ItemKind, pos: V2, size: V2) -> Id {
        doc.add_item(kind, pos, size)
    }

    #[test]
    fn a_rectangle_exports_with_its_fill_stroke_radius_and_a_fitted_view_box() {
        let mut doc = board();
        let rect = add(&mut doc, ItemKind::Rect { radius: 8.0 }, v2(100.0, 50.0), v2(200.0, 100.0));
        let item = doc.item_mut(rect).unwrap();
        item.style.stroke_width = 0.0;
        item.style.fill = Rgba([255, 0, 0, 128]);
        let export = export(&doc, &[rect], &no_assets).unwrap();
        assert_eq!(export.size, v2(200.0, 100.0));
        assert!(export.svg.contains(r#"viewBox="0 0 200 100""#), "{}", export.svg);
        assert!(export.svg.contains(r##"fill="#ff0000" fill-opacity="0.5""##), "{}", export.svg);
        assert!(export.svg.contains(r#"rx="8""#));
    }

    #[test]
    fn an_ellipse_keeps_its_stroke_inside_the_view_box() {
        let mut doc = board();
        let ellipse = add(&mut doc, ItemKind::Ellipse, v2(0.0, 0.0), v2(100.0, 50.0));
        doc.item_mut(ellipse).unwrap().style.stroke_width = 4.0;
        doc.item_mut(ellipse).unwrap().style.stroke = Rgba::rgb(24, 20, 32);
        let export = export(&doc, &[ellipse], &no_assets).unwrap();
        assert!(export.svg.contains(r#"<ellipse cx="0" cy="0" rx="50" ry="25""#), "{}", export.svg);
        assert!(export.svg.contains(r#"stroke-width="4""#));
        assert_eq!(export.size, v2(104.0, 54.0));
    }

    #[test]
    fn a_path_keeps_its_bezier_curves() {
        let mut doc = board();
        let points = vec![
            PathPoint { p: v2(0.0, 0.0), handle: v2(10.0, 0.0) },
            PathPoint { p: v2(100.0, 0.0), handle: V2::ZERO },
            PathPoint { p: v2(100.0, 100.0), handle: V2::ZERO },
        ];
        let path = doc.add_path(points, true).unwrap();
        let export = export(&doc, &[path], &no_assets).unwrap();
        assert!(export.svg.contains(" C"), "{}", export.svg);
        assert!(export.svg.contains(" L"));
        assert!(export.svg.contains(" Z\""));
    }

    #[test]
    fn text_exports_its_words_with_font_size_weight_and_colour() {
        let mut doc = board();
        let text = ItemKind::Text { text: "**Hello** & <you>\nSecond line".into(), font_size: 20.0 };
        let label = add(&mut doc, text, v2(0.0, 0.0), v2(200.0, 60.0));
        doc.item_mut(label).unwrap().typeface =
            Some(crate::typeface::Typeface { family: Some("Geist Mono".into()), weight: 700, ..Default::default() });
        let export = export(&doc, &[label], &no_assets).unwrap();
        assert!(export.svg.contains(r#"font-family="Geist Mono" font-size="20" font-weight="700""#), "{}", export.svg);
        assert!(export.svg.contains("Hello</tspan><tspan> &amp; &lt;you&gt;</tspan></tspan>"), "{}", export.svg);
        assert!(export.svg.contains("Second line</tspan>"));
    }

    #[test]
    fn a_word_with_its_own_size_and_weight_is_its_own_tspan_and_its_row_is_taller() {
        let mut doc = board();
        let text = ItemKind::Text { text: "a [big]{size=40 weight=800 color=red} word\nnext".into(), font_size: 20.0 };
        let label = add(&mut doc, text, v2(0.0, 0.0), v2(200.0, 60.0));
        doc.item_mut(label).unwrap().typeface =
            Some(crate::typeface::Typeface { weight: 400, ..Default::default() });
        let export = export(&doc, &[label], &no_assets).unwrap();
        assert!(export.svg.contains(r##"<tspan font-size="40" font-weight="800" fill="#"##), "{}", export.svg);
        assert!(export.svg.contains(r#">a </tspan>"#), "{}", export.svg);
        let tall = crate::design_tree::text::styled(doc.item(label).unwrap()).unwrap();
        assert_eq!(tall.rows.len(), 2);
        assert!(tall.rows[0].line_height > tall.rows[1].line_height * 1.9, "{:?}", tall.rows);
    }

    #[test]
    fn a_word_with_its_own_family_and_letter_spacing_is_a_tspan_with_both() {
        let mut doc = board();
        let text = ItemKind::Text { text: "a [fancy]{family=\"Open Sans\" spacing=10} word".into(), font_size: 20.0 };
        let label = add(&mut doc, text, v2(0.0, 0.0), v2(200.0, 30.0));
        let export = export(&doc, &[label], &no_assets).unwrap();
        // Ten percent of the 20-unit size is 2 units after each letter.
        assert!(
            export.svg.contains(r#"<tspan font-family="Open Sans" letter-spacing="2">fancy</tspan>"#),
            "{}",
            export.svg
        );
    }

    #[test]
    fn an_image_is_embedded_as_a_data_uri() {
        let mut doc = board();
        let kind = ItemKind::Media { asset: "abc.png".into(), media: MediaKind::Image };
        let image = add(&mut doc, kind, v2(0.0, 0.0), v2(40.0, 30.0));
        let read = |id: &str| if id == "abc.png" { Some(b"PNGDATA".to_vec()) } else { None };
        let export = export(&doc, &[image], &read).unwrap();
        assert!(export.svg.contains(r#"href="data:image/png;base64,UE5HREFUQQ==""#), "{}", export.svg);
    }

    #[test]
    fn an_svg_image_is_nested_with_its_view_box() {
        let mut doc = board();
        let kind = ItemKind::Media { asset: "logo.svg".into(), media: MediaKind::Image };
        let image = add(&mut doc, kind, v2(0.0, 0.0), v2(40.0, 40.0));
        let file = concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10">"#,
            r#"<circle cx="5" cy="5" r="5"/></svg>"#
        )
        .as_bytes();
        let read = |_: &str| Some(file.to_vec());
        let export = export(&doc, &[image], &read).unwrap();
        assert!(export.svg.contains(r#"viewBox="0 0 10 10" preserveAspectRatio="none"><circle"#), "{}", export.svg);
    }

    #[test]
    fn cards_with_no_svg_form_and_missing_files_are_listed_and_left_out() {
        let mut doc = board();
        let rect = add(&mut doc, ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(10.0, 10.0));
        let note = add(&mut doc, ItemKind::Note { text: "hi".into() }, v2(0.0, 0.0), v2(10.0, 10.0));
        let missing = ItemKind::Media { asset: "gone.png".into(), media: MediaKind::Image };
        let image = add(&mut doc, missing, v2(0.0, 0.0), v2(10.0, 10.0));
        let export = export(&doc, &[rect, note, image], &no_assets).unwrap();
        let skipped: Vec<Id> = export.skipped.iter().map(|item| item.item).collect();
        assert_eq!(skipped, vec![note, image]);
        assert!(super::export(&doc, &[note], &no_assets).is_err());
    }

    #[test]
    fn a_frame_exports_with_its_content_clipped_to_it_and_hidden_items_left_out() {
        let mut doc = board();
        let frame = add(&mut doc, ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(100.0, 100.0));
        let inside = add(&mut doc, ItemKind::Ellipse, v2(40.0, 0.0), v2(80.0, 80.0));
        let hidden = add(&mut doc, ItemKind::Ellipse, v2(0.0, 0.0), v2(10.0, 10.0));
        doc.item_mut(inside).unwrap().style.stroke_width = 0.0;
        doc.item_mut(inside).unwrap().frame = Some(frame);
        doc.item_mut(hidden).unwrap().is_hidden = true;
        doc.item_mut(hidden).unwrap().frame = Some(frame);
        let export = export(&doc, &[frame], &no_assets).unwrap();
        assert_eq!(export.size, v2(100.0, 100.0));
        assert!(export.svg.contains(&format!(r#"clip-path="url(#fc-clip-{frame})""#)), "{}", export.svg);
        assert_eq!(export.svg.matches("<ellipse").count(), 1);
    }

    #[test]
    fn an_export_passes_sanitize_and_keeps_its_size_on_import() {
        let mut doc = board();
        let frame = add(&mut doc, ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(390.0, 844.0));
        let rect = add(&mut doc, ItemKind::Rect { radius: 12.0 }, v2(0.0, -300.0), v2(300.0, 100.0));
        let title = add(&mut doc, ItemKind::Text { text: "Title".into(), font_size: 32.0 }, v2(0.0, 0.0), v2(200.0, 40.0));
        for child in [rect, title] {
            doc.item_mut(child).unwrap().frame = Some(frame);
        }
        let export = export(&doc, &[frame], &no_assets).unwrap();
        let clean = crate::svg::sanitize(export.svg.as_bytes()).unwrap();
        assert_eq!(crate::svg::size(&clean), Some([390.0, 844.0]));
        assert!(clean.contains("clipPath"), "{clean}");
        assert!(clean.contains("<tspan"));
    }

    #[test]
    fn numbers_have_two_decimals_at_most_and_no_negative_zero() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(-0.001), "0");
        assert_eq!(num(2.345_67), "2.35");
        assert_eq!(num(f32::NAN), "0");
    }

    #[test]
    fn base64_pads_the_last_group() {
        assert_eq!(base64(b"a"), "YQ==");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"abc"), "YWJj");
        assert_eq!(base64(b""), "");
    }

    #[test]
    fn a_labels_typography_reaches_the_svg_text() {
        let mut doc = Document::default();
        let text = ItemKind::Text { text: "one\ntwo\nthree".into(), font_size: 10.0 };
        let label = add(&mut doc, text, v2(0.0, 0.0), v2(200.0, 100.0));
        let typography = crate::typography::Typography {
            line_height_percent: Some(200.0),
            letter_spacing_percent: 10.0,
            align: TextAlign::Right,
            case: crate::typography::TextCase::Upper,
            max_lines: Some(2),
            is_italic: true,
            ..Default::default()
        };
        doc.item_mut(label).unwrap().typeface = Some(crate::typeface::Typeface { typography, ..Default::default() });
        let svg = export(&doc, &[label], &|_| None).unwrap().svg;
        assert!(svg.contains(r#"text-anchor="end""#), "{svg}");
        assert!(svg.contains(r#"letter-spacing="1""#), "{svg}");
        assert!(svg.contains(r#"font-style="italic""#), "{svg}");
        assert!(svg.contains(">ONE<") && svg.contains(">TWO…<") && !svg.contains("THREE"), "{svg}");
    }
}
