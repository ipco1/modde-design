//! Stand-in look for an item kind whose card isn't built yet: a white card with the kind's name, and the kind's
//! name in the inspector. A new kind's card file starts by calling these, then replaces them one by one.
// ponytail: a grey label on a white card is my placeholder look; every kind replaces it with its own card.

use crate::canvas::paint::{Anchor, CARD_RADIUS, Line, MUTED, card};
use eframe::egui::{self, Color32, vec2};
use fc_core::Item;

use super::{CardPaint, CardView};

const LABEL_FONT: f32 = 13.0;
const LABEL_INSET: f32 = 12.0;

/// Selection outline radius of a placeholder card (world units).
pub const OUTLINE_RADIUS: f32 = CARD_RADIUS;

/// Paints a white card with the kind's name.
pub fn paint(paint: &mut CardPaint<'_>, view: &CardView<'_>) {
    let geo = view.geo;
    card(paint.painter, geo, Color32::WHITE);
    if geo.shows_text(LABEL_FONT) {
        let line = Line { text: view.item.kind.label(), font: paint.fonts.regular(LABEL_FONT), color: MUTED };
        let at = vec2(LABEL_INSET, geo.size.y * 0.5);
        geo.line_mid(paint.painter, line, at, geo.size.x - LABEL_INSET * 2.0, Anchor::Start);
    }
}

// ponytail: the kind's name only; agents edit the kind's data over MCP until the card has its inspector section.
/// The inspector's Content section: the kind's name.
pub fn inspector(ui: &mut egui::Ui, item: &Item) {
    ui.label(item.kind.label());
}
