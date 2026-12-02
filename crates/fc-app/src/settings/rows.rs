//! The Settings window's parts (pen `50 · Settings` › 1 · Components): `Settings/NavItem`, `Settings/SectionHeader`
//! (group and title) and `Settings/Row` (a label, an optional one-line description, the control on the right, a
//! divider under it). Every section builds its page from these, so equal rows look equal.

use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align, Id, Layout, Rect, Response, RichText, Sense, Ui, vec2};

/// `Settings/NavItem`: 184 × 28, radius 6, 8 px padding, a 16 px icon.
const NAV_ITEM_WIDTH: f32 = 184.0;
const NAV_ITEM_HEIGHT: f32 = 28.0;
const NAV_ICON_SIZE: f32 = 16.0;
const NAV_PADDING: f32 = 8.0;
/// Left inset of the list inside its 216 px column.
const NAV_INSET: f32 = 16.0;
/// `Settings/Row` body: 12 px above and below, 24 px between the text and the control.
const ROW_PADDING_Y: f32 = 12.0;
const ROW_GAP: f32 = 24.0;
/// Room the control column gets on the right of a row.
const CONTROL_WIDTH: f32 = 240.0;

/// A group title in the list ("App", "Connections").
pub fn group_header(ui: &mut Ui, title: &str) {
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.add_space(NAV_INSET + NAV_PADDING);
        ui.label(RichText::new(title).font(theme::medium(11.0)).color(theme::text_secondary()));
    });
    ui.add_space(4.0);
}

/// One section in the list: default, hover, selected.
pub fn nav_item(ui: &mut Ui, icon: Icon, label: &str, is_selected: bool) -> Response {
    let (row, _) = ui.allocate_exact_size(vec2(NAV_INSET + NAV_ITEM_WIDTH, NAV_ITEM_HEIGHT), Sense::hover());
    let rect = Rect::from_min_size(row.min + vec2(NAV_INSET, 0.0), vec2(NAV_ITEM_WIDTH, NAV_ITEM_HEIGHT));
    let response = ui.interact(rect, Id::unique(("fc-settings-nav", label)), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if is_selected {
            painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_pressed());
        } else if response.hovered() {
            painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
        }
        let icon_rect = Rect::from_min_size(
            egui::pos2(rect.left() + NAV_PADDING, rect.center().y - NAV_ICON_SIZE / 2.0),
            egui::Vec2::splat(NAV_ICON_SIZE),
        );
        icons::paint(painter, icon_rect, icon, theme::palette().icon_default);
        let font = if is_selected { theme::semibold(13.0) } else { theme::medium(13.0) };
        let text_pos = egui::pos2(icon_rect.right() + 8.0, rect.center().y);
        painter.text(text_pos, egui::Align2::LEFT_CENTER, label, font, theme::text_primary());
    }
    response
}

/// The open section's name at the top of the page.
pub fn page_title(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).font(theme::semibold(18.0)).color(theme::text_primary()));
    ui.add_space(8.0);
}

/// `Settings/SectionHeader/title`: a block of rows inside a page ("Editing").
pub fn section_title(ui: &mut Ui, title: &str) {
    ui.add_space(20.0);
    ui.label(RichText::new(title).font(theme::semibold(13.0)).color(theme::text_primary()));
    ui.add_space(4.0);
}

/// `Settings/Row`: `label`, an optional `description` under it, and `control` on the right. Returns what the
/// control returns.
pub fn row<R>(ui: &mut Ui, label: &str, description: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let mut result = None;
    ui.add_space(ROW_PADDING_Y);
    ui.horizontal(|ui| {
        ui.set_width(width);
        let text_width = (width - CONTROL_WIDTH - ROW_GAP).max(0.0);
        ui.allocate_ui_with_layout(vec2(text_width, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(text_width);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(label).font(theme::medium(13.0)).color(theme::text_primary()));
            if !description.is_empty() {
                ui.label(RichText::new(description).font(theme::regular(12.0)).color(theme::text_secondary()));
            }
        });
        ui.add_space(ROW_GAP);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            result = Some(control(ui));
        });
    });
    ui.add_space(ROW_PADDING_Y);
    divider(ui);
    result.expect("the control closure always runs")
}

/// The hairline under a row (`border/subtle`).
pub fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, theme::border_subtle());
}
