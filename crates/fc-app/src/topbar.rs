//! The Draft top bar (pen `TopBar/draft/*` in `06 · Barras y paneles`): app menu, left-panel toggle, mode switcher
//! (Draft, Design, Motion), breadcrumb with back and forward, collaborators, notifications, Compartir, present, zoom
//! and the right-panel toggle. 44 px tall, docked across the window.

use crate::app::FrankApp;
use crate::breadcrumb;
use eframe::egui::Ui;

/// Draws the bar into the top panel's `ui`.
pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    // ponytail: the breadcrumb is the only part so far; the rest of the bar comes with the top bar pass.
    let rect = ui.max_rect();
    breadcrumb::show(app, ui, rect);
}
