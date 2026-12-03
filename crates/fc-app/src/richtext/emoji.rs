//! Emoji in rich text (DR6.9): search by name or shortcode for the `:` popup, and the picker with categories,
//! search and skin tone. Emoji are content here (what people write), so the chrome rule against emoji icons
//! doesn't apply to them.
//!
//! Only emoji the app's fonts draw as one glyph are offered (egui's fallback emoji font is monochrome and has no
//! sequences), worked out once per run. The text inserted is the full Unicode emoji, skin tone included, so other
//! apps show it in colour.

use crate::theme;
use eframe::egui::{self, FontId, Sense, Vec2, vec2};
use emojis::{Emoji, Group, SkinTone};
use std::sync::{Arc, OnceLock};
use crate::widgets::TooltipExt;

/// Search results the `:` popup lists.
pub const MAX_RESULTS: usize = 8;
/// Emoji per row in the picker grid.
const GRID_COLUMNS: usize = 8;
/// Side of one emoji cell in the picker (screen points, 4 px grid).
const CELL_SIDE: f32 = 32.0;
/// Emoji size inside a cell.
const EMOJI_SIZE: f32 = 20.0;
/// Rows of the grid visible before it scrolls.
const VISIBLE_ROWS: f32 = 6.0;
/// Side of a skin tone swatch.
const TONE_SIDE: f32 = 16.0;

/// The picker's categories, in order, with their tab labels.
pub const GROUPS: [(Group, &str); 9] = [
    (Group::SmileysAndEmotion, "Smileys"),
    (Group::PeopleAndBody, "People"),
    (Group::AnimalsAndNature, "Nature"),
    (Group::FoodAndDrink, "Food"),
    (Group::TravelAndPlaces, "Travel"),
    (Group::Activities, "Activities"),
    (Group::Objects, "Objects"),
    (Group::Symbols, "Symbols"),
    (Group::Flags, "Flags"),
];

/// The skin tones offered, with the swatch each shows (Unicode's Fitzpatrick modifiers; Default is the yellow).
/// The swatches are content (the skin colours they stand for), so they stay the same in both themes.
pub const SKIN_TONES: [(SkinTone, egui::Color32); 6] = [
    (SkinTone::Default, egui::Color32::from_rgb(0xFF, 0xCC, 0x22)),
    (SkinTone::Light, egui::Color32::from_rgb(0xF7, 0xD7, 0xC4)),
    (SkinTone::MediumLight, egui::Color32::from_rgb(0xD8, 0xB0, 0x94)),
    (SkinTone::Medium, egui::Color32::from_rgb(0xBB, 0x86, 0x6B)),
    (SkinTone::MediumDark, egui::Color32::from_rgb(0x9E, 0x5E, 0x40)),
    (SkinTone::Dark, egui::Color32::from_rgb(0x5C, 0x3D, 0x2E)),
];

/// What the picker remembers between frames: the open category and the chosen skin tone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PickerState {
    /// Index into [`GROUPS`].
    pub group: usize,
    /// Index into [`SKIN_TONES`].
    pub tone: usize,
}

/// One emoji with its lowercase search words.
struct Entry {
    emoji: &'static Emoji,
    name: String,
    /// Shortcodes, space-separated.
    keywords: String,
}

/// The drawable emoji, built once.
struct Catalog {
    entries: Vec<Entry>,
}

static CATALOG: OnceLock<Arc<Catalog>> = OnceLock::new();

fn catalog(ctx: &egui::Context) -> Arc<Catalog> {
    CATALOG.get_or_init(|| Arc::new(build_catalog(ctx))).clone()
}

fn build_catalog(ctx: &egui::Context) -> Catalog {
    let font = FontId::proportional(EMOJI_SIZE);
    let entries = ctx.fonts_mut(|fonts| {
        emojis::iter()
            .filter(|emoji| is_single_glyph(emoji.as_str()) && fonts.has_glyphs(&font, base_glyph(emoji.as_str())))
            .map(|emoji| Entry {
                emoji,
                name: emoji.name().to_lowercase(),
                keywords: emoji.shortcodes().collect::<Vec<_>>().join(" ").replace('_', " "),
            })
            .collect()
    });
    Catalog { entries }
}

/// The emoji without its presentation selector (U+FE0F), which fonts don't draw.
fn base_glyph(emoji: &str) -> &str {
    emoji.trim_end_matches('\u{FE0F}')
}

/// One code point, apart from a presentation selector: sequences (flags, families, joined emoji) need a colour
/// font with ligatures, which egui doesn't have.
fn is_single_glyph(emoji: &str) -> bool {
    base_glyph(emoji).chars().count() == 1
}

/// The emoji's text with `tone` applied when it has skin tones.
pub fn with_tone(emoji: &'static Emoji, tone: SkinTone) -> &'static str {
    emoji.with_skin_tone(tone).unwrap_or(emoji).as_str()
}

/// The emoji whose name or shortcode matches `query`, best first, at most `limit`.
pub fn search(ctx: &egui::Context, query: &str, limit: usize) -> Vec<&'static Emoji> {
    let query = query.trim().to_lowercase().replace('_', " ");
    let catalog = catalog(ctx);
    let mut ranked: Vec<(usize, &'static Emoji)> =
        catalog.entries.iter().filter_map(|entry| rank(&query, entry).map(|rank| (rank, entry.emoji))).collect();
    ranked.sort_by_key(|(rank, _)| *rank);
    ranked.into_iter().take(limit).map(|(_, emoji)| emoji).collect()
}

/// 0 when the name starts with the query, 1 when a word of it or a shortcode does, 2 when it is anywhere in them.
fn rank(query: &str, entry: &Entry) -> Option<usize> {
    if query.is_empty() || entry.name.starts_with(query) {
        return Some(0);
    }
    let mut words = entry.name.split_whitespace().chain(entry.keywords.split_whitespace());
    if words.any(|word| word.starts_with(query)) {
        return Some(1);
    }
    if entry.name.contains(query) || entry.keywords.contains(query) {
        return Some(2);
    }
    None
}

/// The picker: category tabs, skin tones, then a grid of the category (or of the search results while `query` is
/// not empty). Returns the emoji clicked, with the skin tone applied.
pub fn picker(ui: &mut egui::Ui, state: &mut PickerState, query: &str) -> Option<&'static str> {
    let ctx = ui.ctx().clone();
    let is_searching = !query.trim().is_empty();
    if !is_searching {
        group_tabs(ui, state);
    }
    tone_row(ui, state);
    let shown: Vec<&'static Emoji> = if is_searching {
        search(&ctx, query, usize::MAX)
    } else {
        let group = GROUPS[state.group.min(GROUPS.len() - 1)].0;
        catalog(&ctx).entries.iter().map(|entry| entry.emoji).filter(|emoji| emoji.group() == group).collect()
    };
    if shown.is_empty() {
        let hint = egui::RichText::new("No emoji match").font(theme::regular(theme::UI_SM));
        ui.label(hint.color(theme::text_secondary()));
        return None;
    }
    let tone = SKIN_TONES[state.tone.min(SKIN_TONES.len() - 1)].0;
    grid(ui, &shown, tone)
}

fn group_tabs(ui: &mut egui::Ui, state: &mut PickerState) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for (index, (_, label)) in GROUPS.iter().enumerate() {
            if group_tab(ui, label, state.group == index).clicked() {
                state.group = index;
            }
        }
    });
}

/// Height and inset of a category tab.
const TAB_HEIGHT: f32 = 24.0;
const TAB_PADDING_X: f32 = 8.0;

/// A category tab, as the kit's `Tabs` (grey pill and semibold when active), small enough to wrap in the popup.
fn group_tab(ui: &mut egui::Ui, label: &str, is_active: bool) -> egui::Response {
    let font = if is_active { theme::semibold(theme::UI_SM) } else { theme::regular(theme::UI_SM) };
    let color = if is_active { theme::text_primary() } else { theme::text_secondary() };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let size = vec2(galley.size().x + TAB_PADDING_X * 2.0, TAB_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, is_active, label));
    if is_active || response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

fn tone_row(ui: &mut egui::Ui, state: &mut PickerState) {
    ui.horizontal(|ui| {
        let title = egui::RichText::new("Skin tone").font(theme::regular(theme::UI_SM));
        ui.label(title.color(theme::text_secondary()));
        for (index, (_, swatch)) in SKIN_TONES.iter().enumerate() {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(TONE_SIDE), Sense::click());
            ui.painter().circle_filled(rect.center(), TONE_SIDE * 0.5, *swatch);
            if state.tone == index {
                ui.painter().circle_stroke(rect.center(), TONE_SIDE * 0.5 + 2.0, (2.0, theme::accent()));
            }
            if response.clicked() {
                state.tone = index;
            }
        }
    });
}

/// The emoji in rows of [`GRID_COLUMNS`]; only the rows in view are laid out.
fn grid(ui: &mut egui::Ui, shown: &[&'static Emoji], tone: SkinTone) -> Option<&'static str> {
    let row_count = shown.len().div_ceil(GRID_COLUMNS);
    let mut picked = None;
    egui::ScrollArea::vertical()
        .id_salt("fc-emoji-grid")
        .max_height(CELL_SIDE * VISIBLE_ROWS)
        .show_rows(ui, CELL_SIDE, row_count, |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let start = row * GRID_COLUMNS;
                    let end = (start + GRID_COLUMNS).min(shown.len());
                    for emoji in &shown[start..end] {
                        if emoji_cell(ui, emoji).clicked() {
                            picked = Some(with_tone(emoji, tone));
                        }
                    }
                });
            }
        });
    picked
}

fn emoji_cell(ui: &mut egui::Ui, emoji: &'static Emoji) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(CELL_SIDE), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let font = FontId::proportional(EMOJI_SIZE);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        base_glyph(emoji.as_str()),
        font,
        theme::text_primary(),
    );
    // egui's tooltip: the rich-text module only uses `theme` (the `richtext` example builds it alone).
    response.tooltip(emoji.name())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(emoji: &'static str) -> Entry {
        let emoji = emojis::get(emoji).unwrap();
        Entry {
            emoji,
            name: emoji.name().to_lowercase(),
            keywords: emoji.shortcodes().collect::<Vec<_>>().join(" ").replace('_', " "),
        }
    }

    #[test]
    fn a_name_that_starts_with_the_query_ranks_before_a_word_match() {
        let ghost = entry("👻");
        assert_eq!(rank("gho", &ghost), Some(0));
        let jack = entry("🎃");
        assert_eq!(rank("lantern", &jack), Some(1), "jack-o-lantern has the word in its name");
        assert_eq!(rank("zzz-nothing", &jack), None);
    }

    #[test]
    fn a_skin_tone_is_applied_only_to_emoji_that_have_them() {
        let wave = emojis::get("👋").unwrap();
        assert_eq!(with_tone(wave, SkinTone::Dark), "👋🏿");
        let ghost = emojis::get("👻").unwrap();
        assert_eq!(with_tone(ghost, SkinTone::Dark), "👻");
    }

    #[test]
    fn sequences_and_flags_are_not_single_glyphs() {
        assert!(is_single_glyph("👻"));
        assert!(is_single_glyph("❤\u{FE0F}"));
        assert!(!is_single_glyph("🇫🇷"));
        assert!(!is_single_glyph("👩‍💻"));
    }
}
