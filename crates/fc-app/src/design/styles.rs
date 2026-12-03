//! The Assets tab's text styles (Figma's local text styles): the project's styles, each shown in its own font.
//!
//! - A **click** gives the selected texts that style (`design_apply` `text_style`).
//! - **+** makes a style from the selected text (H1.2, E12.2): it asks for a name, takes the text's family, weight,
//!   size, line height and letter spacing, and binds the selected texts to it, so editing the style moves them.
//! - **Pencil** opens the style's settings under its row (H1.5); every change reaches every text that uses the style.
//! - **Trash** deletes the style (H1.7); the texts keep their values and lose the binding.
//!
//! Every action is the command `variables_set` runs (`text_styles`, `remove_text_styles`) plus `design_apply`
//! `text_style`, so an agent does the same through MCP. A style's name can't change in the app yet: delete it and
//! make another (ponytail: renaming needs a rename field in `variables_set`).

use crate::app::FrankApp;
use crate::canvas;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, SelectOption};
use eframe::egui::{self, RichText, Sense, Ui};
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::typeface::{self, Typeface};
use fc_core::variables::{TextStyle, TextStyleSpec, VariablesCommand, VariablesSet};
use fc_core::{BoardId, Command, Id, ItemKind};

/// Height of a style's row, and the largest preview size (screen points).
const ROW_HEIGHT: f32 = 32.0;
const MAX_PREVIEW_SIZE: f32 = 20.0;
/// Width of the weight list and of the number fields in a style's settings (screen points).
const WEIGHT_FIELD_WIDTH: f32 = 112.0;
/// Sizes a style accepts (world units), as `variables_set` checks them.
const STYLE_SIZES: std::ops::RangeInclusive<f32> = 1.0..=1_000.0;
/// Line height in the settings, as a percentage of the size; 0 is the font's own.
const LINE_HEIGHT_PERCENTS: std::ops::RangeInclusive<f32> = 0.0..=500.0;
/// Letter spacing in the settings (world units).
const LETTER_SPACINGS: std::ops::RangeInclusive<f32> = -50.0..=50.0;
/// Family of a style that has none: the app font.
const DEFAULT_FAMILY: &str = "Inter";

/// The tab's own state: which style's settings are open, and the name being typed for a new one. Kept in egui's
/// memory with the tab (view state, not model).
#[derive(Clone, Default)]
struct StylesUi {
    editing: Option<String>,
    naming: Option<String>,
}

pub fn assets_section(app: &mut FrankApp, ui: &mut Ui, query: &str) {
    let state_id = egui::Id::unique("fc-design-text-styles-ui");
    let mut state: StylesUi = ui.data(|data| data.get_temp(state_id)).unwrap_or_default();
    let all = app.ws.project_info(app.current).text_styles.clone();
    let shown: Vec<TextStyle> =
        all.iter().filter(|style| query.is_empty() || style.name.to_lowercase().contains(query)).cloned().collect();
    if shown.is_empty() && state.naming.is_none() && !query.is_empty() {
        return;
    }
    let texts = selected_texts(app);
    let tooltip = if texts.is_empty() { "New text style" } else { "New text style from the selected text" };
    if widgets::section_header(ui, "Text styles", Some((Icon::Plus, tooltip))).is_some_and(|plus| plus.clicked()) {
        state.naming = Some(suggested_name(&all));
    }
    if all.is_empty() && state.naming.is_none() {
        let hint = "Select a text and press + to make a style from it.";
        ui.label(RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
    }
    if let Some(name) = &mut state.naming
        && let Some(outcome) = naming_row(ui, name, &all)
    {
        match outcome {
            Naming::Create(name) => {
                if create(app, &name, &texts) {
                    state.editing = Some(name);
                    state.naming = None;
                }
            }
            Naming::Cancel => state.naming = None,
        }
    }
    let project_fonts = app.ws.project_info(app.current).fonts.clone();
    let mut picked = None;
    for style in &shown {
        match style_row(ui, app, style, &project_fonts, state.editing.as_deref() == Some(&style.name)) {
            Some(RowAction::Apply) => picked = Some(style.name.clone()),
            Some(RowAction::ToggleEdit) => {
                let is_open = state.editing.as_deref() == Some(&style.name);
                state.editing = if is_open { None } else { Some(style.name.clone()) };
            }
            Some(RowAction::Delete) => {
                canvas::emit(app, delete_command(app.current, &style.name));
                if state.editing.as_deref() == Some(&style.name) {
                    state.editing = None;
                }
            }
            None => {}
        }
        if state.editing.as_deref() == Some(&style.name)
            && let Some(change) = settings_rows(ui, style, &project_fonts)
        {
            canvas::emit(app, edit_command(app.current, change));
        }
    }
    ui.data_mut(|data| data.insert_temp(state_id, state));
    if let Some(name) = picked
        && !texts.is_empty()
    {
        canvas::emit(app, bind_command(app.current, &name, &texts));
    }
}

/// What a click on a style's row buttons asks for.
enum RowAction {
    Apply,
    ToggleEdit,
    Delete,
}

/// A style's row: its name in its own font (click applies it), then the settings and delete buttons.
fn style_row(
    ui: &mut Ui,
    app: &FrankApp,
    style: &TextStyle,
    project_fonts: &[fc_core::project_info::ProjectFont],
    is_editing: bool,
) -> Option<RowAction> {
    let typeface = Typeface { family: style.font_family.clone(), weight: style.font_weight, ..Default::default() };
    let size = style.font_size.min(MAX_PREVIEW_SIZE);
    let font = match super::typefaces::resolve(ui.ctx(), project_fonts, Some(&typeface)) {
        Some(faces) => egui::FontId::new(size, faces.regular),
        None => theme::regular(size),
    };
    let detail = format!("{} · {}/{}", style.name, style.font_size, style.font_weight);
    let mut action = None;
    ui.horizontal(|ui| {
        let buttons_width = 2.0 * (theme::ICON_BUTTON_SIZE + ui.spacing().item_spacing.x);
        let label = RichText::new(detail).font(font).color(theme::text_primary());
        let row = egui::Button::new(label).frame(false).sense(Sense::click());
        let response = ui.add_sized([(ui.available_width() - buttons_width).max(0.0), ROW_HEIGHT], row);
        let hint = if app.sel.items.is_empty() { "Select texts, then click to give them this style" } else {
            "Click gives the selected texts this style"
        };
        if response.on_hover_text(hint).clicked() {
            action = Some(RowAction::Apply);
        }
        if widgets::icon_button(ui, Icon::PencilSimple, IconButtonSize::Small, is_editing, "Edit style").clicked() {
            action = Some(RowAction::ToggleEdit);
        }
        let hint = "Delete style (texts keep their look)";
        if widgets::icon_button(ui, Icon::Trash, IconButtonSize::Small, false, hint).clicked() {
            action = Some(RowAction::Delete);
        }
    });
    action
}

/// The settings of one style: family, weight, size, line height and letter spacing. Returns the field the user
/// changed this frame, as a spec naming the style.
fn settings_rows(
    ui: &mut Ui,
    style: &TextStyle,
    project_fonts: &[fc_core::project_info::ProjectFont],
) -> Option<TextStyleSpec> {
    let mut change = TextStyleSpec { name: style.name.clone(), ..Default::default() };
    let mut is_changed = false;
    let family = style.font_family.clone().unwrap_or_else(|| DEFAULT_FAMILY.to_owned());
    let width = ui.available_width();
    if let Some(picked) = super::font_picker::show(ui, ("fc-style-family", &style.name), &family, project_fonts, width) {
        change.font_family = Some(picked);
        is_changed = true;
    }
    ui.horizontal(|ui| {
        let weights = super::font_picker::weights_of(ui.ctx(), &family, project_fonts);
        let options: Vec<SelectOption<'_, u16>> =
            weights.iter().map(|value| SelectOption { value: *value, label: typeface::weight_name(*value) }).collect();
        let mut weight = style.font_weight;
        if widgets::select(ui, ("fc-style-weight", &style.name), &mut weight, &options, WEIGHT_FIELD_WIDTH).changed() {
            change.font_weight = Some(weight);
            is_changed = true;
        }
        let mut size = style.font_size;
        let field = egui::DragValue::new(&mut size).speed(0.5).range(STYLE_SIZES).fixed_decimals(0).suffix(" px");
        if ui.add(field).on_hover_text("Size").changed() {
            change.font_size = Some(size);
            is_changed = true;
        }
    });
    ui.horizontal(|ui| {
        let mut percent = style.line_height.map_or(0.0, |ratio| ratio * 100.0);
        let field = egui::DragValue::new(&mut percent).speed(1.0).range(LINE_HEIGHT_PERCENTS).fixed_decimals(0);
        let field = field.custom_formatter(|value, _| {
            if value == 0.0 { "Auto".to_owned() } else { format!("{value:.0}%") }
        });
        if ui.add(field).on_hover_text("Line height (0 is the font's own)").changed() {
            change.line_height = Some(percent / 100.0);
            is_changed = true;
        }
        let mut spacing = style.letter_spacing.unwrap_or_default();
        let field = egui::DragValue::new(&mut spacing).speed(0.1).range(LETTER_SPACINGS).fixed_decimals(1);
        if ui.add(field.suffix(" px")).on_hover_text("Letter spacing").changed() {
            change.letter_spacing = Some(spacing);
            is_changed = true;
        }
    });
    is_changed.then_some(change)
}

/// What the name row of a new style ended with.
enum Naming {
    Create(String),
    Cancel,
}

/// The name field of a style being made, with Create and Cancel. Enter creates.
fn naming_row(ui: &mut Ui, name: &mut String, existing: &[TextStyle]) -> Option<Naming> {
    let mut outcome = None;
    let problem = name_problem(name, existing);
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 140.0).max(80.0);
        let field = widgets::Input::new(name).hint("Style name").width(width).id_salt("fc-new-text-style").show(ui);
        let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        ui.add_enabled_ui(problem.is_none(), |ui| {
            let create = widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, "Create");
            if create.clicked() || (is_entered && problem.is_none()) {
                outcome = Some(Naming::Create(name.trim().to_owned()));
            }
        });
        if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "Cancel").clicked() {
            outcome = Some(Naming::Cancel);
        }
    });
    if let Some(problem) = problem.filter(|_| !name.trim().is_empty()) {
        let text = RichText::new(problem).font(theme::regular(theme::UI_SM)).color(theme::danger());
        ui.label(text);
    }
    outcome
}

/// Why `name` can't be a new style's name, in words for the field; `None` when it can.
fn name_problem(name: &str, existing: &[TextStyle]) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        return Some("Give the style a name");
    }
    if existing.iter().any(|style| style.name == name) {
        return Some("A style with this name exists");
    }
    let is_valid = name.chars().count() <= 64
        && name.chars().all(|character| character.is_alphanumeric() || "-_./".contains(character));
    if is_valid { None } else { Some("Use letters, digits, - _ . and /") }
}

/// `style-1`, `style-2`…: the first name no style has.
fn suggested_name(existing: &[TextStyle]) -> String {
    (1..)
        .map(|number| format!("style-{number}"))
        .find(|name| existing.iter().all(|style| style.name != *name))
        .expect("the counter is unbounded")
}

/// The selected text labels.
fn selected_texts(app: &FrankApp) -> Vec<Id> {
    let is_text = |id: &Id| app.doc.item(*id).is_some_and(|item| matches!(item.kind, ItemKind::Text { .. }));
    app.sel.items.iter().copied().filter(is_text).collect()
}

/// Makes the style `name` from the first of `texts` (or with the defaults without any) and binds them to it, in
/// one gesture so one undo takes both back. Returns whether the style was made.
pub(super) fn create(app: &mut FrankApp, name: &str, texts: &[Id]) -> bool {
    let board = app.current;
    if app.dispatch(create_command(board, name, texts.first().copied())).is_err() {
        return false;
    }
    if !texts.is_empty() {
        canvas::emit(app, bind_command(board, name, texts));
    }
    true
}

/// `variables_set` with one style taken from `source`'s settings.
pub(super) fn create_command(board: BoardId, name: &str, source: Option<Id>) -> Command {
    let spec = TextStyleSpec { name: name.to_owned(), from_item: source, ..Default::default() };
    Command::Variables(VariablesCommand::Set(VariablesSet { board, text_styles: vec![spec], ..Default::default() }))
}

/// `variables_set` with one field of a style changed.
pub(super) fn edit_command(board: BoardId, change: TextStyleSpec) -> Command {
    Command::Variables(VariablesCommand::Set(VariablesSet { board, text_styles: vec![change], ..Default::default() }))
}

/// `variables_set` removing a style. Texts using it keep their values and lose the binding.
pub(super) fn delete_command(board: BoardId, name: &str) -> Command {
    let set = VariablesSet { board, remove_text_styles: vec![name.to_owned()], ..Default::default() };
    Command::Variables(VariablesCommand::Set(set))
}

/// `design_apply` giving `texts` the style `name`.
pub(super) fn bind_command(board: BoardId, name: &str, texts: &[Id]) -> Command {
    let ops = texts
        .iter()
        .map(|id| {
            let props = NodeProps { text_style: Some(name.to_owned()), ..NodeProps::default() };
            DesignOp::Update(UpdateOp { node: NodeRef::Id(*id), props })
        })
        .collect();
    Command::Design(DesignCommand::Apply(DesignApply { board, ops }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn style(name: &str) -> TextStyle {
        TextStyle {
            name: name.into(),
            font_family: None,
            font_weight: 400,
            font_size: 14.0,
            line_height: None,
            letter_spacing: None,
        }
    }

    #[test]
    fn a_new_styles_name_is_checked_before_the_command_runs() {
        let existing = [style("body")];
        assert_eq!(name_problem("", &existing), Some("Give the style a name"));
        assert_eq!(name_problem("  ", &existing), Some("Give the style a name"));
        assert_eq!(name_problem(" body ", &existing), Some("A style with this name exists"));
        assert_eq!(name_problem("two words", &existing), Some("Use letters, digits, - _ . and /"));
        assert_eq!(name_problem("heading/lg", &existing), None);
    }

    #[test]
    fn the_suggested_name_skips_the_taken_ones() {
        assert_eq!(suggested_name(&[]), "style-1");
        assert_eq!(suggested_name(&[style("style-1"), style("style-3")]), "style-2");
    }
}
