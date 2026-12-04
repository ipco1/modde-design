//! Smart guides in a design space, after Figma: a moved layer snaps its edges and centre to its siblings' and to
//! its parent frame's, and snaps to equal spacing (the gap to a neighbour matches a gap between two siblings, or
//! the layer sits halfway between two). A resized layer's moving edges snap to the same lines. The guides are
//! drawn in the measurement red with the matched gaps' values (kit G-12, `Canvas/SmartGuide`: a hairline from box
//! to box with a small X on each matched corner).
//!
//! Ruler guides and visible tracks of the parent frame are snap lines too, for moves and resizes.
//!
//! The targets are the layer's siblings on screen (`tree.rs`), never the whole board, so a design space of
//! hundreds of layers costs what its visible siblings do. Snapping only changes where the pointer puts things:
//! the commands carry exact positions (UI-only, like `canvas/snap.rs`).

use super::tree::DesignTree;
use crate::app::FrankApp;
use crate::canvas::drag::Drag;
use crate::canvas::snap::{Axis, Guide};
use crate::theme;
use eframe::egui::{Align2, Painter, Pos2, Rect, Stroke, pos2, vec2};
use fc_core::layout_guides::{GuideKind, LayoutGuide, tracks};
use fc_core::ruler_guides::GuideAxis;
use fc_core::{Aabb, Document, Id, ItemKind, V2, v2};
use std::collections::HashSet;

mod geometry;

/// An edge, centre or gap this close to a target (screen points) snaps to it.
const SNAP_DISTANCE: f32 = 6.0;
/// Lines and gaps this close (screen points) count as matched and get a guide.
const MATCH_DISTANCE: f32 = 0.5;
/// Half the side of the X drawn on a matched point of an alignment guide (screen points; the kit's 6 pt X).
const X_TICK_HALF: f32 = 3.0;
/// The outline of the frame a moved layer will be dropped in (screen points).
const DROP_FRAME_WIDTH: f32 = 1.5;
/// Half the length of the bar across each end of a spacing guide (screen points; the kit's measure bars are 12).
const TICK: f32 = 6.0;
/// The gap value's label: height, text inset (screen points).
const LABEL_HEIGHT: f32 = 16.0;
const LABEL_PADDING_X: f32 = 4.0;

/// What a moved or resized layer lines up with: its siblings' boxes, its parent's box and the board's ruler
/// guides.
#[derive(Default)]
pub struct Targets {
    pub siblings: Vec<Aabb>,
    pub parent: Option<Aabb>,
    /// Ruler guides: world x of the vertical ones, world y of the horizontal ones.
    pub ruler_x: Vec<f32>,
    pub ruler_y: Vec<f32>,
    /// Parent frame's visible layout-track edges in world coordinates.
    track_x: Vec<f32>,
    track_y: Vec<f32>,
}

impl Targets {
    /// Every box whose edges and centre are alignment lines.
    fn boxes(&self) -> impl Iterator<Item = &Aabb> {
        self.siblings.iter().chain(self.parent.iter())
    }

    /// Every alignment line on `axis`: the boxes' edges and centres, then the ruler guides across it.
    fn lines(&self, axis: Axis) -> impl Iterator<Item = f32> + '_ {
        let rulers = match axis {
            Axis::X => &self.ruler_x,
            Axis::Y => &self.ruler_y,
        };
        self.boxes().flat_map(move |target| lines(*target, axis))
            .chain(rulers.iter().copied())
            .chain(self.track_lines(axis).iter().copied())
    }

    fn track_lines(&self, axis: Axis) -> &[f32] {
        match axis {
            Axis::X => &self.track_x,
            Axis::Y => &self.track_y,
        }
    }
}

/// An equal-spacing guide: along `axis`, the gap from `from` to `to`, drawn at `across` on the other axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub axis: Axis,
    pub from: f32,
    pub to: f32,
    pub across: f32,
}

/// Where the moved layer `item` lands when the pointer puts its centre at `center`: snapped to its siblings and
/// parent, by alignment or by equal spacing, whichever is closer on each axis.
pub fn snap_move(app: &FrankApp, item: Id, center: V2) -> V2 {
    let Some(half) = half_extent(app, item) else { return center };
    let targets = targets(app, item);
    let moved = Aabb { min: center - half, max: center + half };
    let threshold = SNAP_DISTANCE / app.canvas.cam.zoom;
    let alignment = snap_offset(moved, &targets, threshold);
    center + geometry::snap_move(app, item, moved, threshold).unwrap_or(alignment)
}

/// The resized box of `item` with its moving edges snapped to its siblings and parent. `moving` says which edges
/// move per axis (-1 the left or top, 1 the right or bottom, 0 none). Unrotated layers only.
fn snap_resize(app: &FrankApp, item: Id, bounds: Aabb, moving: V2) -> Aabb {
    let targets = targets(app, item);
    let threshold = SNAP_DISTANCE / app.canvas.cam.zoom;
    if let Some(snapped) = geometry::snap_resize(app, item, bounds, moving, threshold) {
        return snapped;
    }
    let mut snapped = bounds;
    for axis in [Axis::X, Axis::Y] {
        let sign = component(moving, axis);
        if sign == 0.0 {
            continue;
        }
        let edge = if sign < 0.0 { component(bounds.min, axis) } else { component(bounds.max, axis) };
        let Some(offset) = nearest([edge].into_iter(), targets.lines(axis), threshold) else { continue };
        let opposite = if sign < 0.0 { component(bounds.max, axis) } else { component(bounds.min, axis) };
        if (edge + offset - opposite) * sign < fc_core::auto_layout::MIN_ITEM_SIZE {
            continue;
        }
        if sign < 0.0 {
            set_component(&mut snapped.min, axis, edge + offset);
        } else {
            set_component(&mut snapped.max, axis, edge + offset);
        }
    }
    snapped
}

/// A resize's new box (`center`, `size` in world units) with its moving edges snapped, when the layer is upright
/// and unscaled: to its siblings, parent and ruler guides in a design space, to the items on screen on a mood board
/// (`canvas::snap`, DR3.5.3). `moving` is the grabbed handle's signs per axis.
pub fn snap_resized(
    app: &FrankApp,
    item: Id,
    transform: &fc_core::Transform,
    center: V2,
    size: V2,
    moving: V2,
) -> (V2, V2) {
    let is_upright = transform.rotation == 0.0 && transform.scale == 1.0;
    if !is_upright {
        return (center, size);
    }
    let half = size * 0.5;
    let bounds = Aabb { min: center - half, max: center + half };
    let snapped = if super::is_design_board(app) {
        snap_resize(app, item, bounds, moving)
    } else {
        crate::canvas::snap::snap_resized_to_items(app, bounds, moving)
    };
    ((snapped.min + snapped.max) * 0.5, snapped.max - snapped.min)
}

/// The design space's smart guides while a layer moves or resizes: the matched alignment lines and gaps.
pub fn paint(app: &FrankApp, painter: &Painter, rect: Rect) {
    let item = match app.canvas.drag() {
        Drag::Move { origins, .. } => origins.first().map(|(id, _)| *id),
        Drag::Resize { id, .. } => Some(*id),
        _ => None,
    };
    let Some(item) = item else { return };
    let Some(found) = app.doc.item(item) else { return };
    let moved = app.doc.transform_at(found, app.time).aabb();
    let targets = targets(app, item);
    let tolerance = MATCH_DISTANCE / app.canvas.cam.zoom;
    let cam = app.canvas.cam;
    let stroke = Stroke::new(1.0, theme::measure_red());
    for guide in alignment_guides(moved, &targets, tolerance) {
        let (start, end) = match guide.axis {
            Axis::X => (v2(guide.at, guide.from), v2(guide.at, guide.to)),
            Axis::Y => (v2(guide.from, guide.at), v2(guide.to, guide.at)),
        };
        painter.line_segment([cam.to_screen(rect, start), cam.to_screen(rect, end)], stroke);
        for across in x_tick_positions(moved, &targets, &guide, tolerance) {
            let point = match guide.axis {
                Axis::X => v2(guide.at, across),
                Axis::Y => v2(across, guide.at),
            };
            paint_x_tick(painter, cam.to_screen(rect, point), stroke);
        }
    }
    if matches!(app.canvas.drag(), Drag::Move { .. }) {
        for gap in spacing_guides(moved, &targets.siblings, tolerance) {
            paint_gap(app, painter, rect, gap, stroke);
        }
        paint_drop_frame(app, painter, rect, found.frame);
    }
}

/// Where along `guide` its X ticks go, in world units on the other axis: the two ends of every box the guide
/// runs along (the moved layer, its siblings and its parent), as the kit's `Canvas/SmartGuide` marks them.
fn x_tick_positions(moved: Aabb, targets: &Targets, guide: &Guide, tolerance: f32) -> Vec<f32> {
    let across = match guide.axis {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    };
    let mut positions: Vec<f32> = std::iter::once(&moved)
        .chain(targets.boxes())
        .filter(|bounds| lines(**bounds, guide.axis).iter().any(|line| (line - guide.at).abs() <= tolerance))
        .flat_map(|bounds| [component(bounds.min, across), component(bounds.max, across)])
        .collect();
    positions.sort_by(f32::total_cmp);
    positions.dedup_by(|a, b| (*a - *b).abs() <= tolerance);
    positions
}

/// A small X centred on `center`, 6 pt across (kit `Tick`).
fn paint_x_tick(painter: &Painter, center: Pos2, stroke: Stroke) {
    let half = vec2(X_TICK_HALF, X_TICK_HALF);
    let mirrored = vec2(X_TICK_HALF, -X_TICK_HALF);
    painter.line_segment([center - half, center + half], stroke);
    painter.line_segment([center - mirrored, center + mirrored], stroke);
}

/// The frame a moved layer is in now (it joins the frame under its centre as it moves, `kinds/frame.rs`): a
/// selection-blue outline, so the user sees where it will be dropped.
fn paint_drop_frame(app: &FrankApp, painter: &Painter, rect: Rect, frame: Option<Id>) {
    let Some(frame) = frame.and_then(|frame| bounds_of(&app.doc, &app.design_ui.tree, frame)) else { return };
    let cam = app.canvas.cam;
    let outline = Rect::from_two_pos(cam.to_screen(rect, frame.min), cam.to_screen(rect, frame.max));
    let stroke = Stroke::new(DROP_FRAME_WIDTH, theme::selection_box());
    painter.rect_stroke(outline, 0.0, stroke, eframe::egui::StrokeKind::Outside);
}

/// One spacing guide: a line with end ticks across the gap, and its length on a red label.
fn paint_gap(app: &FrankApp, painter: &Painter, rect: Rect, gap: Gap, stroke: Stroke) {
    let cam = app.canvas.cam;
    let (start, end) = match gap.axis {
        Axis::X => (v2(gap.from, gap.across), v2(gap.to, gap.across)),
        Axis::Y => (v2(gap.across, gap.from), v2(gap.across, gap.to)),
    };
    let (screen_start, screen_end) = (cam.to_screen(rect, start), cam.to_screen(rect, end));
    painter.line_segment([screen_start, screen_end], stroke);
    let tick = match gap.axis {
        Axis::X => vec2(0.0, TICK),
        Axis::Y => vec2(TICK, 0.0),
    };
    for point in [screen_start, screen_end] {
        painter.line_segment([point - tick, point + tick], stroke);
    }
    // ponytail: one short string per guide per frame while dragging; there are a handful at most.
    let text = super::handles::number(gap.to - gap.from);
    let galley = painter.layout_no_wrap(text, theme::semibold(theme::UI_XS), theme::text_on_accent());
    let size = vec2(galley.size().x + LABEL_PADDING_X * 2.0, LABEL_HEIGHT);
    let middle = screen_start + (screen_end - screen_start) * 0.5;
    let label = Align2::CENTER_CENTER.anchor_size(middle, size);
    // ponytail: darker than the kit's `measure/red` so the white text passes 4.5:1 (`theme::label_fill`).
    painter.rect_filled(label, theme::RADIUS_XS, theme::label_fill(theme::measure_red()));
    let text_pos = pos2(label.min.x + LABEL_PADDING_X, label.center().y - galley.size().y * 0.5);
    painter.galley(text_pos, galley, theme::text_on_accent());
}

/// The boxes `item` lines up with: its siblings on screen that don't move with the selection, and its parent.
pub fn targets(app: &FrankApp, item: Id) -> Targets {
    let mut targets = Targets::default();
    if app.canvas.view.prefs.snaps_to_items {
        let tree = &app.design_ui.tree;
        let cam = app.canvas.cam;
        let view = app.canvas.rect;
        let visible = Aabb::from_points(cam.to_world(view, view.min), cam.to_world(view, view.max));
        let selected: HashSet<Id> = app.sel.items.iter().copied().collect();
        targets.siblings = tree
            .siblings(item)
            .iter()
            .filter(|id| !selected.contains(id) && **id != item)
            .filter_map(|id| bounds_of(&app.doc, tree, *id))
            .filter(|bounds| bounds.intersects(&visible))
            .collect();
        targets.parent = tree.parent(item).and_then(|parent| bounds_of(&app.doc, tree, parent));
    }
    if let Some(frame) = app.doc.item(item).and_then(|item| item.frame).and_then(|id| app.doc.item(id))
        && let ItemKind::Frame(data) = &frame.kind
        && !frame.is_hidden
        && frame.transform.rotation == 0.0
        && frame.transform.scale == 1.0
    {
        append_track_lines(&mut targets, &data.guides, frame.transform.aabb());
    }
    let guides = app.ws.board(app.current).map(|board| board.settings.guides.as_slice()).unwrap_or_default();
    let ruler_at = |axis: GuideAxis| guides.iter().filter(move |guide| guide.axis == axis).map(|guide| guide.at);
    targets.ruler_x = ruler_at(GuideAxis::Vertical).collect();
    targets.ruler_y = ruler_at(GuideAxis::Horizontal).collect();
    targets
}

fn append_track_lines(targets: &mut Targets, guides: &[LayoutGuide], frame: Aabb) {
    // ponytail: existing smart-guide gestures use world X/Y; only upright, unscaled frame tracks participate.
    for guide in guides.iter().filter(|guide| guide.is_visible) {
        if matches!(guide.kind, GuideKind::Columns | GuideKind::Grid) {
            append_axis_tracks(&mut targets.track_x, guide, frame.min.x, frame.max.x);
        }
        if matches!(guide.kind, GuideKind::Rows | GuideKind::Grid) {
            append_axis_tracks(&mut targets.track_y, guide, frame.min.y, frame.max.y);
        }
    }
}

fn append_axis_tracks(lines: &mut Vec<f32>, guide: &LayoutGuide, min: f32, max: f32) {
    let length = max - min;
    for (start, end) in tracks(guide, length) {
        for at in [start, end] {
            if (0.0..=length).contains(&at) {
                lines.push(min + at);
            }
        }
    }
}

/// An item's box, found through the tree's index (a scan only if a command moved items since it was built).
fn bounds_of(doc: &Document, tree: &DesignTree, id: Id) -> Option<Aabb> {
    let indexed = tree.index_of(id).and_then(|index| doc.items.get(index)).filter(|item| item.id == id);
    let item = indexed.or_else(|| doc.item(id))?;
    Some(item.transform.aabb())
}

/// Half the size of the item's box on screen (rotation included).
fn half_extent(app: &FrankApp, item: Id) -> Option<V2> {
    let item = app.doc.item(item)?;
    let bounds = app.doc.transform_at(item, app.time).aabb();
    Some((bounds.max - bounds.min) * 0.5)
}

/// The shift that snaps `moved` on each axis, by alignment or equal spacing (whichever is closer), within
/// `threshold`.
fn snap_offset(moved: Aabb, targets: &Targets, threshold: f32) -> V2 {
    let mut offset = V2::ZERO;
    for axis in [Axis::X, Axis::Y] {
        let edges = lines(moved, axis);
        let align = nearest(edges.into_iter(), targets.lines(axis), threshold);
        let spacing = spacing_offset(moved, &targets.siblings, axis, threshold);
        let best = match (align, spacing) {
            (Some(align), Some(spacing)) => Some(if spacing.abs() < align.abs() { spacing } else { align }),
            (align, spacing) => align.or(spacing),
        };
        set_component(&mut offset, axis, best.unwrap_or(0.0));
    }
    offset
}

/// The shift along `axis` that gives `moved` an equal gap: halfway between its two nearest neighbours, or the
/// same gap to a neighbour as one between two siblings of its row. `None` when nothing is within `threshold`.
/// Only the row (siblings sharing its span across `axis`) counts, which keeps the pair search small.
fn spacing_offset(moved: Aabb, siblings: &[Aabb], axis: Axis, threshold: f32) -> Option<f32> {
    let row: Vec<Aabb> = siblings.iter().copied().filter(|other| overlaps_across(moved, *other, axis)).collect();
    let (before, after) = neighbours(moved, &row, axis);
    let mut candidates = Vec::new();
    if let (Some(before), Some(after)) = (before, after) {
        let room = component(after.min, axis) - component(before.max, axis);
        let length = component(moved.max, axis) - component(moved.min, axis);
        let start = component(before.max, axis) + (room - length) * 0.5;
        candidates.push(start - component(moved.min, axis));
    }
    for gap in sibling_gaps(&row, axis) {
        if let Some(before) = before {
            candidates.push(component(before.max, axis) + gap - component(moved.min, axis));
        }
        if let Some(after) = after {
            candidates.push(component(after.min, axis) - gap - component(moved.max, axis));
        }
    }
    candidates.into_iter().filter(|offset| offset.abs() <= threshold).min_by(|a, b| a.abs().total_cmp(&b.abs()))
}

/// The nearest box wholly before `moved` and the nearest wholly after it along `axis`.
fn neighbours(moved: Aabb, row: &[Aabb], axis: Axis) -> (Option<Aabb>, Option<Aabb>) {
    let moved_center = (component(moved.min, axis) + component(moved.max, axis)) * 0.5;
    let before = row
        .iter()
        .filter(|other| component(other.max, axis) <= moved_center)
        .max_by(|a, b| component(a.max, axis).total_cmp(&component(b.max, axis)))
        .copied();
    let after = row
        .iter()
        .filter(|other| component(other.min, axis) >= moved_center)
        .min_by(|a, b| component(a.min, axis).total_cmp(&component(b.min, axis)))
        .copied();
    (before, after)
}

/// The gaps between siblings that sit next to each other along `axis` (overlapping across it).
fn sibling_gaps(siblings: &[Aabb], axis: Axis) -> Vec<f32> {
    sibling_gap_guides(siblings, axis).iter().map(|gap| gap.to - gap.from).collect()
}

/// The alignment lines `moved` matches, each spanning the boxes it joins.
fn alignment_guides(moved: Aabb, targets: &Targets, tolerance: f32) -> Vec<Guide> {
    let mut found: Vec<Guide> = Vec::new();
    for other in targets.boxes() {
        for axis in [Axis::X, Axis::Y] {
            for edge in lines(moved, axis) {
                if lines(*other, axis).iter().any(|target| (target - edge).abs() <= tolerance) {
                    add_guide(&mut found, axis, edge, moved, *other);
                }
                if let Some(parent) = targets.parent {
                    for axis in [Axis::X, Axis::Y] {
                        for edge in lines(moved, axis) {
                            if targets.track_lines(axis).iter().any(|target| (target - edge).abs() <= tolerance) {
                                add_guide(&mut found, axis, edge, moved, parent);
                            }
                        }
                    }
                }
            }
        }
    }
    found
}

/// Adds the guide at `at` spanning both boxes, or stretches the one already there.
fn add_guide(found: &mut Vec<Guide>, axis: Axis, at: f32, moved: Aabb, other: Aabb) {
    let across = match axis {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    };
    let from = component(moved.min, across).min(component(other.min, across));
    let to = component(moved.max, across).max(component(other.max, across));
    match found.iter_mut().find(|guide| guide.axis == axis && (guide.at - at).abs() < f32::EPSILON) {
        Some(guide) => {
            guide.from = guide.from.min(from);
            guide.to = guide.to.max(to);
        }
        None => found.push(Guide { axis, at, from, to }),
    }
}

/// The equal gaps `moved` takes part in: its gaps to its neighbours that match a gap between siblings (or each
/// other), and those siblings' gaps, so the eye sees which spaces are equal.
fn spacing_guides(moved: Aabb, siblings: &[Aabb], tolerance: f32) -> Vec<Gap> {
    let mut found = Vec::new();
    for axis in [Axis::X, Axis::Y] {
        let row: Vec<Aabb> = siblings.iter().copied().filter(|other| overlaps_across(moved, *other, axis)).collect();
        let (before, after) = neighbours(moved, &row, axis);
        let mine: Vec<Gap> = [
            before.map(|before| gap_between(before, moved, axis)),
            after.map(|after| gap_between(moved, after, axis)),
        ]
        .into_iter()
        .flatten()
        .collect();
        let theirs = sibling_gap_guides(&row, axis);
        for gap in &mine {
            let length = gap.to - gap.from;
            let matches = |other: &Gap| ((other.to - other.from) - length).abs() <= tolerance;
            let matched_theirs: Vec<Gap> = theirs.iter().copied().filter(matches).collect();
            let matched_mine = mine.iter().filter(|other| *other != gap && matches(other)).count();
            if !matched_theirs.is_empty() || matched_mine > 0 {
                found.push(*gap);
                found.extend(matched_theirs);
            }
        }
    }
    found.dedup();
    found
}

/// The gaps between siblings that sit next to each other along `axis` (overlapping across it), as guides.
fn sibling_gap_guides(siblings: &[Aabb], axis: Axis) -> Vec<Gap> {
    let mut sorted: Vec<Aabb> = siblings.to_vec();
    sorted.sort_by(|a, b| component(a.min, axis).total_cmp(&component(b.min, axis)));
    let mut gaps = Vec::new();
    for (index, first) in sorted.iter().enumerate() {
        let next = sorted[index + 1..].iter().find(|other| {
            overlaps_across(*first, **other, axis) && component(other.min, axis) >= component(first.max, axis)
        });
        if let Some(next) = next {
            gaps.push(gap_between(*first, *next, axis));
        }
    }
    gaps
}

/// The gap from `first` to `second` along `axis`, drawn across the middle of their shared span.
fn gap_between(first: Aabb, second: Aabb, axis: Axis) -> Gap {
    let across = match axis {
        Axis::X => Axis::Y,
        Axis::Y => Axis::X,
    };
    let shared_min = component(first.min, across).max(component(second.min, across));
    let shared_max = component(first.max, across).min(component(second.max, across));
    let across = (shared_min + shared_max) * 0.5;
    Gap { axis, from: component(first.max, axis), to: component(second.min, axis), across }
}

/// Whether two boxes share some span across `axis` (they sit in one row for a horizontal gap).
fn overlaps_across(first: Aabb, second: Aabb, axis: Axis) -> bool {
    match axis {
        Axis::X => first.min.y < second.max.y && second.min.y < first.max.y,
        Axis::Y => first.min.x < second.max.x && second.min.x < first.max.x,
    }
}

/// The three lines of a box along `axis`: its start edge, centre and end edge.
fn lines(bounds: Aabb, axis: Axis) -> [f32; 3] {
    let start = component(bounds.min, axis);
    let end = component(bounds.max, axis);
    [start, (start + end) * 0.5, end]
}

/// The smallest shift (within `threshold`) that puts one of `moved` on one of `targets`.
fn nearest(
    moved: impl Iterator<Item = f32> + Clone,
    targets: impl Iterator<Item = f32>,
    threshold: f32,
) -> Option<f32> {
    let mut best: Option<f32> = None;
    for target in targets {
        for edge in moved.clone() {
            let offset = target - edge;
            let is_closer = best.is_none_or(|best| offset.abs() < best.abs());
            if offset.abs() <= threshold && is_closer {
                best = Some(offset);
            }
        }
    }
    best
}

fn component(point: V2, axis: Axis) -> f32 {
    match axis {
        Axis::X => point.x,
        Axis::Y => point.y,
    }
}

fn set_component(point: &mut V2, axis: Axis, value: f32) {
    match axis {
        Axis::X => point.x = value,
        Axis::Y => point.y = value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(min: (f32, f32), max: (f32, f32)) -> Aabb {
        Aabb { min: v2(min.0, min.1), max: v2(max.0, max.1) }
    }

    #[test]
    fn a_guide_gets_an_x_on_every_matched_box_end_as_in_the_kit() {
        // The kit's `Canvas/SmartGuide`: A spans x 0..70, the moved B spans 120..200, both start at y 20.
        let sibling = bounds((0.0, 20.0), (70.0, 70.0));
        let moved = bounds((120.0, 20.0), (200.0, 100.0));
        let targets = Targets { siblings: vec![sibling], ..Targets::default() };
        let guides = alignment_guides(moved, &targets, 0.5);
        let guide = guides.iter().find(|guide| guide.axis == Axis::Y && guide.at == 20.0).expect("the top edges match");
        assert_eq!((guide.from, guide.to), (0.0, 200.0));
        assert_eq!(x_tick_positions(moved, &targets, guide, 0.5), vec![0.0, 70.0, 120.0, 200.0]);
    }

    #[test]
    fn a_box_that_does_not_sit_on_the_line_gets_no_x() {
        let on_line = bounds((0.0, 20.0), (70.0, 70.0));
        let off_line = bounds((300.0, 40.0), (340.0, 90.0));
        let moved = bounds((120.0, 20.0), (200.0, 100.0));
        let targets = Targets { siblings: vec![on_line, off_line], ..Targets::default() };
        let guide = Guide { axis: Axis::Y, at: 20.0, from: 0.0, to: 200.0 };
        assert_eq!(x_tick_positions(moved, &targets, &guide, 0.5), vec![0.0, 70.0, 120.0, 200.0]);
    }

    #[test]
    fn a_moved_layer_snaps_to_its_parents_centre() {
        let targets = Targets { parent: Some(bounds((0.0, 0.0), (400.0, 400.0))), ..Targets::default() };
        let moved = bounds((153.0, 20.0), (253.0, 60.0));
        assert_eq!(snap_offset(moved, &targets, 6.0), v2(-3.0, 0.0), "its centre 203 snaps to 200");
    }

    #[test]
    fn a_moved_layer_snaps_halfway_between_two_siblings() {
        let siblings = vec![bounds((0.0, 0.0), (100.0, 50.0)), bounds((300.0, 0.0), (400.0, 50.0))];
        // 100 wide in a 200 room: halfway is 150..250. At 154 it snaps 4 back.
        let moved = bounds((154.0, 10.0), (254.0, 40.0));
        assert_eq!(spacing_offset(moved, &siblings, Axis::X, 6.0), Some(-4.0));
    }

    #[test]
    fn a_moved_layer_snaps_to_the_gap_between_two_siblings_and_shows_both_gaps() {
        let siblings = vec![bounds((0.0, 0.0), (100.0, 50.0)), bounds((120.0, 0.0), (220.0, 50.0))];
        // Right of the second with a 23 gap: snaps to the 20 gap the siblings have.
        let moved = bounds((243.0, 0.0), (343.0, 50.0));
        assert_eq!(spacing_offset(moved, &siblings, Axis::X, 6.0), Some(-3.0));
        let snapped = bounds((240.0, 0.0), (340.0, 50.0));
        let gaps = spacing_guides(snapped, &siblings, 0.5);
        assert_eq!(gaps.len(), 2, "{gaps:?}");
        assert!(gaps.iter().all(|gap| gap.to - gap.from == 20.0));
    }

    #[test]
    fn a_moved_layer_snaps_its_edge_to_a_ruler_guide() {
        let targets = Targets { ruler_x: vec![500.0], ruler_y: vec![80.0], ..Targets::default() };
        let moved = bounds((396.0, 83.0), (496.0, 123.0));
        assert_eq!(snap_offset(moved, &targets, 6.0), v2(4.0, -3.0), "its right edge to x 500, its top to y 80");
    }

    #[test]
    fn a_resized_edge_snaps_to_a_siblings_edge_and_the_other_edges_stay() {
        let targets = Targets { siblings: vec![bounds((0.0, 200.0), (300.0, 260.0))], ..Targets::default() };
        let threshold = 6.0;
        let resized = bounds((0.0, 0.0), (296.0, 50.0));
        let lines = targets.boxes().flat_map(|target| lines(*target, Axis::X));
        assert_eq!(nearest([resized.max.x].into_iter(), lines, threshold), Some(4.0));
    }

    #[test]
    fn visible_parent_track_edges_snap_move_and_resize_at_world_coordinates() {
        let frame = bounds((100.0, 100.0), (300.0, 300.0));
        let mut targets = Targets { parent: Some(frame), ..Targets::default() };
        let columns = LayoutGuide { count: 2, margin: 20.0, gutter: 20.0, ..Default::default() };
        let hidden = LayoutGuide { kind: GuideKind::Rows, is_visible: false, ..columns.clone() };
        append_track_lines(&mut targets, &[columns, hidden], frame);
        assert_eq!(targets.track_x, [120.0, 190.0, 210.0, 280.0]);
        assert!(targets.track_y.is_empty());
        let moved = bounds((155.0, 118.0), (186.0, 145.0));
        assert_eq!(snap_offset(moved, &targets, 6.0), v2(4.0, 0.0));
        assert_eq!(nearest([moved.max.x].into_iter(), targets.lines(Axis::X), 6.0), Some(4.0));
    }
}
