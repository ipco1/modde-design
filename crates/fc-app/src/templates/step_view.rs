//! The step view of a guide (DR9.4.4): one step at a time, as a document. The front (the user's work) is
//! editable; the back (the guide) is read under it. Previous and next walk the guide's steps in order; "Show on
//! the board" goes back to the grid of cards.

use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, RichText, Ui, vec2};
use fc_core::kinds::GuideStep;
use fc_core::kinds::guide::{self, GuideCommand, GuideStepUpdate};
use fc_core::{BoardId, Command, Id};

const WINDOW_WIDTH: f32 = 520.0;
const WINDOW_HEIGHT: f32 = 560.0;
/// Gap between the window and the canvas's top-right corner (points).
const WINDOW_GAP: f32 = 16.0;

pub struct StepView {
    pub board: BoardId,
    /// The step shown.
    pub item: Id,
}

/// What the user did this frame.
enum Request {
    None,
    Close,
    Go(Id),
    ShowOnBoard,
}

pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(view) = app.templates_ui.step_view.take() else { return };
    if view.board != app.current {
        return;
    }
    let Some(step) = app.doc.item(view.item).and_then(guide::step).cloned() else { return };
    let steps: Vec<Id> = guide::steps_of(&app.doc, step.guide).iter().map(|item| item.id).collect();
    let progress = guide::progress(&app.doc, step.guide);
    let position = steps.iter().position(|id| *id == view.item).unwrap_or(0);
    let mut update = GuideStepUpdate { board: view.board, item: view.item, ..Default::default() };
    let mut request = Request::None;
    let mut is_open = true;
    let title = if step.guide_name.is_empty() { "Guide".to_owned() } else { step.guide_name.clone() };
    // Over the right of the canvas, clear of the sidebar and the breadcrumb.
    let anchor = app.canvas.rect.right_top() + vec2(-WINDOW_GAP, WINDOW_GAP);
    egui::Window::new(title)
        .id(egui::Id::unique("fc-guide-step-view"))
        .open(&mut is_open)
        .collapsible(false)
        .pivot(egui::Align2::RIGHT_TOP)
        .default_pos(anchor)
        .default_size(vec2(WINDOW_WIDTH, WINDOW_HEIGHT))
        .show(ctx, |ui| {
            let step_count = steps.len();
            let label = format!("Step {} of {step_count} · {} of {} done", position + 1, progress.done, progress.total);
            ui.label(RichText::new(label).color(theme::text_secondary()));
            ui.add(egui::ProgressBar::new(fraction(progress)).desired_height(4.0));
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(WINDOW_HEIGHT - 120.0).show(ui, |ui| {
                front(ui, &step, &mut update);
                ui.add_space(12.0);
                back(ui, &step);
            });
            ui.separator();
            request = footer(ui, &step, &steps, position, &mut update);
        });
    if !is_open {
        request = Request::Close;
    }
    if has_changes(&update) {
        // The step is on the open board, so this can't fail.
        let _ = app.dispatch(Command::Guide(GuideCommand::StepUpdate(update)));
    }
    match request {
        Request::None => app.templates_ui.step_view = Some(view),
        Request::Close => {}
        Request::Go(item) => app.templates_ui.step_view = Some(StepView { item, ..view }),
        Request::ShowOnBoard => {
            app.sel.items = steps;
            app.canvas.view.fit_selection_requested = true;
        }
    }
}

fn fraction(progress: guide::Progress) -> f32 {
    if progress.total == 0 { 0.0 } else { progress.done as f32 / progress.total as f32 }
}

/// The step's front, editable: title, subtitle and the user's work (Markdown).
fn front(ui: &mut Ui, step: &GuideStep, update: &mut GuideStepUpdate) {
    let mut title = step.front.title.clone();
    let title_field = egui::TextEdit::singleline(&mut title).font(theme::semibold(20.0)).hint_text("Untitled step");
    if ui.add(title_field.desired_width(f32::INFINITY)).changed() {
        update.title = Some(title);
    }
    let mut subtitle = step.front.subtitle.clone();
    let subtitle_field = egui::TextEdit::singleline(&mut subtitle).hint_text("Subtitle");
    if ui.add(subtitle_field.desired_width(f32::INFINITY)).changed() {
        update.subtitle = Some(subtitle);
    }
    ui.add_space(8.0);
    ui.label(RichText::new("My work").font(theme::medium(12.0)).color(theme::text_secondary()));
    let mut content = step.front.content.clone();
    let content_field = egui::TextEdit::multiline(&mut content).desired_rows(6).desired_width(f32::INFINITY);
    if ui.add(content_field.hint_text("Your work on this step…")).changed() {
        update.content = Some(content);
    }
}

/// The step's back, to read: each section of the guide under its heading.
fn back(ui: &mut Ui, step: &GuideStep) {
    let sections = step.back.sections();
    if sections.is_empty() {
        ui.label(RichText::new("This step has no guide yet. Write it in the inspector.").color(theme::text_secondary()));
        return;
    }
    for (heading, text) in sections {
        ui.label(RichText::new(heading.to_uppercase()).font(theme::medium(11.0)).color(theme::text_secondary()));
        ui.label(RichText::new(fc_core::richtext::plain_text(text)).color(theme::text_primary()));
        ui.add_space(8.0);
    }
}

fn footer(ui: &mut Ui, step: &GuideStep, steps: &[Id], position: usize, update: &mut GuideStepUpdate) -> Request {
    let mut request = Request::None;
    ui.horizontal(|ui| {
        let previous = position.checked_sub(1).and_then(|index| steps.get(index));
        if ui.add_enabled(previous.is_some(), egui::Button::new("← Previous")).clicked()
            && let Some(previous) = previous
        {
            request = Request::Go(*previous);
        }
        let mut is_done = step.is_done;
        if ui.checkbox(&mut is_done, "Done").changed() {
            update.is_done = Some(is_done);
        }
        let next = steps.get(position + 1);
        if ui.add_enabled(next.is_some(), egui::Button::new("Next →")).clicked()
            && let Some(next) = next
        {
            request = Request::Go(*next);
        }
        if ui.button("Show on the board").clicked() {
            request = Request::ShowOnBoard;
        }
    });
    request
}

fn has_changes(update: &GuideStepUpdate) -> bool {
    update.title.is_some() || update.subtitle.is_some() || update.content.is_some() || update.is_done.is_some()
}
