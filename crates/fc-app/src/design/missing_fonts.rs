//! The Assets tab's missing fonts (E7.5): the families the board's texts and the project's text styles ask for that
//! the font loader couldn't find (not installed, not on Google Fonts, not copied into the project). Each has a
//! font picker that replaces it across the board in one step (`variables_replace_font`, `VariablesCommand::ReplaceFont`).
//!
//! `design_check` reports the same fonts to an agent (`missing_font`). Drawn in the app font until replaced.

use crate::app::FrankApp;
use crate::canvas;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, RichText, Sense, Ui, vec2};
use fc_core::project_info::ProjectFont;
use fc_core::variables::{FontReplace, TextStyle, VariablesCommand};
use fc_core::{Command, Item, ItemKind};
use fc_fonts::Style;
use std::collections::BTreeMap;

/// Height of a row (screen points).
const ROW_HEIGHT: f32 = 32.0;
/// Width of the "Replace with…" picker (screen points).
const PICKER_WIDTH: f32 = 112.0;

/// A family some text or style asks for, with how many do and the style to probe the loader with.
#[derive(Clone, Debug, PartialEq)]
struct Wanted {
    family: String,
    texts: usize,
    styles: usize,
    probe: Style,
}

pub fn assets_section(app: &mut FrankApp, ui: &mut Ui, query: &str) {
    let project = app.ws.project_info(app.current);
    let (fonts, text_styles) = (project.fonts.clone(), project.text_styles.clone());
    let missing: Vec<(Wanted, String)> = wanted_families(&app.doc.items, &text_styles)
        .into_iter()
        .filter(|wanted| query.is_empty() || wanted.family.to_lowercase().contains(query))
        .filter_map(|wanted| {
            let reason = super::typefaces::missing_reason(ui.ctx(), &fonts, &wanted.family, wanted.probe)?;
            Some((wanted, reason))
        })
        .collect();
    if missing.is_empty() {
        return;
    }
    widgets::section_header(ui, &format!("Missing fonts · {}", missing.len()), None);
    let mut replacement = None;
    for (wanted, reason) in &missing {
        if let Some(to) = row(ui, wanted, reason, &fonts) {
            replacement = Some(FontReplace { board: app.current, from: wanted.family.clone(), to });
        }
    }
    if let Some(replace) = replacement {
        canvas::emit(app, Command::Variables(VariablesCommand::ReplaceFont(replace)));
    }
}

/// One missing family: a warning, its name and what uses it, and the picker to replace it with.
fn row(ui: &mut Ui, wanted: &Wanted, reason: &str, fonts: &[ProjectFont]) -> Option<String> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.set_min_height(ROW_HEIGHT);
        let (icon_rect, _) = ui.allocate_exact_size(vec2(theme::ICON_SIZE, theme::ICON_SIZE), Sense::hover());
        icons::paint(ui.painter(), icon_rect, Icon::Warning, theme::warning());
        let used = used_by(wanted);
        let name = RichText::new(format!("{} · {used}", wanted.family)).font(theme::regular(theme::UI_SM));
        let width = (ui.available_width() - PICKER_WIDTH - ui.spacing().item_spacing.x).max(40.0);
        ui.add_sized([width, ROW_HEIGHT], egui::Label::new(name.color(theme::text_primary())).truncate())
            .on_hover_text(format!("Not found: {reason}. It is drawn in Inter until replaced."));
        picked = super::font_picker::show(ui, ("fc-missing-font", &wanted.family), "Replace with…", fonts, PICKER_WIDTH);
    });
    picked
}

/// "3 texts", "1 text · 2 styles".
fn used_by(wanted: &Wanted) -> String {
    let plural = |count: usize, noun: &str| if count == 1 { format!("1 {noun}") } else { format!("{count} {noun}s") };
    let mut parts = Vec::new();
    if wanted.texts > 0 {
        parts.push(plural(wanted.texts, "text"));
    }
    if wanted.styles > 0 {
        parts.push(plural(wanted.styles, "style"));
    }
    parts.join(" · ")
}

/// Every family not bundled that the texts of `items` and the `text_styles` name, with how many of each. Sorted by
/// name (case-insensitively); the probe style is the first one found.
fn wanted_families(items: &[Item], text_styles: &[TextStyle]) -> Vec<Wanted> {
    let mut by_name: BTreeMap<String, Wanted> = BTreeMap::new();
    let mut want = |family: &str, style: Style, is_text: bool| {
        let family = family.trim();
        if family.is_empty() || family.starts_with('$') || fc_fonts::usage::is_bundled(family) {
            return;
        }
        let entry = by_name.entry(family.to_lowercase()).or_insert_with(|| Wanted {
            family: family.to_owned(),
            texts: 0,
            styles: 0,
            probe: style,
        });
        if is_text {
            entry.texts += 1;
        } else {
            entry.styles += 1;
        }
    };
    for item in items {
        let ItemKind::Text { text, .. } = &item.kind else { continue };
        let Some(typeface) = &item.typeface else { continue };
        let style = Style::new(typeface.weight, typeface.typography.is_italic);
        if let Some(family) = &typeface.family {
            want(family, style, true);
        }
        // Words set in another family (E12.1) count as uses of that family.
        for family in fc_core::richtext::span_families_of(text) {
            want(&family, style, true);
        }
    }
    for style in text_styles {
        if let Some(family) = &style.font_family {
            want(family, Style::upright(style.font_weight), false);
        }
    }
    by_name.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::typeface::Typeface;
    use fc_core::{Item, v2};

    fn text(id: u64, family: Option<&str>) -> Item {
        let kind = ItemKind::Text { text: "x".into(), font_size: 14.0 };
        let mut item = Item::new(id, "t".into(), kind, fc_core::Transform::new(v2(0.0, 0.0), v2(10.0, 10.0)));
        item.typeface = Some(Typeface { family: family.map(str::to_owned), weight: 500, ..Default::default() });
        item
    }

    fn style(name: &str, family: &str) -> TextStyle {
        TextStyle {
            name: name.into(),
            font_family: Some(family.into()),
            font_weight: 400,
            font_size: 14.0,
            line_height: None,
            letter_spacing: None,
        }
    }

    #[test]
    fn families_are_counted_by_texts_and_styles_and_bundled_ones_are_left_out() {
        let items = [text(1, Some("Fraunces")), text(2, Some("fraunces")), text(3, Some("Geist")), text(4, None)];
        let styles = [style("quote", "Fraunces"), style("code", "Geist Mono"), style("other", "Lora")];
        let wanted = wanted_families(&items, &styles);
        let names: Vec<&str> = wanted.iter().map(|wanted| wanted.family.as_str()).collect();
        assert_eq!(names, vec!["Fraunces", "Lora"]);
        assert_eq!((wanted[0].texts, wanted[0].styles), (2, 1));
        assert_eq!(wanted[0].probe, Style::new(500, false), "the first text's style");
        assert_eq!(used_by(&wanted[0]), "2 texts · 1 style");
        assert_eq!(used_by(&wanted[1]), "1 style");
    }
}
