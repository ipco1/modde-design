//! Home's views of the same project list: a grid of cards (H-02, DR1.4.1), a list sorted by its column headers
//! (H-03, DR1.4.2) and a kanban with one column per status where dropping a card changes its status (DR1.4.3).
//! Also the Templates section's grid. Each view only pushes [`Action`]s; `dashboard::apply` turns them into
//! commands.

use super::card::{self, CardPaint, TileLook};
use super::menu::{self, MenuTarget};
use super::{Action, DashboardView, changed_label, listing, status_color};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::projects::{View, truncated};
use crate::theme;
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{
    self, Align2, CornerRadius, Id, Popup, Rect, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use fc_core::BoardId;
use fc_core::project_dashboard::{ProjectSort, ProjectSummary, person_name};
use fc_core::project_info::ProjectStatus;

/// Grid cards are at least this wide; the columns share what is left (pen: four 266 px cards at 1441 px).
const GRID_MIN_CARD_WIDTH: f32 = 240.0;
const GRID_GAP_X: f32 = 24.0;
const GRID_GAP_Y: f32 = 28.0;
const TEMPLATE_MIN_TILE_WIDTH: f32 = 220.0;
const LIST_HEADER_HEIGHT: f32 = 32.0;
const LIST_ROW_HEIGHT: f32 = 40.0;
const LIST_ROW_GAP: f32 = 2.0;
const LIST_CELL_PADDING: f32 = 12.0;
const LIST_STATUS_WIDTH: f32 = 132.0;
const LIST_OWNER_WIDTH: f32 = 172.0;
const LIST_CHANGED_WIDTH: f32 = 132.0;
const LIST_CREATED_WIDTH: f32 = 120.0;
/// The "…" column at the end of a row.
const LIST_MENU_WIDTH: f32 = 40.0;
const LIST_AVATAR_DIAMETER: f32 = 20.0;
const SORT_CARET_SIZE: f32 = 12.0;
const KANBAN_COLUMN_WIDTH: f32 = 272.0;
const KANBAN_PADDING: f32 = 12.0;
const KANBAN_GAP: f32 = 12.0;
const KANBAN_MIN_HEIGHT: f32 = 240.0;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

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
    let recent = listing::recent_projects(app);
    let targets: Vec<MenuTarget> = projects.iter().map(|project| MenuTarget::of(app, project.id, &recent)).collect();
    let view = View { ws: &app.ws, current: app.current, doc: &app.doc };
    let mut paint = CardPaint { media: &mut app.media, view, now_ms };
    match app.dashboard_ui.view {
        DashboardView::Grid => grid(ui, &mut paint, projects, &targets, actions),
        DashboardView::Table => list(ui, &app.dashboard_ui, &app.ws, projects, &targets, now_ms, actions),
        DashboardView::Kanban => kanban(ui, &mut paint, &app.dashboard_ui.statuses, projects, &targets, actions),
    }
}

/// How many columns of at least `min_width` fit in `width`, and how wide each is.
fn grid_columns(width: f32, min_width: f32) -> (usize, f32) {
    let columns = ((width + GRID_GAP_X) / (min_width + GRID_GAP_X)).floor().max(1.0);
    let column_width = ((width - GRID_GAP_X * (columns - 1.0)) / columns).floor();
    // `columns` is at least 1 and a window is a few thousand points wide, so the cast can't overflow.
    (columns as usize, column_width)
}

/// The "New project" tile, then one card per project, row by row.
fn grid(
    ui: &mut Ui,
    paint: &mut CardPaint<'_>,
    projects: &[ProjectSummary],
    targets: &[MenuTarget],
    actions: &mut Vec<Action>,
) {
    egui::ScrollArea::vertical().id_salt("fc-home-grid").auto_shrink([false, false]).show(ui, |ui| {
        let (columns, card_width) = grid_columns(ui.available_width(), GRID_MIN_CARD_WIDTH);
        let tiles = projects.len() + 1;
        ui.spacing_mut().item_spacing = vec2(GRID_GAP_X, GRID_GAP_Y);
        for row_start in (0..tiles).step_by(columns) {
            ui.horizontal_top(|ui| {
                for tile in row_start..(row_start + columns).min(tiles) {
                    let Some(index) = tile.checked_sub(1) else {
                        if card::new_project_tile(ui, card_width).clicked() {
                            actions.push(Action::NewProject);
                        }
                        continue;
                    };
                    card::project_card(ui, paint, &projects[index], card_width, &targets[index], actions);
                }
            });
        }
        ui.add_space(GRID_GAP_Y);
    });
}

/// One column of the list: its title, the sort it stands for, its width.
struct Column {
    title: &'static str,
    sort: Option<ProjectSort>,
    width: f32,
}

/// The list (pen H-03): Name, Status, Owner, Last change, Created; a click on a header sorts by it.
fn list(
    ui: &mut Ui,
    state: &super::DashboardState,
    ws: &fc_core::Workspace,
    projects: &[ProjectSummary],
    targets: &[MenuTarget],
    now_ms: u64,
    actions: &mut Vec<Action>,
) {
    let fixed = LIST_STATUS_WIDTH + LIST_OWNER_WIDTH + LIST_CHANGED_WIDTH + LIST_CREATED_WIDTH + LIST_MENU_WIDTH;
    let name_width = (ui.available_width() - fixed).max(160.0);
    let columns = [
        Column { title: "Name", sort: Some(ProjectSort::Name), width: name_width },
        Column { title: "Status", sort: Some(ProjectSort::Status), width: LIST_STATUS_WIDTH },
        Column { title: "Owner", sort: Some(ProjectSort::Owner), width: LIST_OWNER_WIDTH },
        Column { title: "Last change", sort: Some(ProjectSort::Changed), width: LIST_CHANGED_WIDTH },
        Column { title: "Created", sort: None, width: LIST_CREATED_WIDTH },
    ];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for column in &columns {
            let sorted = column.sort.filter(|sort| state.sorts_by_column && state.sort == *sort);
            let caret = sorted.map(|_| if state.is_descending { Icon::CaretDown } else { Icon::CaretUp });
            let header = header_cell(ui, column, caret);
            if let Some(sort) = column.sort
                && header.clicked()
            {
                actions.push(Action::SortBy(sort));
            }
        }
    });
    egui::ScrollArea::vertical().id_salt("fc-home-list").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = LIST_ROW_GAP;
        for (project, target) in projects.iter().zip(targets) {
            list_row(ui, ws, project, &columns, target, now_ms, actions);
        }
    });
}

fn header_cell(ui: &mut Ui, column: &Column, caret: Option<Icon>) -> egui::Response {
    let sense = if column.sort.is_some() { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(column.width, LIST_HEADER_HEIGHT), sense);
    let is_hovered = column.sort.is_some() && response.hovered();
    let color = if is_hovered { theme::text_primary() } else { theme::text_secondary() };
    let pos = pos2(rect.left() + LIST_CELL_PADDING, rect.center().y);
    let drawn = ui.painter().text(pos, Align2::LEFT_CENTER, column.title, theme::regular(theme::UI_SM), color);
    if let Some(caret) = caret {
        let caret_rect = Rect::from_min_size(
            pos2(drawn.right() + 4.0, rect.center().y - SORT_CARET_SIZE / 2.0),
            Vec2::splat(SORT_CARET_SIZE),
        );
        icons::paint(ui.painter(), caret_rect, caret, theme::icon_secondary());
    }
    response
}

fn list_row(
    ui: &mut Ui,
    ws: &fc_core::Workspace,
    project: &ProjectSummary,
    columns: &[Column; 5],
    target: &MenuTarget,
    now_ms: u64,
    actions: &mut Vec<Action>,
) {
    let width: f32 = columns.iter().map(|column| column.width).sum::<f32>() + LIST_MENU_WIDTH;
    let (rect, response) = ui.allocate_exact_size(vec2(width, LIST_ROW_HEIGHT), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let popup_id = Id::unique(("fc-home-row-menu", project.id));
    let is_menu_open = Popup::is_id_open(ui.ctx(), popup_id);
    let is_hovered = ui.rect_contains_pointer(rect) || is_menu_open;
    if is_hovered {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let mid_y = rect.center().y;
    let mut x = rect.left();
    let text = |ui: &Ui, x: f32, value: &str, cell_width: f32, color| {
        let room = cell_width - LIST_CELL_PADDING * 2.0;
        let galley = truncated(ui, value, theme::regular(theme::UI_MD), color, room);
        ui.painter().galley(pos2(x + LIST_CELL_PADDING, mid_y - galley.size().y * 0.5), galley, color);
    };
    let icon_rect = Rect::from_min_size(pos2(x + LIST_CELL_PADDING, mid_y - 8.0), Vec2::splat(theme::ICON_SIZE));
    icons::paint(ui.painter(), icon_rect, Icon::SquaresFour, theme::icon_secondary());
    let name_left = icon_rect.right() + 8.0 - LIST_CELL_PADDING;
    text(ui, name_left, &project.name, columns[0].width - (name_left - x), theme::text_primary());
    x += columns[0].width;
    card::status_label(ui, pos2(x + LIST_CELL_PADDING, mid_y), project);
    x += columns[1].width;
    let owner = person_name(ws, project.owner);
    let avatar = widgets::person_avatar(&ws.people, project.owner, owner);
    let avatar_center = pos2(x + LIST_CELL_PADDING + LIST_AVATAR_DIAMETER / 2.0, mid_y);
    widgets::paint_avatar(ui.painter(), avatar_center, LIST_AVATAR_DIAMETER, &avatar);
    let owner_left = x + LIST_AVATAR_DIAMETER + 8.0;
    text(ui, owner_left, owner, columns[2].width - LIST_AVATAR_DIAMETER - 8.0, theme::text_primary());
    x += columns[2].width;
    let changed = project.changed.as_ref().map_or("Never".to_owned(), |stamp| changed_label(stamp.at_ms, now_ms));
    text(ui, x, &changed, columns[3].width, theme::text_secondary());
    x += columns[3].width;
    let created = project.created.as_ref().map_or("—".to_owned(), |stamp| super::calendar_date(stamp.at_ms / DAY_MS));
    text(ui, x, &created, columns[4].width, theme::text_secondary());
    x += columns[4].width;
    if response.clicked() {
        actions.push(Action::OpenProject(project.id));
    }
    menu::context_menu(&response, target, actions);
    if is_hovered {
        let button_rect = Rect::from_center_size(
            pos2(x + LIST_MENU_WIDTH / 2.0, mid_y),
            Vec2::splat(theme::ICON_BUTTON_SIZE),
        );
        let mut child = ui.new_child(UiBuilder::new().max_rect(button_rect));
        let dots = widgets::icon_button(
            &mut child,
            Icon::DotsThree,
            IconButtonSize::Small,
            is_menu_open,
            "Project menu",
        );
        menu::dots_menu(&dots, popup_id, target, actions);
    }
}

/// One column per status (only the filtered ones when a filter is on); drop a card on a column to move it there.
fn kanban(
    ui: &mut Ui,
    paint: &mut CardPaint<'_>,
    statuses: &[ProjectStatus],
    projects: &[ProjectSummary],
    targets: &[MenuTarget],
    actions: &mut Vec<Action>,
) {
    let shown: Vec<ProjectStatus> = if statuses.is_empty() {
        ProjectStatus::ALL.to_vec()
    } else {
        ProjectStatus::ALL.into_iter().filter(|status| statuses.contains(status)).collect()
    };
    egui::ScrollArea::both().id_salt("fc-home-kanban").auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = KANBAN_GAP;
            for status in shown {
                kanban_column(ui, paint, status, projects, targets, actions);
            }
        });
    });
}

fn kanban_column(
    ui: &mut Ui,
    paint: &mut CardPaint<'_>,
    status: ProjectStatus,
    projects: &[ProjectSummary],
    targets: &[MenuTarget],
    actions: &mut Vec<Action>,
) {
    let frame = egui::Frame::new().fill(theme::bg_hover()).corner_radius(theme::RADIUS_XL).inner_margin(KANBAN_PADDING);
    let column = frame.show(ui, |ui| {
        let card_width = KANBAN_COLUMN_WIDTH - KANBAN_PADDING * 2.0;
        ui.set_width(card_width);
        ui.set_min_height(KANBAN_MIN_HEIGHT);
        ui.vertical(|ui| {
            let count = projects.iter().filter(|project| project.status == status).count();
            kanban_header(ui, status, count);
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = KANBAN_GAP;
            for (project, target) in projects.iter().zip(targets).filter(|(project, _)| project.status == status) {
                let response = card::project_card(ui, paint, project, card_width, target, actions);
                response.dnd_set_drag_payload(ProjectDrag(project.id));
            }
        });
    });
    let drop_zone = column.response.rect;
    let response = ui.interact(drop_zone, Id::unique(("fc-home-kanban-column", status)), Sense::hover());
    let dragged = egui::DragAndDrop::payload::<ProjectDrag>(ui.ctx());
    let is_hovering_with_card = dragged.is_some() && response.contains_pointer();
    if is_hovering_with_card {
        let stroke = Stroke::new(2.0, theme::accent());
        ui.painter().rect_stroke(drop_zone, CornerRadius::same(theme::RADIUS_XL), stroke, StrokeKind::Inside);
    }
    if is_hovering_with_card
        && ui.input(|input| input.pointer.any_released())
        && let Some(dragged) = egui::DragAndDrop::take_payload::<ProjectDrag>(ui.ctx())
    {
        actions.push(Action::SetStatus(dragged.0, status));
    }
}

/// A kanban column's header: the status dot, its name and its count.
fn kanban_header(ui: &mut Ui, status: ProjectStatus, count: usize) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    let painter = ui.painter();
    painter.circle_filled(pos2(rect.left() + 4.0, rect.center().y), 4.0, status_color(status));
    let name_pos = pos2(rect.left() + 16.0, rect.center().y);
    let name = painter.text(
        name_pos,
        Align2::LEFT_CENTER,
        status.label(),
        theme::semibold(theme::UI_MD),
        theme::text_primary(),
    );
    let count_pos = pos2(name.right() + 8.0, rect.center().y);
    painter.text(
        count_pos,
        Align2::LEFT_CENTER,
        count.to_string(),
        theme::regular(theme::UI_SM),
        theme::text_secondary(),
    );
}

/// The Templates section: every template as a tile; a click starts a new project from it.
pub(super) fn templates(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let entries = app.dashboard_ui.shelf.all(&app.ws);
    let media = &mut app.media;
    egui::ScrollArea::vertical().id_salt("fc-home-templates").auto_shrink([false, false]).show(ui, |ui| {
        let (columns, tile_width) = grid_columns(ui.available_width(), TEMPLATE_MIN_TILE_WIDTH);
        let tile_size = vec2(tile_width, (tile_width * card::THUMB_ASPECT).round() + card::TILE_FOOTER_HEIGHT);
        ui.spacing_mut().item_spacing = vec2(GRID_GAP_X, GRID_GAP_X);
        for row in entries.chunks(columns) {
            ui.horizontal_top(|ui| {
                for entry in row {
                    let tile = card::template_tile(ui, media, Some(entry), tile_size, TileLook::Card);
                    if tile.clicked() {
                        actions.push(Action::NewProjectFrom(entry.summary.template));
                    }
                }
            });
        }
    });
}
