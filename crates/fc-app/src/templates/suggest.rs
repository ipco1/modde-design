//! Template suggestions on an empty board (DR9.1.4), bottom right like Milanote's template picker: a few
//! templates to preview, "More templates…" for the library, a close button for this board and "Don't suggest"
//! (`template_suggestions_set`), which turns them off for the workspace.

use super::preview;
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, Align2, RichText, vec2};
use fc_core::templates::{SystemTemplate, TemplateCommand, TemplateRef, TemplateSuggestionsSet};
use fc_core::Command;

/// The templates the bar offers.
// ponytail: a fixed list of four; suggest by the board's name or the user's own templates later.
const SUGGESTED: [SystemTemplate; 4] = [
    SystemTemplate::MoodBoard,
    SystemTemplate::Storyboard,
    SystemTemplate::CreativeBrief,
    SystemTemplate::ThreeActStory,
];
/// The close button's icon (points).
const CLOSE_ICON: f32 = 16.0;
/// Gap between the bar and the canvas's right edge, and between the bar and the bottom edge, which leaves room
/// for the zoom controls under it (points).
const RIGHT_GAP: f32 = 24.0;
const BOTTOM_GAP: f32 = 80.0;

/// What the user did in the bar this frame.
enum Request {
    None,
    Preview(SystemTemplate),
    More,
    Close,
    TurnOff,
}

pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    // An empty project's root board shows Home's "Start your idea" with the same templates instead (D-01).
    if !is_shown(app) || crate::dashboard::is_empty_project_root(app) {
        return;
    }
    let mut request = Request::None;
    let anchor = app.canvas.rect.right_bottom() - vec2(RIGHT_GAP, BOTTOM_GAP);
    let id = egui::Id::unique("fc-template-suggestions");
    let area = egui::Area::new(id).pivot(Align2::RIGHT_BOTTOM).fixed_pos(anchor);
    area.show(ctx, |ui| {
        theme::island_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Start from a template").font(theme::medium(13.0)).color(theme::text_primary()));
                if icons::icon_button(ui, Icon::X, CLOSE_ICON, false).on_hover_text("Not for this board").clicked() {
                    request = Request::Close;
                }
            });
            ui.horizontal(|ui| {
                for template in SUGGESTED {
                    if ui.button(template.info().name).on_hover_text(template.info().description).clicked() {
                        request = Request::Preview(template);
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.link("More templates…").clicked() {
                    request = Request::More;
                }
                if ui.link(RichText::new("Don't suggest").color(theme::text_secondary())).clicked() {
                    request = Request::TurnOff;
                }
            });
        });
    });
    match request {
        Request::None => {}
        Request::Preview(template) => preview::start(app, TemplateRef::System(template), true),
        Request::More => super::open_library(app),
        Request::Close => {
            app.templates_ui.dismissed.insert(app.current);
        }
        Request::TurnOff => {
            let set = TemplateSuggestionsSet { is_on: false };
            // Changing a setting can't fail.
            let _ = app.dispatch(Command::Template(TemplateCommand::SuggestionsSet(set)));
        }
    }
}

/// On an empty board, with suggestions on, not closed for this board, and nothing else covering the canvas.
pub(super) fn is_shown(app: &FrankApp) -> bool {
    let state = &app.templates_ui;
    app.ws.templates.suggests_templates
        && app.doc.items.is_empty()
        && !state.dismissed.contains(&app.current)
        && state.preview.is_none()
        && state.library.is_none()
        && !app.dashboard_ui.is_open
}
