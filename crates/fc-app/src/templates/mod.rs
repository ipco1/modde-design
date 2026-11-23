//! Templates and guides in the app (DR9, DR2.7, DR1.1.1): the template library window, "Save as template", the
//! template suggestions on an empty board, the live preview on the board, and the step view of a guide.
//!
//! Every change goes through `app.dispatch` (`Command::Template`, `Command::Guide`). The preview is UI state: the
//! template's root content is drawn over the empty board (`canvas/template_preview.rs`) and nothing is applied
//! until the user confirms.

mod library;
mod preview;
mod save;
mod step_view;
mod suggest;
mod thumbnail;
#[cfg(test)]
mod tests;

pub use preview::Preview;

use crate::app::FrankApp;
use eframe::egui;
use fc_core::templates::query::{TemplateListArgs, TemplateSummary, list};
use fc_core::templates::{TemplateApply, TemplateCommand, TemplateRef};
use fc_core::{BoardId, Command, Id};
use std::collections::HashSet;

/// What the templates area shows, besides the model.
#[derive(Default)]
pub struct TemplatesState {
    /// The library window, open on a board.
    pub library: Option<library::Library>,
    /// The "Save as template" dialog, open for a board.
    pub save: Option<save::SaveDialog>,
    /// The template shown over an empty board before it is applied (DR9.1.2).
    pub preview: Option<Preview>,
    /// The guide step shown one at a time (DR9.4.4).
    pub step_view: Option<step_view::StepView>,
    /// Boards whose suggestions the user closed this session.
    pub dismissed: HashSet<BoardId>,
}

/// Called once per frame, after the canvas: the windows and the suggestions bar.
pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    preview::drop_if_stale(app);
    suggest::show(app, ctx);
    preview::confirm_bar(app, ctx);
    library::show(app, ctx);
    save::show(app, ctx);
    step_view::show(app, ctx);
}

/// Opens the template library for the board on screen (background menu "Templates…", the suggestions' "More").
pub fn open_library(app: &mut FrankApp) {
    app.templates_ui.library = Some(library::Library::new(app.current));
}

/// Opens "Save as template" for `board` (board settings, DR2.7).
pub fn open_save_dialog(app: &mut FrankApp, board: BoardId) {
    if let Some(found) = app.ws.board(board) {
        app.templates_ui.save = Some(save::SaveDialog::new(board, &found.name));
    }
}

/// Opens the step view of a guide on the step card `item` of the board on screen (DR9.4.4).
pub fn open_step_view(app: &mut FrankApp, item: Id) {
    app.templates_ui.step_view = Some(step_view::StepView { board: app.current, item });
}

/// Applies `template` to `board` and fits the view on the result. Returns whether it worked; an error is on the
/// status line.
pub fn apply(app: &mut FrankApp, template: TemplateRef, board: BoardId, keeps_sample: bool) -> bool {
    let apply = TemplateApply { template, board, at: None, keeps_sample };
    let is_applied = app.dispatch(Command::Template(TemplateCommand::Apply(apply))).is_ok();
    if is_applied && board == app.current {
        app.canvas.fit_requested = true;
    }
    is_applied
}

/// Every template, for pickers (the new project dialog): name and reference, in library order.
pub fn choices(app: &FrankApp) -> Vec<TemplateSummary> {
    list(&app.ws, &TemplateListArgs::default())
}

/// A template picker for the new project dialog (DR1.1.1): "Blank" or one of the library's templates.
pub fn picker(ui: &mut egui::Ui, choices: &[TemplateSummary], template: &mut Option<TemplateRef>) {
    let selected = template
        .and_then(|chosen| choices.iter().find(|choice| choice.template == chosen))
        .map_or("Blank", |choice| choice.name.as_str());
    egui::ComboBox::from_id_salt("fc-template-picker").selected_text(selected).show_ui(ui, |ui| {
        ui.selectable_value(template, None, "Blank");
        for choice in choices {
            ui.selectable_value(template, Some(choice.template), &choice.name);
        }
    });
}
