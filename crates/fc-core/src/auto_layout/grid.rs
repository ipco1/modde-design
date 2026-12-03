//! Grid flow for auto layout (Figma's grid auto layout, CSS grid's core): a frame lays its children in columns and
//! rows. Each track is a fixed size, a share of the room left (`fr`) or the size of its content (`hug`); children
//! take the next free cells in reading order, or the column and row they name, span one or more tracks, and sit in
//! their cell area by their own alignment or the frame's.
//!
//! Pure, like [`super::arrange`]: the same input gives the same output on every machine.

use super::{AutoLayout, FlowChild, FrameSizing, MIN_ITEM_SIZE, Place, Sizing};
use crate::math::{Aabb, V2, v2};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most tracks a grid has on one axis, and the furthest a child can be placed or span.
pub const MAX_TRACKS: usize = 256;

/// One column or row of a grid.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    /// A fixed size (world units).
    Fixed(f32),
    /// A share of the room the fixed and hug tracks leave (`1` = `1fr`). A frame that hugs on this axis treats
    /// it as `hug`.
    Fraction(f32),
    /// As big as the largest child that sits in this track alone.
    Hug,
}

/// Where a child sits in a grid. Columns and rows count from 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GridCell {
    /// The first column; `None` takes the next free cells in reading order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub column: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u16>,
    /// How many columns and rows it covers. 0 is read as 1.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub column_span: u16,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub row_span: u16,
    /// Where it sits across and down its cell area when it doesn't fill it; `None` follows the frame's alignment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align_x: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub align_y: Option<Place>,
}

fn one() -> u16 {
    1
}

fn is_one(value: &u16) -> bool {
    *value == 1
}

/// A child's cell area in tracks: first column and row, and how many of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Area {
    column: usize,
    row: usize,
    columns: usize,
    rows: usize,
}

/// Lays out `children` (in flow order) in a grid frame of `frame_size`. Returns the frame's size (after hugging)
/// and each child's box from the frame's top-left corner; absolute children get `None`.
pub(super) fn arrange(frame_size: V2, layout: &AutoLayout, children: &[FlowChild]) -> super::Arranged {
    let column_tracks = tracks_or_one(&layout.columns);
    let flow: Vec<usize> = (0..children.len()).filter(|index| !children[*index].layout.is_absolute).collect();
    let areas = place(&flow, children, column_tracks.len());
    let row_count = areas.iter().map(|area| area.row + area.rows).max().unwrap_or(0).max(layout.rows.len()).max(1);
    let mut row_tracks = layout.rows.clone();
    row_tracks.resize(row_count, Track::Hug);
    let column_gap = layout.gap;
    let row_gap = layout.line_gap;
    let padding = layout.padding.size();
    let inner = (frame_size - padding).max(V2::ZERO);
    let hugs_x = layout.width == FrameSizing::Hug;
    let hugs_y = layout.height == FrameSizing::Hug;
    let along_x = |child: &FlowChild| (child.layout.width, own(child).x);
    let along_y = |child: &FlowChild| (child.layout.height, own(child).y);
    let spans_x: Vec<Span> = flow
        .iter()
        .zip(&areas)
        .map(|(index, area)| span(along_x(&children[*index]), area.column, area.columns, FillNeed::Nothing))
        .collect();
    let spans_y: Vec<Span> = flow
        .iter()
        .zip(&areas)
        .map(|(index, area)| span(along_y(&children[*index]), area.row, area.rows, FillNeed::OwnSize))
        .collect();
    let widths = sizes(&column_tracks, &spans_x, inner.x, column_gap, hugs_x);
    let heights = sizes(&row_tracks, &spans_y, inner.y, row_gap, hugs_y);
    let content = v2(total(&widths, column_gap), total(&heights, row_gap));
    let frame_size = v2(
        if hugs_x { content.x + padding.x } else { frame_size.x },
        if hugs_y { content.y + padding.y } else { frame_size.y },
    );
    let starts_x = starts(&widths, column_gap, layout.padding.left);
    let starts_y = starts(&heights, row_gap, layout.padding.top);
    let mut boxes = vec![None; children.len()];
    for (index, area) in flow.iter().zip(&areas) {
        let child = &children[*index];
        let cell_min = v2(starts_x[area.column], starts_y[area.row]);
        let cell_size = v2(
            extent(&widths, area.column, area.columns, column_gap),
            extent(&heights, area.row, area.rows, row_gap),
        );
        boxes[*index] = Some(place_in_cell(child, layout, cell_min, cell_size));
    }
    super::Arranged { frame_size: frame_size.max(v2(MIN_ITEM_SIZE, MIN_ITEM_SIZE)), boxes }
}

/// The tracks, or one `1fr` track when none are given.
fn tracks_or_one(tracks: &[Track]) -> Vec<Track> {
    if tracks.is_empty() {
        return vec![Track::Fraction(1.0)];
    }
    tracks.iter().take(MAX_TRACKS).copied().collect()
}

fn own(child: &FlowChild) -> V2 {
    child.layout.clamp(child.size)
}

/// Each flow child's cell area: children that name both their column and row first (as CSS grid does), then the
/// rest in order, each in the first free cells in reading order that fit its span.
fn place(flow: &[usize], children: &[FlowChild], column_count: usize) -> Vec<Area> {
    let mut taken: Vec<Vec<bool>> = Vec::new();
    let mut cursor = (0usize, 0usize);
    let mut areas: Vec<Option<Area>> = vec![None; flow.len()];
    let cell_of = |index: usize| children[index].layout.grid.unwrap_or_default();
    let spans = |cell: GridCell| {
        let columns = usize::from(cell.column_span.max(1)).min(column_count);
        let rows = usize::from(cell.row_span.max(1)).min(MAX_TRACKS);
        (columns, rows)
    };
    for (slot, index) in flow.iter().enumerate() {
        let cell = cell_of(*index);
        let (Some(column), Some(row)) = (cell.column, cell.row) else { continue };
        let (columns, rows) = spans(cell);
        let column = usize::from(column).min(column_count - columns);
        let area = Area { column, row: usize::from(row).min(MAX_TRACKS - rows), columns, rows };
        mark(&mut taken, area, column_count);
        areas[slot] = Some(area);
    }
    for (slot, index) in flow.iter().enumerate() {
        if areas[slot].is_some() {
            continue;
        }
        let cell = cell_of(*index);
        let (columns, rows) = spans(cell);
        let fixed_column = cell.column.map(|column| usize::from(column).min(column_count - columns));
        let start_row = cell.row.map_or(cursor.0, |row| usize::from(row).min(MAX_TRACKS - rows));
        let is_row_fixed = cell.row.is_some();
        let area = free_area(&taken, start_row, cursor, fixed_column, columns, rows, column_count, is_row_fixed);
        mark(&mut taken, area, column_count);
        if cell.column.is_none() && cell.row.is_none() {
            cursor = (area.row, area.column + area.columns);
        }
        areas[slot] = Some(area);
    }
    areas.into_iter().map(|area| area.expect("every flow child is placed")).collect()
}

/// The first area of `columns` × `rows` free cells at or after the cursor (reading order).
#[expect(clippy::too_many_arguments, reason = "the search's inputs; a struct would only rename them")]
fn free_area(
    taken: &[Vec<bool>],
    start_row: usize,
    cursor: (usize, usize),
    fixed_column: Option<usize>,
    columns: usize,
    rows: usize,
    column_count: usize,
    is_row_fixed: bool,
) -> Area {
    let is_free = |row: usize, column: usize| {
        (row..row + rows).all(|row| {
            (column..column + columns).all(|column| !taken.get(row).is_some_and(|cells| cells[column]))
        })
    };
    let last_row = if is_row_fixed { start_row } else { MAX_TRACKS - rows };
    for row in start_row..=last_row.max(start_row) {
        let first_column = if row == cursor.0 && !is_row_fixed { cursor.1 } else { 0 };
        let candidates: Vec<usize> = match fixed_column {
            Some(column) => vec![column],
            None => (first_column..=column_count - columns).collect(),
        };
        for column in candidates {
            if column + columns <= column_count && is_free(row, column) {
                return Area { column, row, columns, rows };
            }
        }
    }
    Area { column: fixed_column.unwrap_or(0), row: start_row, columns, rows }
}

fn mark(taken: &mut Vec<Vec<bool>>, area: Area, column_count: usize) {
    let needed = (area.row + area.rows).min(MAX_TRACKS);
    while taken.len() < needed {
        taken.push(vec![false; column_count]);
    }
    let columns = area.column..(area.column + area.columns).min(column_count);
    for cells in taken.iter_mut().take(needed).skip(area.row) {
        for cell in cells.iter_mut().take(columns.end).skip(columns.start) {
            *cell = true;
        }
    }
}

/// What one child asks of the tracks on one axis.
struct Span {
    start: usize,
    count: usize,
    /// The room it needs: its own size, or nothing when it fills its cell area.
    need: f32,
}

/// What a child that fills its cell area asks of the tracks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FillNeed {
    /// Nothing: across columns, fill means "as wide as the columns make it".
    Nothing,
    /// Its own size: down rows, a card that fills its cell's height still needs its content's height (reflow's
    /// hug pass gives a filling frame its content height first), so a row hugs its tallest card.
    OwnSize,
}

fn span((sizing, size): (Sizing, f32), start: usize, count: usize, fill_need: FillNeed) -> Span {
    let need = if sizing == Sizing::Fill && fill_need == FillNeed::Nothing { 0.0 } else { size };
    Span { start, count, need }
}

/// Track sizes on one axis: fixed tracks keep theirs, hug tracks take their largest single-track child, `fr`
/// tracks share what is left of `inner` (or hug when the frame hugs). A child spanning several tracks grows the
/// last hug or `fr` one it covers if they are too small together.
fn sizes(tracks: &[Track], spans: &[Span], inner: f32, gap: f32, hugs: bool) -> Vec<f32> {
    let is_hug = |track: &Track| matches!(track, Track::Hug) || hugs && matches!(track, Track::Fraction(_));
    let mut sizes: Vec<f32> = tracks.iter().map(fixed_size).collect();
    for span in spans.iter().filter(|span| span.count == 1) {
        if tracks.get(span.start).is_some_and(is_hug) {
            sizes[span.start] = sizes[span.start].max(span.need);
        }
    }
    let gaps = gap * tracks.len().saturating_sub(1) as f32;
    if !hugs {
        let used: f32 = tracks
            .iter()
            .zip(&sizes)
            .filter(|(track, _)| !matches!(track, Track::Fraction(_)))
            .map(|(_, size)| size)
            .sum();
        let shares: f32 = tracks.iter().map(share_of).sum();
        let room = (inner - used - gaps).max(0.0);
        for (track, size) in tracks.iter().zip(sizes.iter_mut()) {
            if let Track::Fraction(share) = track
                && shares > 0.0
            {
                *size = room * share.max(0.0) / shares;
            }
        }
    }
    for span in spans.iter().filter(|span| span.count > 1) {
        let end = (span.start + span.count).min(tracks.len());
        let covered = extent(&sizes, span.start, end - span.start, gap);
        let growable = (span.start..end).rev().find(|track| is_hug(&tracks[*track]));
        if let Some(track) = growable
            && span.need > covered
        {
            sizes[track] += span.need - covered;
        }
    }
    sizes
}

fn fixed_size(track: &Track) -> f32 {
    if let Track::Fixed(size) = track { *size } else { 0.0 }
}

fn share_of(track: &Track) -> f32 {
    if let Track::Fraction(share) = track { share.max(0.0) } else { 0.0 }
}

fn total(sizes: &[f32], gap: f32) -> f32 {
    sizes.iter().sum::<f32>() + gap * sizes.len().saturating_sub(1) as f32
}

fn starts(sizes: &[f32], gap: f32, origin: f32) -> Vec<f32> {
    let mut at = origin;
    sizes
        .iter()
        .map(|size| {
            let start = at;
            at += size + gap;
            start
        })
        .collect()
}

/// The length of `count` tracks from `start`, with the gaps between them.
fn extent(sizes: &[f32], start: usize, count: usize, gap: f32) -> f32 {
    let end = (start + count).min(sizes.len());
    if end <= start {
        return 0.0;
    }
    sizes[start..end].iter().sum::<f32>() + gap * (end - start - 1) as f32
}

/// A child's box in its cell area: fill takes the area, other sizes keep theirs and are aligned.
fn place_in_cell(child: &FlowChild, layout: &AutoLayout, cell_min: V2, cell_size: V2) -> Aabb {
    let cell = child.layout.grid.unwrap_or_default();
    let own = own(child);
    let width = if child.layout.width == Sizing::Fill { cell_size.x } else { own.x };
    let height = if child.layout.height == Sizing::Fill { cell_size.y } else { own.y };
    let size = child.layout.clamp(v2(width, height));
    let offset = |place: Place, room: f32| match place {
        Place::Start => 0.0,
        Place::Center => room * 0.5,
        Place::End => room,
    };
    let x = cell_min.x + offset(cell.align_x.unwrap_or(layout.align_x), cell_size.x - size.x);
    let y = cell_min.y + offset(cell.align_y.unwrap_or(layout.align_y), cell_size.y - size.y);
    Aabb { min: v2(x, y), max: v2(x, y) + size }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auto_layout::{ChildLayout, Direction, Padding};

    fn grid(columns: usize, gap: f32) -> AutoLayout {
        AutoLayout {
            direction: Direction::Grid,
            gap,
            line_gap: gap,
            padding: Padding::uniform(0.0),
            width: FrameSizing::Fixed,
            height: FrameSizing::Hug,
            columns: vec![Track::Fraction(1.0); columns],
            ..AutoLayout::default()
        }
    }

    fn card(column_span: u16, height: f32) -> FlowChild {
        let layout = ChildLayout {
            width: Sizing::Fill,
            grid: Some(GridCell { column_span, ..GridCell::default() }),
            ..ChildLayout::default()
        };
        FlowChild { size: v2(10.0, height), layout, baseline: None }
    }

    fn boxes(arranged: &super::super::Arranged) -> Vec<(f32, f32, f32)> {
        arranged.boxes.iter().map(|placed| placed.map(|b| (b.min.x, b.min.y, b.max.x - b.min.x)).unwrap()).collect()
    }

    #[test]
    fn fraction_columns_share_the_width_and_spans_cover_columns_and_gaps() {
        let arranged = arrange(v2(1240.0, 10.0), &grid(12, 20.0), &[card(3, 100.0), card(9, 100.0), card(12, 50.0)]);
        // 12 columns of (1240 - 11 × 20) / 12 = 85.
        assert_eq!(boxes(&arranged), vec![(0.0, 0.0, 295.0), (315.0, 0.0, 925.0), (0.0, 120.0, 1240.0)]);
        assert_eq!(arranged.frame_size, v2(1240.0, 170.0));
    }

    #[test]
    fn a_child_that_doesnt_fit_the_rest_of_a_row_starts_the_next_one() {
        let arranged = arrange(v2(400.0, 10.0), &grid(4, 0.0), &[card(3, 10.0), card(2, 10.0), card(1, 10.0)]);
        let placed = boxes(&arranged);
        assert_eq!((placed[1].0, placed[1].1), (0.0, 10.0));
        assert_eq!((placed[2].0, placed[2].1), (200.0, 10.0));
    }

    #[test]
    fn a_child_can_name_its_cell_and_others_flow_around_it() {
        let mut pinned = card(1, 10.0);
        pinned.layout.grid = Some(GridCell { column: Some(0), row: Some(0), ..GridCell::default() });
        let arranged = arrange(v2(300.0, 10.0), &grid(3, 0.0), &[card(1, 10.0), pinned]);
        let placed = boxes(&arranged);
        assert_eq!((placed[0].0, placed[1].0), (100.0, 0.0));
    }

    #[test]
    fn hug_rows_take_their_tallest_child_and_a_short_child_aligns_in_its_cell() {
        let mut short = card(1, 20.0);
        short.layout.width = Sizing::Fixed;
        let centred = GridCell { align_x: Some(Place::Center), align_y: Some(Place::End), ..GridCell::default() };
        short.layout.grid = Some(centred);
        let arranged = arrange(v2(200.0, 10.0), &grid(2, 0.0), &[card(1, 80.0), short]);
        let second = arranged.boxes[1].unwrap();
        assert_eq!((second.min.x, second.min.y), (145.0, 60.0));
        assert_eq!(arranged.frame_size.y, 80.0);
    }

    #[test]
    fn fixed_and_hug_columns_keep_their_size_and_fr_takes_the_rest() {
        let columns = vec![Track::Fixed(100.0), Track::Hug, Track::Fraction(1.0)];
        let layout = AutoLayout { columns, ..grid(0, 10.0) };
        let mut wide = card(1, 10.0);
        wide.layout.width = Sizing::Fixed;
        wide.size = v2(60.0, 10.0);
        wide.layout.grid = Some(GridCell { column: Some(1), row: Some(0), ..GridCell::default() });
        let arranged = arrange(v2(400.0, 10.0), &layout, &[card(1, 10.0), wide, card(1, 10.0)]);
        let placed = boxes(&arranged);
        assert_eq!(placed[0], (0.0, 0.0, 100.0));
        assert_eq!(placed[1], (110.0, 0.0, 60.0));
        assert_eq!(placed[2], (180.0, 0.0, 220.0));
    }

    #[test]
    fn hostile_spans_and_cells_stay_inside_the_grid() {
        let mut huge = card(u16::MAX, 10.0);
        let far = Some(u16::MAX);
        let everywhere = GridCell { column: far, row: far, column_span: u16::MAX, row_span: u16::MAX, ..GridCell::default() };
        huge.layout.grid = Some(everywhere);
        let arranged = arrange(v2(300.0, 10.0), &grid(3, 0.0), &[huge, card(0, 10.0)]);
        assert!(arranged.boxes.iter().all(|placed| placed.is_some_and(|b| b.min.x.is_finite() && b.max.x <= 300.0)));
    }
}
