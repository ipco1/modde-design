//! "Save as template" (DR9.3, DR2.7): name, description and category of the new template, whether the boards
//! inside come along, and whether the cards become sample content. One `template_save`.

use crate::app::FrankApp;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, SelectOption, TooltipExt};
use eframe::egui::{self, RichText, Ui};
use fc_core::templates::{TemplateCategory, TemplateCommand, TemplateSave};
use fc_core::{BoardId, Command};
use crate::i18n::tr;

const DIALOG_WIDTH: f32 = 360.0;
/// Gap between a field's label and the field, and between fields.
const LABEL_GAP: f32 = 4.0;
const FIELD_GAP: f32 = 12.0;
const DESCRIPTION_ROWS: usize = 2;

pub struct SaveDialog {
    board: BoardId,
    name: String,
    description: String,
    category: TemplateCategory,
    includes_sub_boards: bool,
    marks_sample: bool,
}

impl SaveDialog {
    pub fn new(board: BoardId, board_name: &str) -> SaveDialog {
        SaveDialog {
            board,
            name: board_name.to_owned(),
            description: String::new(),
            category: TemplateCategory::Other,
            includes_sub_boards: true,
            marks_sample: false,
        }
    }
}

/// What the user decided this frame.
enum Choice {
    Open,
    Save,
    Cancel,
}

pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut dialog) = app.templates_ui.save.take() else { return };
    let mut choice = Choice::Open;
    let modal = egui::Modal::new(egui::Id::unique("fc-template-save"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim());
    let shown = modal.show(ctx, |ui| {
        ui.set_width(DIALOG_WIDTH);
        if widgets::modal_title_bar(ui, "Save as template").clicked() {
            choice = Choice::Cancel;
        }
        fields(ui, &mut dialog);
        widgets::modal_footer(ui, |ui| {
            if widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, "Save template").clicked() {
                choice = Choice::Save;
            }
            if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
                choice = Choice::Cancel;
            }
        });
    });
    if shown.should_close() && matches!(choice, Choice::Open) {
        choice = Choice::Cancel;
    }
    match choice {
        Choice::Open => app.templates_ui.save = Some(dialog),
        Choice::Cancel => {}
        Choice::Save => save(app, dialog),
    }
}

fn fields(ui: &mut Ui, dialog: &mut SaveDialog) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let width = ui.available_width();
    label(ui, "Name");
    widgets::Input::new(&mut dialog.name).hint("Template name").width(width).id_salt("fc-template-name").show(ui);
    ui.add_space(FIELD_GAP);
    label(ui, "Description");
    let description = egui::TextEdit::multiline(&mut dialog.description)
        .desired_rows(DESCRIPTION_ROWS)
        .desired_width(f32::INFINITY)
        .font(theme::regular(theme::UI_MD))
        .hint_text(RichText::new(tr("What it is for")).color(theme::text_secondary()));
    ui.add(description);
    ui.add_space(FIELD_GAP);
    label(ui, "Category");
    let options: Vec<SelectOption<'_, TemplateCategory>> = TemplateCategory::ALL
        .iter()
        .map(|category| SelectOption { value: *category, label: category.label() })
        .collect();
    widgets::select(ui, "fc-template-category", &mut dialog.category, &options, width);
    ui.add_space(FIELD_GAP);
    widgets::checkbox(ui, &mut dialog.includes_sub_boards, "Include the boards inside it");
    ui.add_space(LABEL_GAP);
    widgets::checkbox(ui, &mut dialog.marks_sample, "Mark the cards as sample content")
        .tooltip("Whoever uses the template can leave them out and keep walls, headings and board cards");
    // ponytail: templates are private to this project folder; sharing with a team waits for accounts (DR10).
}

fn label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::medium(theme::UI_SM)).color(theme::text_secondary()));
    ui.add_space(LABEL_GAP);
}

pub(super) fn save(app: &mut FrankApp, dialog: SaveDialog) {
    let save = TemplateSave {
        board: dialog.board,
        name: Some(dialog.name.trim().to_owned()).filter(|name| !name.is_empty()),
        description: dialog.description,
        category: Some(dialog.category),
        includes_sub_boards: dialog.includes_sub_boards,
        marks_sample: dialog.marks_sample,
    };
    if app.dispatch(Command::Template(TemplateCommand::Save(save))).is_ok() {
        app.status = "Saved as a template. Find it in Templates, under My templates.".to_owned();
    }
}
