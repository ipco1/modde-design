//! The live preview (DR9.1.2): a template's root content drawn over the empty board on screen, with a bar to use
//! it or not. Nothing is applied until "Use template"; leaving the board or adding a card drops the preview.

use crate::app::FrankApp;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align2, RichText, vec2};
use fc_core::templates::place::root_preview;
use fc_core::templates::query::read;
use fc_core::templates::{TemplateRef, content_of};
use fc_core::{BoardId, Document, Workspace};

/// Gap between the confirm bar and the bottom of the canvas (points), above the toolbar.
const BAR_BOTTOM_GAP: f32 = 88.0;
/// Gap between the bar's parts.
const BAR_GAP: f32 = 8.0;

pub struct Preview {
    pub board: BoardId,
    pub template: TemplateRef,
    pub name: String,
    pub keeps_sample: bool,
    pub has_sample: bool,
    /// The root content as it would land on the empty board.
    pub doc: Document,
    /// A one-project workspace holding the template's colours, fonts and labels, so the previewed cards find
    /// them by the template's own ids (the real project gets them only when the template is applied).
    pub ws: Workspace,
    /// The project of `ws`.
    pub project: BoardId,
    /// Fit the camera on the preview on its next frame.
    pub needs_fit: bool,
}

impl Preview {
    /// A preview of `template` on `board`, or `None` for a deleted template.
    pub fn new(app: &FrankApp, board: BoardId, template: TemplateRef, keeps_sample: bool) -> Option<Preview> {
        let content = content_of(&app.ws, template)?;
        let doc = root_preview(&content, keeps_sample)?;
        let name = read(&app.ws, template).map(|view| view.summary.name).unwrap_or_default();
        let has_sample = content.sample_count() > 0;
        let mut ws = Workspace::default();
        let project = ws.add_project(&name);
        if let Some(info) = ws.project_info_mut(project) {
            info.colors = content.colors.clone();
            info.fonts = content.fonts.clone();
            info.labels = content.labels.clone();
        }
        Some(Preview { board, template, name, keeps_sample, has_sample, doc, ws, project, needs_fit: true })
    }
}

/// Starts previewing `template` on the board on screen, when it is empty.
pub fn start(app: &mut FrankApp, template: TemplateRef, keeps_sample: bool) {
    if !app.doc.items.is_empty() {
        app.templates_ui.preview = None;
        return;
    }
    let is_same = app.templates_ui.preview.as_ref().is_some_and(|shown| shown.template == template);
    if is_same {
        return;
    }
    app.templates_ui.preview = Preview::new(app, app.current, template, keeps_sample);
}

/// Drops the preview once its board isn't on screen or isn't empty any more.
pub fn drop_if_stale(app: &mut FrankApp) {
    let is_stale = app
        .templates_ui
        .preview
        .as_ref()
        .is_some_and(|preview| preview.board != app.current || !app.doc.items.is_empty());
    if is_stale {
        app.templates_ui.preview = None;
    }
}

/// The bar under a preview shown from the suggestions: keep the samples or not, use it, or cancel.
pub fn confirm_bar(app: &mut FrankApp, ctx: &egui::Context) {
    if app.templates_ui.library.is_some() {
        return;
    }
    let Some(preview) = &app.templates_ui.preview else { return };
    let mut keeps_sample = preview.keeps_sample;
    let has_sample = preview.has_sample;
    let name = preview.name.clone();
    let mut action = Action::None;
    let anchor = app.canvas.rect.center_bottom() - vec2(0.0, BAR_BOTTOM_GAP);
    let id = egui::Id::unique("fc-template-preview-bar");
    let area = egui::Area::new(id).pivot(Align2::CENTER_BOTTOM).fixed_pos(anchor);
    area.show(ctx, |ui| {
        widgets::popover_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = BAR_GAP;
                let label = RichText::new(format!("Preview: {name}")).font(theme::medium(theme::UI_MD));
                ui.label(label.color(theme::text_primary()));
                if has_sample {
                    widgets::checkbox(ui, &mut keeps_sample, "Keep sample content");
                }
                if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Cancel").clicked() {
                    action = Action::Cancel;
                }
                if widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, "Use template").clicked() {
                    action = Action::Use;
                }
            });
        });
    });
    finish(app, action, keeps_sample);
}

/// What the user did with a preview this frame.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    None,
    Use,
    Cancel,
}

/// Applies the preview's template (`Use`), drops it (`Cancel`) or rebuilds it when the sample choice changed.
pub fn finish(app: &mut FrankApp, action: Action, keeps_sample: bool) {
    let Some(preview) = app.templates_ui.preview.take() else { return };
    match action {
        Action::Use => {
            super::apply(app, preview.template, preview.board, keeps_sample);
        }
        Action::Cancel => {}
        Action::None if keeps_sample != preview.keeps_sample => {
            let mut rebuilt = Preview::new(app, preview.board, preview.template, keeps_sample);
            if let Some(rebuilt) = &mut rebuilt {
                rebuilt.needs_fit = false;
            }
            app.templates_ui.preview = rebuilt;
        }
        Action::None => app.templates_ui.preview = Some(preview),
    }
}
