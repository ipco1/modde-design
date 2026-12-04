//! What an agent (or the UI) writes to build and change Design nodes in `design_apply`: node types, sizes that
//! can be a number, `"fill"` or `"hug"`, colours as hex or any CSS colour, `[r, g, b, a]` or a variable (`"$surface"`), numbers or
//! variables, padding shorthands, and references to nodes by id or by a local name (`"@sidebar"`).

use crate::auto_layout::Padding;
use crate::model::{Id, Rgba};
use crate::typography::{TextAlign, VerticalAlign};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NodeType {
    /// A box that holds other nodes, clips them and can lay them out (auto layout).
    Frame,
    /// Titled, non-clipping free-placement container; its boundary is editor chrome.
    Section,
    /// Axis-aligned export region, never visible artwork and never a parent.
    Slice,
    Text,
    Rect,
    Ellipse,
    /// A regular polygon (`sides`).
    Polygon,
    /// A pen path (read only here; draw one with `path_create`).
    Path,
    /// An image card of an imported asset (`asset`).
    Image,
    /// A Phosphor regular icon (`icon`).
    Icon,
    /// Several nodes that move as one; its box is theirs.
    Group,
    /// Any other card on the board (notes, links…), read only here.
    Other,
    /// A main component: a frame whose instances follow it (`variant`, `property_definitions`).
    Component,
    /// A frame holding the variants of one component: `component` children with `variant` values.
    ComponentSet,
    /// A copy of a main component that follows it (`component`, `variant`, `properties`, `overrides`). No children:
    /// they come from the main.
    Instance,
}

/// A node by id, by the local name (`key`) a node got earlier in the same `design_apply` (`"@sidebar"`), or by a
/// path of layer names that names exactly one node (`"Sidebar/Nav/Customers"`; `design_read` gives paths).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum NodeRef {
    Id(Id),
    Key(String),
}

/// A size: a number (world units, CSS pixels), `"fill"` (take the room the parent has) or `"hug"` (wrap the
/// content: a text's words, a frame's children).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Dimension {
    Fixed(f32),
    Mode(SizeMode),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SizeMode {
    Fill,
    Hug,
}

/// A colour: `"#RRGGBB"`, `"#RRGGBBAA"`, `"rgb(240 140 46)"`, `"hsl(29 87% 55%)"`, a CSS name (`"tomato"`),
/// `"none"`, a variable `"$surface"`, or `[r, g, b, a]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum ColorValue {
    Text(String),
    Rgba([u8; 4]),
}

/// What a colour value means once read.
pub(crate) enum ColorChoice<'a> {
    Plain(Rgba),
    Variable(&'a str),
}

impl ColorValue {
    pub(crate) fn choice(&self) -> Result<ColorChoice<'_>, String> {
        match self {
            ColorValue::Rgba(rgba) => Ok(ColorChoice::Plain(Rgba(*rgba))),
            ColorValue::Text(text) => {
                let text = text.trim();
                if let Some(name) = text.strip_prefix('$') {
                    return Ok(ColorChoice::Variable(name));
                }
                if text.eq_ignore_ascii_case("none") || text.eq_ignore_ascii_case("transparent") {
                    return Ok(ColorChoice::Plain(Rgba::TRANSPARENT));
                }
                match crate::color::css::parse(text) {
                    Some(color) => Ok(ColorChoice::Plain(color)),
                    None => Err(format!(
                        "`{text}` is not a colour; use #RRGGBB, #RRGGBBAA, rgb(), hsl(), a CSS name, none or $variable"
                    )),
                }
            }
        }
    }
}

/// A number, or a variable that holds one: `16` or `"$gap-md"`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum NumberValue {
    Number(f32),
    Variable(String),
}

/// A yes/no, or a boolean variable that holds one: `false` or `"$has-icon"`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum BoolValue {
    Bool(bool),
    Variable(String),
}

/// Padding: one number or variable for every side, `[vertical, horizontal]` or `[top, right, bottom, left]`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum PaddingValue {
    All(NumberValue),
    Sides(Vec<f32>),
}

impl PaddingValue {
    /// The sides, or the variable every side follows.
    pub(crate) fn sides(&self) -> Result<(Option<Padding>, Option<&str>), String> {
        let padding = match self {
            PaddingValue::All(NumberValue::Number(all)) => Padding::uniform(*all),
            PaddingValue::All(NumberValue::Variable(name)) => return Ok((None, Some(name.trim_start_matches('$')))),
            PaddingValue::Sides(sides) => match sides.as_slice() {
                [all] => Padding::uniform(*all),
                [vertical, horizontal] => {
                    Padding { top: *vertical, right: *horizontal, bottom: *vertical, left: *horizontal }
                }
                [top, right, bottom, left] => Padding { top: *top, right: *right, bottom: *bottom, left: *left },
                _ => return Err("padding takes 1, 2 or 4 numbers".into()),
            },
        };
        Ok((Some(padding), None))
    }
}

/// A frame's auto layout direction, or `none` to place children freely.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LayoutMode {
    None,
    Horizontal,
    Vertical,
    /// Left to right in rows that wrap at the frame's width.
    Wrap,
    /// In columns and rows (`columns`, `rows`); children take the next free cells, or the one they name.
    Grid,
}

/// Grid tracks: a count of equal columns (`12`, twelve `1fr`) or each track: a number (fixed, world units),
/// `"2fr"` (a share of the room left) or `"hug"` (its content).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum TracksValue {
    Count(u16),
    Tracks(Vec<TrackValue>),
}

/// One grid track: `240`, `"1fr"`, `"hug"`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum TrackValue {
    Size(f32),
    Text(String),
}

/// How a node follows its frame when the frame is resized, per axis; leave one out to keep it. Applies to
/// children of frames without auto layout and to `absolute` children of frames with it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ConstraintsValue {
    /// `start` (left), `end` (right), `both` (stretch), `center` or `scale`.
    #[serde(default)]
    pub horizontal: Option<crate::auto_layout::Constraint>,
    /// `start` (top), `end` (bottom), `both`, `center` or `scale`.
    #[serde(default)]
    pub vertical: Option<crate::auto_layout::Constraint>,
    /// What `horizontal` follows: `"frame"`, or `{"track": {"guide": 0, "track": 2}}` for a band of a guide.
    #[serde(default)]
    pub horizontal_reference: Option<crate::auto_layout::ConstraintReference>,
    /// What `vertical` follows: `"frame"`, or a band of a stretching `rows` guide.
    #[serde(default)]
    pub vertical_reference: Option<crate::auto_layout::ConstraintReference>,
}

/// Where children sit across the flow (cross axis).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Start,
    Center,
    End,
    /// Line children up on the first baseline of their text (rows only; CSS `align-items: baseline`). On a grid
    /// child's cell alignment it reads as `start`.
    Baseline,
}

/// How children are spread along the flow (main axis).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Justify {
    Start,
    Center,
    End,
    SpaceBetween,
    /// The same room around every child, half of it at the ends (CSS `space-around`).
    SpaceAround,
    /// The same room between children and at both ends (CSS `space-evenly`).
    SpaceEvenly,
}

/// How a text box follows its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TextGrowth {
    /// The box hugs the text on one line per paragraph (the default without a width).
    Auto,
    /// The width is set (a number or `"fill"`) and lines wrap; the height follows the text (the default with a
    /// width).
    FixedWidth,
    /// Width and height are set; the text wraps and may overflow (`design_check` reports it).
    FixedSize,
}

/// Properties of a node, all optional. On `insert` they set up the new node; on `update` only the ones given change.
/// Positions are relative to the parent frame's top-left corner (to the board's origin for top-level nodes), and
/// ignored by a parent with auto layout unless `absolute` is on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeProps {
    /// Layer name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    /// A number, `"fill"` or `"hug"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<Dimension>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<Dimension>,
    /// Smallest and largest size a fill or hug size takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<f32>,
    /// Left out of the parent's auto layout, placed by `x`/`y` (Figma's "Ignore auto layout").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absolute: Option<bool>,
    /// 0..1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    /// Replace the layer's 3D settings; `null` removes them. Omit to keep the current settings.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub projection: Option<Option<crate::projection::Projection>>,
    /// `true`, `false`, or a boolean variable `"$show-icon"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<BoolValue>,
    /// Background of a frame, colour of a shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<ColorValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<ColorValue>,
    /// Fills over `fill`, bottom to top, as `paint_update` takes them: solid, linear, radial and angular gradients
    /// (a stop's `variable` follows a colour variable) and images. The whole list is replaced; `[]` removes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fills: Option<Vec<crate::paint::Fill>>,
    /// Strokes over `stroke` / `stroke_width` (the bottom one), bottom to top, each with its own `width` and
    /// `color` (its alpha is its opacity), as `paint_update` takes them. The top stroke covers the ones below it,
    /// so a wider one under a narrower one shows its excess. The whole list is replaced; `[]` removes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strokes: Option<Vec<crate::paint::StrokeLayer>>,
    /// Shadows and blurs, as `paint_update` takes them (a shadow's `variable` follows a colour variable). The whole
    /// list is replaced; `[]` removes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<Vec<crate::paint::Effect>>,
    /// Default 1 when a stroke is given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<NumberValue>,
    /// Corner radius of a frame, rectangle or image: one number for the four corners (`radius` is also what
    /// `design_read` gives when they are equal).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<NumberValue>,
    /// A radius per corner, CSS `border-radius` with four values: `{"top_left": 12, "top_right": 12,
    /// "bottom_right": 0, "bottom_left": 0}`. A corner left out keeps its radius. Equal corners become `radius`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radii: Option<crate::corners::CornerRadiiUpdate>,
    /// A stroke width per side of a frame or rectangle, CSS `border-top` and friends: `{"bottom": 1}` is a divider
    /// line. A side left out keeps its width, or is 0 when the stroke had one width on every side. The stroke's
    /// colour is `stroke`. Drawn inside the box. Equal sides become `stroke_width`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_widths: Option<crate::paint::SideWidthsUpdate>,
    /// A frame hides what falls outside it. Default on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<bool>,
    /// A frame's auto layout: `horizontal`, `vertical`, `wrap` or `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<LayoutMode>,
    /// Space between children along the flow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<NumberValue>,
    /// `16`, `[12, 16]` (vertical, horizontal), `[t, r, b, l]` or `"$pad"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<PaddingValue>,
    /// Children across the flow: `start`, `center`, `end`, or `baseline` (text lines up on its first baseline; rows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    /// Children along the flow: `start`, `center`, `end`, `space_between`, `space_around`, `space_evenly`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justify: Option<Justify>,
    /// The variable mode of a frame and what is inside it: `light`, `dark`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// A text's words, as plain text (`\n` breaks a line).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// A text's words with per-span formatting, as the rich-text Markdown dialect: `**bold**`, `*italic*`,
    /// `[word]{size=32 weight=800 color=red}`, `[word]{family="Open Sans" spacing=-5}`, `[docs](https://…)`. Size is
    /// in world units (4–1000), weight 100–900, spacing in percent of the size (−50–200).
    /// Replaces `text`; give one of the two. `design_read` returns it for texts that have formatting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rich_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<NumberValue>,
    /// A project text style by name (`"body"`, `"heading/lg"`): its family, weight, size, line height and letter
    /// spacing, kept in step when the style changes. Font props given by hand detach it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_style: Option<String>,
    /// "Inter", "Geist"… An installed or project font, or a string variable `"$font-sans"`; missing ones are drawn
    /// in Inter and reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    /// 100–900 (400 regular, 500 medium, 600 semibold).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<u16>,
    /// Line height as a multiple of the font size: `1.4`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f32>,
    /// Extra room between letters, in world units (negative tightens): `-0.5`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_align: Option<TextAlign>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical_align: Option<VerticalAlign>,
    /// `auto`, `fixed_width` or `fixed_size`. Default: `auto` without a width, `fixed_width` with one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_growth: Option<TextGrowth>,
    /// Colour of a text or an icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorValue>,
    /// An icon's Phosphor slug: `house`, `magnifying-glass` (`icon_search` finds them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// Corners of a polygon (3–60).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sides: Option<u32>,
    /// The asset id of an image node (from `media_import`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// A frame's grid columns: `12` (equal) or `[240, "1fr", "2fr", "hug"]`. Makes its layout a grid; `gap` is
    /// then the space between columns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<TracksValue>,
    /// A grid's rows, as `columns`. Rows past these (all, when left out) hug their content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<TracksValue>,
    /// Space between grid rows (or wrapped lines). Default: `gap`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_gap: Option<NumberValue>,
    /// A grid child's first column and row, from 0. Left out: the next free cell in reading order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_column: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid_row: Option<u16>,
    /// `true` lets a grid child that was pinned to a cell (`grid_column`, `grid_row`) take the next free cell
    /// in reading order again. Given with `grid_column` or `grid_row`, those win.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_grid_cell_auto: Option<bool>,
    /// How many grid columns and rows the child covers. Default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column_span: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_span: Option<u16>,
    /// Where a grid child that doesn't fill its cell area sits in it. Default: the frame's `justify` / `align`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell_align_x: Option<Align>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell_align_y: Option<Align>,
    /// How the node follows its frame when the frame is resized: `{"horizontal": "both", "vertical": "start"}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints: Option<ConstraintsValue>,
    /// A frame's layout guides (replaces the list; `[]` removes them): `[{"kind": "columns", "count": 12,
    /// "gutter": 20, "margin": 32}]`, `{"kind": "rows", …}`, `{"kind": "grid", "size": 8}`. Shown in the app only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guides: Option<Vec<crate::layout_guides::LayoutGuide>>,
    /// A frame's export presets (replaces the list; `[]` removes them): `[{"format": "png", "scale": 2}, {"format":
    /// "svg"}]`. `frame_export_files` writes the files.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exports: Option<Vec<crate::export::preset::ExportPreset>>,
}

/// A node to insert, with its children.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NodeSpec {
    #[serde(rename = "type")]
    pub node_type: NodeType,
    /// A local name, so later operations of the same call can point at this node as `"@key"`; the returned
    /// `names` map gives its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(flatten)]
    pub props: NodeProps,
    /// Child nodes, back to front (in auto layout: first to last). Frames, sections and groups only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<NodeSpec>,
    /// What a `component`, `component_set` or `instance` node adds.
    #[serde(flatten)]
    pub component: super::apply::ComponentSpec,
}
