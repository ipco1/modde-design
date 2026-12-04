//! Template suggestions on an empty board (DR9.1.4), bottom right like Milanote's template picker: a few
//! templates to preview, "More templates…" for the library, a close button for this board and "Don't suggest"
//! (`template_suggestions_set`), which turns them off for the workspace.

use super::preview;
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{self, Align2, RichText, vec2};
use fc_core::templates::{TemplateCommand, TemplateRef, TemplateSuggestionsSet, suggest};
use fc_core::Command;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use crate::i18n::tr;

/// Gap between the suggestions' rows and between their buttons.
const ROW_GAP: f32 = 8.0;
/// Gap between the bar and the canvas's right edge, and between the bar and the bottom edge, which leaves room
/// for the zoom controls under it (points).
const RIGHT_GAP: f32 = 24.0;
const BOTTOM_GAP: f32 = 80.0;

/// What the user did in the bar this frame.
enum Request {
    None,
    Preview(TemplateRef),
    More,
    Close,
    TurnOff,
}

pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    // An empty project's root board shows Home's "Start your idea" with the same templates instead (D-01).
    if !is_shown(app) || crate::dashboard::is_empty_project_root(app) {
        return;
    }
    let suggested = suggested_for_board(app);
    let mut request = Request::None;
    let anchor = app.canvas.rect.right_bottom() - vec2(RIGHT_GAP, BOTTOM_GAP);
    let id = egui::Id::unique("fc-template-suggestions");
    let area = egui::Area::new(id).pivot(Align2::RIGHT_BOTTOM).fixed_pos(anchor);
    area.show(ctx, |ui| {
        widgets::popover_frame().show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(ROW_GAP, ROW_GAP);
            ui.horizontal(|ui| {
                let title = RichText::new(tr("Start from a template")).font(theme::semibold(theme::UI_SM));
                ui.label(title.color(theme::text_primary()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let close = widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Not for this board");
                    if close.clicked() {
                        request = Request::Close;
                    }
                });
            });
            ui.horizontal(|ui| {
                for template in &suggested {
                    let (name, description) = describe(&app.ws, *template);
                    let button = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, &name);
                    if button.tooltip(&description).clicked() {
                        request = Request::Preview(*template);
                    }
                }
            });
            ui.horizontal(|ui| {
                if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "More templates\u{2026}").clicked() {
                    request = Request::More;
                }
                if widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, None, "Don't suggest").clicked() {
                    request = Request::TurnOff;
                }
            });
        });
    });
    match request {
        Request::None => {}
        Request::Preview(template) => preview::start(app, template, true),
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
        // A design space starts from G-01's frame presets (`design::empty`), not from Draft's templates.
        && !crate::design::is_design_board(app)
        && !state.dismissed.contains(&app.current)
        && state.preview.is_none()
        && state.library.is_none()
        && !app.dashboard_ui.is_open
}

/// What the bar remembers about the last suggestions: the board and name they were made for, and a fingerprint of
/// the user's templates, so a new board, a rename or a saved, renamed or deleted template asks again.
pub struct Suggested {
    board: fc_core::BoardId,
    name: String,
    library: u64,
    pub(super) templates: Vec<TemplateRef>,
}

/// The suggestions for the open board, from the cache when nothing they depend on changed.
fn suggested_for_board(app: &mut FrankApp) -> Vec<TemplateRef> {
    let name = app.ws.board(app.current).map(|board| board.name.clone()).unwrap_or_default();
    let library = library_fingerprint(&app.ws);
    let is_fresh = app.templates_ui.suggested.as_ref().is_some_and(|known| {
        known.board == app.current && known.name == name && known.library == library
    });
    if !is_fresh {
        let templates = suggest::suggest(&app.ws, &name);
        app.templates_ui.suggested = Some(Suggested { board: app.current, name, library, templates });
    }
    app.templates_ui.suggested.as_ref().map(|known| known.templates.clone()).unwrap_or_default()
}

/// A number that changes when a user template is added, deleted or edited in what the suggestions read: its id,
/// name, description and category. Cheap enough for every frame of an empty board (a few templates, short strings).
fn library_fingerprint(ws: &fc_core::Workspace) -> u64 {
    let mut hasher = DefaultHasher::new();
    for template in &ws.templates.templates {
        template.id.hash(&mut hasher);
        template.name.hash(&mut hasher);
        template.description.hash(&mut hasher);
        template.category.hash(&mut hasher);
    }
    hasher.finish()
}

/// A template's name and description for the button and its tooltip.
fn describe(ws: &fc_core::Workspace, template: TemplateRef) -> (String, String) {
    match template {
        TemplateRef::System(system) => {
            let info = system.info();
            (info.name.to_owned(), info.description.to_owned())
        }
        TemplateRef::User(id) => match ws.templates.get(id) {
            Some(found) => (found.name.clone(), found.description.clone()),
            None => ("Deleted template".to_owned(), String::new()),
        },
    }
}
