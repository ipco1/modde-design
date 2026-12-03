//! Pen path: an open line or a closed, filled shape through bezier points. It paints through
//! `canvas/vector_paint.rs`, which fills concave shapes right and draws the path's design paint. Double-clicking
//! it in a design space edits its points (`design/vector_edit.rs`).

use super::{Card, CardPaint, CardView, update};
use crate::canvas::vector_paint;
use eframe::egui;
use fc_core::{BoardId, Command, Item, ItemKind, V2, command};
use crate::i18n::tr;

pub struct PathCard;

impl Card for PathCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Path { points, closed } = &view.item.kind else { return None };
        let outline = Item::path_outline(points, *closed);
        vector_paint::paint_shape(paint, view, &outline, *closed);
        None
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, board: BoardId, edits: &mut Vec<Command>) {
        let ItemKind::Path { points, closed } = &item.kind else { return };
        ui.label(format!("{} points", points.len()));
        let mut closed = *closed;
        if ui.checkbox(&mut closed, tr("Closed")).changed() {
            edits.push(Command::ItemUpdate(command::ItemUpdate { closed: Some(closed), ..update(board, item.id) }));
        }
    }
}
