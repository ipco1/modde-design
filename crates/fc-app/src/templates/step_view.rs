//! The step view of a guide (DR9.4.4): one step at a time, as a document. The front (the user's work) is
//! editable; the back (the guide) is read under it. Previous and next walk the guide's steps in order; "Show on
//! the board" goes back to the grid of cards.

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align2, RichText, Sense, Ui, vec2};
use fc_core::kinds::GuideStep;
use fc_core::kinds::guide::{self, GuideCommand, GuideStepUpdate};
use fc_core::{BoardId, Command, Id};
use crate::i18n::tr;

/// The window's content width and the height its step scrolls in (points).
const CONTENT_WIDTH: f32 = 480.0;
const STEP_HEIGHT: f32 = 400.0;
/// The progress bar under the step count.
const PROGRESS_HEIGHT: f32 = 4.0;
/// Gaps between the window's parts and between a section's heading and its text.
const PART_GAP: f32 = 12.0;
const LINE_GAP: f32 = 4.0;
/// The step's title on the front.
const STEP_TITLE_SIZE: f32 = 20.0;
const CONTENT_ROWS: usize = 6;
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
    egui::Window::new(&title)
        .id(egui::Id::unique("fc-guide-step-view"))
        .title_bar(false)
        .frame(widgets::modal_frame())
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::RIGHT_TOP)
        .default_pos(anchor)
        // Over the canvas, never over the top bar or the side panels.
        .constrain_to(app.canvas.rect)
        .show(ctx, |ui| {
            ui.set_width(CONTENT_WIDTH);
            if widgets::modal_title_bar(ui, &title).clicked() {
                is_open = false;
            }
            let step_count = steps.len();
            let label = format!("Step {} of {step_count} · {} of {} done", position + 1, progress.done, progress.total);
            ui.label(RichText::new(label).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            ui.add_space(LINE_GAP);
            progress_bar(ui, fraction(progress));
            ui.add_space(PART_GAP);
            egui::ScrollArea::vertical().max_height(STEP_HEIGHT).auto_shrink([false, true]).show(ui, |ui| {
                front(ui, &step, &mut update);
                ui.add_space(PART_GAP);
                back(ui, &step);
            });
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

/// A thin accent bar on a grey rail, `fraction` (0..=1) of the way.
fn progress_bar(ui: &mut Ui, fraction: f32) {
    let (rail, _) = ui.allocate_exact_size(vec2(ui.available_width(), PROGRESS_HEIGHT), Sense::hover());
    let radius = PROGRESS_HEIGHT / 2.0;
    ui.painter().rect_filled(rail, radius, theme::bg_pressed());
    let done = rail.with_max_x(rail.left() + rail.width() * fraction.clamp(0.0, 1.0));
    if done.width() > 0.0 {
        ui.painter().rect_filled(done, radius, theme::accent());
    }
}

fn fraction(progress: guide::Progress) -> f32 {
    if progress.total == 0 { 0.0 } else { progress.done as f32 / progress.total as f32 }
}

/// The step's front, editable: title, subtitle and the user's work (Markdown).
fn front(ui: &mut Ui, step: &GuideStep, update: &mut GuideStepUpdate) {
    let mut title = step.front.title.clone();
    let title_field =
        egui::TextEdit::singleline(&mut title).font(theme::semibold(STEP_TITLE_SIZE)).hint_text(tr("Untitled step"));
    if ui.add(title_field.desired_width(f32::INFINITY)).changed() {
        update.title = Some(title);
    }
    let mut subtitle = step.front.subtitle.clone();
    let subtitle_field =
        egui::TextEdit::singleline(&mut subtitle).font(theme::regular(theme::UI_MD)).hint_text(tr("Subtitle"));
    if ui.add(subtitle_field.desired_width(f32::INFINITY)).changed() {
        update.subtitle = Some(subtitle);
    }
    ui.add_space(PART_GAP);
    ui.label(RichText::new(tr("My work")).font(theme::medium(theme::UI_SM)).color(theme::text_secondary()));
    let mut content = step.front.content.clone();
    let content_field = egui::TextEdit::multiline(&mut content)
        .desired_rows(CONTENT_ROWS)
        .desired_width(f32::INFINITY)
        .font(theme::regular(theme::UI_MD));
    if ui.add(content_field.hint_text(tr("Your work on this step…"))).changed() {
        update.content = Some(content);
    }
}

/// The step's back, to read: each section of the guide under its heading.
fn back(ui: &mut Ui, step: &GuideStep) {
    let sections = step.back.sections();
    if sections.is_empty() {
        let hint = "This step has no guide yet. Write it in the inspector.";
        let hint = RichText::new(hint).font(theme::regular(theme::UI_SM));
        ui.add(egui::Label::new(hint.color(theme::text_secondary())).wrap());
        return;
    }
    for (heading, text) in sections {
        ui.label(RichText::new(heading).font(theme::semibold(theme::UI_SM)).color(theme::text_secondary()));
        ui.add_space(LINE_GAP);
        let body = RichText::new(fc_core::richtext::plain_text(text)).font(theme::regular(theme::UI_MD));
        ui.add(egui::Label::new(body.color(theme::text_primary())).wrap());
        ui.add_space(PART_GAP);
    }
}

fn footer(ui: &mut Ui, step: &GuideStep, steps: &[Id], position: usize, update: &mut GuideStepUpdate) -> Request {
    let mut request = Request::None;
    crate::story::window_footer(ui, |ui| {
        let next = steps.get(position + 1);
        let next_button = ui.add_enabled_ui(next.is_some(), |ui| {
            widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, Some(Icon::CaretRight), "Next")
        });
        if next_button.inner.clicked()
            && let Some(next) = next
        {
            request = Request::Go(*next);
        }
        let previous = position.checked_sub(1).and_then(|index| steps.get(index));
        let previous_button = ui.add_enabled_ui(previous.is_some(), |ui| {
            widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, Some(Icon::CaretLeft), "Previous")
        });
        if previous_button.inner.clicked()
            && let Some(previous) = previous
        {
            request = Request::Go(*previous);
        }
        let mut is_done = step.is_done;
        if widgets::checkbox(ui, &mut is_done, "Done").changed() {
            update.is_done = Some(is_done);
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Medium, None, "Show on the board").clicked() {
                request = Request::ShowOnBoard;
            }
        });
    });
    request
}

fn has_changes(update: &GuideStepUpdate) -> bool {
    update.title.is_some() || update.subtitle.is_some() || update.content.is_some() || update.is_done.is_some()
}
