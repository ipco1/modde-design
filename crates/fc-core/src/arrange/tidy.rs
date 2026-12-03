//! Position-driven tidy and smart spacing for free Design siblings. Only selected layers move.

use super::{Placed, check_exist, free_items, gap_or_default, index_by_id, move_box_to, union};
use crate::command::{CommandError, Outcome};
use crate::design_tree::tree_parent;
use crate::{BoardId, Document, Id, ItemKind, V2, v2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Tidy up free siblings by position. With `gap` or `reorder`, act on an already aligned free row or column,
/// keeping the cross-axis positions. Does not add an auto layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsTidy {
    pub board: BoardId,
    pub items: Vec<Id>,
    /// Smart selection spacing (0–2,000 world units). Omit to tidy up at the default gap, or preserve existing
    /// slot gaps when reordering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reorder: Option<SmartReorder>,
}

/// Moves a selected layer to a new slot in visual order, not stacking order.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SmartReorder {
    pub item: Id,
    /// The selected layer to place it before, or omit to move it to the end of the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Id>,
}

/// Reads the visual order and spacing of a selection, like the Design Smart selection inspector.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct SmartSelectionRead {
    pub board: BoardId,
    pub items: Vec<Id>,
}

/// An aligned free selection's visual order and spacing. `gap` is `None` when the gaps differ.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SmartSelection {
    pub order: Vec<Id>,
    pub gap: Option<f32>,
}

#[derive(Clone, Copy)]
enum Direction {
    Horizontal,
    Vertical,
}

impl Direction {
    fn along(self, point: V2) -> f32 {
        match self {
            Self::Horizontal => point.x,
            Self::Vertical => point.y,
        }
    }

    fn across(self, point: V2) -> f32 {
        match self {
            Self::Horizontal => point.y,
            Self::Vertical => point.x,
        }
    }

    fn position(self, along: f32, across: f32) -> V2 {
        match self {
            Self::Horizontal => v2(along, across),
            Self::Vertical => v2(across, along),
        }
    }
}

/// The UI checks tidy eligibility without mutating the document.
pub fn can_tidy(doc: &Document, ids: &[Id]) -> bool {
    siblings(doc, ids).is_ok()
}

pub fn smart_selection(doc: &Document, ids: &[Id]) -> Result<Option<SmartSelection>, CommandError> {
    let mut placed = siblings(doc, ids)?;
    let Some(direction) = order_run(&mut placed) else { return Ok(None) };
    let mut gaps = gaps_in(&placed, direction);
    let first = gaps.next().expect("two or more aligned items");
    let gap = gaps.all(|gap| (gap - first).abs() <= GAP_EPSILON).then_some(first);
    Ok(Some(SmartSelection { order: placed.iter().map(|item| item.id).collect(), gap }))
}

// ponytail: Two world units of cross-axis drift tolerate hand placement without classifying diagonal lists as runs.
const ALIGN_TOLERANCE: f32 = 2.0;
const GAP_EPSILON: f32 = 0.01;

pub(super) fn apply(doc: &mut Document, args: &ItemsTidy) -> Result<Outcome, CommandError> {
    let mut placed = siblings(doc, &args.items)?;
    let gap = gap_or_default(args.gap)?;
    let targets = if args.gap.is_some() || args.reorder.is_some() {
        let direction = order_run(&mut placed)
            .ok_or_else(|| CommandError("select an aligned free row or column".into()))?;
        let anchor = direction.along(placed[0].bounds.min);
        let slot_gaps: Vec<_> = gaps_in(&placed, direction).collect();
        if let Some(reorder) = args.reorder {
            reorder_run(&mut placed, reorder)?;
        }
        space_run(&placed, direction, anchor, |slot| args.gap.unwrap_or(slot_gaps[slot]))
    } else {
        tidy_rows(&placed, gap)
    };
    if targets.iter().any(|(item, target)| {
        let delta = *target - item.bounds.min;
        let center = doc.transform_at(&doc.items[item.index], 0.0).pos + delta;
        !center.x.is_finite() || !center.y.is_finite()
    }) {
        return Err(CommandError("these layers are too far apart to arrange".into()));
    }
    for (item, target) in targets {
        move_box_to(doc, &item, target);
    }
    Ok(Outcome::default())
}

fn siblings(doc: &Document, ids: &[Id]) -> Result<Vec<Placed>, CommandError> {
    let index = index_by_id(doc);
    check_exist(&index, ids)?;
    let placed = free_items(doc, &index, ids);
    if placed.len() < 2 || placed.len() != ids.len() {
        return Err(CommandError("select at least two distinct layers outside walls".into()));
    }
    let first = &doc.items[placed[0].index];
    let parent = tree_parent(first);
    if placed.iter().any(|placed| {
        let item = &doc.items[placed.index];
        tree_parent(item) != parent || item.is_locked || item.is_hidden
            || matches!(item.kind, ItemKind::Wall { .. } | ItemKind::FreeWall(_))
    }) {
        return Err(CommandError("select visible, unlocked siblings in a free layout".into()));
    }
    if first.frame.and_then(|id| index.get(&id)).is_some_and(|&at| {
        matches!(&doc.items[at].kind, ItemKind::Frame(frame) if frame.layout.is_some())
    }) {
        return Err(CommandError("use the parent frame's auto layout spacing".into()));
    }
    Ok(placed)
}

/// Orders one non-overlapping run aligned by its start, centre or end on the cross axis.
fn order_run(items: &mut [Placed]) -> Option<Direction> {
    for direction in [Direction::Horizontal, Direction::Vertical] {
        let coherent = [
            (|item: &Placed| item.bounds.min) as fn(&Placed) -> V2,
            Placed::center,
            |item| item.bounds.max,
        ].into_iter().any(|edge| {
            let cross = direction.across(edge(&items[0]));
            items.iter().all(|item| (direction.across(edge(item)) - cross).abs() <= ALIGN_TOLERANCE)
        });
        if !coherent {
            continue;
        }
        items.sort_by(|a, b| {
            direction.along(a.bounds.min).total_cmp(&direction.along(b.bounds.min)).then(a.id.cmp(&b.id))
        });
        if items.windows(2).all(|pair| direction.along(pair[0].bounds.max) <= direction.along(pair[1].bounds.min)) {
            return Some(direction);
        }
    }
    None
}

fn gaps_in(items: &[Placed], direction: Direction) -> impl Iterator<Item = f32> + '_ {
    items.windows(2).map(move |pair| direction.along(pair[1].bounds.min) - direction.along(pair[0].bounds.max))
}

fn reorder_run(items: &mut Vec<Placed>, reorder: SmartReorder) -> Result<(), CommandError> {
    let from = items.iter().position(|item| item.id == reorder.item)
        .ok_or_else(|| CommandError("the moved layer must be in the smart selection".into()))?;
    let to = match reorder.before {
        Some(before) => items.iter().position(|item| item.id == before)
            .ok_or_else(|| CommandError("the target layer must be in the smart selection".into()))?,
        None => items.len(),
    };
    if from != to {
        let item = items.remove(from);
        items.insert(if from < to { to - 1 } else { to }, item);
    }
    Ok(())
}

fn space_run(
    items: &[Placed],
    direction: Direction,
    mut along: f32,
    gap_at: impl Fn(usize) -> f32,
) -> Vec<(Placed, V2)> {
    items.iter().enumerate().map(|(slot, item)| {
        let target = direction.position(along, direction.across(item.bounds.min));
        if slot + 1 < items.len() {
            along += direction.along(item.size()) + gap_at(slot);
        }
        (*item, target)
    }).collect()
}

/// Infers row membership from overlapping vertical bands, then aligns rows to common grid tracks.
fn tidy_rows(items: &[Placed], gap: f32) -> Vec<(Placed, V2)> {
    // ponytail: Infer tracks from current vertical overlap, with a fixed default gap; there is no persisted grid.
    let mut sorted = items.to_vec();
    sorted.sort_by(|a, b| a.bounds.min.y.total_cmp(&b.bounds.min.y).then(a.id.cmp(&b.id)));
    let mut rows: Vec<Vec<Placed>> = Vec::new();
    let mut bottom = f32::NEG_INFINITY;
    for item in sorted {
        if rows.is_empty() || item.center().y > bottom {
            rows.push(Vec::new());
            bottom = item.bounds.max.y;
        } else {
            bottom = bottom.min(item.bounds.max.y);
        }
        rows.last_mut().expect("a row was started").push(item);
    }
    let mut widths = Vec::<f32>::new();
    for row in &mut rows {
        row.sort_by(|a, b| a.bounds.min.x.total_cmp(&b.bounds.min.x).then(a.id.cmp(&b.id)));
        widths.resize(widths.len().max(row.len()), 0.0);
        for (index, item) in row.iter().enumerate() {
            widths[index] = widths[index].max(item.size().x);
        }
    }
    let origin = union(items.iter().map(|item| item.bounds)).expect("nonempty selection").min;
    let mut y = origin.y;
    let mut targets = Vec::with_capacity(items.len());
    for row in rows {
        let mut x = origin.x;
        let mut height = 0.0f32;
        for (item, width) in row.into_iter().zip(&widths) {
            targets.push((item, v2(x, y)));
            x += width + gap;
            height = height.max(item.size().y);
        }
        y += height + gap;
    }
    targets
}
