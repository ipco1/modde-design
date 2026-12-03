use super::{GAP_EPSILON, Placed};
use crate::{V2, v2};

pub(super) struct Grid {
    pub columns: usize,
    pub gap: f32,
}

impl Grid {
    pub fn infer(items: &mut [Placed]) -> Option<Self> {
        // ponytail: Only top-left aligned, packed grids with a shared track gap qualify; the final row may be short.
        if items.len() < 3 {
            return None;
        }
        items.sort_by(|a, b| a.bounds.min.y.total_cmp(&b.bounds.min.y).then(a.id.cmp(&b.id)));
        let mut rows = Vec::new();
        let mut start = 0;
        while start < items.len() {
            let top = items[start].bounds.min.y;
            let end = start + items[start..].partition_point(|item| near(item.bounds.min.y, top));
            let row = &mut items[start..end];
            row.sort_by(|a, b| a.bounds.min.x.total_cmp(&b.bounds.min.x).then(a.id.cmp(&b.id)));
            rows.push(start..end);
            start = end;
        }
        let columns = rows[0].len();
        if columns < 2 || rows.len() < 2
            || rows[..rows.len() - 1].iter().any(|row| row.len() != columns)
            || rows.last()?.len() > columns
        {
            return None;
        }
        let (widths, heights) = track_sizes(items, columns);
        let gap = items[1].bounds.min.x - items[0].bounds.min.x - widths[0];
        if !gap.is_finite() || gap < -GAP_EPSILON {
            return None;
        }
        let grid = Self { columns, gap: gap.max(0.0) };
        grid.positions(items[0].bounds.min, &widths, &heights, grid.gap).into_iter()
            .zip(items)
            .all(|(target, item)| near(target.x, item.bounds.min.x) && near(target.y, item.bounds.min.y))
            .then_some(grid)
    }

    pub fn targets(&self, items: &[Placed], origin: V2, gap: f32) -> Vec<(Placed, V2)> {
        let (widths, heights) = track_sizes(items, self.columns);
        items.iter().copied().zip(self.positions(origin, &widths, &heights, gap)).collect()
    }

    fn positions(
        &self, origin: V2, widths: &[f32], heights: &[f32], gap: f32,
    ) -> Vec<V2> {
        let x: Vec<_> = starts(origin.x, widths, gap).collect();
        starts(origin.y, heights, gap).flat_map(|y| x.iter().map(move |&x| v2(x, y))).collect()
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= GAP_EPSILON
}

fn track_sizes(items: &[Placed], columns: usize) -> (Vec<f32>, Vec<f32>) {
    let mut widths = vec![0.0_f32; columns];
    let mut heights = vec![0.0_f32; items.len().div_ceil(columns)];
    for (index, item) in items.iter().enumerate() {
        let (column, row) = (index % columns, index / columns);
        widths[column] = widths[column].max(item.size().x);
        heights[row] = heights[row].max(item.size().y);
    }
    (widths, heights)
}

fn starts(origin: f32, sizes: &[f32], gap: f32) -> impl Iterator<Item = f32> + '_ {
    sizes.iter().scan(origin, move |start, size| {
        let current = *start;
        *start += size + gap;
        Some(current)
    })
}
