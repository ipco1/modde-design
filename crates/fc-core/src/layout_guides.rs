//! Layout guides on frames (Figma's layout grids, inventory B12): columns, rows or a square grid drawn over a
//! frame to line things up by. They are part of the design (saved with the frame, shown in the app, listed by
//! `design_read`), but not drawn in exports or renders. Design's move and resize gestures can snap to visible
//! tracks; a grid auto layout with the same columns and gutter keeps cards on them after reflow.
//!
//! [`tracks`] gives where each column or row falls inside a frame of a given size, for the app's overlay and for
//! checks. Set them with `design_apply` (`guides` on a frame); the app's Layout guide section emits the same.

use crate::model::Rgba;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most guides one frame holds, and most columns or rows one guide draws.
pub const MAX_GUIDES: usize = 16;
pub const MAX_GUIDE_COUNT: u16 = 1_000;
/// Defaults of a new guide: Figma's (12 columns, 20 gutter) and a 10 px square grid.
pub const DEFAULT_COUNT: u16 = 12;
pub const DEFAULT_GUTTER: f32 = 20.0;
pub const DEFAULT_GRID_SIZE: f32 = 10.0;
// ponytail: guides are Figma's translucent red; the app may want a token for it.
pub const DEFAULT_COLOR: Rgba = Rgba([255, 0, 0, 26]);

/// What a guide draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GuideKind {
    /// Vertical bands, left to right.
    #[default]
    Columns,
    /// Horizontal bands, top to bottom.
    Rows,
    /// Square cells of `size`.
    Grid,
}

/// How columns or rows sit in the frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GuideAlignment {
    /// They share the frame's length less the margins and gutters.
    #[default]
    Stretch,
    /// Each is `size` long, from the start (left or top) after the margin.
    Start,
    Center,
    End,
}

/// One layout guide of a frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LayoutGuide {
    #[serde(default)]
    pub kind: GuideKind,
    /// Columns or rows (1–1000). Default 12. Ignored by `grid`.
    #[serde(default = "default_count")]
    pub count: u16,
    /// Space between columns or rows (world units). Default 20.
    #[serde(default = "default_gutter")]
    pub gutter: f32,
    /// Space before the first and after the last column or row, for `stretch` (or before the first, for `start`
    /// and `end`). Default 0.
    #[serde(default)]
    pub margin: f32,
    #[serde(default)]
    pub alignment: GuideAlignment,
    /// Width of each column (height of each row) when not stretched; the cell side of a `grid`. Default 10 for a
    /// grid, 80 otherwise.
    #[serde(default)]
    pub size: Option<f32>,
    /// `[r, g, b, a]`. Default translucent red.
    #[serde(default = "default_color")]
    pub color: Rgba,
    /// Shown in the app. Default on (Figma's eye on each guide).
    #[serde(default = "is_on")]
    pub is_visible: bool,
}

fn default_count() -> u16 {
    DEFAULT_COUNT
}

fn default_gutter() -> f32 {
    DEFAULT_GUTTER
}

fn default_color() -> Rgba {
    DEFAULT_COLOR
}

fn is_on() -> bool {
    true
}

impl Default for LayoutGuide {
    fn default() -> Self {
        LayoutGuide {
            kind: GuideKind::Columns,
            count: DEFAULT_COUNT,
            gutter: DEFAULT_GUTTER,
            margin: 0.0,
            alignment: GuideAlignment::Stretch,
            size: None,
            color: DEFAULT_COLOR,
            is_visible: true,
        }
    }
}

/// Track length of a column or row guide that isn't stretched, without a `size` (world units).
const DEFAULT_TRACK: f32 = 80.0;
/// Largest gutter, margin or size accepted (world units).
const MAX_LENGTH: f32 = 100_000.0;

impl LayoutGuide {
    /// Refuses values that can't be drawn: counts out of range, non-finite or negative lengths.
    pub fn check(&self) -> Result<(), String> {
        if self.count == 0 || self.count > MAX_GUIDE_COUNT {
            return Err(format!("a guide has 1–{MAX_GUIDE_COUNT} columns or rows"));
        }
        let lengths = [Some(self.gutter), Some(self.margin), self.size];
        if lengths.into_iter().flatten().any(|length| !length.is_finite() || !(0.0..=MAX_LENGTH).contains(&length)) {
            return Err(format!("a guide's gutter, margin and size are 0–{MAX_LENGTH}"));
        }
        if self.kind == GuideKind::Grid && self.size.is_some_and(|size| size < 1.0) {
            return Err("a grid guide's size is at least 1".into());
        }
        Ok(())
    }
}

/// The bands a guide draws along its axis in a frame `length` long (width for columns, height for rows): each
/// band's start and end from the frame's edge. A `grid` guide gives its cell edges as zero-length bands.
pub fn tracks(guide: &LayoutGuide, length: f32) -> Vec<(f32, f32)> {
    if guide.kind == GuideKind::Grid {
        let side = guide.size.unwrap_or(DEFAULT_GRID_SIZE).max(1.0);
        let count = ((length / side).floor() as usize).min(usize::from(MAX_GUIDE_COUNT));
        return (1..=count).map(|index| (index as f32 * side, index as f32 * side)).collect();
    }
    let count = usize::from(guide.count.clamp(1, MAX_GUIDE_COUNT));
    let gutters = guide.gutter * (count - 1) as f32;
    let (track, first) = match guide.alignment {
        GuideAlignment::Stretch => (((length - 2.0 * guide.margin - gutters) / count as f32).max(0.0), guide.margin),
        GuideAlignment::Start => (guide.size.unwrap_or(DEFAULT_TRACK), guide.margin),
        GuideAlignment::Center => {
            let track = guide.size.unwrap_or(DEFAULT_TRACK);
            (track, (length - track * count as f32 - gutters) * 0.5)
        }
        GuideAlignment::End => {
            let track = guide.size.unwrap_or(DEFAULT_TRACK);
            (track, length - guide.margin - track * count as f32 - gutters)
        }
    };
    (0..count)
        .map(|index| {
            let start = first + index as f32 * (track + guide.gutter);
            (start, start + track)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_stretched_columns_share_the_frame_less_margins_and_gutters() {
        let guide = LayoutGuide { margin: 32.0, ..LayoutGuide::default() };
        let columns = tracks(&guide, 1440.0);
        assert_eq!(columns.len(), 12);
        // (1440 - 64 - 220) / 12 = 96.33…
        assert_eq!(columns[0].0, 32.0);
        assert!((columns[11].1 - 1408.0).abs() < 0.01);
        assert!((columns[1].0 - columns[0].1 - 20.0).abs() < 0.01);
    }

    #[test]
    fn centred_columns_keep_their_size_and_a_grid_gives_cell_edges() {
        let alignment = GuideAlignment::Center;
        let centred = LayoutGuide { count: 2, gutter: 10.0, alignment, size: Some(100.0), ..LayoutGuide::default() };
        assert_eq!(tracks(&centred, 410.0), vec![(100.0, 200.0), (210.0, 310.0)]);
        let grid = LayoutGuide { kind: GuideKind::Grid, size: Some(50.0), ..LayoutGuide::default() };
        assert_eq!(tracks(&grid, 120.0), vec![(50.0, 50.0), (100.0, 100.0)]);
    }

    #[test]
    fn a_guide_with_bad_numbers_is_refused() {
        assert!(LayoutGuide { count: 0, ..LayoutGuide::default() }.check().is_err());
        assert!(LayoutGuide { gutter: f32::NAN, ..LayoutGuide::default() }.check().is_err());
        assert!(LayoutGuide { margin: -1.0, ..LayoutGuide::default() }.check().is_err());
        assert!(LayoutGuide::default().check().is_ok());
    }
}
