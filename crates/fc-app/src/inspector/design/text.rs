//! The Text section of a Design text label (kit G-05): font family (the font picker), weight and size, line height
//! and letter spacing, horizontal and vertical alignment, resizing mode, italic, case, paragraph spacing, max lines
//! and colour.
//!
//! Family and weight go through `item_style`, the size through `item_update`, everything else through
//! `text_typography` (`fc_core::typography`). Switching to auto height or fixed keeps the box the label has now.

use super::tokens::{self, ColorToken, TokenContext};
use super::{HALF_FIELD_WIDTH, labelled, style};
use crate::design::font_picker;
use crate::widgets::{self, IconButtonSize, SelectOption};
use crate::icons::Icon;
use eframe::egui;
use fc_core::command::{ItemStyle, ItemUpdate};
use fc_core::project_info::ProjectFont;
use fc_core::typeface::DEFAULT_WEIGHT;
use fc_core::typography::{
    LETTER_SPACING_PERCENT, LINE_HEIGHT_PERCENT, MAX_LINES, PARAGRAPH_SPACING, TextAlign, TextCase, TextResize,
    TextTypography, VerticalAlign,
};
use fc_core::{BoardId, Command, Item};

/// Font sizes a text label accepts (as `item_update` clamps them).
const FONT_SIZES: std::ops::RangeInclusive<f32> = 4.0..=1000.0;
/// Width of the case field, so it fits after the resizing and italic buttons in the panel's 208 px.
const CASE_FIELD_WIDTH: f32 = 64.0;
/// The line height a field shows for "the font's own": the body text's 20 px lines at 14 px.
const AUTO_LINE_HEIGHT_PERCENT: f32 = 143.0;

const ALIGNS: [(TextAlign, Icon, &str); 4] = [
    (TextAlign::Left, Icon::TextAlignLeft, "Align left"),
    (TextAlign::Center, Icon::TextAlignCenter, "Align centre"),
    (TextAlign::Right, Icon::TextAlignRight, "Align right"),
    (TextAlign::Justify, Icon::TextAlignJustify, "Justify"),
];
const VERTICAL_ALIGNS: [(VerticalAlign, Icon, &str); 3] = [
    (VerticalAlign::Top, Icon::AlignTop, "Align top (fixed size)"),
    (VerticalAlign::Middle, Icon::AlignCenterVertical, "Align middle (fixed size)"),
    (VerticalAlign::Bottom, Icon::AlignBottom, "Align bottom (fixed size)"),
];
const RESIZES: [(TextResize, Icon, &str); 3] = [
    (TextResize::AutoWidth, Icon::ArrowsHorizontal, "Auto width"),
    (TextResize::AutoHeight, Icon::ArrowsVertical, "Auto height"),
    (TextResize::Fixed, Icon::FrameCorners, "Fixed size"),
];
const CASES: [SelectOption<'static, TextCase>; 4] = [
    SelectOption { value: TextCase::Original, label: "As typed" },
    SelectOption { value: TextCase::Upper, label: "UPPER CASE" },
    SelectOption { value: TextCase::Lower, label: "lower case" },
    SelectOption { value: TextCase::Title, label: "Title Case" },
];

fn typography_update(board: BoardId, item: &Item) -> TextTypography {
    TextTypography { board, item: item.id, ..Default::default() }
}

/// The section's rows, pushing a command per change.
pub(super) fn text_rows(
    ui: &mut egui::Ui,
    item: &Item,
    font_size: f32,
    tokens: &TokenContext<'_>,
    project_fonts: &[ProjectFont],
    commands: &mut Vec<Command>,
) {
    let board = tokens.board;
    let typeface = item.typeface.clone().unwrap_or_default();
    let typography = &typeface.typography;
    let family = typeface.family.clone().unwrap_or_else(|| font_picker::BUNDLED_FAMILIES[0].to_owned());
    let width = ui.available_width();
    if let Some(picked) = font_picker::show(ui, ("fc-design-family", item.id), &family, project_fonts, width) {
        let font_family = Some(picked);
        commands.push(Command::ItemStyle(ItemStyle { font_family, ..style(board, item.id) }));
    }
    ui.horizontal(|ui| {
        weight_select(ui, item, &family, typeface.weight, project_fonts, board, commands);
        let mut size = font_size;
        let field = egui::DragValue::new(&mut size).speed(0.5).range(FONT_SIZES).fixed_decimals(0);
        if labelled(ui, "Size", field).changed() {
            let update = ItemUpdate { board, item: item.id, font_size: Some(size), ..Default::default() };
            commands.push(Command::ItemUpdate(update));
        }
    });
    spacing_rows(ui, item, board, commands);
    ui.horizontal(|ui| {
        for (align, icon, tooltip) in ALIGNS {
            if widgets::icon_button(ui, icon, IconButtonSize::Small, typography.align == align, tooltip).clicked() {
                let update = TextTypography { align: Some(align), ..typography_update(board, item) };
                commands.push(Command::TextTypography(update));
            }
        }
        ui.add_space(8.0);
        for (align, icon, tooltip) in VERTICAL_ALIGNS {
            let is_active = typography.vertical_align == align;
            if widgets::icon_button(ui, icon, IconButtonSize::Small, is_active, tooltip).clicked() {
                let update = TextTypography { vertical_align: Some(align), ..typography_update(board, item) };
                commands.push(Command::TextTypography(update));
            }
        }
    });
    ui.horizontal(|ui| {
        for (resize, icon, tooltip) in RESIZES {
            if widgets::icon_button(ui, icon, IconButtonSize::Small, typography.resize == resize, tooltip).clicked() {
                let update = TextTypography { resize: Some(resize), ..typography_update(board, item) };
                commands.push(Command::TextTypography(update));
            }
        }
        ui.add_space(8.0);
        let is_italic = typography.is_italic;
        if widgets::icon_button(ui, Icon::TextItalic, IconButtonSize::Small, is_italic, "Italic").clicked() {
            let update = TextTypography { is_italic: Some(!is_italic), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
        let mut case = typography.case;
        if widgets::select(ui, ("fc-design-case", item.id), &mut case, &CASES, CASE_FIELD_WIDTH).changed() {
            let update = TextTypography { case: Some(case), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
    });
    let picked = tokens::color_row(ui, "Colour", item, ColorToken::Text, item.style.text_color, tokens, commands);
    if let Some(color) = picked {
        commands.push(Command::ItemStyle(ItemStyle { text_color: Some(color), ..style(board, item.id) }));
    }
}

/// The weight field: the weights installed for the family.
fn weight_select(
    ui: &mut egui::Ui,
    item: &Item,
    family: &str,
    weight: u16,
    project_fonts: &[ProjectFont],
    board: BoardId,
    commands: &mut Vec<Command>,
) {
    let weight = if weight == 0 { DEFAULT_WEIGHT } else { weight };
    let weights = font_picker::weights_of(ui.ctx(), family, project_fonts);
    let options: Vec<SelectOption<'_, u16>> =
        weights.iter().map(|value| SelectOption { value: *value, label: weight_name(*value) }).collect();
    let mut picked = weight;
    if widgets::select(ui, ("fc-design-weight", item.id), &mut picked, &options, HALF_FIELD_WIDTH + 28.0).changed() {
        commands.push(Command::ItemStyle(ItemStyle { font_weight: Some(picked), ..style(board, item.id) }));
    }
}

/// CSS's names for the weights.
pub(super) fn weight_name(weight: u16) -> &'static str {
    match weight {
        100 => "Thin",
        200 => "Extra light",
        300 => "Light",
        400 => "Regular",
        500 => "Medium",
        600 => "Semibold",
        700 => "Bold",
        800 => "Extra bold",
        _ => "Black",
    }
}

/// Line height and letter spacing, then paragraph spacing and max lines.
fn spacing_rows(ui: &mut egui::Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let typography = item.typeface.as_ref().map(|typeface| typeface.typography.clone()).unwrap_or_default();
    ui.horizontal(|ui| {
        let mut line_height = typography.line_height_percent.unwrap_or(AUTO_LINE_HEIGHT_PERCENT);
        let field = egui::DragValue::new(&mut line_height).speed(1.0).range(LINE_HEIGHT_PERCENT).suffix("%");
        if labelled(ui, "Line", field.fixed_decimals(0)).on_hover_text("Line height").changed() {
            let update = TextTypography { line_height_percent: Some(line_height), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
        let mut spacing = typography.letter_spacing_percent;
        let field = egui::DragValue::new(&mut spacing).speed(0.1).range(LETTER_SPACING_PERCENT).suffix("%");
        if labelled(ui, "Letter", field.fixed_decimals(1)).on_hover_text("Letter spacing").changed() {
            let update = TextTypography { letter_spacing_percent: Some(spacing), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
    });
    ui.horizontal(|ui| {
        let mut spacing = typography.paragraph_spacing;
        let field = egui::DragValue::new(&mut spacing).speed(0.5).range(PARAGRAPH_SPACING).fixed_decimals(0);
        if labelled(ui, "Para", field).on_hover_text("Paragraph spacing").changed() {
            let update = TextTypography { paragraph_spacing: Some(spacing), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
        let mut max_lines = typography.max_lines.unwrap_or(0);
        let field = egui::DragValue::new(&mut max_lines).speed(0.1).range(0..=MAX_LINES).custom_formatter(
            |value, _| if value == 0.0 { "All".to_owned() } else { format!("{value:.0}") },
        );
        let hint = "Truncate: the most lines shown, the last ending in \u{2026}";
        if labelled(ui, "Lines", field).on_hover_text(hint).changed() {
            let update = TextTypography { max_lines: Some(max_lines), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
    });
}
