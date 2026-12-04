//! The Design text layer bar (pen X-08 `Bar/Design text`): Family ▾, Weight ▾, Size | Colour ▾ | Align ▾, Line
//! height ▾. The same commands as the properties panel's Text section (`inspector/design/text.rs`): family and
//! weight through `item_style`, the size through `item_update`, alignment and line height through
//! `text_typography`, the colour through `item_style` `text_color`. The family list is the font picker's
//! (`design::font_picker::menu`).

use super::BarTarget;
use super::parts::{self, ButtonState};
use crate::app::FrankApp;
use crate::canvas;
use crate::design::color::{self, Picked, PickerContext};
use crate::design::font_picker;
use crate::icons::Icon;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Ui};
use fc_core::command::{ItemStyle, ItemUpdate};
use fc_core::typeface::DEFAULT_WEIGHT;
use fc_core::typography::{TextAlign, TextTypography};
use fc_core::{BoardId, Command, Id, ItemKind, Rgba, design_tree};

/// Widths of the Family and Weight menus and the Size field (pen: 120, 96, 48).
const FAMILY_WIDTH: f32 = 120.0;
const WEIGHT_WIDTH: f32 = 96.0;
const SIZE_WIDTH: f32 = 48.0;
/// The family popover is as wide as the properties panel's font menu.
const FAMILY_POPOVER_WIDTH: f32 = 240.0;
/// Font sizes a text label accepts (as `item_update` clamps them).
const FONT_SIZES: std::ops::RangeInclusive<f32> = 4.0..=1000.0;

const FAMILY: &str = "design_text.family";
const WEIGHT: &str = "design_text.weight";
const COLOR: &str = "design_text.color";
const ALIGN: &str = "design_text.align";
const LINE_HEIGHT: &str = "design_text.line_height";

const ALIGNS: [(TextAlign, Icon, &str); 4] = [
    (TextAlign::Left, Icon::TextAlignLeft, "Align left"),
    (TextAlign::Center, Icon::TextAlignCenter, "Align centre"),
    (TextAlign::Right, Icon::TextAlignRight, "Align right"),
    (TextAlign::Justify, Icon::TextAlignJustify, "Justify"),
];
// ponytail: the pen's line height popover isn't drawn; Figma's common steps as rows, with Auto (the font's own,
// `0`). The properties panel keeps the free field.
const LINE_HEIGHTS: [(f32, &str); 6] =
    [(0.0, "Auto"), (100.0, "100%"), (120.0, "120%"), (140.0, "140%"), (160.0, "160%"), (200.0, "200%")];

pub(super) fn contents(app: &mut FrankApp, ui: &mut Ui, target: &BarTarget) {
    let &[id] = target.items.as_slice() else { return };
    let Some(item) = app.doc.item(id).cloned() else { return };
    let ItemKind::Text { font_size, .. } = item.kind else { return };
    let board = target.board;
    let ctx = ui.ctx().clone();
    let typeface = item.typeface.clone().unwrap_or_default();
    let family = typeface.family.clone().unwrap_or_else(|| font_picker::BUNDLED_FAMILIES[0].to_owned());
    let weight = if typeface.weight == 0 { DEFAULT_WEIGHT } else { typeface.weight };
    let typography = typeface.typography;
    let project_fonts = app.ws.project_info(board).fonts.clone();
    let mut commands = Vec::new();

    let family_button = parts::text_menu(ui, &family, FAMILY_WIDTH, false, "Font", state(&ctx, FAMILY));
    toggle_on_click(&ctx, &family_button, FAMILY);
    parts::popover(ui, FAMILY, &family_button, target.is_below, |ui| {
        ui.set_width(FAMILY_POPOVER_WIDTH);
        if let Some(picked) = font_picker::menu(ui, ("fc-bar-family", id), &family, &project_fonts) {
            commands.push(Command::ItemStyle(ItemStyle { font_family: Some(picked), ..style(board, id) }));
            parts::close_popover(ui.ctx());
        }
    });

    let weight_label = fc_core::typeface::weight_name(weight);
    let weight_button = parts::text_menu(ui, weight_label, WEIGHT_WIDTH, false, "Weight", state(&ctx, WEIGHT));
    toggle_on_click(&ctx, &weight_button, WEIGHT);
    parts::popover(ui, WEIGHT, &weight_button, target.is_below, |ui| {
        dark_menu(ui);
        for option in font_picker::weights_of(ui.ctx(), &family, &project_fonts) {
            let kind = if option == weight { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
            let label = fc_core::typeface::weight_name(option);
            if widgets::menu_row(ui, kind, None, label, "").clicked() {
                commands.push(Command::ItemStyle(ItemStyle { font_weight: Some(option), ..style(board, id) }));
                parts::close_popover(ui.ctx());
            }
        }
    });

    let mut size = font_size;
    if parts::field(ui, &mut size, FONT_SIZES, "", SIZE_WIDTH).on_hover_text("Font size").changed() {
        commands.push(Command::ItemUpdate(ItemUpdate { board, item: id, font_size: Some(size), ..Default::default() }));
    }
    parts::divider(ui);

    let swatch = to_color32(item.style.text_color);
    let color_button = parts::color(ui, Some(swatch), "Text colour", state(&ctx, COLOR));
    toggle_on_click(&ctx, &color_button, COLOR);
    parts::popover(ui, COLOR, &color_button, target.is_below, |ui| {
        let picked = color_popover(app, ui, board, id, item.style.text_color, true);
        if let Some(color) = picked {
            commands.push(Command::ItemStyle(ItemStyle { text_color: Some(color), ..style(board, id) }));
        }
    });
    parts::divider(ui);

    let align_icon = ALIGNS.iter().find(|(align, ..)| *align == typography.align).map_or(Icon::TextAlignLeft, |found| found.1);
    let align_button = parts::menu_button(ui, align_icon, "Text align", state(&ctx, ALIGN));
    toggle_on_click(&ctx, &align_button, ALIGN);
    parts::popover(ui, ALIGN, &align_button, target.is_below, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (align, icon, tooltip) in ALIGNS {
                let is_on = typography.align == align;
                let button_state = if is_on { ButtonState::On } else { ButtonState::Rest };
                if parts::button(ui, icon, tooltip, button_state).clicked() {
                    let update = TextTypography { align: Some(align), ..typography_update(board, id) };
                    commands.push(Command::TextTypography(update));
                    parts::close_popover(ui.ctx());
                }
            }
        });
    });

    let line_button = parts::menu_button(ui, Icon::ArrowsVertical, "Line height", state(&ctx, LINE_HEIGHT));
    toggle_on_click(&ctx, &line_button, LINE_HEIGHT);
    parts::popover(ui, LINE_HEIGHT, &line_button, target.is_below, |ui| {
        dark_menu(ui);
        let current = typography.line_height_percent.unwrap_or(0.0);
        for (percent, label) in LINE_HEIGHTS {
            let kind = if (current - percent).abs() < 0.5 { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
            if widgets::menu_row(ui, kind, None, label, "").clicked() {
                let update = TextTypography { line_height_percent: Some(percent), ..typography_update(board, id) };
                commands.push(Command::TextTypography(update));
                parts::close_popover(ui.ctx());
            }
        }
    });

    for command in commands {
        canvas::emit(app, command);
    }
}

fn state(ctx: &egui::Context, name: &'static str) -> ButtonState {
    parts::state_for(ctx, name, ButtonState::Rest)
}

fn toggle_on_click(ctx: &egui::Context, button: &egui::Response, name: &'static str) {
    if button.clicked() {
        parts::toggle_popover(ctx, name);
    }
}

fn style(board: BoardId, item: Id) -> ItemStyle {
    ItemStyle { board, item, ..Default::default() }
}

fn typography_update(board: BoardId, item: Id) -> TextTypography {
    TextTypography { board, item, ..Default::default() }
}

pub(super) fn to_color32(color: Rgba) -> egui::Color32 {
    let [red, green, blue, alpha] = color.0;
    egui::Color32::from_rgba_unmultiplied(red, green, blue, alpha)
}

/// The menu rows of `widgets` draw dark once the popover carries the dark menu style.
pub(super) fn dark_menu(ui: &mut Ui) {
    let mut style = (**ui.style()).clone();
    widgets::overlay::menu_style().apply(&mut style);
    ui.set_style(style);
}

/// The Design colour picker (`design::color::show`, the properties panel's) for one colour of `item`. Returns the
/// colour picked this frame. `is_text` adds the contrast line a text colour gets.
// ponytail: plain colours only; binding a variable stays in the properties panel's colour row.
pub(super) fn color_popover(app: &FrankApp, ui: &mut Ui, board: BoardId, item: Id, color: Rgba, is_text: bool) -> Option<Rgba> {
    let page_colors = color::refresh_page_colors(ui.ctx(), &app.doc, board, app.doc_revision);
    let text_contrast = if is_text { design_tree::check::text_contrast(&app.doc, item) } else { None };
    let picker = PickerContext {
        id: egui::Id::unique(("fc-bar-color", item, is_text)),
        page_colors: &page_colors,
        variables: None,
        text_contrast,
    };
    match color::show(ui, &picker, color)? {
        Picked::Color(color) => Some(color),
        Picked::Variable(_) | Picked::CreateVariable => None,
    }
}
