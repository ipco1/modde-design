//! Pen path: an open line or a closed, filled shape through bezier points.

use super::{Card, CardPaint, CardView, update};
use eframe::egui::{self, Pos2, Shape};
use fc_core::{BoardId, Command, Item, ItemKind, V2, command};

pub struct PathCard;

impl Card for PathCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Path { points, closed } = &view.item.kind else { return None };
        let transform = view.transform;
        let outline: Vec<Pos2> = Item::path_outline(points, *closed)
            .into_iter()
            .map(|point| paint.cam.to_screen(paint.rect, transform.local_to_world(point)))
            .collect();
        if *closed {
            paint.painter.add(Shape::convex_polygon(outline, view.fill(), view.stroke()));
        } else {
            paint.painter.add(Shape::line(outline, view.stroke()));
        }
        None
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Path { points, closed } = &item.kind else { return };
        ui.label(format!("{} points", points.len()));
        let mut closed = *closed;
        if ui.checkbox(&mut closed, "Closed").changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { closed: Some(closed), ..update(board, item.id) }));
        }
    }
}
