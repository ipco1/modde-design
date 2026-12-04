//! The Text section of a Design text label (kit G-05, `Props/Typography`): the title with the Styles and OpenType
//! buttons, the font family (the font picker), the weight and the size, line height and letter spacing, horizontal
//! and vertical alignment, and the resizing mode. What the kit's fourth resizing segment, "…", holds (italic, case,
//! paragraph spacing, most lines) opens from that segment. The text's colour is the first row of the Fill section, as
//! the kit has it.
//!
//! Family and weight go through `item_style`, the size through `item_update`, everything else through
//! `text_typography` (`fc_core::typography`). Switching to auto height or fixed keeps the box the label has now.

use super::panel::section_with_actions;
use super::rows::{self, Num};
use super::style;
use super::tokens::TokenContext;
use crate::design::font_picker;
use crate::icons::Icon;
use crate::widgets::panel::HeaderAction;
use crate::widgets::{self, MenuRowKind, Segment, SegmentContent, SegmentedKind, SelectOption};
use eframe::egui::Ui;
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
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
/// Width of the size field next to the weight (kit: 64).
const SIZE_FIELD_WIDTH: f32 = 64.0;
/// The line height a field shows for "the font's own": the body text's 20 px lines at 14 px.
const AUTO_LINE_HEIGHT_PERCENT: f32 = 143.0;

const ALIGNS: [(TextAlign, Icon, &str); 4] = [
    (TextAlign::Left, Icon::TextAlignLeft, "Align left"),
    (TextAlign::Center, Icon::TextAlignCenter, "Align centre"),
    (TextAlign::Right, Icon::TextAlignRight, "Align right"),
    (TextAlign::Justify, Icon::TextAlignJustify, "Justify"),
];
const VERTICAL_ALIGNS: [(VerticalAlign, Icon, &str); 3] = [
    (VerticalAlign::Top, Icon::AlignTopSimple, "Align top (fixed size)"),
    (VerticalAlign::Middle, Icon::AlignCenterVerticalSimple, "Align middle (fixed size)"),
    (VerticalAlign::Bottom, Icon::AlignBottomSimple, "Align bottom (fixed size)"),
];
const RESIZES: [(TextResize, Icon, &str); 3] = [
    (TextResize::AutoWidth, Icon::ArrowsHorizontal, "Auto width"),
    (TextResize::AutoHeight, Icon::ArrowsVertical, "Auto height"),
    (TextResize::Fixed, Icon::FrameCorners, "Fixed size"),
];
/// What the fourth segment of the resizing row is: a mode, or the button that opens the rest of the type settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResizeChoice {
    Mode(TextResize),
    More,
}

/// The tooltip of the OpenType button, which has nothing to open yet.
const OPEN_TYPE_TOOLTIP: &str = "OpenType features (not supported yet)";

const CASES: [SelectOption<'static, TextCase>; 4] = [
    SelectOption { value: TextCase::Original, label: "As typed" },
    SelectOption { value: TextCase::Upper, label: "UPPER CASE" },
    SelectOption { value: TextCase::Lower, label: "lower case" },
    SelectOption { value: TextCase::Title, label: "Title Case" },
];

fn typography_update(board: BoardId, item: &Item) -> TextTypography {
    TextTypography { board, item: item.id, ..Default::default() }
}

/// The Text section: its title with the Styles and OpenType buttons, then the rows.
pub(super) fn text_section(
    ui: &mut Ui,
    item: &Item,
    font_size: f32,
    (context, project_fonts): (&TokenContext<'_>, &[ProjectFont]),
    commands: &mut Vec<Command>,
) {
    // The first action is the rightmost: OpenType, then Styles.
    // ponytail: the model has no OpenType features (ligatures, small caps, tabular figures) and the text engine can't
    // draw them, so the button is the kit's and stays off. Build the popover when the engine can.
    let actions = [
        HeaderAction::word("fi", OPEN_TYPE_TOOLTIP).enabled(false),
        HeaderAction::new(Icon::TextAa, "Text styles"),
    ];
    section_with_actions(ui, "Text", &actions, |ui, responses| {
        let picked = super::super::popover(&responses[1], |ui| styles_menu(ui, item, context));
        if let Some(Some(props)) = picked {
            let op = DesignOp::Update(UpdateOp { node: NodeRef::Id(item.id), props });
            let apply = DesignApply { board: context.board, ops: vec![op] };
            commands.push(Command::Design(DesignCommand::Apply(apply)));
        }
        text_rows(ui, item, font_size, context.board, project_fonts, commands);
    });
}

/// The project's text styles to apply to the label, with a check on the one it follows. Returns the update for the
/// one picked (`""` takes the label off its style, keeping what it looks like now).
fn styles_menu(ui: &mut Ui, item: &Item, context: &TokenContext<'_>) -> Option<NodeProps> {
    let mut names: Vec<&str> = context.palette.text_styles.keys().map(String::as_str).collect();
    names.sort_unstable();
    if names.is_empty() {
        super::hint(ui, "No text styles yet. Make one from a label in the Assets tab.");
        return None;
    }
    let current = item.tokens.as_ref().and_then(|tokens| tokens.text_style.as_deref());
    let mut picked = None;
    for name in names {
        let kind = if current == Some(name) { MenuRowKind::Checked } else { MenuRowKind::Default };
        if widgets::menu_row_verbatim(ui, kind, None, name, "").clicked() {
            picked = Some(name.to_owned());
        }
    }
    if current.is_some() && widgets::menu_row(ui, MenuRowKind::Default, None, "Detach style", "").clicked() {
        picked = Some(String::new());
    }
    picked.map(|text_style| NodeProps { text_style: Some(text_style), ..NodeProps::default() })
}

/// `choices` as the icon segments of a segmented control.
fn icon_segments<'a, T: Copy>(choices: &'a [(T, Icon, &'a str)]) -> Vec<Segment<'a, T>> {
    choices.iter().map(|(value, icon, tooltip)| Segment::new(*value, SegmentContent::Icon(*icon, tooltip))).collect()
}

/// The section's rows, pushing a command per change.
pub(super) fn text_rows(
    ui: &mut Ui,
    item: &Item,
    font_size: f32,
    board: BoardId,
    project_fonts: &[ProjectFont],
    commands: &mut Vec<Command>,
) {
    let typeface = item.typeface.clone().unwrap_or_default();
    let family = typeface.family.clone().unwrap_or_else(|| font_picker::BUNDLED_FAMILIES[0].to_owned());
    let width = ui.available_width();
    if let Some(picked) = font_picker::show(ui, ("fc-design-family", item.id), &family, project_fonts, width) {
        let font_family = Some(picked);
        commands.push(Command::ItemStyle(ItemStyle { font_family, ..style(board, item.id) }));
    }
    rows::row(ui, |ui| {
        let weight_width = (ui.available_width() - super::panel::ROW_GAP - SIZE_FIELD_WIDTH).max(0.0);
        weight_select(ui, item, &family, typeface.weight, (project_fonts, weight_width), board, commands);
        let mut size = font_size;
        let field = Num::bare().range(FONT_SIZES).speed(0.5).tip("Font size");
        if rows::number(ui, ("fc-design-font-size", item.id), &mut size, &field, SIZE_FIELD_WIDTH) {
            let update = ItemUpdate { board, item: item.id, font_size: Some(size), ..Default::default() };
            commands.push(Command::ItemUpdate(update));
        }
    });
    spacing_row(ui, item, board, commands);
    alignment_rows(ui, item, board, commands);
    resize_row(ui, item, board, commands);
}

/// The weight field: the weights installed for the family.
fn weight_select(
    ui: &mut Ui,
    item: &Item,
    family: &str,
    weight: u16,
    (project_fonts, width): (&[ProjectFont], f32),
    board: BoardId,
    commands: &mut Vec<Command>,
) {
    let weight = if weight == 0 { DEFAULT_WEIGHT } else { weight };
    let weights = font_picker::weights_of(ui.ctx(), family, project_fonts);
    let options: Vec<SelectOption<'_, u16>> =
        weights.iter().map(|value| SelectOption { value: *value, label: weight_name(*value) }).collect();
    let mut picked = weight;
    if widgets::select(ui, ("fc-design-weight", item.id), &mut picked, &options, width).changed() {
        commands.push(Command::ItemStyle(ItemStyle { font_weight: Some(picked), ..style(board, item.id) }));
    }
}

/// CSS's names for the weights.
pub(super) fn weight_name(weight: u16) -> &'static str {
    fc_core::typeface::weight_name(weight)
}

/// Line height and letter spacing, side by side.
fn spacing_row(ui: &mut Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let typography = item.typeface.as_ref().map(|typeface| typeface.typography.clone()).unwrap_or_default();
    rows::row(ui, |ui| {
        let width = rows::half(ui);
        let mut line_height = typography.line_height_percent.unwrap_or(AUTO_LINE_HEIGHT_PERCENT);
        let field = Num::icon(Icon::ArrowsVertical).range(LINE_HEIGHT_PERCENT).suffix("%").tip("Line height");
        if rows::number(ui, ("fc-design-line-height", item.id), &mut line_height, &field, width) {
            let update = TextTypography { line_height_percent: Some(line_height), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
        let mut spacing = typography.letter_spacing_percent;
        let field = Num::icon(Icon::ArrowsHorizontal)
            .range(LETTER_SPACING_PERCENT)
            .speed(0.1)
            .decimals(1)
            .suffix("%")
            .tip("Letter spacing");
        if rows::number(ui, ("fc-design-letter-spacing", item.id), &mut spacing, &field, width) {
            let update = TextTypography { letter_spacing_percent: Some(spacing), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
    });
}

/// Horizontal alignment, then vertical alignment, two segmented controls of the panel's 32 point segments.
/// The kit puts three and three side by side; Justify is a fourth horizontal choice, and four plus three don't fit
/// one 216 point row, so the vertical one goes on a row of its own.
fn alignment_rows(ui: &mut Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let typography = item.typeface.as_ref().map(|typeface| typeface.typography.clone()).unwrap_or_default();
    let (mut align, mut vertical) = (typography.align, typography.vertical_align);
    rows::row(ui, |ui| {
        if widgets::segmented_as(ui, SegmentedKind::Props, &mut align, &icon_segments(&ALIGNS)).changed() {
            let update = TextTypography { align: Some(align), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
    });
    rows::row(ui, |ui| {
        let segments = icon_segments(&VERTICAL_ALIGNS);
        if widgets::segmented_as(ui, SegmentedKind::Props, &mut vertical, &segments).changed() {
            let update = TextTypography { vertical_align: Some(vertical), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
    });
}

/// The resizing mode, and "…", the fourth segment, that opens the rest of the typography.
fn resize_row(ui: &mut Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let typography = item.typeface.as_ref().map(|typeface| typeface.typography.clone()).unwrap_or_default();
    let mut segments: Vec<Segment<'_, ResizeChoice>> = RESIZES
        .iter()
        .map(|(mode, icon, tooltip)| Segment::new(ResizeChoice::Mode(*mode), SegmentContent::Icon(*icon, tooltip)))
        .collect();
    segments.push(Segment::new(ResizeChoice::More, SegmentContent::Icon(Icon::DotsThreeOutline, "More type settings")));
    let mut choice = ResizeChoice::Mode(typography.resize);
    rows::row(ui, |ui| {
        let response = widgets::segmented_as(ui, SegmentedKind::Props, &mut choice, &segments);
        // The fourth segment is never the chosen one: it opens the popover and the mode stays as it was.
        let is_more_clicked = response.changed() && choice == ResizeChoice::More;
        if let ResizeChoice::Mode(resize) = choice
            && response.changed()
        {
            let update = TextTypography { resize: Some(resize), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
        super::super::popover_when(&response, is_more_clicked, |ui| more_rows(ui, item, board, commands));
    });
}

/// Italic, case, paragraph spacing and the most lines shown.
fn more_rows(ui: &mut Ui, item: &Item, board: BoardId, commands: &mut Vec<Command>) {
    let typography = item.typeface.as_ref().map(|typeface| typeface.typography.clone()).unwrap_or_default();
    let mut is_italic = typography.is_italic;
    if widgets::switch(ui, &mut is_italic, "Italic").changed() {
        let update = TextTypography { is_italic: Some(is_italic), ..typography_update(board, item) };
        commands.push(Command::TextTypography(update));
    }
    let mut case = typography.case;
    let changed = widgets::property_row(ui, "Case", |ui| {
        let width = ui.available_width();
        widgets::select(ui, ("fc-design-case", item.id), &mut case, &CASES, width).changed()
    });
    if changed {
        let update = TextTypography { case: Some(case), ..typography_update(board, item) };
        commands.push(Command::TextTypography(update));
    }
    let width = ((ui.available_width() - super::panel::ROW_GAP) / 2.0).max(0.0);
    ui.horizontal(|ui| {
        let mut spacing = typography.paragraph_spacing;
        let field = Num::text("Para").range(PARAGRAPH_SPACING).speed(0.5).tip("Paragraph spacing");
        if rows::number(ui, ("fc-design-paragraph", item.id), &mut spacing, &field, width) {
            let update = TextTypography { paragraph_spacing: Some(spacing), ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
        let field = Num::text("Lines")
            .range(0.0..=MAX_LINES as f32)
            .speed(0.1)
            .zero_text("All")
            .tip("Truncate: the most lines shown, the last ending in \u{2026}");
        let mut lines = typography.max_lines.unwrap_or(0) as f32;
        if rows::number(ui, ("fc-design-max-lines", item.id), &mut lines, &field, width) {
            let max_lines = Some(lines.round().max(0.0) as u32);
            let update = TextTypography { max_lines, ..typography_update(board, item) };
            commands.push(Command::TextTypography(update));
        }
    });
}
