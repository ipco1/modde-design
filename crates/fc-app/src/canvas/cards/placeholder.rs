//! Stand-in card for an item kind that has no card file yet: a white card with the kind's name.
//!
//! Map a new `ItemKind` to it in `cards::card` so the board shows the item, until the kind gets its own file.
// ponytail: a grey label on a white card is my placeholder look; every kind replaces it with its own card.

use super::{Card, CardPaint, CardView};
use crate::canvas::paint::{Anchor, CARD_RADIUS, Line, MUTED, card};
use eframe::egui::{self, Color32, vec2};
use fc_core::{BoardId, Command, Item, V2};

const LABEL_FONT: f32 = 13.0;
const LABEL_INSET: f32 = 12.0;

pub struct PlaceholderCard;

impl Card for PlaceholderCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let geo = view.geo;
        card(paint.painter, geo, Color32::WHITE);
        if geo.shows_text(LABEL_FONT) {
            let line = Line { text: view.item.kind.label(), font: paint.fonts.regular(LABEL_FONT), color: MUTED };
            let at = vec2(LABEL_INSET, geo.size.y * 0.5);
            geo.line_mid(paint.painter, line, at, geo.size.x - LABEL_INSET * 2.0, Anchor::Start);
        }
        None
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    // ponytail: the kind's name only; each kind gets its inspector section with its card. Agents edit the
    // kind's data over MCP meanwhile.
    fn inspector(&self, ui: &mut egui::Ui, item: &Item, _board: BoardId, _edits: &mut Vec<Command>) {
        ui.label(item.kind.label());
    }
}
