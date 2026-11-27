//! A Design icon (`fc_core::kinds::icon`): one Phosphor regular icon drawn in its box, tinted with the item's fill.
//! Its name and colour change through `design_apply` (the icon picker is Design UX work still to come).

use super::{Card, CardPaint, CardView};
use eframe::egui;
use fc_core::{BoardId, Command, Item, ItemKind, V2};

pub struct IconCard;

impl Card for IconCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Icon(icon) = &view.item.kind else { return None };
        let Ok(slug) = fc_core::kinds::icon::check_name(&icon.name) else { return None };
        let svg = fc_core::kinds::icon::svg(slug)?;
        crate::icons::paint_svg(paint.painter, view.geo.full(), slug, svg.as_bytes(), view.fill());
        None
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, _board: BoardId, _edits: &mut Vec<Command>) {
        if let ItemKind::Icon(icon) = &item.kind {
            ui.label(format!("Icon: {}", icon.name));
        }
    }
}
