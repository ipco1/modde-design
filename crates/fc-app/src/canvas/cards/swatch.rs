//! The swatch card (DR5.11): a project colour shown as a Classic card (colour block, name, value), a Spec card
//! (block, name, the value in every format) or a Chip (a pill). The card's height follows its style and format
//! (`fc_core::kinds::swatch::card_height`); the user sets the width.
//!
//! The colour lives in the project (`ProjectInfo::colors`), so the inspector's name and value edit the project
//! colour (`project_color_update`) and every swatch that shows it changes. Format, style and which colour the card
//! shows are the card's own (`swatch_update`).
// ponytail: v3 draws swatches as a colour block with the name and HEX under it; Spec and Chip follow Storyflow's
// names with a look of my own. A translucent colour draws over white, without a checkerboard.

use super::{Card, CardPaint, CardView, DoubleClick};
use crate::app::FrankApp;
use crate::canvas::menu::AddEntry;
use crate::canvas::paint::{Anchor, CARD_RADIUS, Geo, Line, MUTED, SKELETON, card, card_shadow, radius, radius_top};
use crate::icons::Icon;
use crate::swatch_font::eyedropper;
use crate::theme;
use eframe::egui::{self, Color32, Vec2, vec2};
use fc_core::color::Color16;
use fc_core::color::names::readable_name;
use fc_core::color::palette::{PALETTE, PaletteColor, PaletteGroup, Theme};
use fc_core::command::Command;
use fc_core::ids::ColorId;
use fc_core::kinds::SwatchCommand;
use fc_core::kinds::swatch::{
    CARD_PADDING, CHIP_HEIGHT, CLASSIC_BLOCK_RATIO, ColorFormat, NAME_ROW, NewSwatch, SPEC_BLOCK_RATIO, SwatchCreate,
    SwatchStyle, SwatchUpdate, VALUE_ROW, card_height, value_text,
};
use fc_core::project_info::{ProjectColor, ProjectColorUpdate, ProjectCommand};
use fc_core::{Id, Item, ItemKind, Rgba, V2, v2};

/// Context menu and toolbar entry: a new swatch at the point.
pub const ADD: &[AddEntry] = &[AddEntry { label: "Swatch", icon: Icon::Palette, add: add_swatch }];

const NAME_FONT: f32 = 13.0;
const VALUE_FONT: f32 = 11.0;
/// Chip: the colour dot and the gap after it (world units).
const CHIP_DOT: f32 = 24.0;
const CHIP_INSET: f32 = 8.0;
const CHIP_TEXT_GAP: f32 = 8.0;
/// Spec: width of the format label column (world units).
const SPEC_LABEL_COLUMN: f32 = 40.0;
/// Chip: most of the text width the name keeps when a value shares the line.
const CHIP_NAME_SHARE: f32 = 0.45;
/// Width of the HEX field in the inspector (points).
const HEX_FIELD_WIDTH: f32 = 96.0;
/// Fill of a swatch whose project colour was deleted.
const MISSING_FILL: Color32 = SKELETON;

pub struct SwatchCard;

impl Card for SwatchCard {
    fn paint(&self, paint: &mut CardPaint<'_>, view: &CardView<'_>) -> Option<V2> {
        let ItemKind::Swatch(swatch) = &view.item.kind else { return None };
        let shown = Shown::of(paint.ws.color(swatch.color));
        match swatch.style {
            SwatchStyle::Classic => paint_classic(paint, view.geo, &shown, swatch.format),
            SwatchStyle::Spec => paint_spec(paint, view.geo, &shown),
            SwatchStyle::Chip => paint_chip(paint, view.geo, &shown, swatch.format),
        }
        let size = view.transform.size;
        let height = card_height(swatch.style, swatch.format, size.x);
        if (height - size.y).abs() > 0.5 { Some(v2(size.x, height)) } else { None }
    }

    fn outline_radius(&self) -> f32 {
        CARD_RADIUS
    }

    fn double_click(&self, _item: &Item, _local: V2, _size: V2) -> DoubleClick {
        DoubleClick::Act
    }

    /// Opens the inspector, where the colour is picked and named.
    fn act(&self, app: &mut FrankApp, _item: Id) {
        app.show_inspector = true;
    }

    fn is_size_editable(&self) -> bool {
        false
    }

    fn inspector_with_app(&self, ui: &mut egui::Ui, item: &Item, app: &mut FrankApp, edits: &mut Vec<Command>) {
        let ItemKind::Swatch(swatch) = &item.kind else { return };
        let colors = app.ws.project_info(app.current).colors.clone();
        match colors.iter().find(|color| color.id == swatch.color) {
            Some(color) => color_fields(ui, item.id, color, edits),
            None => {
                ui.label(egui::RichText::new("This colour was deleted from the project.").color(theme::text_secondary()));
            }
        }
        ui.add_space(8.0);
        let update = || SwatchUpdate { board: app.current, item: item.id, ..Default::default() };
        let mut push = |update: SwatchUpdate| edits.push(Command::Swatch(SwatchCommand::Update(update)));
        egui::Grid::new("swatch-card").num_columns(2).spacing([8.0, 8.0]).show(ui, |ui| {
            ui.label("Shows");
            if let Some(color) = colour_choice(ui, swatch.color, &colors) {
                push(SwatchUpdate { color: Some(color), ..update() });
            }
            ui.end_row();
            ui.label("Value");
            if let Some(format) = format_choice(ui, swatch.format) {
                push(SwatchUpdate { format: Some(format), ..update() });
            }
            ui.end_row();
            ui.label("Card");
            if let Some(style) = style_choice(ui, swatch.style) {
                push(SwatchUpdate { style: Some(style), ..update() });
            }
            ui.end_row();
        });
    }
}

/// What a swatch shows of its project colour.
struct Shown<'a> {
    value: Option<Color16>,
    name: &'a str,
}

impl<'a> Shown<'a> {
    fn of(color: Option<&'a ProjectColor>) -> Self {
        match color {
            Some(color) => Shown { value: Some(color.value), name: &color.name },
            None => Shown { value: None, name: "Missing colour" },
        }
    }

    fn fill(&self) -> Color32 {
        self.value.map_or(MISSING_FILL, |value| theme::color(Rgba::from(value), 1.0))
    }

    fn value_text(&self, format: ColorFormat) -> Option<String> {
        self.value.and_then(|value| value_text(value, format))
    }
}

/// The colour block on top, the name, and the value in the card's format.
fn paint_classic(paint: &CardPaint<'_>, geo: &Geo, shown: &Shown<'_>, format: ColorFormat) {
    let painter = paint.painter;
    card(painter, geo, Color32::WHITE);
    let width = geo.size.x;
    let block_height = width * CLASSIC_BLOCK_RATIO;
    geo.fill(painter, Vec2::ZERO, vec2(width, block_height), radius_top(CARD_RADIUS * geo.scale), shown.fill());
    if !geo.shows_text(VALUE_FONT) {
        return;
    }
    let text_width = width - CARD_PADDING * 2.0;
    let name_middle = block_height + CARD_PADDING + NAME_ROW * 0.5;
    let name = Line { text: shown.name, font: paint.fonts.strong(NAME_FONT), color: theme::text_primary() };
    geo.line_mid(painter, name, vec2(CARD_PADDING, name_middle), text_width, Anchor::Start);
    if let Some(value) = shown.value_text(format) {
        let value_middle = block_height + CARD_PADDING + NAME_ROW + VALUE_ROW * 0.5;
        let line = Line { text: &value, font: theme::mono(VALUE_FONT), color: MUTED };
        geo.line_mid(painter, line, vec2(CARD_PADDING, value_middle), text_width, Anchor::Start);
    }
}

/// The colour block, the name, and one row per format: its label on the left, the value on the right.
fn paint_spec(paint: &CardPaint<'_>, geo: &Geo, shown: &Shown<'_>) {
    let painter = paint.painter;
    card(painter, geo, Color32::WHITE);
    let width = geo.size.x;
    let block_height = width * SPEC_BLOCK_RATIO;
    geo.fill(painter, Vec2::ZERO, vec2(width, block_height), radius_top(CARD_RADIUS * geo.scale), shown.fill());
    if !geo.shows_text(VALUE_FONT) {
        return;
    }
    let text_width = width - CARD_PADDING * 2.0;
    let name_middle = block_height + CARD_PADDING + NAME_ROW * 0.5;
    let name = Line { text: shown.name, font: paint.fonts.strong(NAME_FONT), color: theme::text_primary() };
    geo.line_mid(painter, name, vec2(CARD_PADDING, name_middle), text_width, Anchor::Start);
    let rows_top = block_height + CARD_PADDING + NAME_ROW;
    for (row, format) in ColorFormat::SHOWN.into_iter().enumerate() {
        let middle = rows_top + VALUE_ROW * (row as f32 + 0.5);
        let label = Line { text: format.label(), font: paint.fonts.regular(VALUE_FONT), color: MUTED };
        geo.line_mid(painter, label, vec2(CARD_PADDING, middle), SPEC_LABEL_COLUMN, Anchor::Start);
        let Some(value) = shown.value_text(format) else { continue };
        let value_line = Line { text: &value, font: theme::mono(VALUE_FONT), color: theme::text_primary() };
        let value_width = text_width - SPEC_LABEL_COLUMN;
        geo.line_mid(painter, value_line, vec2(width - CARD_PADDING, middle), value_width, Anchor::End);
    }
}

/// A pill: the colour as a dot, the name, and the value at the right end.
fn paint_chip(paint: &CardPaint<'_>, geo: &Geo, shown: &Shown<'_>, format: ColorFormat) {
    let painter = paint.painter;
    let pill = radius(CHIP_HEIGHT * 0.5 * geo.scale);
    card_shadow(painter, geo, CHIP_HEIGHT * 0.5);
    geo.fill(painter, Vec2::ZERO, geo.size, pill, Color32::WHITE);
    let dot_min = vec2(CHIP_INSET, (CHIP_HEIGHT - CHIP_DOT) * 0.5);
    geo.fill(painter, dot_min, Vec2::splat(CHIP_DOT), radius(CHIP_DOT * 0.5 * geo.scale), shown.fill());
    if !geo.shows_text(VALUE_FONT) {
        return;
    }
    let text_left = CHIP_INSET + CHIP_DOT + CHIP_TEXT_GAP;
    let middle = CHIP_HEIGHT * 0.5;
    let right = geo.size.x - CHIP_HEIGHT * 0.5;
    let available = right - text_left;
    let name_font = paint.fonts.strong(NAME_FONT);
    let mut name_width = available;
    if let Some(value) = shown.value_text(format) {
        // The name keeps up to its share; the value takes the rest and is cut first.
        let natural = geo.galley(painter, shown.name, name_font.clone(), theme::text_primary(), available).size().x / geo.scale;
        let value_room = available - natural.min(available * CHIP_NAME_SHARE) - CHIP_TEXT_GAP;
        let line = Line { text: &value, font: theme::mono(VALUE_FONT), color: MUTED };
        let value_width = geo.line_mid(painter, line, vec2(right, middle), value_room.max(0.0), Anchor::End);
        name_width -= value_width + CHIP_TEXT_GAP;
    }
    let name = Line { text: shown.name, font: name_font, color: theme::text_primary() };
    geo.line_mid(painter, name, vec2(text_left, middle), name_width.max(0.0), Anchor::Start);
}

// ------------------------------------------------------------------ inspector

/// Name, value and palette membership of the project colour (they change every swatch of it).
fn color_fields(ui: &mut egui::Ui, item: Id, color: &ProjectColor, edits: &mut Vec<Command>) {
    let update = || ProjectColorUpdate { color: color.id, name: None, hex: None, is_in_palette: None };
    let mut push = |update: ProjectColorUpdate| edits.push(Command::Project(ProjectCommand::ColorUpdate(update)));
    let mut name = color.name.clone();
    ui.horizontal(|ui| {
        let field = egui::TextEdit::singleline(&mut name).hint_text("Colour name").desired_width(f32::INFINITY);
        if ui.add(field).changed() && !name.trim().is_empty() {
            push(ProjectColorUpdate { name: Some(name.clone()), ..update() });
        }
    });
    let suggested = readable_name(color.value);
    if suggested != color.name && ui.small_button(format!("Name it “{suggested}”")).clicked() {
        push(ProjectColorUpdate { name: Some(suggested.to_owned()), ..update() });
    }
    ui.horizontal(|ui| {
        let mut rgba = Rgba::from(color.value).0;
        if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
            push(ProjectColorUpdate { hex: Some(Color16::from(Rgba(rgba)).to_hex()), ..update() });
        }
        if let Some(hex) = hex_field(ui, item, color.value) {
            push(ProjectColorUpdate { hex: Some(hex), ..update() });
        }
        let owner = ui.make_persistent_id(("fc-swatch-eyedropper", item));
        if let Some(picked) = eyedropper::button(ui, owner) {
            push(ProjectColorUpdate { hex: Some(Color16::from(picked).to_hex()), ..update() });
        }
    });
    let mut is_in_palette = color.is_in_palette;
    if ui.checkbox(&mut is_in_palette, "Show in every colour picker").changed() {
        push(ProjectColorUpdate { is_in_palette: Some(is_in_palette), ..update() });
    }
    let note = "Name and value belong to the project colour: every swatch of it changes.";
    ui.label(egui::RichText::new(note).small().color(theme::text_secondary()));
}

/// A HEX field whose text lives in egui's memory while the user types. Returns a valid new value.
fn hex_field(ui: &mut egui::Ui, item: Id, value: Color16) -> Option<String> {
    let id = ui.make_persistent_id(("fc-swatch-hex", item));
    let current = value.to_hex();
    let mut text = ui.data(|data| data.get_temp::<String>(id)).unwrap_or_else(|| current.clone());
    let field = egui::TextEdit::singleline(&mut text).desired_width(HEX_FIELD_WIDTH).hint_text("#RRGGBB");
    let response = ui.add(field);
    let typed = Color16::from_hex(&text).map(Color16::to_hex).filter(|hex| *hex != current);
    let changed = if response.changed() { typed } else { None };
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, text));
    } else {
        ui.data_mut(|data| data.remove::<String>(id));
    }
    changed
}

fn colour_choice(ui: &mut egui::Ui, current: ColorId, colors: &[ProjectColor]) -> Option<ColorId> {
    let mut picked = current;
    let shown = colors.iter().find(|color| color.id == current).map_or("Missing colour", |color| &color.name);
    egui::ComboBox::from_id_salt("swatch-colour").selected_text(shown).show_ui(ui, |ui| {
        for color in colors {
            ui.selectable_value(&mut picked, color.id, &color.name);
        }
    });
    if picked == current { None } else { Some(picked) }
}

fn format_choice(ui: &mut egui::Ui, current: ColorFormat) -> Option<ColorFormat> {
    let mut picked = current;
    egui::ComboBox::from_id_salt("swatch-format").selected_text(current.label()).show_ui(ui, |ui| {
        for format in ColorFormat::SHOWN.into_iter().chain([ColorFormat::Hidden]) {
            ui.selectable_value(&mut picked, format, format.label());
        }
    });
    if picked == current { None } else { Some(picked) }
}

fn style_choice(ui: &mut egui::Ui, current: SwatchStyle) -> Option<SwatchStyle> {
    let mut picked = current;
    ui.horizontal(|ui| {
        for style in SwatchStyle::ALL {
            ui.selectable_value(&mut picked, style, style.label());
        }
    });
    if picked == current { None } else { Some(picked) }
}

// ------------------------------------------------------------------ create

/// Adds a swatch at `at` (world units) with a proposed colour, and selects it.
fn add_swatch(app: &mut FrankApp, at: V2) {
    let known: Vec<Color16> = app.ws.project_info(app.current).colors.iter().map(|color| color.value).collect();
    let hex = proposed_color(&known).to_hex();
    let create = SwatchCreate {
        board: app.current,
        colors: vec![NewSwatch { hex, name: None }],
        at: Some(at),
        format: ColorFormat::Hex,
        style: SwatchStyle::Classic,
        is_in_palette: false,
    };
    if let Ok(outcome) = app.dispatch(Command::SwatchCreate(create))
        && let Some(item) = outcome.items.first()
    {
        app.sel.set(*item);
    }
}

/// The first solid palette colour the project doesn't have yet, so new swatches don't repeat; grey when it has
/// them all.
// ponytail: Milanote proposes a colour that goes with the board's images; this walks the palette instead. Use the
// board's image palettes (`color::extract`) once they are cached per asset.
fn proposed_color(known: &[Color16]) -> Color16 {
    let solid = PALETTE.iter().filter(|entry| entry.group == PaletteGroup::Solid);
    let fills = solid.map(|entry| Color16::from(entry.color.fill(Theme::Light)));
    let mut fresh = fills.filter(|fill| !known.contains(fill));
    fresh.next().unwrap_or_else(|| Color16::from(PaletteColor::Grey.fill(Theme::Light)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_swatch_proposes_a_palette_colour_the_project_does_not_have() {
        let first = proposed_color(&[]);
        let second = proposed_color(&[first]);
        assert_ne!(first, second);
        assert_eq!(second, proposed_color(&[first, Color16::from(Rgba::rgb(1, 2, 3))]));
    }

    #[test]
    fn the_new_swatch_entry_adds_a_named_project_colour_and_selects_its_card() {
        let dir = std::env::temp_dir().join(format!("fc-swatch-card-test-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let colors_before = app.ws.project_info(app.current).colors.len();
        add_swatch(&mut app, v2(10.0, 20.0));
        let item = app.sel.single().and_then(|id| app.doc.item(id)).expect("the new swatch is selected");
        assert!(matches!(item.kind, ItemKind::Swatch(_)));
        assert_eq!(item.transform.pos, v2(10.0, 20.0));
        let colors = &app.ws.project_info(app.current).colors;
        assert_eq!(colors.len(), colors_before + 1);
        assert!(!colors.last().unwrap().name.starts_with('#'), "named automatically");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_swatch_whose_colour_was_deleted_reads_as_missing() {
        let shown = Shown::of(None);
        assert_eq!(shown.name, "Missing colour");
        assert_eq!(shown.fill(), MISSING_FILL);
        assert_eq!(shown.value_text(ColorFormat::Hex), None);
    }
}
