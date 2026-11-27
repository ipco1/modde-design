//! Home's menus: the project menu of a card or a list row (H-04: open, rename, details, duplicate, status,
//! favourite, remove from recents, move to trash; open in Design and share are "Soon"), the entries the left
//! panel's project menu shares, and the header's status filter (H-03) and order menus. Each one only pushes
//! [`Action`]s.

use super::{Action, DashboardState, HomeOrder, current_order, status_color};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, CheckState, MenuRowKind, TooltipExt};
use eframe::egui::{self, Align2, Popup, PopupCloseBehavior, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2};
use eframe::egui::containers::menu::SubMenu;
use eframe::egui::{pos2, vec2};
use fc_core::BoardId;
use fc_core::project_info::ProjectStatus;

/// Width of the project menu and the header menus (pen: 240).
const MENU_WIDTH: f32 = 240.0;
const FILTER_MENU_WIDTH: f32 = 220.0;
/// The header's menu buttons (pen: `Estado: todos ▾`, `Último uso ▾`).
const MENU_BUTTON_HEIGHT: f32 = 32.0;
const MENU_BUTTON_PADDING_X: f32 = 10.0;
const MENU_BUTTON_GAP: f32 = 6.0;
const CARET_SIZE: f32 = 12.0;

/// What a project menu knows about its project.
pub(super) struct MenuTarget {
    pub project: BoardId,
    pub status: ProjectStatus,
    pub is_favourite: bool,
    pub is_recent: bool,
}

impl MenuTarget {
    pub(super) fn of(app: &FrankApp, project: BoardId, recent: &[(BoardId, u64)]) -> MenuTarget {
        MenuTarget {
            project,
            status: app.ws.project_info(project).status,
            is_favourite: super::listing::is_favourite(app, project),
            is_recent: recent.iter().any(|(opened, _)| *opened == project),
        }
    }
}

/// Opens the project menu on a right-click on `response` (a card or a row).
pub(super) fn context_menu(response: &Response, target: &MenuTarget, actions: &mut Vec<Action>) {
    let menu = Popup::context_menu(response).frame(widgets::menu_frame()).width(MENU_WIDTH);
    menu.close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| project_menu(ui, target, actions));
}

/// Opens the project menu under the "…" button `response`, as the popup `popup_id` (the card keeps the button
/// shown while it is open).
pub(super) fn dots_menu(response: &Response, popup_id: egui::Id, target: &MenuTarget, actions: &mut Vec<Action>) {
    let menu = Popup::menu(response).id(popup_id).frame(widgets::menu_frame()).width(MENU_WIDTH);
    menu.close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| project_menu(ui, target, actions));
}

/// The project menu (pen H-04). Closes itself when an entry was picked.
fn project_menu(ui: &mut Ui, target: &MenuTarget, actions: &mut Vec<Action>) {
    let picked_before = actions.len();
    let project = target.project;
    ui.set_min_width(MENU_WIDTH - 8.0);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    push_on_click(ui, actions, MenuRowKind::Default, Some(Icon::NotePencil), "Open in Draft", Action::OpenProject(project));
    // ponytail: Design mode isn't built (pen G-01..G-13); the entry is disabled with "Soon".
    ui.add_enabled_ui(false, |ui| {
        widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::PenNib), "Open in Design", "Soon")
            .tooltip("Design mode is coming soon");
    });
    widgets::menu_separator(ui);
    push_on_click(ui, actions, MenuRowKind::Default, Some(Icon::PencilSimple), "Rename", Action::Rename(project));
    project_entries(ui, project, target.status, actions);
    // ponytail: sharing needs accounts and a server (DR10); the board screen's Share has what works locally.
    ui.add_enabled_ui(false, |ui| {
        widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::ShareNetwork), "Share", "Soon")
            .tooltip("Sharing with people is coming soon");
    });
    let favourite_label = if target.is_favourite { "Remove from favourites" } else { "Add to favourites" };
    push_on_click(ui, actions, MenuRowKind::Default, Some(Icon::Star), favourite_label, Action::ToggleFavourite(project));
    widgets::menu_separator(ui);
    ui.add_enabled_ui(target.is_recent, |ui| {
        push_on_click(ui, actions, MenuRowKind::Default, None, "Remove from recents", Action::RemoveFromRecents(project));
    });
    push_on_click(ui, actions, MenuRowKind::Danger, Some(Icon::Trash), "Move to trash…", Action::AskDelete(project));
    if actions.len() > picked_before {
        ui.close();
    }
}

fn push_on_click(
    ui: &mut Ui,
    actions: &mut Vec<Action>,
    kind: MenuRowKind,
    icon: Option<Icon>,
    label: &str,
    action: Action,
) {
    if widgets::menu_row(ui, kind, icon, label, "").clicked() {
        actions.push(action);
    }
}

/// Details, status and duplicate: the entries every project menu has (the left panel adds them to its own).
pub(crate) fn project_entries(ui: &mut Ui, project: BoardId, status: ProjectStatus, actions: &mut Vec<Action>) {
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Info), "Project details…", "").clicked() {
        actions.push(Action::Details(project));
    }
    if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::Copy), "Duplicate", "").clicked() {
        actions.push(Action::Duplicate(project));
    }
    let status_row = widgets::menu_row(ui, MenuRowKind::Submenu, Some(Icon::CircleHalf), "Change status", "");
    SubMenu::new().show(ui, &status_row, |ui| {
        ui.set_min_width(FILTER_MENU_WIDTH - 8.0);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for choice in ProjectStatus::ALL {
            let kind = if choice == status { MenuRowKind::Checked } else { MenuRowKind::Default };
            if status_row_entry(ui, kind, choice).clicked() {
                actions.push(Action::SetStatus(project, choice));
                ui.close();
            }
        }
    });
}

/// A menu row with a status dot before the status's name (the check, when it is the current one, goes first).
fn status_row_entry(ui: &mut Ui, kind: MenuRowKind, status: ProjectStatus) -> Response {
    let response = widgets::menu_row(ui, kind, None, "", "");
    let dot = pos2(response.rect.left() + 36.0, response.rect.center().y);
    let painter = ui.painter();
    painter.circle_filled(dot, 3.0, status_color(status));
    let label_pos = pos2(dot.x + 10.0, dot.y);
    let font = theme::regular(theme::UI_MD);
    painter.text(label_pos, Align2::LEFT_CENTER, status.label(), font, theme::text_primary());
    response
}

/// "Status: all ▾" and its menu: a checkbox per status and "Clear filters" (pen H-03).
pub(super) fn status_filter(ui: &mut Ui, app: &FrankApp, actions: &mut Vec<Action>) {
    let statuses = &app.dashboard_ui.statuses;
    let label = match statuses.as_slice() {
        [] => "Status: all".to_owned(),
        [status] => format!("Status: {}", status.label()),
        several => format!("Status: {}", several.len()),
    };
    let button = menu_button(ui, Icon::FunnelSimple, &label);
    let menu = Popup::menu(&button).frame(widgets::menu_frame()).width(FILTER_MENU_WIDTH);
    menu.close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(FILTER_MENU_WIDTH - 8.0);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        widgets::menu_header(ui, "Status");
        for status in ProjectStatus::ALL {
            let count = app.ws.projects.iter().filter(|project| app.ws.project_info(**project).status == status).count();
            let state = if statuses.contains(&status) { CheckState::Checked } else { CheckState::Unchecked };
            if filter_row(ui, state, status, count).clicked() {
                actions.push(Action::ToggleStatus(status));
            }
        }
        widgets::menu_separator(ui);
        ui.add_enabled_ui(!statuses.is_empty(), |ui| {
            if widgets::menu_row(ui, MenuRowKind::Default, None, "Clear filters", "").clicked() {
                actions.push(Action::ClearStatuses);
                ui.close();
            }
        });
    });
}

/// One status of the filter: a checkbox, the status's dot and name, and how many projects have it.
fn filter_row(ui: &mut Ui, state: CheckState, status: ProjectStatus, count: usize) -> Response {
    let response = widgets::menu_row(ui, MenuRowKind::Default, None, "", &count.to_string());
    let rect = response.rect;
    let box_rect = Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), Vec2::splat(14.0));
    paint_checkbox(ui, box_rect, state == CheckState::Checked);
    let dot = pos2(rect.left() + 36.0, rect.center().y);
    let painter = ui.painter();
    painter.circle_filled(dot, 3.0, status_color(status));
    let font = theme::regular(theme::UI_MD);
    painter.text(pos2(dot.x + 10.0, dot.y), Align2::LEFT_CENTER, status.label(), font, theme::text_primary());
    response
}

/// The kit's checkbox look (`Checkbox`) inside a menu row, which takes the click itself.
// ponytail: `widgets::checkbox` allocates its own row; a paint-only variant there would replace this.
fn paint_checkbox(ui: &Ui, rect: Rect, is_checked: bool) {
    let painter = ui.painter();
    if is_checked {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::accent());
        let check = rect.shrink(1.0);
        icons::paint(painter, check, Icon::Check, theme::icon_on_accent());
    } else {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_panel());
        painter.rect_stroke(rect, theme::RADIUS_SM, Stroke::new(1.0, theme::border_strong()), StrokeKind::Inside);
    }
}

/// "Last opened ▾" and its menu of orders.
pub(super) fn order_menu(ui: &mut Ui, state: &DashboardState, actions: &mut Vec<Action>) {
    let current = current_order(state);
    let label = current.map_or("Custom order", HomeOrder::label);
    let button = menu_button(ui, Icon::SortAscending, label);
    let menu = Popup::menu(&button).frame(widgets::menu_frame()).width(FILTER_MENU_WIDTH);
    menu.close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_min_width(FILTER_MENU_WIDTH - 8.0);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        widgets::menu_header(ui, "Order");
        for order in HomeOrder::ALL {
            let kind = if current == Some(order) { MenuRowKind::Checked } else { MenuRowKind::Default };
            if widgets::menu_row(ui, kind, None, order.label(), "").clicked() {
                actions.push(Action::Order(order));
                ui.close();
            }
        }
    });
}

/// A secondary button with a leading icon and a trailing caret that opens a menu (pen: the header's
/// `Estado: todos ▾`).
// ponytail: move to widgets.rs as the kit's menu button (a `Button/secondary` with a caret) once a second screen
// needs it.
fn menu_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let font = theme::medium(theme::UI_MD);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, theme::text_primary());
    let width = MENU_BUTTON_PADDING_X * 2.0
        + theme::ICON_SIZE
        + MENU_BUTTON_GAP
        + galley.size().x
        + MENU_BUTTON_GAP
        + CARET_SIZE;
    let (rect, response) = ui.allocate_exact_size(vec2(width, MENU_BUTTON_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, label));
    let is_open = Popup::is_id_open(ui.ctx(), Popup::default_response_id(&response));
    let painter = ui.painter();
    let fill = if is_open || response.is_pointer_button_down_on() {
        theme::bg_pressed()
    } else if response.hovered() {
        theme::bg_hover()
    } else {
        theme::bg_panel()
    };
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    painter.rect_stroke(rect, theme::RADIUS_MD, Stroke::new(1.0, theme::border()), StrokeKind::Inside);
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let icon_rect = Rect::from_min_size(
        pos2(rect.left() + MENU_BUTTON_PADDING_X, rect.center().y - theme::ICON_SIZE / 2.0),
        Vec2::splat(theme::ICON_SIZE),
    );
    icons::paint(painter, icon_rect, icon, theme::icon_default());
    let text_pos = pos2(icon_rect.right() + MENU_BUTTON_GAP, rect.center().y - galley.size().y / 2.0);
    let text_width = galley.size().x;
    painter.galley(text_pos, galley, theme::text_primary());
    let caret = if is_open { Icon::CaretUp } else { Icon::CaretDown };
    let caret_rect = Rect::from_min_size(
        pos2(text_pos.x + text_width + MENU_BUTTON_GAP, rect.center().y - CARET_SIZE / 2.0),
        Vec2::splat(CARET_SIZE),
    );
    icons::paint(painter, caret_rect, caret, theme::icon_secondary());
    response
}
