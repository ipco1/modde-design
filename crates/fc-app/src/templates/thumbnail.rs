//! A template's root board drawn small, as blocks, for the library's tiles and its detail panel.

use crate::theme;
use eframe::egui::{Color32, CornerRadius, Painter, Rect, Stroke, StrokeKind, pos2};
use fc_core::{Aabb, Document, ItemKind};

/// Room around the content inside a thumbnail (points).
const INSET: f32 = 8.0;
/// Blocks smaller than this on screen (points) still show.
const MIN_BLOCK: f32 = 1.5;
/// Items a thumbnail draws at most, so a huge saved board stays cheap.
const MAX_BLOCKS: usize = 400;

/// Paints `doc` scaled to fit `rect`, on the canvas colour.
pub fn paint(painter: &Painter, rect: Rect, doc: &Document) {
    painter.rect_filled(rect, theme::RADIUS_LG, theme::bg_canvas());
    let Some(bounds) = bounds(doc) else { return };
    let inner = rect.shrink(INSET);
    let size = bounds.max - bounds.min;
    let scale = (inner.width() / size.x.max(1.0)).min(inner.height() / size.y.max(1.0));
    let offset = inner.center() - pos2((bounds.min.x + size.x * 0.5) * scale, (bounds.min.y + size.y * 0.5) * scale);
    let painter = painter.with_clip_rect(rect);
    for item in doc.items.iter().take(MAX_BLOCKS) {
        let aabb = item.transform.aabb();
        let min = pos2(aabb.min.x * scale, aabb.min.y * scale) + offset;
        let max = pos2(aabb.max.x * scale, aabb.max.y * scale) + offset;
        let block = Rect::from_min_max(min, max.max(min + eframe::egui::vec2(MIN_BLOCK, MIN_BLOCK)));
        let (fill, stroke) = look(&item.kind);
        painter.rect(block, CornerRadius::same(2), fill, stroke, StrokeKind::Inside);
    }
}

/// Fill and outline of an item's block: walls are grey columns, headings dark bars, cards the card surface.
fn look(kind: &ItemKind) -> (Color32, Stroke) {
    match kind {
        ItemKind::Wall { .. } => (theme::bg_wall(), Stroke::new(1.0, theme::border())),
        ItemKind::Text { .. } => (theme::text_secondary(), Stroke::NONE),
        ItemKind::BoardRef { .. } | ItemKind::BoardShortcut { .. } => {
            (theme::bg_section(), Stroke::new(1.0, theme::border_strong()))
        }
        ItemKind::GuideStep(_) => (theme::bg_panel(), Stroke::new(1.0, theme::accent())),
        _ => (theme::bg_panel(), Stroke::new(1.0, theme::border())),
    }
}

fn bounds(doc: &Document) -> Option<Aabb> {
    let mut boxes = doc.items.iter().map(|item| item.transform.aabb());
    let first = boxes.next()?;
    Some(boxes.fold(first, |all, next| Aabb { min: all.min.min(next.min), max: all.max.max(next.max) }))
}
