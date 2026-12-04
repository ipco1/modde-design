//! The font card (DR5.12): a project font with its family name, where it comes from, and one line of sample text
//! per weight, each written in that weight. The height follows the number of weights; the user sets the width.
//!
//! Faces load on the font library's worker (`swatch_font::fonts`) the first time a card on screen asks for them
//! at a readable size; until then the line is a skeleton. A face that can't load (not installed, over the font
//! budget) writes the sample in the app font and says why.
// ponytail: v3's "Screen tokens" card ("Fraunces 600 · 28 / title") is the model; this layout is my own.

use super::{Card, CardPaint, CardView, DoubleClick};
use crate::app::FrankApp;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{card_surface, Anchor, CARD_RADIUS, Geo, Line, card, radius, skeleton};
use crate::icons::Icon;
use crate::swatch_font::fonts::{self, Face, UploadTarget};
use crate::theme;
use eframe::egui::{self, FontFamily, FontId, epaint, vec2};
use fc_core::command::Command;
use fc_core::ids::FontId as ProjectFontId;
use fc_core::kinds::FontCommand;
use fc_core::kinds::font::{DEFAULT_SAMPLE, FontSample, FontSampleUpdate, weight_name};
use fc_core::project_info::{FontSource, ProjectFont, ProjectFontCreate};
use fc_core::{Id, Item, ItemKind, V2, v2};
use crate::i18n::tr;

/// Context menu and toolbar entries: a font card for the project's first font, or for an uploaded file.
pub const ADD: &[AddEntry] = &[
    AddEntry { label: "Font card", icon: Icon::TextAa, add: add_font_card },
    AddEntry { label: "Upload a font…", icon: Icon::UploadSimple, add: upload_font },
];

const PAD: f32 = 16.0;
/// The family name and source row (world units).
const HEADER_ROW: f32 = 20.0;
const NAME_FONT: f32 = 13.0;
const META_FONT: f32 = 11.0;
/// Each weight: its label row, then the sample row, then a gap (world units).
const LABEL_ROW: f32 = 16.0;
const SAMPLE_ROW: f32 = 36.0;
const SAMPLE_FONT: f32 = 24.0;
const WEIGHT_GAP: f32 = 8.0;
/// Height of the skeleton bar while a face loads, as a share of the sample row.
const SKELETON_SHARE: f32 = 0.6;
/// Weight shown when neither the card nor its project font lists one.
const REGULAR: u16 = 400;
/// Family a new font card uses when the project has no font yet (the app bundles it, so it always draws).
const DEFAULT_FAMILY: &str = "Inter";
const DEFAULT_WEIGHTS: [u16; 2] = [400, 600];
/// Height of the installed-fonts list in the inspector before it scrolls (points).
const FAMILY_LIST_HEIGHT: f32 = 200.0;

pub struct FontCard;

impl Card for FontCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Font(sample) = &view.item.kind else { return None };
        let geo = view.geo;
        let font = paint.ws.font(sample.font);
        let weights = shown_weights(sample, font);
        card(paint.painter, geo, card_surface());
        if geo.shows_text(META_FONT) {
            paint_header(paint, geo, font);
            match font {
                Some(font) => paint_weights(paint, geo, font, sample.sample_text(), &weights),
                None => paint_missing_font(paint, geo),
            }
        }
        let size = view.transform.size;
        let height = card_height(weights.len());
        if (height - size.y).abs() > 0.5 { Some(v2(size.x, height)) } else { None }
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::Act
    }

    /// Opens the inspector, where the font, the sample and the weights are chosen.
    fn act(&self, app: &mut FrankApp, _item: Id) {
        app.show_inspector = true;
    }

    fn is_size_editable(&self) -> bool {
        false
    }

    fn inspector_with_app(&self, ui: &mut egui::Ui, item: &Item, app: &mut FrankApp, edits: &mut Vec<Command>) {
        let ItemKind::Font(sample) = &item.kind else { return };
        let fonts = app.ws.project_info(app.current).fonts.clone();
        let font = fonts.iter().find(|font| font.id == sample.font);
        let update = || FontSampleUpdate { board: app.current, item: item.id, ..Default::default() };
        let mut push = |update: FontSampleUpdate| edits.push(Command::Font(FontCommand::Update(update)));

        if let Some(picked) = font_choice(ui, sample.font, &fonts) {
            push(FontSampleUpdate { font: Some(picked), ..update() });
        }
        let mut text = sample.sample.clone();
        let field = egui::TextEdit::multiline(&mut text).hint_text(DEFAULT_SAMPLE).desired_rows(2);
        if ui.add(field.desired_width(f32::INFINITY)).changed() {
            push(FontSampleUpdate { sample: Some(text), ..update() });
        }
        if let Some(font) = font
            && let Some(weights) = weight_choice(ui, sample, font)
        {
            push(FontSampleUpdate { weights: Some(weights), ..update() });
        }
        ui.add_space(8.0);
        add_font_fields(ui, app, item.id);
    }
}

/// Height of a card listing `weight_count` weights.
fn card_height(weight_count: usize) -> f32 {
    let rows = weight_count.max(1) as f32;
    PAD * 2.0 + HEADER_ROW + rows * (LABEL_ROW + SAMPLE_ROW + WEIGHT_GAP)
}

/// The weights a card shows: its own list, else its font's, else Regular.
fn shown_weights(sample: &FontSample, font: Option<&ProjectFont>) -> Vec<u16> {
    if !sample.weights.is_empty() {
        return sample.weights.clone();
    }
    match font {
        Some(font) if !font.weights.is_empty() => font.weights.clone(),
        _ => vec![REGULAR],
    }
}

/// "System", "Uploaded" or the library's name.
fn source_label(source: &FontSource) -> &str {
    match source {
        FontSource::System => "System",
        FontSource::Library { provider } => provider,
        FontSource::Uploaded { .. } => "Uploaded",
    }
}

/// The family name on the left and its source on the right.
fn paint_header(paint: &CardPaint<'_>, geo: &Geo, font: Option<&ProjectFont>) {
    let painter = paint.painter;
    let width = geo.size.x - PAD * 2.0;
    let middle = PAD + HEADER_ROW * 0.5;
    let family = font.map_or("Missing font", |font| font.family.as_str());
    let source = font.map_or("", |font| source_label(&font.source));
    let meta = Line { text: source, font: paint.fonts.regular(META_FONT), color: theme::text_secondary() };
    let meta_width = geo.line_mid(painter, meta, vec2(geo.size.x - PAD, middle), width * 0.5, Anchor::End);
    let name = Line { text: family, font: paint.fonts.strong(NAME_FONT), color: theme::text_primary() };
    geo.line_mid(painter, name, vec2(PAD, middle), width - meta_width - PAD, Anchor::Start);
}

fn paint_missing_font(paint: &CardPaint<'_>, geo: &Geo) {
    let text = "This font was removed from the project.";
    let line = Line { text, font: paint.fonts.regular(META_FONT), color: theme::text_secondary() };
    let middle = PAD + HEADER_ROW + LABEL_ROW * 0.5;
    geo.line_mid(paint.painter, line, vec2(PAD, middle), geo.size.x - PAD * 2.0, Anchor::Start);
}

/// What one weight line draws, owned so the font library's lock is released before painting.
enum ShownFace {
    Ready { family: FontFamily, weight: u16 },
    Loading,
    Missing(String),
}

fn shown_face(paint: &CardPaint<'_>, font: &ProjectFont, weight: u16) -> ShownFace {
    let ctx = paint.painter.ctx();
    let library = fonts::library(ctx);
    let mut library = library.lock();
    match library.face(ctx, font, weight) {
        Face::Ready { family, weight } => ShownFace::Ready { family, weight },
        Face::Loading => ShownFace::Loading,
        Face::Missing(reason) => ShownFace::Missing(reason.to_owned()),
    }
}

/// One label line ("Bold · 700") and one sample line per weight.
fn paint_weights(paint: &mut CardPaint<'_>, geo: &Geo, font: &ProjectFont, text: &str, weights: &[u16]) {
    let width = geo.size.x - PAD * 2.0;
    let shows_sample = geo.shows_text(SAMPLE_FONT);
    for (row, weight) in weights.iter().enumerate() {
        let top = PAD + HEADER_ROW + row as f32 * (LABEL_ROW + SAMPLE_ROW + WEIGHT_GAP) + WEIGHT_GAP;
        // Small on screen: the label only, and no face is loaded for it.
        let face = if shows_sample { shown_face(paint, font, *weight) } else { ShownFace::Loading };
        let label = weight_label(*weight, &face);
        let label_line = Line { text: &label, font: paint.fonts.regular(META_FONT), color: theme::text_secondary() };
        geo.line_mid(paint.painter, label_line, vec2(PAD, top + LABEL_ROW * 0.5), width, Anchor::Start);
        if !shows_sample {
            continue;
        }
        let sample_middle = top + LABEL_ROW + SAMPLE_ROW * 0.5;
        match face {
            ShownFace::Ready { family, .. } => {
                paint_sample(paint, geo, text, FontId::new(SAMPLE_FONT, family), sample_middle, width)
            }
            ShownFace::Loading => {
                let bar_height = SAMPLE_ROW * SKELETON_SHARE;
                let min = vec2(PAD, sample_middle - bar_height * 0.5);
                geo.fill(paint.painter, min, vec2(width, bar_height), radius(4.0 * geo.scale), skeleton());
                paint.is_loading = true;
            }
            ShownFace::Missing(_) => {
                paint_sample(paint, geo, text, FontId::proportional(SAMPLE_FONT), sample_middle, width)
            }
        }
    }
}

/// "Bold · 700", the nearest weight found when it differs, or why the face can't be drawn.
fn weight_label(weight: u16, face: &ShownFace) -> String {
    let asked = format!("{} · {weight}", weight_name(weight));
    match face {
        ShownFace::Ready { weight: found, .. } if *found != weight => format!("{asked} (nearest: {found})"),
        ShownFace::Ready { .. } | ShownFace::Loading => asked,
        ShownFace::Missing(reason) => format!("{asked} · {reason}"),
    }
}

fn paint_sample(paint: &CardPaint<'_>, geo: &Geo, text: &str, font: FontId, middle: f32, width: f32) {
    let galley = geo.galley(paint.painter, text, font, theme::text_primary(), width);
    let height = galley.size().y / geo.scale;
    let shape = epaint::TextShape::new(geo.at(vec2(PAD, middle - height * 0.5)), galley, theme::text_primary());
    paint.painter.add(shape.with_angle(geo.rotation));
}

// ------------------------------------------------------------------ inspector

fn font_label(font: &ProjectFont) -> String {
    format!("{} · {}", font.family, source_label(&font.source))
}

fn font_choice(ui: &mut egui::Ui, current: ProjectFontId, fonts: &[ProjectFont]) -> Option<ProjectFontId> {
    let mut picked = current;
    let shown = fonts.iter().find(|font| font.id == current).map_or("Missing font".to_owned(), font_label);
    egui::ComboBox::from_id_salt("font-card-font").selected_text(shown).width(f32::INFINITY).show_ui(ui, |ui| {
        for font in fonts {
            ui.selectable_value(&mut picked, font.id, font_label(font));
        }
    });
    if picked == current { None } else { Some(picked) }
}

/// A checkbox per weight the font has (installed weights, the project font's and the card's). Returns the new
/// list when one was toggled. The last weight can't be unchecked: an empty list means "every weight".
fn weight_choice(ui: &mut egui::Ui, sample: &FontSample, font: &ProjectFont) -> Option<Vec<u16>> {
    let shown = shown_weights(sample, Some(font));
    let mut available = shown.clone();
    available.extend(&font.weights);
    if font.source == FontSource::System
        && let Some(families) = fonts::system_families(ui.ctx())
        && let Some(installed) = families.iter().find(|family| family.family == font.family)
    {
        available.extend(fonts::weights(&installed.styles));
    }
    available.sort_unstable();
    available.dedup();
    let mut picked = None;
    ui.label(tr("Weights"));
    ui.horizontal_wrapped(|ui| {
        for weight in available {
            let mut is_shown = shown.contains(&weight);
            let is_last = is_shown && shown.len() == 1;
            let label = format!("{} {weight}", weight_name(weight));
            let response = ui.add_enabled(!is_last, egui::Checkbox::new(&mut is_shown, label));
            if response.changed() {
                let mut weights: Vec<u16> = shown.iter().copied().filter(|shown| *shown != weight).collect();
                if is_shown {
                    weights.push(weight);
                }
                picked = Some(weights);
            }
        }
    });
    picked
}

/// "Use an installed font", "Use a Google font" (filtered lists) and "Upload a font file…", each pointing this
/// card at the new font. A Google font downloads on first use and `swatch_font::carry` copies it into the project.
fn add_font_fields(ui: &mut egui::Ui, app: &mut FrankApp, item: Id) {
    ui.collapsing("Use an installed font", |ui| {
        let Some(families) = fonts::system_families(ui.ctx()) else {
            ui.label(egui::RichText::new(tr("Looking for installed fonts…")).color(theme::text_secondary()));
            return;
        };
        let needle = filter_field(ui, "font-card-filter");
        let matching: Vec<_> = families.iter().filter(|family| family.family.to_lowercase().contains(&needle)).collect();
        let names: Vec<&str> = matching.iter().map(|family| family.family.as_str()).collect();
        if let Some(index) = family_list(ui, &names) {
            let family = matching[index];
            let installed = fonts::weights(&family.styles);
            let mut weights: Vec<u16> =
                installed.iter().copied().filter(|weight| DEFAULT_WEIGHTS.contains(weight)).collect();
            if weights.is_empty() {
                weights = installed.into_iter().take(1).collect();
            }
            let source = FontSource::System;
            let create = ProjectFontCreate { project: app.current, family: family.family.clone(), source, weights };
            fonts::show_new_font(app, create, item);
        }
    });
    ui.collapsing("Use a Google font", |ui| {
        let needle = filter_field(ui, "font-card-google-filter");
        let catalogue = fc_fonts::catalogue::catalogue();
        let mut matching: Vec<_> =
            catalogue.families().iter().filter(|family| family.family.to_lowercase().contains(&needle)).collect();
        matching.sort_by_key(|family| family.popularity);
        let names: Vec<&str> = matching.iter().map(|family| family.family.as_str()).collect();
        if let Some(index) = family_list(ui, &names) {
            let family = matching[index];
            let mut weights: Vec<u16> =
                DEFAULT_WEIGHTS.iter().map(|weight| family.nearest(fc_fonts::Style::upright(*weight)).weight).collect();
            weights.dedup();
            let source = FontSource::google_fonts();
            let create = ProjectFontCreate { project: app.current, family: family.family.clone(), source, weights };
            fonts::show_new_font(app, create, item);
        }
    });
    if ui.button(tr("Upload a font file…")).clicked() {
        fonts::upload_dialog(app, UploadTarget::Card { item });
    }
}

/// A search field whose text lives in egui's memory under `id`. Returns it in lower case.
fn filter_field(ui: &mut egui::Ui, id: &str) -> String {
    let filter_id = ui.make_persistent_id(id);
    let mut filter = ui.data(|data| data.get_temp::<String>(filter_id)).unwrap_or_default();
    let field = egui::TextEdit::singleline(&mut filter).hint_text(tr("Search fonts")).desired_width(f32::INFINITY);
    if ui.add(field).changed() {
        ui.data_mut(|data| data.insert_temp(filter_id, filter.clone()));
    }
    filter.to_lowercase()
}

/// A scrolling list of family names; only the rows on screen are laid out. Returns the index clicked.
fn family_list(ui: &mut egui::Ui, names: &[&str]) -> Option<usize> {
    let mut picked = None;
    let row_height = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical().max_height(FAMILY_LIST_HEIGHT).show_rows(ui, row_height, names.len(), |ui, rows| {
        for index in rows {
            if ui.selectable_label(false, names[index]).clicked() {
                picked = Some(index);
            }
        }
    });
    picked
}

// ------------------------------------------------------------------ create

/// A font card at `at` for the project's first font, or for the bundled Inter when the project has none.
fn add_font_card(app: &mut FrankApp, at: V2) {
    let first = app.ws.project_info(app.current).fonts.first().map(|font| font.id);
    match first {
        Some(font) => fonts::add_card(app, font, at),
        None => {
            let create = ProjectFontCreate {
                project: app.current,
                family: DEFAULT_FAMILY.to_owned(),
                source: FontSource::System,
                weights: DEFAULT_WEIGHTS.to_vec(),
            };
            fonts::add_font_and_card(app, create, at);
        }
    }
}

fn upload_font(app: &mut FrankApp, at: V2) {
    fonts::upload_dialog(app, UploadTarget::NewCard { at });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project_font(weights: Vec<u16>) -> ProjectFont {
        let source = FontSource::System;
        ProjectFont { id: ProjectFontId(1), family: "Inter".into(), source, weights, faces: Vec::new() }
    }

    #[test]
    fn a_card_shows_its_own_weights_else_its_fonts_else_regular() {
        let mut sample = FontSample { font: ProjectFontId(1), sample: String::new(), weights: vec![700] };
        assert_eq!(shown_weights(&sample, Some(&project_font(vec![400, 600]))), [700]);
        sample.weights.clear();
        assert_eq!(shown_weights(&sample, Some(&project_font(vec![400, 600]))), [400, 600]);
        assert_eq!(shown_weights(&sample, Some(&project_font(Vec::new()))), [REGULAR]);
        assert_eq!(shown_weights(&sample, None), [REGULAR]);
    }

    #[test]
    fn a_font_card_in_a_project_without_fonts_adds_inter_first() {
        let dir = std::env::temp_dir().join(format!("fc-font-card-test-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let had_fonts = !app.ws.project_info(app.current).fonts.is_empty();
        add_font_card(&mut app, v2(0.0, 0.0));
        let item = app.sel.single().and_then(|id| app.doc.item(id)).expect("the new card is selected");
        let ItemKind::Font(sample) = &item.kind else { panic!("not a font card") };
        let font = app.ws.font(sample.font).expect("the card shows a project font");
        if !had_fonts {
            assert_eq!(font.family, DEFAULT_FAMILY);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_card_grows_by_one_row_per_weight() {
        let row = LABEL_ROW + SAMPLE_ROW + WEIGHT_GAP;
        assert_eq!(card_height(2) - card_height(1), row);
        assert_eq!(card_height(0), card_height(1));
    }

    #[test]
    fn a_weight_label_names_the_nearest_weight_or_why_it_is_missing() {
        let ready = ShownFace::Ready { family: FontFamily::Proportional, weight: 600 };
        assert_eq!(weight_label(700, &ready), "Bold · 700 (nearest: 600)");
        assert_eq!(weight_label(400, &ShownFace::Loading), "Regular · 400");
        let missing = ShownFace::Missing("not installed on this computer".into());
        assert_eq!(weight_label(400, &missing), "Regular · 400 · not installed on this computer");
    }
}
