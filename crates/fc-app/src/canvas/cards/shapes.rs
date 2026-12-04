//! Pen shapes: rectangle, ellipse, and Design's polygon and star. A rectangle or ellipse without design paint is
//! one egui shape; with paint (and polygons always) it goes through `canvas/vector_paint.rs`.

use super::{Card, CardPaint, CardView, update};
use crate::canvas::vector_paint;
use eframe::egui::{self, Pos2, Shape, StrokeKind, epaint};
use fc_core::kinds::PolygonCommand;
use fc_core::kinds::polygon::{MAX_CORNERS, MIN_CORNERS, PolygonUpdate};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command, v2};
use crate::i18n::tr;

/// Corner radii the inspector slider offers (world units).
const INSPECTOR_RADII: std::ops::RangeInclusive<f32> = 0.0..=120.0;
/// Points on an ellipse's outline.
const ELLIPSE_SEGMENTS: usize = 64;

pub struct RectCard;

impl Card for RectCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        if !matches!(view.item.kind, ItemKind::Rect { .. }) {
            return None;
        }
        if view.item.paint.is_some() {
            paint_outline(paint, view);
            return None;
        }
        let geo = view.geo;
        let radii = fc_core::corners::radii_of(view.item);
        let corner = crate::canvas::paint::corner_radius(radii, view.transform.size, geo.scale);
        let shape = epaint::RectShape::new(geo.full(), corner, view.fill(), view.stroke(), StrokeKind::Inside);
        paint.painter.add(shape.with_angle(geo.rotation));
        None
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Rect { radius } = &item.kind else { return };
        let mut radius = *radius;
        if ui.add(egui::Slider::new(&mut radius, INSPECTOR_RADII).text("corner radius")).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { radius: Some(radius), ..update(board, item.id) }));
        }
    }
}

pub struct EllipseCard;

impl Card for EllipseCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        if view.item.paint.is_some() {
            paint_outline(paint, view);
            return None;
        }
        let transform = view.transform;
        let half = transform.size * 0.5;
        let points: Vec<Pos2> = (0..ELLIPSE_SEGMENTS)
            .map(|i| {
                let angle = i as f32 / ELLIPSE_SEGMENTS as f32 * std::f32::consts::TAU;
                let local = v2(angle.cos() * half.x, angle.sin() * half.y);
                paint.cam.to_screen(paint.rect, transform.local_to_world(local))
            })
            .collect();
        paint.painter.add(Shape::convex_polygon(points, view.fill(), view.stroke()));
        None
    }

    fn inspector(&self, ui: &mut egui::Ui, _item: &Item, _board: BoardId, _edits: &mut Vec<Command>) {
        ui.label(tr("Ellipse"));
    }
}

/// Paints a shape from its outline with its design paint.
fn paint_outline(paint: &mut CardPaint<'_>, view: &CardView<'_>) {
    let Some((outline, is_closed)) = fc_core::vector::local_outline(view.item) else { return };
    vector_paint::paint_shape(paint, view, &outline, is_closed);
}

/// A Design polygon or star (C1.7, C1.8): its outline in its box, filled even when a star makes it concave.
pub struct PolygonCard;

impl Card for PolygonCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Polygon(polygon) = &view.item.kind else { return None };
        let outline = polygon.outline(view.transform.size);
        vector_paint::paint_shape(paint, view, &outline, true);
        None
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Polygon(polygon) = &item.kind else { return };
        let mut corners = polygon.corners;
        let label = if polygon.is_star() { "points" } else { "corners" };
        if ui.add(egui::Slider::new(&mut corners, MIN_CORNERS..=MAX_CORNERS).text(label)).changed() {
            let update = PolygonUpdate { board, item: item.id, corners: Some(corners), ..Default::default() };
            edits.push(Command::Polygon(PolygonCommand::Update(update)));
        }
    }
}
