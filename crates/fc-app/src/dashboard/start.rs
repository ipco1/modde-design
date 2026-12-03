//! Home's empty states and the empty project's first screen.
//!
//! - H-01 "Create your first project": no project at all; New project and the featured templates.
//! - An empty section: nothing opened lately, or no project with the filtered statuses.
//! - D-01 "Start your idea": a floating panel on the right of an empty project's root board, offered once per
//!   project. It offers the featured templates and "See all templates"; its X closes it and leaves a clean board. A template tile applies the template to the board (`template_apply`). Which projects already closed it
//!   is view state (`DashboardState::dismissed_starts`).

use super::card::{self, TileLook};
use super::shelf::ShelfEntry;
use super::{Action, HomeSection};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Id, Rect, Ui, UiBuilder, Vec2, pos2, vec2};
use fc_core::templates::TemplateRef;

/// Template tiles under H-01's empty state (pen: 218 × 166).
const HOME_TILE_SIZE: Vec2 = vec2(220.0, 168.0);
const TILE_GAP: f32 = 16.0;
/// Between the empty state's button and the tiles.
const TILES_TOP_GAP: f32 = 56.0;
/// Height the H-01 block takes before the tiles (icon, title, text, button), to centre the whole block.
const EMPTY_STATE_HEIGHT: f32 = 140.0;

/// H-01: no project yet.
pub(super) fn first_project(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let area = ui.available_rect_before_wrap();
    let block_height = EMPTY_STATE_HEIGHT + TILES_TOP_GAP + HOME_TILE_SIZE.y;
    let top = (area.center().y - block_height / 2.0).max(area.top());
    let block = Rect::from_min_max(pos2(area.left(), top), area.max);
    ui.scope_builder(UiBuilder::new().max_rect(block), |ui| {
        let text = "A project holds your mood board and the boards inside it.";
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
        let (icon, title, text) = match app.dashboard_ui.section {
            HomeSection::Drafts => (Icon::FileText, "No drafts", "Use a project's menu to move it to Drafts."),
            HomeSection::AllProjects => (Icon::FolderSimple, "No filed projects", "Projects in Drafts are listed separately."),
            _ => (Icon::Clock, "Nothing opened lately", "Projects you open show up here, the most recent first."),
        };
        let (button_label, section) = if app.dashboard_ui.section == HomeSection::AllProjects {
            ("Drafts", HomeSection::Drafts)
        } else {
            ("All projects", HomeSection::AllProjects)
        };
        let button = widgets::empty_state(ui, icon, title, text, button_label);
        if button.is_some_and(|button| button.clicked()) {
            actions.push(Action::ShowSection(section));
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

/// Whether the D-01 popup shows this frame: an empty project root, templates suggested, not closed yet.
pub(super) fn wants_start_popup(app: &FrankApp, ctx: &egui::Context) -> bool {
    shows_start(app, ctx)
        && app.ws.templates.suggests_templates
        && !app.dashboard_ui.dismissed_starts.contains(&app.current)
}

/// What the user picked on the empty project this frame.
enum StartPick {
    Template(TemplateRef),
    Library,
    StartEmpty,
}

/// The D-01 panel floats at the canvas's right edge, where the properties panel would be, this wide.
const START_PANEL_WIDTH: f32 = 272.0;
/// Its template tiles fill the panel's width (inside a 12 px padding).
const START_TILE_SIZE: Vec2 = vec2(START_PANEL_WIDTH - 24.0, 152.0);
/// Space between the panel and the canvas edges.
const START_PANEL_MARGIN: f32 = 12.0;

/// D-01 as a floating panel on the right of the canvas, while [`wants_start_popup`]. It doesn't block the board:
/// the user can draw, drop or type, and the panel goes as soon as the board has something on it. The X closes it.
pub(super) fn show_on_canvas(app: &mut FrankApp, ctx: &egui::Context) {
    if !wants_start_popup(app, ctx) {
        return;
    }
    let canvas = app.canvas.rect;
    let corner = pos2(canvas.right() - START_PANEL_MARGIN, canvas.top() + START_PANEL_MARGIN);
    let max_height = (canvas.height() - START_PANEL_MARGIN * 2.0).max(120.0);
    let mut pick = None;
    egui::Area::new(Id::unique("fc-start-your-idea"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_TOP)
        .fixed_pos(corner)
        .show(ctx, |ui| {
            widgets::popover_frame().inner_margin(egui::Margin::same(12)).show(ui, |ui| {
                ui.set_width(START_TILE_SIZE.x);
                if widgets::modal_title_bar(ui, "Start your idea").clicked() {
                    pick = Some(StartPick::StartEmpty);
                }
                let hint = "Start from a template, or close this and use the empty board.";
                let text = egui::RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
                ui.add(egui::Label::new(text).wrap());
                ui.add_space(12.0);
                let featured = app.dashboard_ui.shelf.featured(&app.ws);
                egui::ScrollArea::vertical().max_height(max_height - 140.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = TILE_GAP / 2.0;
                    for entry in &featured {
                        let tile = card::template_tile(ui, &mut app.media, Some(entry), START_TILE_SIZE, TileLook::Card);
                        if tile.clicked() {
                            pick = Some(StartPick::Template(entry.summary.template));
                        }
                    }
                });
                ui.add_space(8.0);
                let all = ui.allocate_ui(vec2(START_TILE_SIZE.x, widgets::BUTTON_HEIGHT_MD), |ui| {
                    widgets::button(ui, ButtonKind::Ghost, ButtonSize::Medium, None, "See all templates")
                });
                if all.inner.clicked() {
                    pick = Some(StartPick::Library);
                }
            });
        });
    let Some(pick) = pick else { return };
    let board = app.current;
    app.dashboard_ui.dismissed_starts.insert(board);
    match pick {
        StartPick::StartEmpty => {}
        StartPick::Template(template) => {
            // A template that fails says why on the status line; the board stays empty.
            let _ = crate::templates::apply(app, template, board, true);
        }
        StartPick::Library => crate::templates::open_library(app),
    }
}




