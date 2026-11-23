//! The dashboard's three views of the same project list: a grid of cards (DR1.4.1), a table sorted by its column
//! headers (DR1.4.2), and a kanban with one column per status where dropping a card changes its status (DR1.4.3).
//! Each view only pushes [`Action`]s; `dashboard::apply` turns them into commands.

use super::card::{project_card, status_label};
use super::{Action, DashboardView, SMALL_SIZE, TEXT_SIZE, changed_label, project_menu, status_color};
use crate::app::FrankApp;
use crate::projects::{View, truncated};
use crate::theme;
use eframe::egui::{self, CornerRadius, Id, Popup, PopupCloseBehavior, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use fc_core::project_dashboard::{ProjectSort, ProjectSummary, person_name};
use fc_core::project_info::ProjectStatus;
use fc_core::BoardId;

const GRID_CARD_SIZE: egui::Vec2 = vec2(256.0, 232.0);
const GRID_GAP: f32 = 16.0;
const TABLE_ROW_HEIGHT: f32 = 40.0;
const TABLE_STATUS_WIDTH: f32 = 140.0;
const TABLE_OWNER_WIDTH: f32 = 120.0;
const TABLE_CHANGED_WIDTH: f32 = 140.0;
const TABLE_BOARDS_WIDTH: f32 = 72.0;
const KANBAN_COLUMN_WIDTH: f32 = 272.0;
const KANBAN_CARD_SIZE: egui::Vec2 = vec2(248.0, 176.0);
const KANBAN_GAP: f32 = 12.0;

/// Drag-and-drop payload of a project card in the kanban.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ProjectDrag(BoardId);

pub(super) fn show(
    ui: &mut Ui,
    app: &mut FrankApp,
    projects: &[ProjectSummary],
    now_ms: u64,
    actions: &mut Vec<Action>,
) {
    if projects.is_empty() {
        let text = if app.ws.projects.is_empty() { "No projects yet" } else { "No projects with these statuses" };
        ui.label(egui::RichText::new(text).font(theme::regular(TEXT_SIZE)).color(theme::text_secondary()));
        if app.dashboard_ui.view != DashboardView::Kanban {
            return;
        }
    }
    match app.dashboard_ui.view {
        DashboardView::Grid => grid(ui, app, projects, now_ms, actions),
        DashboardView::Table => table(ui, app, projects, now_ms, actions),
        DashboardView::Kanban => kanban(ui, app, projects, now_ms, actions),
    }
}

/// Opens the project on click and its menu on right-click.
fn card_interactions(response: &egui::Response, project: &ProjectSummary, actions: &mut Vec<Action>) {
    if response.clicked() {
        actions.push(Action::OpenProject(project.id));
    }
    let menu = Popup::context_menu(response).close_behavior(PopupCloseBehavior::CloseOnClick);
    menu.show(|ui| project_menu(ui, project.id, project.status, actions));
}

fn grid(ui: &mut Ui, app: &mut FrankApp, projects: &[ProjectSummary], now_ms: u64, actions: &mut Vec<Action>) {
    let view = View { ws: &app.ws, current: app.current, doc: &app.doc };
    let media = &mut app.media;
    egui::ScrollArea::vertical().id_salt("fc-dashboard-grid").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing = vec2(GRID_GAP, GRID_GAP);
        ui.horizontal_wrapped(|ui| {
            for project in projects {
                let response = project_card(ui, media, view, project, GRID_CARD_SIZE, now_ms);
                card_interactions(&response.on_hover_cursor(egui::CursorIcon::PointingHand), project, actions);
            }
        });
    });
}

/// One sortable column of the table.
struct Column {
    title: &'static str,
    sort: ProjectSort,
    width: f32,
}

fn table(ui: &mut Ui, app: &FrankApp, projects: &[ProjectSummary], now_ms: u64, actions: &mut Vec<Action>) {
    let name_width = (ui.available_width() - TABLE_STATUS_WIDTH - TABLE_OWNER_WIDTH - TABLE_CHANGED_WIDTH
        - TABLE_BOARDS_WIDTH)
        .max(160.0);
    let columns = [
        Column { title: "Name", sort: ProjectSort::Name, width: name_width },
        Column { title: "Status", sort: ProjectSort::Status, width: TABLE_STATUS_WIDTH },
        Column { title: "Owner", sort: ProjectSort::Owner, width: TABLE_OWNER_WIDTH },
        Column { title: "Last change", sort: ProjectSort::Changed, width: TABLE_CHANGED_WIDTH },
    ];
    let state = &app.dashboard_ui;
    egui::Frame::new().fill(theme::bg_panel()).corner_radius(12).stroke(Stroke::new(1.0, theme::border())).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for column in &columns {
                let arrow = match (state.sort == column.sort, state.is_descending) {
                    (true, false) => " ↑",
                    (true, true) => " ↓",
                    (false, _) => "",
                };
                if header_cell(ui, &format!("{}{arrow}", column.title), column.width).clicked() {
                    actions.push(Action::SortBy(column.sort));
                }
            }
            header_cell(ui, "Boards", TABLE_BOARDS_WIDTH);
        });
        egui::ScrollArea::vertical().id_salt("fc-dashboard-table").auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for project in projects {
                table_row(ui, app, project, &columns, now_ms, actions);
            }
        });
    });
}

fn header_cell(ui: &mut Ui, text: &str, width: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, TABLE_ROW_HEIGHT), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, theme::bg_hover());
    }
    let galley = ui.painter().layout_no_wrap(text.to_owned(), theme::medium(SMALL_SIZE), theme::text_secondary());
    ui.painter().galley(pos2(rect.left() + 16.0, rect.center().y - galley.size().y * 0.5), galley, theme::text_secondary());
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, theme::border()));
    response
}

fn table_row(
    ui: &mut Ui,
    app: &FrankApp,
    project: &ProjectSummary,
    columns: &[Column; 4],
    now_ms: u64,
    actions: &mut Vec<Action>,
) {
    let width: f32 = columns.iter().map(|column| column.width).sum::<f32>() + TABLE_BOARDS_WIDTH;
    let (rect, response) = ui.allocate_exact_size(vec2(width, TABLE_ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, CornerRadius::ZERO, theme::bg_hover());
    }
    painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, theme::border()));
    let mut x = rect.left();
    let mid_y = rect.center().y;
    let cell_text = |x: f32, text: &str, cell_width: f32, color| {
        let galley = truncated(ui, text, theme::regular(TEXT_SIZE), color, cell_width - 32.0);
        ui.painter().galley(pos2(x + 16.0, mid_y - galley.size().y * 0.5), galley, color);
    };
    cell_text(x, &project.name, columns[0].width, theme::text_primary());
    x += columns[0].width;
    status_label(ui, pos2(x + 16.0, mid_y), project);
    x += columns[1].width;
    cell_text(x, person_name(&app.ws, project.owner), columns[2].width, theme::text_secondary());
    x += columns[2].width;
    let changed = project.changed.as_ref().map_or("Never".to_owned(), |stamp| changed_label(stamp.at_ms, now_ms));
    cell_text(x, &changed, columns[3].width, theme::text_secondary());
    x += columns[3].width;
    cell_text(x, &project.boards.to_string(), TABLE_BOARDS_WIDTH, theme::text_secondary());
    card_interactions(&response.on_hover_cursor(egui::CursorIcon::PointingHand), project, actions);
}

fn kanban(ui: &mut Ui, app: &mut FrankApp, projects: &[ProjectSummary], now_ms: u64, actions: &mut Vec<Action>) {
    let shown: Vec<ProjectStatus> = if app.dashboard_ui.statuses.is_empty() {
        ProjectStatus::ALL.to_vec()
    } else {
        ProjectStatus::ALL.into_iter().filter(|status| app.dashboard_ui.statuses.contains(status)).collect()
    };
    let view = View { ws: &app.ws, current: app.current, doc: &app.doc };
    let media = &mut app.media;
    egui::ScrollArea::both().id_salt("fc-dashboard-kanban").auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = KANBAN_GAP;
            for status in shown {
                let column: Vec<&ProjectSummary> = projects.iter().filter(|project| project.status == status).collect();
                kanban_column(ui, media, view, status, &column, now_ms, actions);
            }
        });
    });
}

fn kanban_column(
    ui: &mut Ui,
    media: &mut crate::media::MediaCache,
    view: View<'_>,
    status: ProjectStatus,
    projects: &[&ProjectSummary],
    now_ms: u64,
    actions: &mut Vec<Action>,
) {
    let frame = egui::Frame::new().fill(theme::bg_section()).corner_radius(12).inner_margin(12);
    let column = frame.show(ui, |ui| {
        ui.set_width(KANBAN_COLUMN_WIDTH - 24.0);
        ui.set_min_height(240.0);
        // The columns sit in a horizontal row; a column's header and cards stack vertically.
        ui.vertical(|ui| kanban_column_content(ui, media, view, status, projects, now_ms, actions));
    });
    let drop_zone = Rect::from_min_size(column.response.rect.min, column.response.rect.size());
    let response = ui.interact(drop_zone, Id::unique(("fc-dashboard-kanban-column", status)), Sense::hover());
    let dragged = egui::DragAndDrop::payload::<ProjectDrag>(ui.ctx());
    let is_hovering_with_card = dragged.is_some() && response.contains_pointer();
    if is_hovering_with_card {
        ui.painter().rect_stroke(drop_zone, 12, Stroke::new(2.0, theme::accent()), StrokeKind::Inside);
    }
    if is_hovering_with_card
        && ui.input(|input| input.pointer.any_released())
        && let Some(dragged) = egui::DragAndDrop::take_payload::<ProjectDrag>(ui.ctx())
    {
        actions.push(Action::SetStatus(dragged.0, status));
    }
}

/// A kanban column's header (status dot, name, count) and its cards, each one draggable to another column.
fn kanban_column_content(
    ui: &mut Ui,
    media: &mut crate::media::MediaCache,
    view: View<'_>,
    status: ProjectStatus,
    projects: &[&ProjectSummary],
    now_ms: u64,
    actions: &mut Vec<Action>,
) {
    ui.horizontal(|ui| {
        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
        ui.painter().circle_filled(dot.center(), 4.0, status_color(status));
        ui.label(egui::RichText::new(status.label()).font(theme::semibold(TEXT_SIZE)).color(theme::text_primary()));
        let count = egui::RichText::new(projects.len().to_string()).font(theme::regular(SMALL_SIZE));
        ui.label(count.color(theme::text_secondary()));
    });
    ui.add_space(8.0);
    ui.spacing_mut().item_spacing.y = KANBAN_GAP;
    for project in projects {
        let response = project_card(ui, media, view, project, KANBAN_CARD_SIZE, now_ms);
        response.dnd_set_drag_payload(ProjectDrag(project.id));
        card_interactions(&response, project, actions);
    }
}
