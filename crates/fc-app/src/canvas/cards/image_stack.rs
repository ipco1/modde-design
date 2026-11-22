//! The DR5.6 image stack. Draws the placeholder until this kind's card is built.
// ponytail: placeholder look and inspector; this file is where the kind's card gets built.

use super::{Card, CardPaint, CardView, placeholder};
use crate::canvas::menu::AddEntry;
use eframe::egui;
use fc_core::{BoardId, Command, Item, V2};

/// Context menu entries that add this kind at the clicked point (none yet).
pub const ADD: &[AddEntry] = &[];

pub struct ImageStackCard;

impl Card for ImageStackCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        placeholder::paint(paint, view);
        None
    }

    fn outline_radius(&self) -> f32 {
        placeholder::OUTLINE_RADIUS
    }

    fn inspector(&self, ui: &mut egui::Ui, item: &Item, _board: BoardId, _edits: &mut Vec<Command>) {
        placeholder::inspector(ui, item);
    }
}
