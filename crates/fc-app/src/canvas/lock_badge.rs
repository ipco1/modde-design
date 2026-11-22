//! The lock badge (DR4.8): a small lock in the top-right corner of a locked item while it is selected or under the
//! pointer, so the user sees why it doesn't move. Only those few items are looked at, never the whole board.

use super::paint::Geo;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Painter, Rect, Stroke, vec2};
use fc_core::Id;

/// Diameter of the badge and size of its icon (screen points, on the 4 px grid).
const BADGE_SIZE: f32 = 20.0;
const ICON_SIZE: f32 = 12.0;
/// Gap between the badge and the item's top-right corner (screen points).
const BADGE_INSET: f32 = 6.0;
/// Items smaller than this on screen get no badge (it would cover them).
const MIN_ITEM_SIDE: f32 = 48.0;

pub fn paint(app: &FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    let hovered = ui
        .input(|input| input.pointer.hover_pos())
        .filter(|pos| rect.contains(*pos))
        .and_then(|pos| app.doc.hit_test(app.canvas.cam.to_world(rect, pos), app.time));
    let mut shown: Vec<Id> = app.sel.items.clone();
    shown.extend(hovered.filter(|id| !shown.contains(id)));
    for id in shown {
        let Some(item) = app.doc.item(id).filter(|item| item.is_locked) else { continue };
        let transform = app.doc.transform_at(item, app.time);
        let geo = Geo::new(&app.canvas.cam, rect, &transform);
        let screen = geo.full();
        if screen.width().min(screen.height()) < MIN_ITEM_SIDE {
            continue;
        }
        let corner = app.canvas.cam.to_screen(rect, transform.corners()[1]);
        let center = corner + vec2(-BADGE_INSET - BADGE_SIZE / 2.0, BADGE_INSET + BADGE_SIZE / 2.0);
        painter.circle(center, BADGE_SIZE / 2.0, theme::ISLAND, Stroke::new(1.0, theme::LINE_2));
        let icon_rect = Rect::from_center_size(center, vec2(ICON_SIZE, ICON_SIZE));
        icons::paint(painter, icon_rect, Icon::Lock, theme::TEXT_2);
    }
}
