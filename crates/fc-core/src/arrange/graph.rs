//! Graph layouts of a selection (DR16.5.8): a mind map ([`tree`]) and a flow chart ([`flow`]). Both read the links
//! between the laid-out items; links to items outside the selection are ignored.
//!
//! - **Tree** grows to the right from a root: each depth is a column, each child sits beside its parent, and a
//!   parent is centred on its children. Links count in both directions, so a map drawn with arrows pointing inward
//!   still reads from its root. Items the root doesn't reach form further trees below it.
//! - **Flow** follows the arrows from top to bottom: an item's row is one below its lowest predecessor (longest
//!   path), rows are centred on each other, and items in a row are ordered by where their predecessors are, so
//!   lines cross less. A walk that starts at the items nothing points at (in reading order) finds the arrows that
//!   close a loop, such as "try again" back to an earlier step; those go back up and don't count for the rows, so
//!   the steps before a loop keep their order. A group of items that only point at each other starts at the one
//!   with the most arrows out and the fewest in, so a loop back to the start keeps the start on top.

use super::{Placed, SequenceOrder, move_box_to, reading_order};
use crate::math::{V2, v2};
use crate::model::{Document, Id};
use std::collections::{HashMap, HashSet};

/// How many times the gap separates two depths of a tree or two rows of a flow chart, so the lines between them
/// have room to read.
// ponytail: 3× the item gap is a guess that leaves room for an arrowhead and a short label; no spec gives a number.
const LEVEL_GAP_FACTOR: f32 = 3.0;
/// The smallest space between two levels (world units), so a gap of 0 still leaves the lines visible.
const MIN_LEVEL_GAP: f32 = 32.0;
/// Times the rows of a flow chart are reordered by their neighbours' positions (down, then up, per sweep).
const ORDER_SWEEPS: usize = 4;

/// The space between two levels for an item gap of `gap`.
fn level_gap(gap: f32) -> f32 {
    (gap * LEVEL_GAP_FACTOR).max(MIN_LEVEL_GAP)
}

/// The links between the placed items, as pairs of positions in `placed`, each pair once.
fn edges(doc: &Document, placed: &[Placed]) -> Vec<(usize, usize)> {
    let position: HashMap<Id, usize> = placed.iter().enumerate().map(|(at, item)| (item.id, at)).collect();
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for link in &doc.links {
        let (Some(from), Some(to)) = (link.from.item_id(), link.to.item_id()) else { continue };
        let (Some(&from), Some(&to)) = (position.get(&from), position.get(&to)) else { continue };
        if from != to && seen.insert((from, to)) {
            result.push((from, to));
        }
    }
    result
}

/// Positions in `placed` in reading order, or as listed.
fn sequence(placed: &[Placed], order: SequenceOrder) -> Vec<usize> {
    match order {
        SequenceOrder::List => (0..placed.len()).collect(),
        SequenceOrder::Position => {
            let boxes: Vec<_> = placed.iter().map(|item| item.bounds).collect();
            reading_order(&boxes)
        }
    }
}

// ------------------------------------------------------------------ tree

/// Lays `placed` out as trees growing right from `root` (a position in `placed`). The root keeps its left edge and
/// its vertical centre; further trees go below.
pub(super) fn tree(doc: &mut Document, placed: &[Placed], root: usize, gap: f32, order: SequenceOrder) {
    let neighbours = undirected(placed.len(), &edges(doc, placed));
    let rank: Vec<usize> = rank_of(&sequence(placed, order), placed.len());
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); placed.len()];
    let mut depth = vec![0usize; placed.len()];
    let mut visited = vec![false; placed.len()];
    let mut roots = Vec::new();
    let mut starts = vec![root];
    starts.extend(sequence(placed, order));
    for start in starts {
        if visited[start] {
            continue;
        }
        roots.push(start);
        visited[start] = true;
        // Breadth first, so every item hangs from the parent nearest the root.
        let mut queue = std::collections::VecDeque::from([start]);
        while let Some(parent) = queue.pop_front() {
            let mut next: Vec<usize> = neighbours[parent].iter().copied().filter(|child| !visited[*child]).collect();
            next.sort_by_key(|child| rank[*child]);
            for child in next {
                visited[child] = true;
                depth[child] = depth[parent] + 1;
                children[parent].push(child);
                queue.push_back(child);
            }
        }
    }
    let levels = depth.iter().copied().max().unwrap_or(0) + 1;
    let mut column_widths = vec![0.0f32; levels];
    for (at, item) in placed.iter().enumerate() {
        column_widths[depth[at]] = column_widths[depth[at]].max(item.size().x);
    }
    let between = level_gap(gap);
    let mut column_lefts = Vec::with_capacity(levels);
    let mut cursor = placed[root].bounds.min.x;
    for width in &column_widths {
        column_lefts.push(cursor);
        cursor += width + between;
    }
    let heights: Vec<f32> = placed.iter().map(|item| item.size().y).collect();
    let mut block = vec![0.0f32; placed.len()];
    for &start in &roots {
        measure(start, &children, &heights, gap, &mut block);
    }
    let mut top = placed[root].center().y - block[root] * 0.5;
    let mut tops = vec![0.0f32; placed.len()];
    for &start in &roots {
        place_block(start, top, &children, &heights, &block, gap, &mut tops);
        top += block[start] + between;
    }
    for (at, item) in placed.iter().enumerate() {
        move_box_to(doc, item, v2(column_lefts[depth[at]], tops[at]));
    }
}

/// Each position's neighbours, whichever way their links point.
fn undirected(count: usize, edges: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut neighbours = vec![Vec::new(); count];
    for &(from, to) in edges {
        neighbours[from].push(to);
        neighbours[to].push(from);
    }
    neighbours
}

/// `rank[position]` = where `position` comes in `sequence`.
fn rank_of(sequence: &[usize], count: usize) -> Vec<usize> {
    let mut rank = vec![0; count];
    for (place, &position) in sequence.iter().enumerate() {
        rank[position] = place;
    }
    rank
}

/// The height of the block a node and its subtree take, stored in `block`. Iterative, so a long chain of items
/// can't overflow the stack.
fn measure(start: usize, children: &[Vec<usize>], heights: &[f32], gap: f32, block: &mut [f32]) {
    for node in post_order(start, children) {
        let kids = &children[node];
        let stacked: f32 = kids.iter().map(|child| block[*child]).sum::<f32>() + gap * kids.len().saturating_sub(1) as f32;
        block[node] = heights[node].max(stacked);
    }
}

/// Sets each node's top edge: centred on its block, with its children's blocks stacked inside it.
fn place_block(
    start: usize,
    top: f32,
    children: &[Vec<usize>],
    heights: &[f32],
    block: &[f32],
    gap: f32,
    tops: &mut [f32],
) {
    let mut pending = vec![(start, top)];
    while let Some((node, block_top)) = pending.pop() {
        tops[node] = block_top + (block[node] - heights[node]) * 0.5;
        let kids = &children[node];
        let stacked: f32 = kids.iter().map(|child| block[*child]).sum::<f32>() + gap * kids.len().saturating_sub(1) as f32;
        let mut cursor = block_top + (block[node] - stacked) * 0.5;
        for &child in kids {
            pending.push((child, cursor));
            cursor += block[child] + gap;
        }
    }
}

/// The subtree of `start`, children before their parent.
fn post_order(start: usize, children: &[Vec<usize>]) -> Vec<usize> {
    let mut order = Vec::new();
    let mut pending = vec![start];
    while let Some(node) = pending.pop() {
        order.push(node);
        pending.extend(children[node].iter().copied());
    }
    order.reverse();
    order
}

// ------------------------------------------------------------------ flow

/// Lays `placed` out in rows that follow the links' direction, from the top edge of `origin` down, every row
/// centred on `origin`'s x.
pub(super) fn flow(doc: &mut Document, placed: &[Placed], origin: V2, gap: f32, order: SequenceOrder) {
    let count = placed.len();
    let sequence = sequence(placed, order);
    let rank = rank_of(&sequence, count);
    let edges = edges(doc, placed);
    let going_back = back_edges(count, &edges, &sequence, &rank);
    let forward: Vec<(usize, usize)> = edges.into_iter().filter(|edge| !going_back.contains(edge)).collect();
    let row_of = rows(count, &forward, &sequence);
    let row_count = row_of.iter().copied().max().unwrap_or(0) + 1;
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); row_count];
    for &position in &sequence {
        rows[row_of[position]].push(position);
    }
    reduce_crossings(&mut rows, &forward, count, &rank);
    let between = level_gap(gap);
    let mut top = origin.y;
    for row in &rows {
        let width: f32 = row.iter().map(|at| placed[*at].size().x).sum::<f32>() + gap * row.len().saturating_sub(1) as f32;
        let height = row.iter().map(|at| placed[*at].size().y).fold(0.0, f32::max);
        let mut left = origin.x - width * 0.5;
        for &at in row {
            let size = placed[at].size();
            move_box_to(doc, &placed[at], v2(left, top + (height - size.y) * 0.5));
            left += size.x + gap;
        }
        top += height + between;
    }
}

/// The arrows that close a loop: found by a depth first walk that follows arrows in reading order from the items
/// nothing points at, then from whatever only a cycle reaches (the item with the most arrows out and the fewest in
/// first). An arrow to an item still on the walk's path goes back to it. Without those arrows nothing points in a
/// circle, so every item has a row.
fn back_edges(count: usize, edges: &[(usize, usize)], sequence: &[usize], rank: &[usize]) -> HashSet<(usize, usize)> {
    let mut successors = vec![Vec::new(); count];
    let mut arrows_in = vec![0usize; count];
    for &(from, to) in edges {
        successors[from].push(to);
        arrows_in[to] += 1;
    }
    for next in &mut successors {
        next.sort_by_key(|to| rank[*to]);
    }
    let mut starts: Vec<usize> = sequence.iter().copied().filter(|at| arrows_in[*at] == 0).collect();
    let mut inside_cycles: Vec<usize> = sequence.iter().copied().filter(|at| arrows_in[*at] > 0).collect();
    // A stable sort, so equal scores keep reading order.
    inside_cycles.sort_by_key(|at| std::cmp::Reverse(successors[*at].len() as i64 - arrows_in[*at] as i64));
    starts.extend(inside_cycles);
    let mut state = vec![Walk::New; count];
    let mut going_back = HashSet::new();
    for start in starts {
        if state[start] != Walk::New {
            continue;
        }
        state[start] = Walk::OnPath;
        // Each entry is an item on the path and how many of its arrows the walk has taken.
        let mut path = vec![(start, 0usize)];
        while let Some((node, taken)) = path.last_mut() {
            let node = *node;
            let Some(&to) = successors[node].get(*taken) else {
                state[node] = Walk::Done;
                path.pop();
                continue;
            };
            *taken += 1;
            match state[to] {
                Walk::New => {
                    state[to] = Walk::OnPath;
                    path.push((to, 0));
                }
                Walk::OnPath => {
                    going_back.insert((node, to));
                }
                Walk::Done => {}
            }
        }
    }
    going_back
}

/// Where a depth first walk has been to an item.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Walk {
    New,
    OnPath,
    Done,
}

/// Each position's row: 0 for items nothing points at, otherwise one below the lowest predecessor. `edges` must not
/// go in a circle (see [`back_edges`]).
fn rows(count: usize, edges: &[(usize, usize)], sequence: &[usize]) -> Vec<usize> {
    let mut successors = vec![Vec::new(); count];
    let mut waiting = vec![0usize; count];
    for &(from, to) in edges {
        successors[from].push(to);
        waiting[to] += 1;
    }
    let mut row = vec![0usize; count];
    let mut ready: Vec<usize> = sequence.iter().copied().filter(|at| waiting[*at] == 0).collect();
    ready.reverse();
    while let Some(node) = ready.pop() {
        for &next in &successors[node] {
            row[next] = row[next].max(row[node] + 1);
            waiting[next] -= 1;
            if waiting[next] == 0 {
                ready.push(next);
            }
        }
    }
    row
}

/// Reorders each row by the mean place of its neighbours in the row above (sweeping down) and below (sweeping up).
/// Ties keep `rank` order, so the result doesn't depend on hash order.
fn reduce_crossings(rows: &mut [Vec<usize>], edges: &[(usize, usize)], count: usize, rank: &[usize]) {
    let mut above = vec![Vec::new(); count];
    let mut below = vec![Vec::new(); count];
    for &(from, to) in edges {
        above[to].push(from);
        below[from].push(to);
    }
    let mut place = vec![0.0f32; count];
    let set_places = |rows: &[Vec<usize>], place: &mut Vec<f32>| {
        for row in rows {
            for (column, &at) in row.iter().enumerate() {
                place[at] = column as f32;
            }
        }
    };
    set_places(rows, &mut place);
    for _ in 0..ORDER_SWEEPS {
        for index in 1..rows.len() {
            sort_by_neighbours(&mut rows[index], &above, &place, rank);
            set_places(rows, &mut place);
        }
        for index in (0..rows.len().saturating_sub(1)).rev() {
            sort_by_neighbours(&mut rows[index], &below, &place, rank);
            set_places(rows, &mut place);
        }
    }
}

/// Sorts `row` by the mean place of each item's `neighbours`; an item without neighbours keeps its own place.
fn sort_by_neighbours(row: &mut [usize], neighbours: &[Vec<usize>], place: &[f32], rank: &[usize]) {
    let key = |at: usize| -> f32 {
        let around = &neighbours[at];
        if around.is_empty() {
            return place[at];
        }
        around.iter().map(|other| place[*other]).sum::<f32>() / around.len() as f32
    };
    row.sort_by(|a, b| key(*a).total_cmp(&key(*b)).then(rank[*a].cmp(&rank[*b])));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows of items `0..count`, listed in reading order, joined by `edges`, and the arrows that go back.
    fn rows_of(count: usize, edges: &[(usize, usize)]) -> (Vec<usize>, HashSet<(usize, usize)>) {
        let sequence: Vec<usize> = (0..count).collect();
        let rank = rank_of(&sequence, count);
        let going_back = back_edges(count, edges, &sequence, &rank);
        let forward: Vec<(usize, usize)> = edges.iter().copied().filter(|edge| !going_back.contains(edge)).collect();
        (rows(count, &forward, &sequence), going_back)
    }

    #[test]
    fn arrows_that_go_in_no_circle_are_all_followed_and_none_goes_back() {
        // 0 -> 1 -> 3, 0 -> 2 -> 3, 3 -> 4: a diamond with a tail.
        let (rows, going_back) = rows_of(5, &[(0, 1), (0, 2), (1, 3), (2, 3), (3, 4)]);
        assert!(going_back.is_empty());
        assert_eq!(rows, vec![0, 1, 1, 2, 3]);
    }

    #[test]
    fn a_retry_loop_is_the_arrow_that_goes_back_and_the_steps_before_it_keep_their_order() {
        // 0 brief -> 1 scout -> 2 permit -> 3 pick another place -> back to 1; 2 -> 4 shoot -> 5 cut.
        let (rows, going_back) = rows_of(6, &[(0, 1), (1, 2), (2, 3), (3, 1), (2, 4), (4, 5)]);
        assert_eq!(going_back, HashSet::from([(3, 1)]));
        assert_eq!(rows, vec![0, 1, 2, 3, 3, 4]);
    }

    #[test]
    fn a_loop_back_to_the_very_first_item_keeps_it_on_top() {
        let (rows, going_back) = rows_of(3, &[(0, 1), (1, 2), (2, 0)]);
        assert_eq!(going_back, HashSet::from([(2, 0)]));
        assert_eq!(rows, vec![0, 1, 2]);
    }

    #[test]
    fn items_that_only_point_at_each_other_start_at_the_one_with_most_arrows_out() {
        // Nothing points at no one: 3 points at 0 and 1 and is pointed at by 2, so it starts the walk.
        let (rows, going_back) = rows_of(4, &[(0, 2), (1, 2), (2, 3), (3, 0), (3, 1)]);
        assert_eq!(going_back, HashSet::from([(2, 3)]));
        assert_eq!(rows, vec![1, 1, 2, 0]);
    }

    #[test]
    fn two_separate_groups_are_each_laid_out_from_their_own_start() {
        let (rows, going_back) = rows_of(5, &[(0, 1), (1, 0), (2, 3), (3, 4)]);
        assert_eq!(going_back, HashSet::from([(1, 0)]));
        assert_eq!(rows, vec![0, 1, 0, 1, 2]);
    }

    /// A deterministic stream of numbers for the property test below.
    fn next_number(state: &mut u64) -> usize {
        *state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (*state >> 33) as usize
    }

    #[test]
    fn on_any_graph_every_arrow_goes_down_or_is_one_that_goes_back() {
        let mut state = 7_u64;
        for round in 0..300 {
            let count = 2 + round % 30;
            let arrow_count = next_number(&mut state) % (count * 3);
            let mut edges = Vec::new();
            for _ in 0..arrow_count {
                let (from, to) = (next_number(&mut state) % count, next_number(&mut state) % count);
                if from != to && !edges.contains(&(from, to)) {
                    edges.push((from, to));
                }
            }
            let (rows, going_back) = rows_of(count, &edges);
            assert_eq!(rows.len(), count);
            for edge in &edges {
                let goes_down = rows[edge.1] > rows[edge.0];
                assert!(goes_down || going_back.contains(edge), "round {round}: {edge:?} in {edges:?} gives {rows:?}");
            }
            assert!(going_back.iter().all(|edge| edges.contains(edge)), "round {round}");
        }
    }
}
