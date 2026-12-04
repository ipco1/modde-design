//! The font picker of a Design text label (kit G-05): a field that opens a menu with a search box, category filters
//! and one scrolling list in sections: **Recent** (the families picked last, `prefs::recent_fonts`), **In this
//! project** (the bundled families and the project's fonts), **Installed** (every family on this computer) and
//! **Google Fonts** (every family, by popularity). A family is listed once, in the first of the last three that has
//! it (`fc_fonts::search`).
//!
//! Only the rows on screen are laid out, and each writes its name in its own face: project rows through the font
//! library (`typefaces::resolve`), installed and Google rows through the preview loader
//! (`swatch_font::previews`), within its budget; past it, names stay in the app font. The list is computed when
//! the search, the filter or the fonts change, not every frame.
//!
//! Picking a family returns it; the caller dispatches `item_style` with `font_family`. A Google family then
//! downloads on first use, and `swatch_font::carry` copies it into the project (`project_font_embed`).

use crate::swatch_font::fonts;
use crate::swatch_font::previews::{self, PreviewSource};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Align2, FontFamily, FontId, RichText, Sense, vec2};
use fc_core::project_info::{FontSource, ProjectFont};
use fc_core::typeface::Typeface;
use fc_fonts::catalogue::{self, Category};
use fc_fonts::search::{FontMatch, Query, Section};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// The families the app always has.
pub const BUNDLED_FAMILIES: [&str; 3] = ["Inter", "Geist", "Geist Mono"];
/// Height of the scrolling list (screen points).
const LIST_HEIGHT: f32 = 320.0;
/// Height of one row, family or section title (screen points).
const ROW_HEIGHT: f32 = 28.0;
/// Size of a family's name in its own face (screen points).
const PREVIEW_SIZE: f32 = 14.0;
/// Left padding of a row's text (screen points).
const ROW_PADDING: f32 = 8.0;
/// Families listed at most for one search; the Google catalogue has about 1 960.
const MAX_LISTED: usize = 5_000;
/// The category filters, in the order shown.
const CATEGORY_FILTERS: [(Option<Category>, &str); 6] = [
    (None, "All"),
    (Some(Category::Sans), "Sans"),
    (Some(Category::Serif), "Serif"),
    (Some(Category::Display), "Display"),
    (Some(Category::Handwriting), "Script"),
    (Some(Category::Mono), "Mono"),
];

/// One row of the list.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    Title(&'static str),
    /// A line of secondary text, such as "Looking for installed fonts…".
    Note(&'static str),
    Family { family: String, preview: Preview, category: Option<Category> },
}

/// Where a row's name gets its face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Preview {
    /// The bundled faces or the project font, through the font library.
    Project,
    Installed,
    GoogleFonts,
}

/// The list and what it was built from, kept in egui's memory between frames.
#[derive(Clone)]
struct CachedRows {
    key: u64,
    rows: Arc<Vec<Row>>,
}

/// Shows the field and its menu. Returns the family picked this frame.
pub fn show(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    current: &str,
    project_fonts: &[ProjectFont],
    width: f32,
) -> Option<String> {
    let mut picked = None;
    widgets::select_menu(ui, id_salt, current, width, |ui| {
        picked = menu(ui, id_salt, current, project_fonts);
        if picked.is_some() {
            ui.close();
        }
    });
    picked
}

/// The menu's contents (search, category filters and the list), for a field of its own such as the Design text
/// bar's Family popover. Returns the family picked this frame; the caller closes the menu.
pub fn menu(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug + Copy,
    current: &str,
    project_fonts: &[ProjectFont],
) -> Option<String> {
    let search_id = ui.make_persistent_id(("fc-font-search", id_salt));
    let category_id = ui.make_persistent_id(("fc-font-category", id_salt));
    let rows_id = ui.make_persistent_id(("fc-font-rows", id_salt));
    let ctx = ui.ctx().clone();
    // At most once a day, a newer list of Google families replaces the built-in one (on its own thread).
    catalogue::refresh_in_background(move || ctx.request_repaint());
    let mut search: String = ui.data_mut(|data| data.get_temp(search_id).unwrap_or_default());
    let field = egui::TextEdit::singleline(&mut search).hint_text("Search fonts").desired_width(f32::INFINITY);
    if ui.add(field).changed() {
        ui.data_mut(|data| data.insert_temp(search_id, search.clone()));
    }
    let mut category: Option<Category> = ui.data_mut(|data| data.get_temp(category_id).unwrap_or_default());
    if category_filters(ui, &mut category) {
        ui.data_mut(|data| data.insert_temp(category_id, category));
    }
    let rows = cached_rows(ui, rows_id, search.trim(), category, project_fonts);
    let picked = list(ui, &rows, current, project_fonts);
    if let Some(family) = &picked {
        crate::prefs::note_recent_font(family);
        ui.data_mut(|data| data.remove::<String>(search_id));
    }
    picked
}

/// The category chips. Returns whether the choice changed.
fn category_filters(ui: &mut egui::Ui, category: &mut Option<Category>) -> bool {
    let mut is_changed = false;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (value, label) in CATEGORY_FILTERS {
            let is_selected = *category == value;
            let text = RichText::new(label).font(theme::regular(theme::UI_SM));
            if ui.add(egui::Button::selectable(is_selected, text)).clicked() && !is_selected {
                *category = value;
                is_changed = true;
            }
        }
    });
    is_changed
}

/// The rows for this search, rebuilt only when what they come from changed.
fn cached_rows(
    ui: &egui::Ui,
    id: egui::Id,
    search: &str,
    category: Option<Category>,
    project_fonts: &[ProjectFont],
) -> Arc<Vec<Row>> {
    let installed = fonts::system_families(ui.ctx());
    let recent = crate::prefs::get().recent_fonts;
    let catalogue = catalogue::catalogue();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (search, category, installed.map(<[_]>::len), catalogue.len(), &recent).hash(&mut hasher);
    for font in project_fonts {
        font.family.hash(&mut hasher);
    }
    let key = hasher.finish();
    let cached: Option<CachedRows> = ui.data(|data| data.get_temp(id));
    if let Some(cached) = cached.filter(|cached| cached.key == key) {
        return cached.rows;
    }
    let rows = Arc::new(build_rows(search, category, project_fonts, installed, &recent, &catalogue));
    ui.data_mut(|data| data.insert_temp(id, CachedRows { key, rows: Arc::clone(&rows) }));
    rows
}

fn build_rows(
    search: &str,
    category: Option<Category>,
    project_fonts: &[ProjectFont],
    installed: Option<&[fc_fonts::installed::InstalledFamily]>,
    recent: &[String],
    catalogue: &catalogue::Catalogue,
) -> Vec<Row> {
    let in_project = in_this_project(project_fonts);
    let query = Query { text: search, category, section: None, limit: MAX_LISTED };
    let found = fc_fonts::search::search(&query, &in_project, installed.unwrap_or(&[]), catalogue);
    let mut rows = Vec::new();
    let needle = search.to_lowercase();
    let recent_rows: Vec<Row> = recent
        .iter()
        .filter_map(|family| found.iter().find(|matched| matched.family.eq_ignore_ascii_case(family)))
        .filter(|matched| needle.is_empty() || matched.family.to_lowercase().contains(&needle))
        .map(family_row)
        .collect();
    if !recent_rows.is_empty() {
        rows.push(Row::Title("Recent"));
        rows.extend(recent_rows);
    }
    let sections = [
        (Section::Project, "In this project"),
        (Section::Installed, "Installed"),
        (Section::GoogleFonts, "Google Fonts"),
    ];
    for (section, title) in sections {
        rows.push(Row::Title(title));
        let before = rows.len();
        rows.extend(found.iter().filter(|matched| matched.section == section).map(family_row));
        if section == Section::Installed && installed.is_none() {
            rows.push(Row::Note("Looking for installed fonts…"));
        } else if rows.len() == before {
            rows.push(Row::Note("No font matches"));
        }
    }
    rows
}

/// The bundled families, then the project's own, as project fonts for the search.
// ponytail: the bundled families get stand-in project fonts (id 0, never saved) so one search lists them in the
// project section; a section argument for extra families in fc_fonts::search would remove the stand-ins.
fn in_this_project(project_fonts: &[ProjectFont]) -> Vec<ProjectFont> {
    let mut fonts: Vec<ProjectFont> = BUNDLED_FAMILIES
        .iter()
        .map(|family| ProjectFont {
            id: fc_core::ids::FontId(0),
            family: (*family).to_owned(),
            source: FontSource::System,
            weights: Vec::new(),
            faces: Vec::new(),
        })
        .collect();
    fonts.extend(project_fonts.iter().cloned());
    fonts
}

fn family_row(matched: &FontMatch) -> Row {
    let preview = match matched.section {
        Section::Project => Preview::Project,
        Section::Installed => Preview::Installed,
        Section::GoogleFonts => Preview::GoogleFonts,
    };
    Row::Family { family: matched.family.clone(), preview, category: matched.category }
}

/// The scrolling list; only the rows on screen are laid out. Returns the family clicked.
fn list(ui: &mut egui::Ui, rows: &[Row], current: &str, project_fonts: &[ProjectFont]) -> Option<String> {
    let mut picked = None;
    egui::ScrollArea::vertical().max_height(LIST_HEIGHT).auto_shrink([false, true]).show_rows(
        ui,
        ROW_HEIGHT,
        rows.len(),
        |ui, range| {
            for row in &rows[range] {
                if let Some(family) = row_ui(ui, row, current, project_fonts) {
                    picked = Some(family);
                }
            }
        },
    );
    picked
}

fn row_ui(ui: &mut egui::Ui, row: &Row, current: &str, project_fonts: &[ProjectFont]) -> Option<String> {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, ROW_HEIGHT), Sense::click());
    let left = egui::pos2(rect.left() + ROW_PADDING, rect.center().y);
    let painter = ui.painter();
    match row {
        Row::Title(title) => {
            painter.text(left, Align2::LEFT_CENTER, *title, theme::medium(theme::UI_XS), theme::text_secondary());
            None
        }
        Row::Note(note) => {
            painter.text(left, Align2::LEFT_CENTER, *note, theme::regular(theme::UI_SM), theme::text_secondary());
            None
        }
        Row::Family { family, preview, category } => {
            let is_current = family.eq_ignore_ascii_case(current);
            let palette = theme::palette();
            if is_current {
                painter.rect_filled(rect, theme::RADIUS_SM, palette.bg_pressed);
            } else if response.hovered() {
                painter.rect_filled(rect, theme::RADIUS_SM, palette.bg_hover);
            }
            let face = preview_face(ui.ctx(), family, *preview, project_fonts);
            let font = match face {
                Some(face) => FontId::new(PREVIEW_SIZE, face),
                None => theme::regular(PREVIEW_SIZE),
            };
            let right = egui::pos2(rect.right() - ROW_PADDING, rect.center().y);
            let mut text_clip = rect.shrink2(vec2(ROW_PADDING, 0.0));
            if let Some(category) = category {
                let small = theme::regular(theme::UI_XS);
                let shown = painter.text(right, Align2::RIGHT_CENTER, category.label(), small, theme::text_secondary());
                text_clip.max.x = shown.left() - ROW_PADDING;
            }
            painter.with_clip_rect(text_clip).text(left, Align2::LEFT_CENTER, family, font, theme::text_primary());
            if response.clicked() { Some(family.clone()) } else { None }
        }
    }
}

/// The face to write `family`'s name in, once loaded; `None`: the app font for now.
fn preview_face(
    ctx: &egui::Context,
    family: &str,
    preview: Preview,
    project_fonts: &[ProjectFont],
) -> Option<FontFamily> {
    match preview {
        Preview::Project => {
            let weight = fc_fonts::REGULAR;
            let typeface = Typeface { family: Some(family.to_owned()), weight, ..Default::default() };
            super::typefaces::resolve(ctx, project_fonts, Some(&typeface)).map(|faces| faces.regular)
        }
        Preview::Installed => previews::previews(ctx).lock().face(ctx, family, PreviewSource::Installed),
        Preview::GoogleFonts => previews::previews(ctx).lock().face(ctx, family, PreviewSource::GoogleFonts),
    }
}

/// The weights to offer for `family`: the bundled ones, the installed ones, the project font's copies and weights,
/// or Google's; else the CSS steps.
pub fn weights_of(ctx: &egui::Context, family: &str, project_fonts: &[ProjectFont]) -> Vec<u16> {
    if family.eq_ignore_ascii_case("Inter") {
        return vec![400, 500, 600, 700];
    }
    if family.eq_ignore_ascii_case("Geist") || family.eq_ignore_ascii_case("Geist Mono") {
        return vec![400, 500, 600];
    }
    let installed = fonts::system_families(ctx)
        .and_then(|families| families.iter().find(|found| found.family.eq_ignore_ascii_case(family)))
        .map(|found| fonts::weights(&found.styles));
    let google = catalogue::catalogue().find(family).map(|found| fonts::weights(&found.styles));
    let from_project = project_fonts.iter().find(|font| font.family.eq_ignore_ascii_case(family)).map(|font| {
        let mut weights = font.weights.clone();
        weights.extend(font.faces.iter().map(|face| face.weight));
        weights.sort_unstable();
        weights.dedup();
        weights
    });
    let mut weights = installed.or(google).or(from_project).unwrap_or_default();
    weights.retain(|weight| fc_core::typeface::check_weight(*weight).is_ok());
    if weights.is_empty() {
        return (1..=9).map(|step| step * 100).collect();
    }
    weights
}

#[cfg(test)]
mod tests {
    use super::*;

    fn families(rows: &[Row]) -> Vec<&str> {
        rows.iter()
            .filter_map(|row| match row {
                Row::Family { family, .. } => Some(family.as_str()),
                Row::Title(_) | Row::Note(_) => None,
            })
            .collect()
    }

    #[test]
    fn recent_families_come_first_then_the_project_installed_and_google_sections() {
        let catalogue = catalogue::catalogue();
        let installed = [fc_fonts::installed::InstalledFamily {
            family: "DejaVu Serif".into(),
            styles: vec![fc_fonts::Style::upright(400)],
        }];
        let recent = vec!["Lora".to_owned()];
        let rows = build_rows("", None, &[], Some(&installed), &recent, &catalogue);
        assert_eq!(rows[0], Row::Title("Recent"));
        assert_eq!(families(&rows)[..5], ["Lora", "Inter", "Geist", "Geist Mono", "DejaVu Serif"]);
        assert!(rows.contains(&Row::Title("Google Fonts")));
        assert!(families(&rows).len() > 1_900, "every Google family is listed");
    }

    #[test]
    fn a_search_with_no_match_says_so_in_each_section_and_waits_for_the_scan() {
        let catalogue = catalogue::catalogue();
        let rows = build_rows("zzqx no such font", None, &[], None, &[], &catalogue);
        assert!(families(&rows).is_empty());
        assert!(rows.contains(&Row::Note("Looking for installed fonts…")));
        assert!(rows.contains(&Row::Note("No font matches")));
    }

    #[test]
    fn the_category_filter_keeps_only_that_kind() {
        let catalogue = catalogue::catalogue();
        let rows = build_rows("", Some(Category::Mono), &[], Some(&[]), &[], &catalogue);
        let categories: Vec<Option<Category>> = rows
            .iter()
            .filter_map(|row| match row {
                Row::Family { category, .. } => Some(*category),
                Row::Title(_) | Row::Note(_) => None,
            })
            .collect();
        assert!(!categories.is_empty() && categories.iter().all(|category| *category == Some(Category::Mono)));
    }
}
