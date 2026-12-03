//! Frame (Design, B3): an artboard. Its fill fills the box; its title (the item's name) sits above its top-left
//! corner at a fixed screen size, as in Figma, and is left out when the frame is too small on screen to carry it
//! or sits inside another frame.
//! What is inside a frame is clipped to it by the paint loop (`canvas/items.rs`, `design::frames`), not here.

use super::{Card, CardPaint, CardView};
use crate::theme;
use eframe::egui::{self, Align2, StrokeKind, epaint, pos2};
use fc_core::kinds::frame::FrameRole;
use fc_core::{V2, v2};

/// Gap between a frame's top edge and its title (screen points).
const TITLE_GAP: f32 = 4.0;
/// A frame narrower than this on screen shows no title (screen points).
const MIN_TITLED_WIDTH: f32 = 48.0;

pub struct FrameCard;

impl Card for FrameCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        if matches!(&view.item.kind, fc_core::ItemKind::Frame(frame) if frame.role == FrameRole::Slice) {
            // ponytail: mark the actual axis-aligned SVG export bounds, including after a generic rotation.
            let size = view.geo.size;
            let corners = [egui::Vec2::ZERO, egui::vec2(size.x, 0.0), size, egui::vec2(0.0, size.y)];
            let rect = egui::Rect::from_points(&corners.map(|corner| view.geo.at(corner)));
            paint.painter.rect_stroke(rect, 0.0, egui::Stroke::new(1.0, theme::selection_box()), StrokeKind::Inside);
        } else if matches!(&view.item.kind, fc_core::ItemKind::Frame(frame) if frame.role == FrameRole::Section) {
            // ponytail: Section bounds are editor chrome, with the kit's neutral hover fill and subtle outline.
            let shape = epaint::RectShape::new(
                view.geo.full(), theme::RADIUS_SM, theme::palette().bg_hover,
                egui::Stroke::new(1.0, theme::border_subtle()), StrokeKind::Inside,
            );
            paint.painter.add(shape.with_angle(view.geo.rotation));
        } else if view.item.paint.is_some() {
            let half = view.transform.size * 0.5;
            let corners = [v2(-half.x, -half.y), v2(half.x, -half.y), half, v2(-half.x, half.y)];
            crate::canvas::vector_paint::paint_shape(paint, view, &corners, true);
        } else {
            let geo = view.geo;
            // Corner radius (world units) at the zoom; the content is still clipped to the square box.
            let radius = match &view.item.kind {
                fc_core::ItemKind::Frame(frame) => frame.radius * geo.scale,
                _ => 0.0,
            };
            let corner = crate::canvas::paint::radius(radius);
            let shape = epaint::RectShape::new(geo.full(), corner, view.fill(), view.stroke(), StrokeKind::Inside);
            paint.painter.add(shape.with_angle(geo.rotation));
        }
        paint_title(paint, view);
        None
    }
}

/// The share of the title's font size one character takes, on average, to size the title's click box without
/// laying the text out (Inter's average advance is a little over half the size).
const AVERAGE_CHARACTER_WIDTH: f32 = 0.6;

/// Where a frame's title sits on screen, for a click on it (`design::frames::title_at`); `None` when the frame
/// shows no title.
pub fn title_rect(
    cam: &crate::canvas::camera::Camera,
    canvas: egui::Rect,
    item: &fc_core::Item,
    transform: &fc_core::Transform,
) -> Option<egui::Rect> {
    let bounds = transform.aabb();
    let min = cam.to_screen(canvas, bounds.min);
    let max = cam.to_screen(canvas, bounds.max);
    let box_width = max.x - min.x;
    let name = item.name.trim();
    if box_width < MIN_TITLED_WIDTH || name.is_empty() || item.frame.is_some() {
        return None;
    }
    let height = theme::UI_XS * 1.4;
    let width = (name.chars().count() as f32 * theme::UI_XS * AVERAGE_CHARACTER_WIDTH).min(box_width);
    let corner = pos2(min.x, min.y - TITLE_GAP);
    Some(Align2::LEFT_BOTTOM.anchor_size(corner, egui::vec2(width, height)))
}

/// The title above the frame's top-left corner, accent while the frame is selected.
fn paint_title(paint: &CardPaint<'_>, view: &CardView<'_>) {
    let geo = view.geo;
    let box_on_screen = geo.full();
    // Only top-level frames carry a title, as in Figma: a nested frame is a layer of its screen.
    if box_on_screen.width() < MIN_TITLED_WIDTH || view.item.name.trim().is_empty() || view.item.frame.is_some() {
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
