//! The auto layout commands (`Command::Layout`, MCP `layout_<op>`).

use super::arrange::main;
use super::{
    AutoLayout, ChildLayout, Constraint, ConstraintReference, DEFAULT_GAP, Direction, Distribution, FrameSizing,
    GAP_RANGE, MAX_WRAP_ITEMS, PADDING_RANGE, Padding, Place, Sizing,
};
use crate::command::{CommandError, Outcome};
use crate::kinds::frame::{self, Frame};
use crate::layout_guides::GuideKind;
use crate::math::{Aabb, V2};
use crate::model::{Document, Id, ItemKind};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Auto layout and constraint edits (Design properties panel: Auto layout section, a child's sizing and
/// constraints, Shift+A).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LayoutCommand {
    Set(LayoutSet),
    Remove(LayoutRemove),
    Child(LayoutChild),
    Wrap(LayoutWrap),
}

impl LayoutCommand {
    pub fn board(&self) -> BoardId {
        match self {
            LayoutCommand::Set(set) => set.board,
            LayoutCommand::Remove(remove) => remove.board,
            LayoutCommand::Child(child) => child.board,
            LayoutCommand::Wrap(wrap) => wrap.board,
        }
    }

    /// The items the command edits (the new frame of a wrap comes in the outcome).
    pub fn items(&self) -> Vec<Id> {
        match self {
            LayoutCommand::Set(set) => vec![set.item],
            LayoutCommand::Remove(remove) => vec![remove.item],
            LayoutCommand::Child(child) => vec![child.item],
            LayoutCommand::Wrap(wrap) => wrap.items.clone(),
        }
    }
}

/// Padding sides to change; the others keep their value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PaddingUpdate {
    #[serde(default)]
    pub top: Option<f32>,
    #[serde(default)]
    pub right: Option<f32>,
    #[serde(default)]
    pub bottom: Option<f32>,
    #[serde(default)]
    pub left: Option<f32>,
}

impl PaddingUpdate {
    pub const fn uniform(value: f32) -> PaddingUpdate {
        PaddingUpdate { top: Some(value), right: Some(value), bottom: Some(value), left: Some(value) }
    }
}

/// Turns on auto layout on a frame or changes it (Auto layout section's "+", direction buttons, alignment box,
/// gap, padding, distribution, Hug/Fixed). Turning it on makes what is inside the frame its children, and the
/// frame hugs them (gap and padding 16) unless the call says otherwise. Only the fields given change.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayoutSet {
    pub board: BoardId,
    /// The frame.
    pub item: Id,
    #[serde(default)]
    pub direction: Option<Direction>,
    /// Space between children (world units, may be negative).
    #[serde(default)]
    pub gap: Option<f32>,
    /// Space between wrapped rows (world units).
    #[serde(default)]
    pub line_gap: Option<f32>,
    #[serde(default)]
    pub padding: Option<PaddingUpdate>,
    /// Across: `start` (left), `center` or `end` (right).
    #[serde(default)]
    pub align_x: Option<Place>,
    /// Down: `start` (top), `center` or `end` (bottom).
    #[serde(default)]
    pub align_y: Option<Place>,
    /// How free room along the flow is shared: `packed`, `space_between`, `space_around` or `space_evenly`.
    #[serde(default)]
    pub distribution: Option<Distribution>,
    /// Line children up on the first baseline of their text instead of the alignment box (the Auto layout
    /// section's baseline button; rows only, `align_y` is ignored while it is on).
    #[serde(default)]
    pub is_baseline_aligned: Option<bool>,
    /// `hug` the children or keep a `fixed` width.
    #[serde(default)]
    pub width: Option<FrameSizing>,
    #[serde(default)]
    pub height: Option<FrameSizing>,
}

/// Turns auto layout off on a frame (Auto layout section's "−"). The children stay where they are.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayoutRemove {
    pub board: BoardId,
    pub item: Id,
}

/// Changes how an item behaves inside its frame (Layout section of a child: Fixed / Hug / Fill, min and max,
/// "Ignore auto layout", and the constraints of a child of a frame without auto layout). Only the fields given
/// change. The item must be inside a frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayoutChild {
    pub board: BoardId,
    /// The child.
    pub item: Id,
    #[serde(default)]
    pub width: Option<Sizing>,
    #[serde(default)]
    pub height: Option<Sizing>,
    /// Minimum and maximum sizes (world units). `0` removes the limit.
    #[serde(default)]
    pub min_width: Option<f32>,
    #[serde(default)]
    pub max_width: Option<f32>,
    #[serde(default)]
    pub min_height: Option<f32>,
    #[serde(default)]
    pub max_height: Option<f32>,
    /// Leave the flow and keep its place (`true`), or go back into it.
    #[serde(default)]
    pub is_absolute: Option<bool>,
    /// How it follows a frame without auto layout that is resized: `start` (left), `end` (right), `both`,
    /// `center` or `scale`.
    #[serde(default)]
    pub horizontal: Option<Constraint>,
    /// The same down: `start` (top), `end` (bottom), `both`, `center` or `scale`.
    #[serde(default)]
    pub vertical: Option<Constraint>,
    /// What `horizontal` follows: `"frame"`, or `{"track": {"guide": 0, "track": 2}}` for a band of a guide.
    pub horizontal_reference: Option<ConstraintReference>,
    /// What `vertical` follows: `"frame"`, or a band of a stretching `rows` guide.
    pub vertical_reference: Option<ConstraintReference>,
}

/// Wraps items in a new frame with auto layout (Shift+A on a selection that isn't one frame). The frame hugs
/// them, takes the average gap between them and no padding, and flows the way they are spread unless
/// `direction` says otherwise; their layer order becomes their order along the flow. Returns the new frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayoutWrap {
    pub board: BoardId,
    pub items: Vec<Id>,
    #[serde(default)]
    pub direction: Option<Direction>,
}

pub(crate) fn apply(doc: &mut Document, cmd: &LayoutCommand) -> Result<Outcome, CommandError> {
    match cmd {
        LayoutCommand::Set(set) => layout_set(doc, set),
        LayoutCommand::Remove(remove) => {
            frame_of(doc, remove.item)?.layout = None;
            Ok(Outcome::default())
        }
        LayoutCommand::Child(child) => layout_child(doc, child),
        LayoutCommand::Wrap(wrap) => layout_wrap(doc, wrap),
    }
}

fn frame_of(doc: &mut Document, id: Id) -> Result<&mut Frame, CommandError> {
    let Some(item) = doc.item_mut(id) else { return Err(CommandError(format!("item {id} does not exist"))) };
    let label = item.kind.label();
    match &mut item.kind {
        ItemKind::Frame(data) if data.role.is_artboard() => Ok(data),
        _ => Err(CommandError(format!("item {id} is a {label}; auto layout is for frames"))),
    }
}

fn check(value: Option<f32>, range: std::ops::RangeInclusive<f32>, what: &str) -> Result<Option<f32>, CommandError> {
    match value {
        Some(value) if !value.is_finite() || !range.contains(&value) => Err(CommandError(format!(
            "{what} must be between {} and {}, not {value}",
            range.start(),
            range.end()
        ))),
        other => Ok(other),
    }
}

fn layout_set(doc: &mut Document, set: &LayoutSet) -> Result<Outcome, CommandError> {
    let gap = check(set.gap, GAP_RANGE, "gap")?;
    let line_gap = check(set.line_gap, GAP_RANGE, "line gap")?;
    let padding = set.padding.unwrap_or_default();
    let sides = [padding.top, padding.right, padding.bottom, padding.left];
    for side in sides {
        check(side, PADDING_RANGE, "padding")?;
    }
    let children = frame::parents(doc);
    let inside: Vec<Id> = children.iter().filter(|(_, parent)| **parent == set.item).map(|(item, _)| *item).collect();
    let data = frame_of(doc, set.item)?;
    if data.layout.is_none() {
        data.children.retain(|id, _| inside.contains(id));
        for id in inside {
            data.children.entry(id).or_default();
        }
    }
    let layout = data.layout.get_or_insert_with(AutoLayout::default);
    if let Some(direction) = set.direction {
        layout.direction = direction;
    }
    if let Some(gap) = gap {
        layout.gap = gap;
    }
    if let Some(line_gap) = line_gap {
        layout.line_gap = line_gap;
    }
    let padding_now = &mut layout.padding;
    let targets = [&mut padding_now.top, &mut padding_now.right, &mut padding_now.bottom, &mut padding_now.left];
    for (target, side) in targets.into_iter().zip(sides) {
        if let Some(side) = side {
            *target = side;
        }
    }
    if let Some(align) = set.align_x {
        layout.align_x = align;
    }
    if let Some(align) = set.align_y {
        layout.align_y = align;
    }
    if let Some(distribution) = set.distribution {
        layout.distribution = distribution;
    }
    if let Some(is_baseline_aligned) = set.is_baseline_aligned {
        layout.is_baseline_aligned = is_baseline_aligned;
    }
    if let Some(width) = set.width {
        layout.width = width;
    }
    if let Some(height) = set.height {
        layout.height = height;
    }
    Ok(Outcome::default())
}

/// `0` clears a limit; anything else must be a positive size.
fn limit(value: Option<f32>) -> Result<Option<Option<f32>>, CommandError> {
    match value {
        None => Ok(None),
        Some(0.0) => Ok(Some(None)),
        Some(value) if value.is_finite() && value > 0.0 => Ok(Some(Some(value))),
        Some(value) => Err(CommandError(format!("a minimum or maximum size must be positive, not {value}"))),
    }
}

fn layout_child(doc: &mut Document, update: &LayoutChild) -> Result<Outcome, CommandError> {
    let limits = [
        limit(update.min_width)?,
        limit(update.max_width)?,
        limit(update.min_height)?,
        limit(update.max_height)?,
    ];
    if doc.item(update.item).is_none() {
        return Err(CommandError(format!("item {} does not exist", update.item)));
    }
    let parents = frame::parents(doc);
    let Some(frame_id) = parents.get(&update.item).copied() else {
        return Err(CommandError(format!("item {} isn't inside a frame", update.item)));
    };
    let data = frame_of(doc, frame_id)?;
    // Checked before anything changes, so a refused reference leaves the child as it was.
    if let Some(reference) = update.horizontal_reference {
        super::track::check(&data.guides, GuideKind::Columns, reference).map_err(CommandError)?;
    }
    if let Some(reference) = update.vertical_reference {
        super::track::check(&data.guides, GuideKind::Rows, reference).map_err(CommandError)?;
    }
    let child = data.children.entry(update.item).or_default();
    if let Some(width) = update.width {
        child.width = width;
    }
    if let Some(height) = update.height {
        child.height = height;
    }
    let targets = [&mut child.min_width, &mut child.max_width, &mut child.min_height, &mut child.max_height];
    for (target, value) in targets.into_iter().zip(limits) {
        if let Some(value) = value {
            *target = value;
        }
    }
    if let Some(is_absolute) = update.is_absolute {
        child.is_absolute = is_absolute;
    }
    if let Some(horizontal) = update.horizontal {
        child.constraints.horizontal = horizontal;
    }
    if let Some(vertical) = update.vertical {
        child.constraints.vertical = vertical;
    }
    if let Some(reference) = update.horizontal_reference {
        child.constraints.horizontal_reference = reference;
    }
    if let Some(reference) = update.vertical_reference {
        child.constraints.vertical_reference = reference;
    }
    Ok(Outcome::default())
}

fn layout_wrap(doc: &mut Document, wrap: &LayoutWrap) -> Result<Outcome, CommandError> {
    if wrap.items.is_empty() {
        return Err(CommandError("pick at least one item to wrap".into()));
    }
    if wrap.items.len() > MAX_WRAP_ITEMS {
        return Err(CommandError(format!("a wrap takes at most {MAX_WRAP_ITEMS} items")));
    }
    let mut slots = Vec::with_capacity(wrap.items.len());
    for id in &wrap.items {
        let Some(index) = doc.items.iter().position(|item| item.id == *id) else {
            return Err(CommandError(format!("item {id} does not exist")));
        };
        if doc.items[index].parent.is_some() {
            return Err(CommandError(format!("item {id} is stacked in a wall; take it out first")));
        }
        if !slots.contains(&index) {
            slots.push(index);
        }
    }
    slots.sort_unstable();
    let bounds = slots
        .iter()
        .map(|index| doc.items[*index].transform.aabb())
        .reduce(|all, next| Aabb { min: all.min.min(next.min), max: all.max.max(next.max) })
        .expect("at least one item");
    let direction = wrap.direction.unwrap_or_else(|| guess_direction(doc, &slots));
    let is_horizontal = direction != Direction::Vertical;
    // Order along the flow is layer order, so give the wrapped items' layer slots to them sorted along the flow.
    let mut wrapped: Vec<crate::model::Item> = slots.iter().map(|index| doc.items[*index].clone()).collect();
    wrapped.sort_by(|a, b| {
        let a_at = main(a.transform.aabb().min, is_horizontal);
        let b_at = main(b.transform.aabb().min, is_horizontal);
        a_at.total_cmp(&b_at)
    });
    let gap = average_gap(&wrapped, is_horizontal);
    for (index, item) in slots.iter().zip(wrapped) {
        doc.items[*index] = item;
    }
    let ids: Vec<Id> = slots.iter().map(|index| doc.items[*index].id).collect();
    // The new frame takes the place of the wrapped items in the frame they were in.
    let outer_frame = doc.items[slots[0]].frame;
    let center = (bounds.min + bounds.max) * 0.5;
    let frame_id = doc.add_item(ItemKind::Frame(Frame::default()), center, bounds.max - bounds.min);
    let mut frame_item = doc.items.pop().expect("just added");
    frame_item.name = "Auto layout".into();
    frame_item.style.fill = crate::model::Rgba::TRANSPARENT;
    let layout = AutoLayout { direction, gap, line_gap: gap, padding: Padding::default(), ..AutoLayout::default() };
    let children: BTreeMap<Id, ChildLayout> = ids.iter().map(|id| (*id, ChildLayout::default())).collect();
    frame_item.kind = ItemKind::Frame(Frame { clips_content: false, layout: Some(layout), children, ..Frame::default() });
    frame_item.frame = outer_frame;
    doc.items.insert(slots[0], frame_item);
    for item in doc.items.iter_mut().filter(|item| ids.contains(&item.id)) {
        item.frame = Some(frame_id);
    }
    hand_over_membership(doc, &ids, frame_id);
    Ok(Outcome { items: vec![frame_id], ..Default::default() })
}

/// The wrapped items' settings in the frame they were in go, and the new frame gets default ones there.
fn hand_over_membership(doc: &mut Document, wrapped: &[Id], new_frame: Id) {
    for item in doc.items.iter_mut() {
        let ItemKind::Frame(data) = &mut item.kind else { continue };
        if item.id == new_frame || data.layout.is_none() {
            continue;
        }
        let had_any = wrapped.iter().any(|id| data.children.remove(id).is_some());
        if had_any {
            data.children.insert(new_frame, ChildLayout::default());
        }
    }
}

/// A row when the items spread wider than tall, a column otherwise.
fn guess_direction(doc: &Document, slots: &[usize]) -> Direction {
    let centers: Vec<V2> = slots
        .iter()
        .map(|index| {
            let bounds = doc.items[*index].transform.aabb();
            (bounds.min + bounds.max) * 0.5
        })
        .collect();
    let min = centers.iter().fold(centers[0], |all, center| all.min(*center));
    let max = centers.iter().fold(centers[0], |all, center| all.max(*center));
    let spread = max - min;
    if spread.x >= spread.y { Direction::Horizontal } else { Direction::Vertical }
}

/// The average space between neighbours along the flow, rounded, never negative. One item: the default gap.
fn average_gap(sorted: &[crate::model::Item], is_horizontal: bool) -> f32 {
    if sorted.len() < 2 {
        return DEFAULT_GAP;
    }
    let total: f32 = sorted
        .windows(2)
        .map(|pair| {
            let end = main(pair[0].transform.aabb().max, is_horizontal);
            let start = main(pair[1].transform.aabb().min, is_horizontal);
            (start - end).max(0.0)
        })
        .sum();
    (total / (sorted.len() - 1) as f32).round()
}
