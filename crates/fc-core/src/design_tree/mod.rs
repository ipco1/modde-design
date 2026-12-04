//! A design space as a tree of nodes, the shape agents read and write (Figma's plugin API and Pencil's batch
//! tools are the models).
//!
//! - **Nodes** are the board's items seen as Design layers: `id`, `name`, `type` (`frame`, `text`, `rect`,
//!   `ellipse`, `polygon`, `path`, `image`, `icon`, `group`), `parent` (the group or frame the node is in, stored
//!   in `Item::group` and `Item::frame`) and their children in stacking order.
//! - **Positions are relative**: `x`/`y` are the node's top-left corner measured from its frame's top-left corner
//!   (a group member's too: groups don't move the origin, as in Figma), or from the board's origin for top-level
//!   nodes. The model keeps world centres (`Transform::pos`); [`relative_box`] and `apply.rs` convert, and nothing
//!   else does. Rotation is left out of `x`/`y`: they place the unrotated box.
//! - **Sizes** are numbers, and `sizing` says when an axis is `fill` or `hug` (auto layout).
//!
//! [`read`] gives the compact tree (`design_read`), [`check::problems`] what looks wrong without a picture
//! (`design_check`), and [`apply`] runs the edits of `design_apply`. Text measurement is [`text`].

pub mod apply;
pub mod arrow;
pub mod check;
pub mod find;
pub mod flip;
mod layout_props;
pub mod spec;
pub mod text;
pub mod transform;
#[cfg(test)]
mod rich_text_tests;
#[cfg(test)]
mod contrast_tests;
#[cfg(test)]
mod tests;

pub use apply::{DesignApply, DesignCommand, DesignMove, DesignOp};
pub use apply::{ReplaceTextOp, replaceable_text};
pub use check::{Problem, ProblemKind};
pub use spec::{NodeProps, NodeRef, NodeSpec, NodeType};

use crate::assets::MediaKind;
use crate::auto_layout::{AutoLayout, Direction, Distribution, FrameSizing, Place, Sizing};
use crate::kinds::frame::{self, Frame};
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind, Rgba};
use crate::variables::TokenBindings;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Most nodes one read returns, so a huge board can't flood the agent; the answer says when it was cut.
pub const MAX_READ_NODES: usize = 2_000;

/// Reads a design space as a tree of nodes (Design: the layers panel and the properties panel). Compact by default:
/// id, name, type, parent, relative x/y, width/height, children and any problems.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignRead {
    pub board: BoardId,
    /// Start from these nodes (with what is inside them). Default: the board's top-level nodes.
    #[serde(default)]
    pub ids: Option<Vec<Id>>,
    /// Levels below the starting nodes to include (0 = only them). Default: all.
    #[serde(default)]
    pub depth: Option<usize>,
    /// Extra fields per node: `style`, `layout`, `text`, `tokens`, or `all`.
    #[serde(default)]
    pub fields: Vec<ReadField>,
    /// Only nodes whose box meets this world-space box.
    #[serde(default)]
    pub within: Option<WorldBox>,
    /// Include each node's problems (as `design_check`). Default: on.
    #[serde(default)]
    pub problems: Option<bool>,
    /// Start from the nodes at this path of layer names (inside `ids` when given): `"Sidebar/Nav/Customers"`. It
    /// may start at any level, `*` matches inside one name (`"Row/*"`), `**` across names
    /// (`"Rows/**/Location"`), case is ignored. Each match comes back with its full `path`, which `design_apply`
    /// takes wherever it takes an id.
    #[serde(default)]
    pub path: Option<String>,
    /// Start from the nodes with this layer name (inside `ids` when given); `*` matches inside it: `"Row/*"`.
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReadField {
    Style,
    Layout,
    Text,
    Tokens,
    All,
}

/// A box in world units: its top-left corner and size.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WorldBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// One node as `design_read` gives it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Node {
    pub id: Id,
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: NodeType,
    /// The frame or group it is in; absent on the board's top level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
    /// The layer names from the top down (`Customers/Sidebar/Nav`), on the nodes a `path` or `name` search found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Top-left corner relative to the parent frame's top-left corner.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// `fill` or `hug` axes (fixed ones are left out).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sizing: Option<NodeSizing>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Id>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projection: Option<crate::projection::Projection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<NodeStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<NodeLayout>,
    /// Its cell in a grid parent (with `fields: ["layout"]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell: Option<crate::auto_layout::grid::GridCell>,
    /// How it follows its frame when resized, when not the default (with `fields: ["layout"]`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints: Option<crate::auto_layout::Constraints>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<NodeText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens: Option<TokenBindings>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<Problem>,
    /// Its stable local name (`key` on insert), which component overrides use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Its part in a component: main, set, instance or a part of one (`components.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<crate::components::NodeComponent>,
    /// A frame's export presets (`frame_exports`), when it has some.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exports: Vec<crate::export::preset::ExportPreset>,
    /// A frame marked as a slot: in a main, where each instance puts its own content; in an instance, that content's
    /// frame (its children are the instance's own). `components::slot_of` finds the slot of any node.
    #[serde(default, skip_serializing_if = "is_false")]
    pub slot: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeSizing {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeStyle {
    /// `#RRGGBB`, `#RRGGBBAA`, or `none`.
    pub fill: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    /// The corner radii, when they differ (always for an image with rounded corners). `radius` is then the largest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radii: Option<crate::corners::CornerRadii>,
    /// The stroke width of each side, when they differ; `stroke_width` is then the widest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_widths: Option<crate::paint::SideWidths>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// An image node's asset id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// Its design paint when it has any: extra `fills` (gradients, images), `stroke` style, `effects` and `blend`,
    /// in the form `paint_update` and `design_apply` take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paint: Option<crate::paint::Paint>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeLayout {
    /// `horizontal`, `vertical` or `wrap`.
    pub layout: String,
    pub gap: f32,
    /// Top, right, bottom, left.
    pub padding: [f32; 4],
    pub align: String,
    pub justify: String,
    pub clip: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// A grid's columns and rows: `"1fr"`, `"hug"` or a size.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<String>,
    /// Space between grid rows or wrapped lines, when it differs from `gap`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_gap: Option<f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<crate::layout_guides::LayoutGuide>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeText {
    pub text: String,
    /// The words as the rich-text Markdown dialect, only when some span has formatting (a size, weight, mark, colour
    /// or link of its own). Feed it back as `rich_text` to rewrite the same text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rich_text: Option<String>,
    pub font_size: f32,
    pub font_family: String,
    pub font_weight: u16,
    /// `auto`, `fixed_width` or `fixed_size`.
    pub text_growth: String,
    pub color: String,
    /// The lines as drawn, after wrapping.
    pub lines: usize,
}

/// The node type of an item.
pub fn node_type(kind: &ItemKind) -> NodeType {
    match kind {
        ItemKind::Frame(frame) => match frame.role {
            crate::kinds::frame::FrameRole::Artboard => NodeType::Frame,
            crate::kinds::frame::FrameRole::Section => NodeType::Section,
            crate::kinds::frame::FrameRole::Slice => NodeType::Slice,
        },
        ItemKind::Text { .. } => NodeType::Text,
        ItemKind::Rect { .. } => NodeType::Rect,
        ItemKind::Ellipse => NodeType::Ellipse,
        ItemKind::Polygon(_) => NodeType::Polygon,
        ItemKind::Path { .. } => NodeType::Path,
        ItemKind::Media { media: MediaKind::Image | MediaKind::Gif, .. } => NodeType::Image,
        ItemKind::Icon(_) => NodeType::Icon,
        ItemKind::Group(_) => NodeType::Group,
        _ => NodeType::Other,
    }
}

/// The group or frame a node is directly in.
pub fn tree_parent(item: &Item) -> Option<Id> {
    item.group.or(item.frame)
}

/// A node's top-left corner relative to its frame's top-left corner, and its size.
pub fn relative_box(doc: &Document, item: &Item) -> (V2, V2) {
    let corner = item.transform.pos - item.transform.size * 0.5;
    let origin = item
        .frame
        .and_then(|frame| doc.item(frame))
        .map_or(V2::ZERO, |frame| frame.transform.pos - frame.transform.size * 0.5);
    (corner - origin, item.transform.size)
}

/// The world-space centre of a node whose top-left corner is `relative` from its frame's corner.
pub fn world_center(doc: &Document, frame: Option<Id>, relative: V2, size: V2) -> V2 {
    let origin = frame
        .and_then(|frame| doc.item(frame))
        .map_or(V2::ZERO, |frame| frame.transform.pos - frame.transform.size * 0.5);
    origin + relative + size * 0.5
}

/// The answer of `design_read`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DesignTree {
    /// Nodes in tree order (each node, then what is inside it, back to front).
    pub nodes: Vec<Node>,
    /// Problems found in the nodes read.
    pub problem_count: usize,
    /// More nodes matched than [`MAX_READ_NODES`]; read a part with `ids` or `within`.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_cut: bool,
}

/// The design tree of `doc` as `read` asks for it.
pub fn read(doc: &Document, read: &DesignRead) -> Result<DesignTree, String> {
    let mut children: HashMap<Option<Id>, Vec<&Item>> = HashMap::new();
    for item in doc.items.iter().filter(|item| item.parent.is_none()) {
        children.entry(tree_parent(item)).or_default().push(item);
    }
    let found = match (&read.path, &read.name) {
        (Some(path), _) => Some(find::by_path(doc, path, read.ids.as_deref())),
        (None, Some(name)) => Some(find::by_name(doc, name, read.ids.as_deref())),
        (None, None) => None,
    };
    if let Some(missing) = read.ids.iter().flatten().find(|id| doc.item(**id).is_none()) {
        return Err(format!("node {missing} does not exist on this board"));
    }
    let roots: Vec<&Item> = match (&found, &read.ids) {
        (Some(found), _) => found.iter().filter_map(|id| doc.item(*id)).collect(),
        (None, Some(ids)) => {
            let mut roots = Vec::new();
            for id in ids {
                roots.push(doc.item(*id).ok_or_else(|| format!("node {id} does not exist on this board"))?);
            }
            roots
        }
        (None, None) => children.get(&None).cloned().unwrap_or_default(),
    };
    let found_roots: HashSet<Id> = found.iter().flatten().copied().collect();
    let wants = |field: ReadField| read.fields.contains(&field) || read.fields.contains(&ReadField::All);
    let problems = if read.problems.unwrap_or(true) { check::problems(doc, None) } else { Vec::new() };
    let mut problems_by_node: HashMap<Id, Vec<Problem>> = HashMap::new();
    for problem in problems {
        problems_by_node.entry(problem.node).or_default().push(problem);
    }
    let within = read.within.map(|area| crate::math::Aabb {
        min: v2(area.x, area.y),
        max: v2(area.x + area.width, area.y + area.height),
    });
    let mut tree = DesignTree::default();
    let mut seen: HashSet<Id> = HashSet::new();
    let mut stack: Vec<(&Item, usize)> = roots.into_iter().rev().map(|item| (item, 0)).collect();
    while let Some((item, depth)) = stack.pop() {
        if !seen.insert(item.id) {
            continue;
        }
        let inside = children.get(&Some(item.id)).cloned().unwrap_or_default();
        if read.depth.is_none_or(|limit| depth < limit) {
            stack.extend(inside.iter().rev().map(|child| (*child, depth + 1)));
        }
        if within.is_some_and(|area| !area.intersects(&item.transform.aabb())) {
            continue;
        }
        if tree.nodes.len() >= MAX_READ_NODES {
            tree.is_cut = true;
            break;
        }
        let mut node = node_of(doc, item, inside.iter().map(|child| child.id).collect());
        if found_roots.contains(&item.id) {
            node.path = find::path_of(doc, item.id);
        }
        if wants(ReadField::Style) {
            node.style = Some(style_of(item));
        }
        if wants(ReadField::Layout) {
            node.layout = layout_of(item);
            let settings = child_settings(doc, item);
            node.cell = settings.and_then(|settings| settings.grid);
            let constraints = settings.map(|settings| settings.constraints);
            node.constraints = constraints.filter(|constraints| *constraints != Default::default());
        }
        if wants(ReadField::Text) {
            node.text = text_of(item);
        }
        if wants(ReadField::Tokens) {
            node.tokens = item.tokens.clone();
        }
        node.problems = problems_by_node.remove(&item.id).unwrap_or_default();
        tree.problem_count += node.problems.len();
        tree.nodes.push(node);
    }
    Ok(tree)
}

fn node_of(doc: &Document, item: &Item, children: Vec<Id>) -> Node {
    let (corner, size) = relative_box(doc, item);
    Node {
        id: item.id,
        name: item.name.clone(),
        node_type: crate::components::node_type_of(item).unwrap_or_else(|| node_type(&item.kind)),
        parent: tree_parent(item),
        path: None,
        x: round(corner.x),
        y: round(corner.y),
        width: round(size.x),
        height: round(size.y),
        sizing: sizing_of(doc, item),
        children,
        hidden: item.is_hidden,
        projection: item.projection,
        style: None,
        layout: None,
        cell: None,
        constraints: None,
        text: None,
        tokens: None,
        problems: Vec::new(),
        key: item.key.clone(),
        component: crate::components::summary(doc, item),
        exports: match &item.kind {
            ItemKind::Frame(frame) => frame.exports.clone(),
            _ => Vec::new(),
        },
        slot: crate::components::is_slot(item),
    }
}

/// Two decimals, so float noise doesn't fill the answer.
fn round(value: f32) -> f32 {
    (value * 100.0).round() / 100.0
}

fn sizing_name(sizing: Sizing) -> Option<String> {
    match sizing {
        Sizing::Fixed => None,
        Sizing::Hug => Some("hug".into()),
        Sizing::Fill => Some("fill".into()),
    }
}

fn sizing_of(doc: &Document, item: &Item) -> Option<NodeSizing> {
    let mut sizing = NodeSizing::default();
    let parent_settings = item.frame.and_then(|frame| match &doc.item(frame)?.kind {
        ItemKind::Frame(Frame { layout: Some(_), children, .. }) => children.get(&item.id).copied(),
        _ => None,
    });
    if let Some(settings) = parent_settings {
        sizing.width = sizing_name(settings.width);
        sizing.height = sizing_name(settings.height);
    }
    if let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &item.kind {
        if layout.width == FrameSizing::Hug {
            sizing.width.get_or_insert_with(|| "hug".into());
        }
        if layout.height == FrameSizing::Hug {
            sizing.height.get_or_insert_with(|| "hug".into());
        }
    }
    if matches!(item.kind, ItemKind::Text { .. }) && text::resize(item) == crate::typography::TextResize::AutoWidth {
        sizing.width.get_or_insert_with(|| "hug".into());
        sizing.height.get_or_insert_with(|| "hug".into());
    }
    if sizing == NodeSizing::default() { None } else { Some(sizing) }
}

/// `#RRGGBB`, `#RRGGBBAA` or `none`.
pub fn hex(color: Rgba) -> String {
    if color.0[3] == 0 {
        return "none".into();
    }
    crate::color::Color16::from(color).to_hex()
}

fn style_of(item: &Item) -> NodeStyle {
    let has_stroke = item.style.stroke_width > 0.0 && item.style.stroke.0[3] > 0;
    let radius = match &item.kind {
        ItemKind::Rect { radius } => Some(*radius),
        ItemKind::Frame(data) if data.radius > 0.0 => Some(data.radius),
        _ => None,
    };
    NodeStyle {
        fill: hex(item.style.fill),
        stroke: has_stroke.then(|| hex(item.style.stroke)),
        stroke_width: has_stroke.then_some(item.style.stroke_width),
        radius,
        corner_radii: item.corners,
        stroke_widths: item.paint.as_ref().and_then(|paint| paint.stroke.sides).filter(|_| has_stroke),
        opacity: (item.transform.opacity < 1.0).then_some(item.transform.opacity),
        icon: match &item.kind {
            ItemKind::Icon(icon) => Some(icon.name.clone()),
            _ => None,
        },
        asset: match &item.kind {
            ItemKind::Media { asset, .. } => Some(asset.clone()),
            _ => None,
        },
        paint: item.paint.clone(),
    }
}

fn place_name(place: Place) -> &'static str {
    match place {
        Place::Start => "start",
        Place::Center => "center",
        Place::End => "end",
    }
}

fn layout_of(item: &Item) -> Option<NodeLayout> {
    let ItemKind::Frame(data) = &item.kind else { return None };
    let default_layout = AutoLayout { gap: 0.0, ..AutoLayout::default() };
    let (direction, layout) = match &data.layout {
        Some(layout) => (layout.direction, layout),
        None => (Direction::Horizontal, &default_layout),
    };
    let is_horizontal = direction != Direction::Vertical;
    let (along, across) = if is_horizontal { (layout.align_x, layout.align_y) } else { (layout.align_y, layout.align_x) };
    let justify = match layout.distribution {
        Distribution::SpaceBetween => "space_between",
        Distribution::SpaceAround => "space_around",
        Distribution::SpaceEvenly => "space_evenly",
        Distribution::Packed => place_name(along),
    };
    let is_baseline = layout.is_baseline_aligned && is_horizontal;
    let name = match (&data.layout, direction) {
        (None, _) => "none",
        (Some(_), Direction::Horizontal) => "horizontal",
        (Some(_), Direction::Vertical) => "vertical",
        (Some(_), Direction::Wrap) => "wrap",
        (Some(_), Direction::Grid) => "grid",
    };
    let padding = layout.padding;
    Some(NodeLayout {
        layout: name.into(),
        gap: layout.gap,
        padding: [padding.top, padding.right, padding.bottom, padding.left],
        align: if is_baseline { "baseline" } else { place_name(across) }.into(),
        justify: justify.into(),
        clip: data.clips_content,
        mode: data.variable_mode.clone(),
        columns: layout.columns.iter().map(track_name).collect(),
        rows: layout.rows.iter().map(track_name).collect(),
        row_gap: (layout.line_gap != layout.gap).then_some(layout.line_gap),
        guides: data.guides.clone(),
    })
}

/// The item's settings in its parent frame, if it has any.
fn child_settings(doc: &Document, item: &Item) -> Option<crate::auto_layout::ChildLayout> {
    match &doc.item(item.frame?)?.kind {
        ItemKind::Frame(data) => data.children.get(&item.id).copied(),
        _ => None,
    }
}

fn track_name(track: &crate::auto_layout::grid::Track) -> String {
    match track {
        crate::auto_layout::grid::Track::Fixed(size) => format!("{size}"),
        crate::auto_layout::grid::Track::Fraction(share) => format!("{share}fr"),
        crate::auto_layout::grid::Track::Hug => "hug".into(),
    }
}

fn text_of(item: &Item) -> Option<NodeText> {
    let ItemKind::Text { text, font_size } = &item.kind else { return None };
    let typeface = item.typeface.clone().unwrap_or_default();
    let growth = match typeface.typography.resize {
        crate::typography::TextResize::AutoWidth => "auto",
        crate::typography::TextResize::AutoHeight => "fixed_width",
        crate::typography::TextResize::Fixed => "fixed_size",
    };
    Some(NodeText {
        text: crate::richtext::plain_text(text),
        rich_text: text::formatted_source(text),
        font_size: *font_size,
        font_family: typeface.family.unwrap_or_else(|| crate::text_metrics::DEFAULT_FAMILY.to_owned()),
        font_weight: typeface.weight,
        text_growth: growth.into(),
        color: hex(item.style.text_color),
        lines: text::lines(item).len(),
    })
}

/// Every item of the subtree under `root` (itself included), in stacking order.
pub fn subtree(doc: &Document, root: Id) -> Vec<Id> {
    let parents = frame::parents(doc);
    doc.items
        .iter()
        .filter(|item| {
            let mut current = Some(item.id);
            for _ in 0..frame::MAX_DEPTH {
                let Some(id) = current else { return false };
                if id == root {
                    return true;
                }
                current = doc.item(id).and_then(|item| item.group.or_else(|| parents.get(&id).copied()));
            }
            false
        })
        .map(|item| item.id)
        .collect()
}
