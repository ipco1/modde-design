//! Frame (Design, B3): an artboard. Its fill fills the box; its title (the item's name) sits above its top-left
//! corner at a fixed screen size, as in Figma, and is left out when the frame is too small on screen to carry it.
//! What is inside a frame is clipped to it by the paint loop (`canvas/items.rs`, `design::frames`), not here.

use super::{Card, CardPaint, CardView};
use crate::theme;
use eframe::egui::{self, Align2, StrokeKind, epaint, pos2};
use fc_core::V2;

/// Gap between a frame's top edge and its title (screen points).
const TITLE_GAP: f32 = 4.0;
/// A frame narrower than this on screen shows no title (screen points).
const MIN_TITLED_WIDTH: f32 = 48.0;

pub struct FrameCard;

impl Card for FrameCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let geo = view.geo;
        let shape = epaint::RectShape::new(geo.full(), 0.0, view.fill(), view.stroke(), StrokeKind::Inside);
        paint.painter.add(shape.with_angle(geo.rotation));
        paint_title(paint, view);
        None
    }
}

/// The title above the frame's top-left corner, accent while the frame is selected.
fn paint_title(paint: &CardPaint<'_>, view: &CardView<'_>) {
    let geo = view.geo;
    let box_on_screen = geo.full();
    if box_on_screen.width() < MIN_TITLED_WIDTH || view.item.name.trim().is_empty() {
        return;
    }
    let is_selected = paint.selection.contains(&view.item.id);
    let color = if is_selected { theme::accent() } else { theme::text_secondary() };
    let corner = pos2(box_on_screen.left(), box_on_screen.top() - TITLE_GAP);
    // The title stays on screen-aligned axes; for a rotated frame it sits by the unrotated corner.
    let font = theme::regular(theme::UI_XS);
    let galley = paint.painter.layout_no_wrap(view.item.name.clone(), font, color);
    let clipped_width = galley.size().x.min(box_on_screen.width());
    let title_rect = Align2::LEFT_BOTTOM.anchor_size(corner, egui::vec2(clipped_width, galley.size().y));
    paint.painter.with_clip_rect(title_rect.intersect(paint.painter.clip_rect())).galley(title_rect.min, galley, color);
}
