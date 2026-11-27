//! Home's empty states and the empty project's first screen.
//!
//! - H-01 "Create your first project": no project at all; New project and the featured templates.
//! - An empty section: nothing opened lately, or no project with the filtered statuses.
//! - D-01 "Start your idea": an empty root board, right after a project was created. Drawn over the canvas: the
//!   text is only painted, and the button and the template tiles are small areas of their own, so a double-click
//!   anywhere else still reaches the canvas (it adds a note there). Adding a note is the Note tool's own path, a
//!   template tile applies the template to the board (`template_apply`), "See all templates" opens the library.

use super::card::{self, TileLook};
use super::shelf::ShelfEntry;
use super::{Action, HomeSection};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align2, Id, LayerId, Order, Rect, Ui, UiBuilder, Vec2, pos2, vec2};
use fc_core::templates::TemplateRef;

/// Template tiles under an empty state (pen H-01: 218 × 166; D-01: 198 × 152).
const HOME_TILE_SIZE: Vec2 = vec2(220.0, 168.0);
const CANVAS_TILE_SIZE: Vec2 = vec2(200.0, 152.0);
const TILE_GAP: f32 = 16.0;
/// Between the empty state's button and the tiles.
const TILES_TOP_GAP: f32 = 56.0;
/// Height the H-01 block takes before the tiles (icon, title, text, button), to centre the whole block.
const EMPTY_STATE_HEIGHT: f32 = 140.0;
const START_ICON_SIZE: f32 = 20.0;
const START_TITLE_SIZE: f32 = 18.0;
/// The widest line of D-01's text before it wraps.
const START_TEXT_WIDTH: f32 = 360.0;
const START_ADD_NOTE_TEXT: &str = "Add note";

/// H-01: no project yet.
pub(super) fn first_project(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let area = ui.available_rect_before_wrap();
    let block_height = EMPTY_STATE_HEIGHT + TILES_TOP_GAP + HOME_TILE_SIZE.y;
    let top = (area.center().y - block_height / 2.0).max(area.top());
    let block = Rect::from_min_max(pos2(area.left(), top), area.max);
    ui.scope_builder(UiBuilder::new().max_rect(block), |ui| {
        let text = "A project holds your mood board and the boards inside it. Start empty or from a template.";
        if let Some(button) = widgets::empty_state(ui, Icon::FilePlus, "Create your first project", text, "New project")
            && button.clicked()
        {
            actions.push(Action::NewProject);
        }
        ui.add_space(TILES_TOP_GAP);
        let featured = app.dashboard_ui.shelf.featured(&app.ws);
        if let Some(template) = template_row(ui, &mut app.media, &featured, HOME_TILE_SIZE) {
            actions.push(Action::NewProjectFrom(template));
        }
    });
}

/// A section with nothing to list: Recent before anything was opened, or a status filter that keeps nothing.
pub(super) fn empty_section(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let area = ui.available_rect_before_wrap();
    let top = (area.center().y - EMPTY_STATE_HEIGHT).max(area.top());
    let block = Rect::from_min_max(pos2(area.left(), top), area.max);
    let is_filtered = !app.dashboard_ui.statuses.is_empty();
    ui.scope_builder(UiBuilder::new().max_rect(block), |ui| {
        if is_filtered {
            let text = "No project has the statuses the filter keeps.";
            let button = widgets::empty_state(ui, Icon::FunnelSimple, "No matching projects", text, "Clear filters");
            if button.is_some_and(|button| button.clicked()) {
                actions.push(Action::ClearStatuses);
            }
            return;
        }
        let text = "Projects you open show up here, the most recent first.";
        let button = widgets::empty_state(ui, Icon::Clock, "Nothing opened lately", text, "All projects");
        if button.is_some_and(|button| button.clicked()) {
            actions.push(Action::ShowSection(HomeSection::AllProjects));
        }
    });
}

/// The featured templates side by side, centred. Returns the one clicked.
fn template_row(
    ui: &mut Ui,
    media: &mut crate::media::MediaCache,
    featured: &[&ShelfEntry],
    size: Vec2,
) -> Option<TemplateRef> {
    let count = featured.len() as f32;
    let width = count * size.x + (count - 1.0).max(0.0) * TILE_GAP;
    let left = ui.max_rect().center().x - width / 2.0;
    let row = Rect::from_min_size(pos2(left, ui.cursor().top()), vec2(width, size.y));
    let mut picked = None;
    ui.scope_builder(UiBuilder::new().max_rect(row).layout(egui::Layout::left_to_right(egui::Align::Min)), |ui| {
        ui.spacing_mut().item_spacing.x = TILE_GAP;
        for entry in featured {
            if card::template_tile(ui, media, Some(entry), size, TileLook::Card).clicked() {
                picked = Some(entry.summary.template);
            }
        }
    });
    picked
}

/// Whether the board on screen is an empty project root board: it gets "Start your idea" (D-01) instead of the
/// template suggestions bar.
pub(crate) fn is_empty_project_root(app: &FrankApp) -> bool {
    app.ws.projects.contains(&app.current) && app.doc.items.is_empty()
}

/// Whether "Start your idea" shows this frame: an empty project root with nothing else over the canvas (D-01).
fn shows_start(app: &FrankApp, ctx: &egui::Context) -> bool {
    let templates = &app.templates_ui;
    let is_dragging_files = ctx.input(|input| !input.raw.hovered_files.is_empty());
    is_empty_project_root(app)
        && !app.dashboard_ui.is_open
        && templates.preview.is_none()
        && templates.library.is_none()
        && !crate::my_tasks::is_open(app)
        && !crate::page_editor::is_open(app)
        && !crate::search::covers_canvas(app)
        && !is_dragging_files
}

/// What the user picked on the empty project this frame.
enum StartPick {
    AddNote,
    Template(TemplateRef),
    Library,
}

/// D-01 over the canvas, while [`shows_start`].
pub(super) fn show_on_canvas(app: &mut FrankApp, ctx: &egui::Context) {
    if !shows_start(app, ctx) {
        return;
    }
    let canvas = app.canvas.rect;
    let show_templates = app.ws.templates.suggests_templates;
    let tiles_height = if show_templates { TILES_TOP_GAP + CANVAS_TILE_SIZE.y + 48.0 } else { 0.0 };
    let block_height = EMPTY_STATE_HEIGHT + tiles_height;
    let top = (canvas.center().y - block_height / 2.0).max(canvas.top() + 24.0);
    let button_top = paint_start_text(ctx, canvas, top);
    let mut pick = None;
    if start_button(ctx, pos2(canvas.center().x, button_top)) {
        pick = Some(StartPick::AddNote);
    }
    if show_templates {
        let tiles_top = button_top + widgets::BUTTON_HEIGHT_MD + TILES_TOP_GAP;
        let featured = app.dashboard_ui.shelf.featured(&app.ws);
        if let Some(template) = canvas_tiles(ctx, &mut app.media, &featured, canvas.center().x, tiles_top) {
            pick = Some(StartPick::Template(template));
        }
        let library_top = tiles_top + CANVAS_TILE_SIZE.y + 16.0;
        if library_button(ctx, pos2(canvas.center().x, library_top)) {
            pick = Some(StartPick::Library);
        }
    }
    match pick {
        None => {}
        Some(StartPick::AddNote) => {
            let center = app.canvas.cam.to_world(canvas, canvas.center());
            crate::canvas::place_with_tool(app, crate::tool::Tool::Note, center);
        }
        Some(StartPick::Template(template)) => {
            let board = app.current;
            crate::templates::apply(app, template, board, true);
        }
        Some(StartPick::Library) => crate::templates::open_library(app),
    }
}

/// Paints the icon, "Start your idea" and the hint, centred on the canvas from `top`. Returns where the button goes.
fn paint_start_text(ctx: &egui::Context, canvas: Rect, top: f32) -> f32 {
    let painter = ctx
        .layer_painter(LayerId::new(Order::Middle, Id::unique("fc-start-your-idea")))
        .with_clip_rect(canvas);
    let center_x = canvas.center().x;
    let icon = Rect::from_min_size(pos2(center_x - START_ICON_SIZE / 2.0, top), Vec2::splat(START_ICON_SIZE));
    icons::paint(&painter, icon, Icon::SquaresFour, theme::icon_secondary());
    let title_top = icon.bottom() + 16.0;
    let title_font = theme::semibold(START_TITLE_SIZE);
    let title = painter.text(
        pos2(center_x, title_top),
        Align2::CENTER_TOP,
        "Start your idea",
        title_font,
        theme::text_primary(),
    );
    let hint = "Double-click the canvas to write a note, drag in images from your computer or start from a template.";
    let job = egui::text::LayoutJob {
        halign: egui::Align::Center,
        ..egui::text::LayoutJob::simple(
            hint.to_owned(),
            theme::regular(theme::UI_MD),
            theme::text_secondary(),
            START_TEXT_WIDTH,
        )
    };
    let galley = painter.layout_job(job);
    let hint_top = title.bottom() + 12.0;
    let hint_height = galley.size().y;
    painter.galley(pos2(center_x, hint_top), galley, theme::text_secondary());
    hint_top + hint_height + 16.0
}

/// "Add note", centred on `top_center`. Returns whether it was clicked.
fn start_button(ctx: &egui::Context, top_center: egui::Pos2) -> bool {
    let area = egui::Area::new(Id::unique("fc-start-add-note")).order(Order::Middle).pivot(Align2::CENTER_TOP);
    let shown = area.fixed_pos(top_center).show(ctx, |ui| {
        widgets::button(ui, ButtonKind::Primary, ButtonSize::Medium, None, START_ADD_NOTE_TEXT).clicked()
    });
    shown.inner
}

/// The featured templates in a row, centred on `center_x`. Returns the one clicked.
fn canvas_tiles(
    ctx: &egui::Context,
    media: &mut crate::media::MediaCache,
    featured: &[&ShelfEntry],
    center_x: f32,
    top: f32,
) -> Option<TemplateRef> {
    let area = egui::Area::new(Id::unique("fc-start-templates")).order(Order::Middle).pivot(Align2::CENTER_TOP);
    let shown = area.fixed_pos(pos2(center_x, top)).show(ctx, |ui| {
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = TILE_GAP;
            for entry in featured {
                if card::template_tile(ui, media, Some(entry), CANVAS_TILE_SIZE, TileLook::Card).clicked() {
                    picked = Some(entry.summary.template);
                }
            }
        });
        picked
    });
    shown.inner
}

/// "See all templates", centred on `top_center`. Returns whether it was clicked.
fn library_button(ctx: &egui::Context, top_center: egui::Pos2) -> bool {
    let area = egui::Area::new(Id::unique("fc-start-library")).order(Order::Middle).pivot(Align2::CENTER_TOP);
    let shown = area.fixed_pos(top_center).show(ctx, |ui| {
        widgets::button(ui, ButtonKind::Ghost, ButtonSize::Medium, None, "See all templates").clicked()
    });
    shown.inner
}
