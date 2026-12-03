//! Settings › Account, signed out (pen `v3G8Ww`): the app works without an account; signing in needs a Modde
//! server, which doesn't exist yet, so both buttons are disabled and say why.
//!
//! MCP parity: nothing to expose; there is no account action yet.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align, Layout, RichText, Sense, Ui};
use crate::i18n::tr;

/// The empty state: a 40 px icon, then 12 px between its lines (pen).
const ICON_SIZE: f32 = 40.0;
const GAP: f32 = 12.0;
/// The body text wraps at 360 px (pen).
const BODY_WIDTH: f32 = 360.0;
/// Room above the empty state, so it sits in the middle of the page (pen: the icon's top at 187 of 539).
const TOP_SPACE: f32 = 180.0;
/// The two buttons side by side, to centre them (pen: 138 + 8 + 67; egui can't centre a row it hasn't measured).
const BUTTONS_WIDTH: f32 = 213.0;
/// Why the buttons are disabled.
// ponytail: accounts need the sync server (DR10); enable the buttons when it exists.
const NO_SERVER_YET: &str = "Accounts need a Modde Design server, which isn’t available yet.";

pub fn show(_app: &mut FrankApp, ui: &mut Ui) {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(TOP_SPACE);
        let (icon_rect, _) = ui.allocate_exact_size(egui::Vec2::splat(ICON_SIZE), Sense::hover());
        icons::paint(ui.painter(), icon_rect, Icon::UserCircle, theme::icon_secondary());
        ui.add_space(GAP);
        let title = RichText::new(tr("You are not signed in")).font(theme::semibold(15.0)).color(theme::text_primary());
        ui.label(title);
        ui.add_space(GAP);
        let body = "Everything works on this computer. Sign in to sync between computers and to share boards.";
        ui.allocate_ui(egui::vec2(BODY_WIDTH, 0.0), |ui| {
            ui.with_layout(Layout::top_down(Align::Center), |ui| {
                let text = RichText::new(body).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
                ui.add(egui::Label::new(text).halign(Align::Center).wrap());
            });
        });
        ui.add_space(GAP + 8.0);
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() - BUTTONS_WIDTH).max(0.0) / 2.0);
            ui.add_enabled_ui(false, |ui| {
                widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Create an account");
                widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Sign in");
            });
        });
        // Said under the buttons, not in a tooltip, so keyboard and touch users read it too.
        ui.add_space(GAP);
        let note = RichText::new(NO_SERVER_YET).font(theme::regular(theme::UI_XS)).color(theme::text_secondary());
        ui.label(note);
    });
}
