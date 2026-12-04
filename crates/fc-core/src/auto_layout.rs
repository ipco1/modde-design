//! Auto layout and constraints on frames (Design, inventory F and B12.1).
//!
//! - **Auto layout** ([`AutoLayout`], on `Frame::layout`) places a frame's children in a row, a column or wrapping
//!   rows, with a gap, padding, a 3 × 3 alignment (or baseline alignment in a row) and packed, space-between,
//!   space-around or space-evenly distribution. The frame can hug its
//!   children or keep its size; each child can be fixed, hug or fill the frame, with a minimum and maximum, or be
//!   left out of the flow (absolute). Children flow in layer order: the bottom layer comes first, as in Figma.
//! - **Grid** (`Direction::Grid`, [`grid`]) places them in columns and rows with spans, as Figma's grid auto layout.
//! - **Constraints** ([`Constraints`]) say how a child of a frame *without* auto layout follows the frame when the
//!   frame is resized: pinned to the left, the right, both, the centre, or scaled (and the same vertically).
//!
//! Each child's settings live on its frame (`Frame::children`, by item id), so no other item kind changes. Who the
//! children are is the explicit parent, `Item::frame` (`kinds/frame.rs`): a child stays inside its frame even when
//! the layout pushes it past the frame's edge (a fixed-size frame that overflows). A group's members flow as their
//! group.
//!
//! **Applied by the commands.** [`Before::note`] notes the board before a board command, and [`Before::reflow`]
//! then settles every item's frame, lays out every frame with auto layout (innermost first for hug sizes, then outermost
//! first for positions and fill sizes) and applies constraints to frames that changed size. So the result is the
//! same from the UI, MCP and undo, and [`arrange`] is a pure function with its own tests, as `wall::layout` is.
//!
//! [`LayoutCommand`] is wrapped by `Command::Layout`; the MCP tool of an op is `layout_<op>`.

mod arrange;
mod command;
mod flow;
pub mod grid;
mod reflow;
pub(crate) mod track;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod tests;

pub use arrange::{Arranged, FlowChild, arrange, constrain};
pub use flow::{FlowSlot, FlowStep, SlotLine, flow_children, flow_frame_at, flow_slot, flow_steps};
pub(crate) use flow::seat_copies;
pub use command::{LayoutChild, LayoutCommand, LayoutRemove, LayoutSet, LayoutWrap, PaddingUpdate};
pub(crate) use command::apply;
pub(crate) use reflow::Before;

use crate::math::{V2, v2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Gap and padding a frame gets when auto layout is turned on (world units), from the kit's G-04 screen.
pub const DEFAULT_GAP: f32 = 16.0;
pub const DEFAULT_PADDING: f32 = 16.0;
/// Gaps and paddings accepted (world units). A negative gap overlaps children, as in Figma.
pub const GAP_RANGE: std::ops::RangeInclusive<f32> = -1_000.0..=10_000.0;
pub const PADDING_RANGE: std::ops::RangeInclusive<f32> = 0.0..=10_000.0;
/// Smallest size layout or a constraint gives an item (world units).
pub const MIN_ITEM_SIZE: f32 = 1.0;
/// Most items one `layout_wrap` takes.
pub const MAX_WRAP_ITEMS: usize = 10_000;

// ------------------------------------------------------------------ data

/// The way children flow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    #[default]
    Horizontal,
    Vertical,
    /// Left to right in rows that wrap at the frame's width.
    Wrap,
    /// In columns and rows (`AutoLayout::columns`, `rows`); `gap` between columns, `line_gap` between rows.
    Grid,
}

/// Where children sit on one axis of the alignment box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Left or top.
    #[default]
    Start,
    Center,
    /// Right or bottom.
    End,
}

/// How free room along the flow is shared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Distribution {
    /// Children keep the gap and sit together ("Packed").
    #[default]
    Packed,
    /// The first and last child touch the padding and the rest spread evenly ("Space between").
    SpaceBetween,
    /// Every child gets the same room on both sides, so the ends get half of what sits between children
    /// ("Space around"; CSS `justify-content: space-around`). The gap stays the least room between children.
    SpaceAround,
    /// The room before the first child, between children and after the last is the same ("Space evenly"; CSS
    /// `justify-content: space-evenly`). The gap stays the least room between children.
    SpaceEvenly,
}

/// How a frame with auto layout is sized on one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FrameSizing {
    /// The frame keeps the size it is given.
    #[default]
    Fixed,
    /// The frame wraps its children and padding.
    Hug,
}

/// How a child of a frame with auto layout is sized on one axis.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Sizing {
    /// The child keeps its size.
    #[default]
    Fixed,
    /// The child's own size: its content, for a frame with auto layout; its size otherwise.
    Hug,
    /// The child takes the room left in the frame (shared with the other fill children along the flow).
    Fill,
}

/// Space inside a frame's edges (world units).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Padding {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Padding {
    pub const fn uniform(value: f32) -> Padding {
        Padding { top: value, right: value, bottom: value, left: value }
    }

    pub(crate) fn size(&self) -> V2 {
        v2(self.left + self.right, self.top + self.bottom)
    }
}

/// A frame's auto layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AutoLayout {
    #[serde(default)]
    pub direction: Direction,
    /// Space between children along the flow (world units).
    #[serde(default)]
    pub gap: f32,
    /// Space between wrapped rows (world units).
    #[serde(default)]
    pub line_gap: f32,
    #[serde(default)]
    pub padding: Padding,
    /// The alignment box: where children sit across (left, centre, right) and down (top, middle, bottom).
    #[serde(default)]
    pub align_x: Place,
    #[serde(default)]
    pub align_y: Place,
    #[serde(default)]
    pub distribution: Distribution,
    /// Children in a row line up on the first baseline of their text (CSS `align-items: baseline`) instead of the
    /// vertical alignment box. A child without text lines up on its bottom edge. Only rows (horizontal and wrap).
    #[serde(default, skip_serializing_if = "is_default")]
    pub is_baseline_aligned: bool,
    #[serde(default)]
    pub width: FrameSizing,
    #[serde(default)]
    pub height: FrameSizing,
    /// The columns of a grid (`Direction::Grid`); none is one `1fr` column.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub columns: Vec<grid::Track>,
    /// The rows of a grid; rows past these (and all of them when none are given) hug their content.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<grid::Track>,
}

impl Default for AutoLayout {
    fn default() -> Self {
        AutoLayout {
            direction: Direction::Horizontal,
            gap: DEFAULT_GAP,
            line_gap: DEFAULT_GAP,
            padding: Padding::uniform(DEFAULT_PADDING),
            align_x: Place::Start,
            align_y: Place::Start,
            distribution: Distribution::Packed,
            is_baseline_aligned: false,
            width: FrameSizing::Hug,
            height: FrameSizing::Hug,
            columns: Vec::new(),
            rows: Vec::new(),
        }
    }
}

/// How a child follows its frame on one axis when the frame (without auto layout) is resized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Constraint {
    /// Keeps its distance from the left (or top) edge.
    #[default]
    Start,
    /// Keeps its distance from the right (or bottom) edge.
    End,
    /// Keeps both distances, so it stretches.
    Both,
    /// Keeps its distance from the centre.
    Center,
    /// Keeps its place and size as a share of the frame.
    Scale,
}

/// What a constraint measures against (inventory B12.4): the frame, or one band of one of its layout guides, so a
/// child centred in a column stays centred in it when the frame changes width.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintReference {
    /// The frame itself.
    #[default]
    Frame,
    /// Band `track` of the frame's layout guide `guide`, both counted from 0: a stretching `columns` guide for a
    /// horizontal constraint, `rows` for a vertical one.
    // ponytail: a guide has no id of its own, so the reference is its position; removing a guide above it leaves the
    // child bound to the next one. Give guides ids when layout guides get an operation of their own.
    Track { guide: u16, track: u16 },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Constraints {
    #[serde(default)]
    pub horizontal: Constraint,
    #[serde(default)]
    pub vertical: Constraint,
    /// What `horizontal` is measured against.
    #[serde(default, skip_serializing_if = "is_default")]
    pub horizontal_reference: ConstraintReference,
    /// What `vertical` is measured against.
    #[serde(default, skip_serializing_if = "is_default")]
    pub vertical_reference: ConstraintReference,
}

/// A child's settings in its frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ChildLayout {
    #[serde(default, skip_serializing_if = "is_default")]
    pub width: Sizing,
    #[serde(default, skip_serializing_if = "is_default")]
    pub height: Sizing,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_height: Option<f32>,
    /// Left out of the flow: it keeps its place in the frame (Figma's "Ignore auto layout").
    #[serde(default, skip_serializing_if = "is_default")]
    pub is_absolute: bool,
    #[serde(default, skip_serializing_if = "is_default")]
    pub constraints: Constraints,
    /// Its cell in a grid frame: column, row, spans and alignment in the cell. `None`: the next free cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<grid::GridCell>,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl ChildLayout {
    /// `size` within this child's minimum and maximum.
    pub(crate) fn clamp(&self, size: V2) -> V2 {
        let clamp_axis = |value: f32, min: Option<f32>, max: Option<f32>| {
            let value = max.map_or(value, |max| value.min(max));
            min.map_or(value, |min| value.max(min)).max(MIN_ITEM_SIZE)
        };
        v2(
            clamp_axis(size.x, self.min_width, self.max_width),
            clamp_axis(size.y, self.min_height, self.max_height),
        )
    }
}
