//! Pen shapes: rectangle and ellipse.

use super::{Card, CardPaint, CardView, update};
use eframe::egui::{self, Pos2, Shape, StrokeKind, epaint};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command, v2};

/// Corner radii the inspector slider offers (world units).
const INSPECTOR_RADII: std::ops::RangeInclusive<f32> = 0.0..=120.0;
/// Points on an ellipse's outline.
const ELLIPSE_SEGMENTS: usize = 64;

pub struct RectCard;

impl Card for RectCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Rect { radius } = &view.item.kind else { return None };
        let geo = view.geo;
        let corner = radius * geo.scale;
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
        ui.label("Ellipse");
    }
}
