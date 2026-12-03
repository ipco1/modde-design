//! The layout function: where a frame's children go, given its auto layout and their sizes. Pure, so it means the
//! same on every machine, and it has no access to the board.

use super::{AutoLayout, ChildLayout, Constraint, Direction, Distribution, FrameSizing, MIN_ITEM_SIZE, Place, Sizing};
use crate::math::{Aabb, V2, v2};

/// One child as [`arrange`] sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowChild {
    /// Its size now (for hug children of a frame with auto layout, the size its own layout gave it).
    pub size: V2,
    pub layout: ChildLayout,
    /// Distance from its top to the first baseline of its text, for baseline alignment. `None`: its bottom edge.
    pub baseline: Option<f32>,
}

impl FlowChild {
    /// Where its baseline sits below its top, clamped into its own height.
    fn baseline_from_top(&self, height: f32) -> f32 {
        self.baseline.unwrap_or(height).clamp(0.0, height)
    }
}

/// What [`arrange`] decided: the frame's size and each child's box, from the frame's top-left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Arranged {
    pub frame_size: V2,
    /// One per child, in the order given. Absolute children keep `None`.
    pub boxes: Vec<Option<Aabb>>,
}

/// Lays out `children` (in flow order) in a frame of `frame_size` with `layout`. Pure: the same input gives the
/// same output on every machine.
pub fn arrange(frame_size: V2, layout: &AutoLayout, children: &[FlowChild]) -> Arranged {
    if layout.direction == Direction::Grid {
        return super::grid::arrange(frame_size, layout, children);
    }
    let is_horizontal = layout.direction != Direction::Vertical;
    let flow: Vec<usize> = (0..children.len()).filter(|index| !children[*index].layout.is_absolute).collect();
    let frame_size = hug_size(frame_size, layout, children, &flow);
    let inner = (frame_size - layout.padding.size()).max(V2::ZERO);
    let lines = break_lines(layout, children, &flow, main(inner, is_horizontal));
    let mut boxes = vec![None; children.len()];
    let line_sizes: Vec<V2> = lines.iter().map(|line| line_extent(layout, children, line, inner)).collect();
    let cross_total = line_sizes.iter().map(|size| cross(*size, is_horizontal)).sum::<f32>()
        + layout.line_gap * lines.len().saturating_sub(1) as f32;
    let place_cross = if is_horizontal { layout.align_y } else { layout.align_x };
    let mut cross_at = offset(place_cross, cross(inner, is_horizontal) - cross_total);
    let is_single_line = lines.len() == 1;
    for (line, line_size) in lines.iter().zip(&line_sizes) {
        let line_cross = if is_single_line { cross(inner, is_horizontal) } else { cross(*line_size, is_horizontal) };
        let line_origin = if is_single_line { 0.0 } else { cross_at };
        place_line(layout, children, line, inner, line_cross, line_origin, &mut boxes);
        cross_at += cross(*line_size, is_horizontal) + layout.line_gap;
    }
    let padding_corner = v2(layout.padding.left, layout.padding.top);
    for item_box in boxes.iter_mut().flatten() {
        *item_box = Aabb { min: item_box.min + padding_corner, max: item_box.max + padding_corner };
    }
    Arranged { frame_size: frame_size.max(v2(MIN_ITEM_SIZE, MIN_ITEM_SIZE)), boxes }
}

pub(super) fn main(value: V2, is_horizontal: bool) -> f32 {
    if is_horizontal { value.x } else { value.y }
}

fn cross(value: V2, is_horizontal: bool) -> f32 {
    if is_horizontal { value.y } else { value.x }
}

/// A vector from its main and cross parts.
fn from_parts(main: f32, cross: f32, is_horizontal: bool) -> V2 {
    if is_horizontal { v2(main, cross) } else { v2(cross, main) }
}

/// How far into `room` an item starts for `place`.
fn offset(place: Place, room: f32) -> f32 {
    match place {
        Place::Start => 0.0,
        Place::Center => room * 0.5,
        Place::End => room,
    }
}

/// The child's size before fill is shared out: fill counts as its own size.
fn own_size(child: &FlowChild) -> V2 {
    child.layout.clamp(child.size)
}

/// How much room a child asks for across the flow: a child that fills across asks for none beyond its minimum,
/// so a hairline that fills a hugging row's height doesn't hold the row open at its own height (Figma's rule).
fn cross_need(child: &FlowChild, is_horizontal: bool) -> f32 {
    let (sizing, min) = if is_horizontal {
        (child.layout.height, child.layout.min_height)
    } else {
        (child.layout.width, child.layout.min_width)
    };
    if sizing == Sizing::Fill {
        return min.unwrap_or(0.0);
    }
    cross(own_size(child), is_horizontal)
}

/// Whether a row lines its children up on their baselines: only rows, and only when the frame asks for it.
fn is_baseline_row(layout: &AutoLayout) -> bool {
    layout.is_baseline_aligned && layout.direction != Direction::Vertical && layout.direction != Direction::Grid
}

/// Whether a child lines up on the baseline of its row. A child that fills the row's height is stretched instead.
fn is_on_baseline(layout: &AutoLayout, child: &FlowChild) -> bool {
    is_baseline_row(layout) && child.layout.height != Sizing::Fill
}

/// The height a row asks for: the tallest child, or in a baseline row the room above the lowest-reaching baseline
/// plus the room below the deepest one.
fn line_cross_need(layout: &AutoLayout, children: &[FlowChild], line: &[usize]) -> f32 {
    let is_horizontal = layout.direction != Direction::Vertical;
    let stretched = line
        .iter()
        .filter(|child| !is_on_baseline(layout, &children[**child]))
        .map(|child| cross_need(&children[*child], is_horizontal))
        .fold(0.0, f32::max);
    if !is_baseline_row(layout) {
        return stretched;
    }
    let (above, below) = baseline_extent(layout, children, line);
    stretched.max(above + below)
}

/// How far the row's children reach above and below their shared baseline.
fn baseline_extent(layout: &AutoLayout, children: &[FlowChild], line: &[usize]) -> (f32, f32) {
    let mut above: f32 = 0.0;
    let mut below: f32 = 0.0;
    for index in line.iter().filter(|child| is_on_baseline(layout, &children[**child])) {
        let child = &children[*index];
        let height = own_size(child).y;
        let from_top = child.baseline_from_top(height);
        above = above.max(from_top);
        below = below.max(height - from_top);
    }
    (above, below)
}

/// The frame's size after hugging its children on the axes set to hug. A wrapping frame that hugs its width keeps
/// one row.
fn hug_size(frame_size: V2, layout: &AutoLayout, children: &[FlowChild], flow: &[usize]) -> V2 {
    let is_horizontal = layout.direction != Direction::Vertical;
    let hugs_x = layout.width == FrameSizing::Hug;
    let hugs_y = layout.height == FrameSizing::Hug;
    if !hugs_x && !hugs_y {
        return frame_size;
    }
    let inner_main = if layout.direction == Direction::Wrap && !hugs_x {
        main(frame_size - layout.padding.size(), is_horizontal)
    } else {
        f32::INFINITY
    };
    let lines = break_lines(layout, children, flow, inner_main);
    let mut content_main: f32 = 0.0;
    let mut content_cross: f32 = 0.0;
    for (index, line) in lines.iter().enumerate() {
        let sizes = line.iter().map(|child| own_size(&children[*child]));
        let line_main = sizes.map(|size| main(size, is_horizontal)).sum::<f32>()
            + layout.gap * line.len().saturating_sub(1) as f32;
        let line_cross = line_cross_need(layout, children, line);
        content_main = content_main.max(line_main);
        content_cross += line_cross + if index > 0 { layout.line_gap } else { 0.0 };
    }
    let content = from_parts(content_main.max(0.0), content_cross, is_horizontal) + layout.padding.size();
    v2(if hugs_x { content.x } else { frame_size.x }, if hugs_y { content.y } else { frame_size.y })
}

/// The flow split into rows: one row unless the layout wraps and a row would pass `inner_main`.
fn break_lines(layout: &AutoLayout, children: &[FlowChild], flow: &[usize], inner_main: f32) -> Vec<Vec<usize>> {
    let is_horizontal = layout.direction != Direction::Vertical;
    if layout.direction != Direction::Wrap {
        return vec![flow.to_vec()];
    }
    let mut lines: Vec<Vec<usize>> = vec![Vec::new()];
    let mut used = 0.0;
    for child in flow {
        let length = main(own_size(&children[*child]), is_horizontal);
        let line = lines.last_mut().expect("starts with one line");
        let needed = if line.is_empty() { length } else { used + layout.gap + length };
        if !line.is_empty() && needed > inner_main {
            lines.push(vec![*child]);
            used = length;
            continue;
        }
        line.push(*child);
        used = needed;
    }
    lines
}

/// The main length and cross height a row takes (fill children counted at their own size).
fn line_extent(layout: &AutoLayout, children: &[FlowChild], line: &[usize], inner: V2) -> V2 {
    let is_horizontal = layout.direction != Direction::Vertical;
    let cross_size = line_cross_need(layout, children, line);
    from_parts(main(inner, is_horizontal), cross_size, is_horizontal)
}

/// Places one row: fill sizes, then main positions (packed or spread), then each child across the row.
fn place_line(
    layout: &AutoLayout,
    children: &[FlowChild],
    line: &[usize],
    inner: V2,
    line_cross: f32,
    line_origin: f32,
    boxes: &mut [Option<Aabb>],
) {
    let is_horizontal = layout.direction != Direction::Vertical;
    let main_sizing = |child: &FlowChild| if is_horizontal { child.layout.width } else { child.layout.height };
    let cross_sizing = |child: &FlowChild| if is_horizontal { child.layout.height } else { child.layout.width };
    let fill_count = line.iter().filter(|child| main_sizing(&children[**child]) == Sizing::Fill).count();
    let fixed_main: f32 = line
        .iter()
        .filter(|child| main_sizing(&children[**child]) != Sizing::Fill)
        .map(|child| main(own_size(&children[*child]), is_horizontal))
        .sum();
    let gaps = layout.gap * line.len().saturating_sub(1) as f32;
    let inner_main = main(inner, is_horizontal);
    let fill_share = if fill_count > 0 { ((inner_main - fixed_main - gaps) / fill_count as f32).max(0.0) } else { 0.0 };
    let sizes: Vec<V2> = line
        .iter()
        .map(|index| {
            let child = &children[*index];
            let mut size = own_size(child);
            if main_sizing(child) == Sizing::Fill {
                size = from_parts(fill_share, cross(size, is_horizontal), is_horizontal);
            }
            if cross_sizing(child) == Sizing::Fill {
                size = from_parts(main(size, is_horizontal), line_cross, is_horizontal);
            }
            child.layout.clamp(size)
        })
        .collect();
    let used: f32 = sizes.iter().map(|size| main(*size, is_horizontal)).sum();
    let spread = if fill_count == 0 { spread(layout, inner_main - used - gaps, line.len()) } else { None };
    let (lead, gap) = match spread {
        Some(Spread { lead, gap }) => (lead, gap),
        None => (offset(if is_horizontal { layout.align_x } else { layout.align_y }, inner_main - used - gaps), layout.gap),
    };
    let place_cross = if is_horizontal { layout.align_y } else { layout.align_x };
    let (above, _) = baseline_extent(layout, children, line);
    let mut main_at = lead;
    for (index, size) in line.iter().zip(sizes) {
        let child = &children[*index];
        let cross_at = if is_on_baseline(layout, child) {
            line_origin + above - child.baseline_from_top(cross(size, is_horizontal))
        } else {
            line_origin + offset(place_cross, line_cross - cross(size, is_horizontal))
        };
        let min = from_parts(main_at, cross_at, is_horizontal);
        boxes[*index] = Some(Aabb { min, max: min + size });
        main_at += main(size, is_horizontal) + gap;
    }
}

/// Where a row's children start and how far apart they sit when the distribution spreads them.
struct Spread {
    /// Room before the first child (along the flow).
    lead: f32,
    /// Distance between the end of one child and the start of the next.
    gap: f32,
}

/// How `layout.distribution` shares `free` (the room left in a row after the children and the gaps between them)
/// among `count` children. `None`: packed, or nothing to share. Space between takes the frame's gap as its own
/// ("Auto"); space around and space evenly keep it as the least room between children, as CSS does, and fall back
/// to packed when the children don't fit.
fn spread(layout: &AutoLayout, free: f32, count: usize) -> Option<Spread> {
    let children = count as f32;
    match layout.distribution {
        Distribution::Packed => None,
        Distribution::SpaceBetween if count > 1 => {
            let gaps = layout.gap * (children - 1.0);
            Some(Spread { lead: 0.0, gap: (free + gaps) / (children - 1.0) })
        }
        Distribution::SpaceBetween => None,
        Distribution::SpaceAround if free > 0.0 && count > 0 => {
            Some(Spread { lead: free / children * 0.5, gap: layout.gap + free / children })
        }
        Distribution::SpaceEvenly if free > 0.0 && count > 0 => {
            let share = free / (children + 1.0);
            Some(Spread { lead: share, gap: layout.gap + share })
        }
        Distribution::SpaceAround | Distribution::SpaceEvenly => None,
    }
}

/// Where a child's span `[start, end]` goes on one axis when its frame's span changes from `old` to `new`.
pub fn constrain(constraint: Constraint, old: (f32, f32), new: (f32, f32), start: f32, end: f32) -> (f32, f32) {
    let (old_min, old_max) = old;
    let (new_min, new_max) = new;
    let length = end - start;
    match constraint {
        Constraint::Start => (new_min + (start - old_min), new_min + (start - old_min) + length),
        Constraint::End => (new_max - (old_max - end) - length, new_max - (old_max - end)),
        Constraint::Both => {
            let from = new_min + (start - old_min);
            let to = (new_max - (old_max - end)).max(from + MIN_ITEM_SIZE);
            (from, to)
        }
        Constraint::Center => {
            let shift = (new_min + new_max) * 0.5 - (old_min + old_max) * 0.5;
            (start + shift, end + shift)
        }
        Constraint::Scale => {
            let old_length = (old_max - old_min).max(MIN_ITEM_SIZE);
            let ratio = (new_max - new_min) / old_length;
            let from = new_min + (start - old_min) * ratio;
            (from, from + (length * ratio).max(MIN_ITEM_SIZE))
        }
    }
}
