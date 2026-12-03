//! Graph layouts of a selection (DR16.5.8): a mind map ([`tree`]) and a flow chart ([`flow`]). Both read the links
//! between the laid-out items; links to items outside the selection are ignored.
//!
//! - **Tree** grows to the right from a root: each depth is a column, each child sits beside its parent, and a
//!   parent is centred on its children. Links count in both directions, so a map drawn with arrows pointing inward
//!   still reads from its root. Items the root doesn't reach form further trees below it.
//! - **Flow** follows the arrows from top to bottom: an item's row is one below its lowest predecessor (longest
//!   path), rows are centred on each other, and items in a row are ordered by where their predecessors are, so
//!   lines cross less. A cycle is broken at the item with the most arrows out and the fewest in (first in reading
//!   order on a tie), so a loop back to the start keeps the start on top.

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
    let edges = edges(doc, placed);
    let sequence = sequence(placed, order);
    let rank = rank_of(&sequence, count);
    let row_of = rows(count, &edges, &sequence);
    let row_count = row_of.iter().copied().max().unwrap_or(0) + 1;
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); row_count];
    for &position in &sequence {
        rows[row_of[position]].push(position);
    }
    reduce_crossings(&mut rows, &edges, count, &rank);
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

/// Each position's row: 0 for items nothing points at, otherwise one below the lowest predecessor. When only cycles
/// are left, [`cycle_breaker`] picks the item that goes on as if nothing pointed at it.
fn rows(count: usize, edges: &[(usize, usize)], sequence: &[usize]) -> Vec<usize> {
    let mut successors = vec![Vec::new(); count];
    let mut waiting = vec![0usize; count];
    for &(from, to) in edges {
        successors[from].push(to);
        waiting[to] += 1;
    }
    let mut row = vec![0usize; count];
    let mut done = vec![false; count];
    let mut ready: Vec<usize> = sequence.iter().copied().filter(|at| waiting[*at] == 0).collect();
    ready.reverse();
    let mut finished = 0;
    while finished < count {
        let Some(node) = ready.pop().or_else(|| cycle_breaker(sequence, &successors, &waiting, &done)) else { break };
        if done[node] {
            continue;
        }
        done[node] = true;
        finished += 1;
        for &next in &successors[node] {
            if done[next] {
                continue;
            }
            row[next] = row[next].max(row[node] + 1);
            waiting[next] = waiting[next].saturating_sub(1);
            if waiting[next] == 0 {
                ready.push(next);
            }
        }
    }
    row
}

/// The item not yet placed with the most arrows to unplaced items minus arrows still waiting on it; the first in
/// `sequence` on a tie.
fn cycle_breaker(sequence: &[usize], successors: &[Vec<usize>], waiting: &[usize], done: &[bool]) -> Option<usize> {
    let score = |at: usize| {
        let out = successors[at].iter().filter(|next| !done[**next]).count() as i64;
        out - waiting[at] as i64
    };
    let mut best: Option<usize> = None;
    for &at in sequence.iter().filter(|at| !done[**at]) {
        if best.is_none_or(|current| score(at) > score(current)) {
            best = Some(at);
        }
    }
    best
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
