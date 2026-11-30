//! The font picker of a Design text label (kit G-05): a field that opens a menu with a search box, the fonts "In
//! this file" (the bundled ones and the project's fonts, each drawn in its own face) and "All fonts" (the installed
//! families, in the app font, so opening the list loads no font).
//!
//! The installed list comes from the font cards' scan (`swatch_font::fonts::system_families`), which runs once on
//! a worker; until it is done the section says so. Picking a family returns it; the caller dispatches
//! `item_style` with `font_family`.

use crate::swatch_font::fonts;
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, FontId, RichText};
use fc_core::project_info::ProjectFont;
use fc_core::typeface::Typeface;

/// The families the app always has.
pub const BUNDLED_FAMILIES: [&str; 3] = ["Inter", "Geist", "Geist Mono"];
/// Height of the scrolling list of installed families (screen points).
const LIST_HEIGHT: f32 = 280.0;
/// Rows of installed families shown at most for one search, so a machine with thousands of fonts stays quick.
const MAX_LISTED: usize = 400;
/// Height of one family row (screen points).
const ROW_HEIGHT: f32 = 28.0;
/// Size of the preview text of a family in its own face (screen points).
const PREVIEW_SIZE: f32 = 14.0;

/// Shows the field and its menu. Returns the family picked this frame.
pub fn show(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    current: &str,
    project_fonts: &[ProjectFont],
    width: f32,
) -> Option<String> {
    let search_id = ui.make_persistent_id(("fc-font-search", id_salt));
    let mut picked = None;
    widgets::select_menu(ui, id_salt, current, width, |ui| {
        let mut search: String = ui.data_mut(|data| data.get_temp(search_id).unwrap_or_default());
        let field = egui::TextEdit::singleline(&mut search).hint_text("Search fonts").desired_width(f32::INFINITY);
        let response = ui.add(field);
        if response.changed() {
            ui.data_mut(|data| data.insert_temp(search_id, search.clone()));
        }
        let query = search.trim().to_lowercase();
        widgets::menu_header(ui, "In this file");
        for family in in_this_file(project_fonts) {
            if !query.is_empty() && !family.to_lowercase().contains(&query) {
                continue;
            }
            if file_row(ui, &family, family == current, project_fonts) {
                picked = Some(family);
            }
        }
        widgets::menu_header(ui, "All fonts");
        if let Some(family) = installed_rows(ui, &query, current) {
            picked = Some(family);
        }
        if picked.is_some() {
            ui.data_mut(|data| data.remove::<String>(search_id));
            ui.close();
        }
    });
    picked
}

/// The bundled families, then the project's own, without repeats.
fn in_this_file(project_fonts: &[ProjectFont]) -> Vec<String> {
    let mut families: Vec<String> = BUNDLED_FAMILIES.iter().map(|family| (*family).to_owned()).collect();
    for font in project_fonts {
        if !families.iter().any(|family| family.eq_ignore_ascii_case(&font.family)) {
            families.push(font.family.clone());
        }
    }
    families
}

/// A family drawn in its own face once that face is loaded (the font cards' library and budget).
fn file_row(ui: &mut egui::Ui, family: &str, is_current: bool, project_fonts: &[ProjectFont]) -> bool {
    let typeface = Typeface { family: Some(family.to_owned()), weight: 400, ..Default::default() };
    let faces = super::typefaces::resolve(ui.ctx(), project_fonts, Some(&typeface));
    let font = match faces {
        Some(faces) => FontId::new(PREVIEW_SIZE, faces.regular),
        None => theme::regular(PREVIEW_SIZE),
    };
    let label = RichText::new(family).font(font).color(theme::text_primary());
    let row = egui::Button::selectable(is_current, label).frame(false);
    ui.add_sized([ui.available_width(), ROW_HEIGHT], row).clicked()
}

/// The installed families that match `query`, in a scrolling list. Returns the one clicked.
fn installed_rows(ui: &mut egui::Ui, query: &str, current: &str) -> Option<String> {
    let Some(families) = fonts::system_families(ui.ctx()) else {
        ui.label(RichText::new("Looking for installed fonts…").color(theme::text_secondary()));
        return None;
    };
    let matching: Vec<&str> = families
        .iter()
        .map(|family| family.family.as_str())
        .filter(|family| query.is_empty() || family.to_lowercase().contains(query))
        .take(MAX_LISTED)
        .collect();
    if matching.is_empty() {
        ui.label(RichText::new("No installed font matches").color(theme::text_secondary()));
        return None;
    }
    let mut picked = None;
    egui::ScrollArea::vertical().max_height(LIST_HEIGHT).auto_shrink([false, true]).show_rows(
        ui,
        ROW_HEIGHT,
        matching.len(),
        |ui, rows| {
            for family in &matching[rows] {
                let kind = if *family == current { MenuRowKind::Checked } else { MenuRowKind::Default };
                if widgets::menu_row(ui, kind, None, family, "").clicked() {
                    picked = Some((*family).to_owned());
                }
            }
        },
    );
    picked
}

/// The weights to offer for `family`: what is installed (or the project font's), else the CSS steps.
pub fn weights_of(ctx: &egui::Context, family: &str, project_fonts: &[ProjectFont]) -> Vec<u16> {
    if family.eq_ignore_ascii_case("Inter") {
        return vec![400, 500, 600, 700];
    }
    if family.eq_ignore_ascii_case("Geist") || family.eq_ignore_ascii_case("Geist Mono") {
        return vec![400, 500, 600];
    }
    let installed = fonts::system_families(ctx)
        .and_then(|families| families.iter().find(|found| found.family.eq_ignore_ascii_case(family)))
        .map(|found| found.weights.clone());
    let from_project =
        project_fonts.iter().find(|font| font.family.eq_ignore_ascii_case(family)).map(|font| font.weights.clone());
    let mut weights = installed.or(from_project).unwrap_or_default();
    weights.retain(|weight| fc_core::typeface::check_weight(*weight).is_ok());
    if weights.is_empty() {
        return (1..=9).map(|step| step * 100).collect();
    }
    weights
}
