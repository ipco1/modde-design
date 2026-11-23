//! "Save as template" (DR9.3, DR2.7): name, description and category of the new template, whether the boards
//! inside come along, and whether the cards become sample content. One `template_save`.

use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, RichText, Ui};
use fc_core::templates::{TemplateCategory, TemplateCommand, TemplateSave};
use fc_core::{BoardId, Command};

const DIALOG_WIDTH: f32 = 360.0;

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
    let modal = egui::Modal::new(egui::Id::unique("fc-template-save")).show(ctx, |ui| {
        ui.set_width(DIALOG_WIDTH);
        ui.label(RichText::new("Save as template").font(theme::semibold(16.0)).color(theme::text_primary()));
        ui.add_space(12.0);
        fields(ui, &mut dialog);
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if crate::dashboard::primary_button(ui, "Save template").clicked() {
                choice = Choice::Save;
            }
            if ui.button("Cancel").clicked() {
                choice = Choice::Cancel;
            }
        });
    });
    if modal.should_close() && matches!(choice, Choice::Open) {
        choice = Choice::Cancel;
    }
    match choice {
        Choice::Open => app.templates_ui.save = Some(dialog),
        Choice::Cancel => {}
        Choice::Save => save(app, dialog),
    }
}

fn fields(ui: &mut Ui, dialog: &mut SaveDialog) {
    label(ui, "Name");
    ui.add(egui::TextEdit::singleline(&mut dialog.name).desired_width(f32::INFINITY));
    ui.add_space(8.0);
    label(ui, "Description");
    let description = egui::TextEdit::multiline(&mut dialog.description).desired_rows(2).desired_width(f32::INFINITY);
    ui.add(description.hint_text("What it is for"));
    ui.add_space(8.0);
    label(ui, "Category");
    egui::ComboBox::from_id_salt("fc-template-category").selected_text(dialog.category.label()).show_ui(ui, |ui| {
        for category in TemplateCategory::ALL {
            ui.selectable_value(&mut dialog.category, category, category.label());
        }
    });
    ui.add_space(8.0);
    ui.checkbox(&mut dialog.includes_sub_boards, "Include the boards inside it");
    ui.checkbox(&mut dialog.marks_sample, "Mark the cards as sample content")
        .on_hover_text("Whoever uses the template can leave them out and keep walls, headings and board cards");
    // ponytail: templates are private to this project folder; sharing with a team waits for accounts (DR10).
}

fn label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::medium(12.0)).color(theme::text_secondary()));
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
