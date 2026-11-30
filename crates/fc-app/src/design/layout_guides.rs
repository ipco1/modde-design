//! Layout guides drawn over frames in a design space (Figma's layout grids; data in `fc_core::layout_guides`):
//! columns and rows as translucent bands, a square grid as thin lines, in each guide's own colour. Ctrl+Shift+4
//! shows or hides them all (Figma's "Show layout guides"), a view setting that changes nothing on the board.
//!
//! The frames that have visible guides are found once per board revision; each frame only paints the guides of the
//! frames on screen.

use crate::app::FrankApp;
use eframe::egui::{Color32, Painter, Rect, Stroke};
use fc_core::layout_guides::{self, GuideKind};
use fc_core::{Aabb, BoardId, Id, ItemKind};

/// Most grid lines one guide draws on screen per axis; past it the cells are too small to read and it is skipped.
const MAX_GRID_LINES: usize = 400;
/// Width of a grid guide's lines (screen points).
const GRID_LINE_WIDTH: f32 = 1.0;

/// Whether guides show, and which frames have visible ones (per board revision).
#[derive(Default)]
pub struct LayoutGuidesState {
    pub is_hidden: bool,
    key: Option<(BoardId, u64)>,
    frames: Vec<Id>,
}

/// Ctrl+Shift+4: shows or hides every layout guide.
pub fn toggle(app: &mut FrankApp) {
    if super::is_design_board(app) {
        app.design_ui.layout_guides.is_hidden = !app.design_ui.layout_guides.is_hidden;
    }
}

/// Paints the visible guides of the frames on screen.
pub fn paint(app: &mut FrankApp, painter: &Painter, rect: Rect) {
    if app.design_ui.layout_guides.is_hidden {
        return;
    }
    refresh(app);
    let cam = app.canvas.cam;
    for id in &app.design_ui.layout_guides.frames {
        let Some(item) = app.doc.item(*id) else { continue };
        let ItemKind::Frame(frame) = &item.kind else { continue };
        if item.is_hidden {
            continue;
        }
        let bounds = item.transform.aabb();
        let screen = Rect::from_min_max(cam.to_screen(rect, bounds.min), cam.to_screen(rect, bounds.max));
        if !screen.intersects(rect) {
            continue;
        }
        let clipped = painter.with_clip_rect(screen.intersect(rect));
        for guide in frame.guides.iter().filter(|guide| guide.is_visible) {
            paint_guide(&clipped, guide, bounds, screen);
        }
    }
}

fn refresh(app: &mut FrankApp) {
    let key = Some((app.current, app.doc_revision));
    let state = &mut app.design_ui.layout_guides;
    if state.key == key {
        return;
    }
    state.key = key;
    state.frames = app
        .doc
        .items
        .iter()
        .filter(|item| match &item.kind {
            ItemKind::Frame(frame) => frame.guides.iter().any(|guide| guide.is_visible),
            _ => false,
        })
        .map(|item| item.id)
        .collect();
}

fn paint_guide(painter: &Painter, guide: &layout_guides::LayoutGuide, bounds: Aabb, screen: Rect) {
    let [red, green, blue, alpha] = guide.color.0;
    let color = Color32::from_rgba_unmultiplied(red, green, blue, alpha);
    let scale_x = screen.width() / (bounds.max.x - bounds.min.x).max(1.0);
    let scale_y = screen.height() / (bounds.max.y - bounds.min.y).max(1.0);
    match guide.kind {
        GuideKind::Columns => {
            for (start, end) in layout_guides::tracks(guide, bounds.max.x - bounds.min.x) {
                let band = Rect::from_x_y_ranges(
                    screen.min.x + start * scale_x..=screen.min.x + end * scale_x,
                    screen.y_range(),
                );
                painter.rect_filled(band, 0.0, color);
            }
        }
        GuideKind::Rows => {
            for (start, end) in layout_guides::tracks(guide, bounds.max.y - bounds.min.y) {
                let band = Rect::from_x_y_ranges(
                    screen.x_range(),
                    screen.min.y + start * scale_y..=screen.min.y + end * scale_y,
                );
                painter.rect_filled(band, 0.0, color);
            }
        }
        GuideKind::Grid => {
            // The lines read better a little stronger than the bands' fill.
            let stroke = Stroke::new(GRID_LINE_WIDTH, color.gamma_multiply(2.0));
            let columns = layout_guides::tracks(guide, bounds.max.x - bounds.min.x);
            let rows = layout_guides::tracks(guide, bounds.max.y - bounds.min.y);
            if columns.len() > MAX_GRID_LINES || rows.len() > MAX_GRID_LINES {
                return;
            }
            for (at, _) in columns {
                painter.vline(screen.min.x + at * scale_x, screen.y_range(), stroke);
            }
            for (at, _) in rows {
                painter.hline(screen.x_range(), screen.min.y + at * scale_y, stroke);
            }
        }
    }
}
