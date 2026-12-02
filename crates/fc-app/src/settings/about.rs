//! Settings › About (pen `FvXt8`): name, version and licence, updates, what's new, help, report a problem, licences.
//!
//! MCP parity: UI-only. Every row opens a page in the browser, this computer's crash log, or runs the update check
//! (`updates.rs`); none changes shared data.

use super::rows;
use super::updates;
use super::{APP_NAME, HELP_PAGE, REPOSITORY};
use crate::app::FrankApp;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align, Layout, RichText, Sense, Ui};

/// The crash log in the project folder (`crash.rs`).
const CRASH_LOG: &str = "crash.log";
/// The header: a 56 px logo, 16 px to the text, 24 px above and 16 below (pen).
const LOGO_SIZE: f32 = 56.0;
const HEADER_GAP: f32 = 16.0;
const HEADER_PADDING_TOP: f32 = 24.0;
const HEADER_PADDING_BOTTOM: f32 = 16.0;

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    header(ui);
    rows::divider(ui);
    let status = app.settings.updates.status.clone();
    rows::row(ui, "Updates", &updates::status_text(&status), |ui| super::general::update_button(app, ui, &status));
    link_row(ui, "What's new", "Changes in each version.", "Open", updates::RELEASES_PAGE);
    link_row(ui, "Help and documentation", "", "Open", HELP_PAGE);
    rows::row(ui, "Report a problem", "Opens the crash log and a prefilled issue.", |ui| {
        if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Report…").clicked() {
            report_a_problem(app, ui);
        }
    });
    let licences = format!("{APP_NAME} is AGPL-3.0. Phosphor icons are MIT.");
    link_row(ui, "Licences", &licences, "View", &format!("{REPOSITORY}/blob/main/LICENSE"));
}

/// The logo, the name, the version and the licence.
fn header(ui: &mut Ui) {
    ui.add_space(HEADER_PADDING_TOP);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = HEADER_GAP;
        let (logo, _) = ui.allocate_exact_size(egui::Vec2::splat(LOGO_SIZE), Sense::hover());
        widgets::paint_logo(ui.painter(), logo);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            ui.add_space((LOGO_SIZE - 36.0) / 2.0);
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(RichText::new(APP_NAME).font(theme::semibold(15.0)).color(theme::text_primary()));
            let version = format!("Version {} · AGPL-3.0", updates::VERSION);
            ui.label(RichText::new(version).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
        });
    });
    ui.add_space(HEADER_PADDING_BOTTOM);
}

/// A row whose button opens `url` in the browser.
fn link_row(ui: &mut Ui, label: &str, description: &str, button: &str, url: &str) {
    rows::row(ui, label, description, |ui| {
        if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, button).clicked() {
            super::open_link(ui, url);
        }
    });
}

/// Shows the folder with the crash log and opens a new GitHub issue with the version filled in. The log stays on
/// this computer: the person attaches it if they want to.
fn report_a_problem(app: &FrankApp, ui: &Ui) {
    super::show_in_file_manager(&app.root);
    let title = "Problem: ";
    let body = format!(
        "What happened:\n\nWhat you expected:\n\n{APP_NAME} {}, {}.\nAttach {CRASH_LOG} from the project folder if there is one.",
        updates::VERSION,
        std::env::consts::OS,
    );
    let url = format!("{REPOSITORY}/issues/new?title={}&body={}", percent_encode(title), percent_encode(&body));
    super::open_link(ui, &url);
}

/// `text` as a URL query value: letters, digits and `-_.~` as they are, every other byte as `%XX`.
fn percent_encode(text: &str) -> String {
    let mut encoded = String::with_capacity(text.len() * 3);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(char::from(byte));
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_encoding_keeps_safe_bytes_and_encodes_the_rest() {
        assert_eq!(percent_encode("a-b_c.d~e"), "a-b_c.d~e");
        assert_eq!(percent_encode("Problem: x\n"), "Problem%3A%20x%0A");
        assert_eq!(percent_encode("é"), "%C3%A9");
    }
}
