//! Home's layout: the top bar across the window, the sidebar on the left and the open section in the rest, with
//! its header (title, status filter, order, view) and its body. Each part only pushes [`Action`]s.

use super::{Action, DashboardView, HomeSection, bar, listing, menu, sidebar, start, views};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, Segment, SegmentContent};
use eframe::egui::{self, Align, Key, Layout, Rect, Stroke, Ui, UiBuilder, pos2, vec2};
use fc_core::author::unix_ms_now;

/// Height of Home's top bar (pen `HomeTopBar`; the board screen's bar is 44).
pub(super) const HOME_BAR_HEIGHT: f32 = 56.0;
/// Space between the content area's edges and the section's title and cards.
const PAGE_MARGIN: f32 = 32.0;
/// The section title (pen: 24 px semibold).
const TITLE_SIZE: f32 = 24.0;
const HEADER_HEIGHT: f32 = 32.0;
/// Between the header and the first row of cards.
const HEADER_GAP: f32 = 28.0;
/// Between the header's controls.
const CONTROL_GAP: f32 = 8.0;

/// Draws Home into the window's `ui` and returns what the user asked for.
pub(super) fn show(app: &mut FrankApp, ui: &mut Ui) -> Vec<Action> {
    let mut actions = Vec::new();
    let window = ui.max_rect();
    ui.painter().rect_filled(window, 0.0, theme::bg_canvas());
    let bar_rect = Rect::from_min_size(window.min, vec2(window.width(), HOME_BAR_HEIGHT));
    let sidebar_rect = Rect::from_min_max(
        pos2(window.left(), bar_rect.bottom()),
        pos2(window.left() + theme::PANEL_LEFT_WIDTH, window.bottom()),
    );
    let content_rect = Rect::from_min_max(pos2(sidebar_rect.right(), bar_rect.bottom()), window.max);
    in_rect(ui, sidebar_rect, |ui| sidebar::show(app, ui, &mut actions));
    in_rect(ui, content_rect, |ui| content(app, ui, &mut actions));
    // The bar goes last so its search field and menus sit over the content when the window is short.
    in_rect(ui, bar_rect, |ui| bar::show(app, ui, &mut actions));
    let hairline = Stroke::new(1.0, theme::border());
    ui.painter().hline(window.x_range(), bar_rect.bottom() - 0.5, hairline);
    ui.painter().vline(sidebar_rect.right() - 0.5, sidebar_rect.y_range(), hairline);
    if escape_closes_home(app, ui.ctx()) {
        actions.push(Action::Close);
    }
    actions
}

/// Runs `add` in a child `Ui` that fills `rect`, clipped to it.
fn in_rect(ui: &mut Ui, rect: Rect, add: impl FnOnce(&mut Ui)) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        add(ui);
    });
}

/// Esc goes back to the board, unless a dialog, the search box or a menu takes it this frame.
fn escape_closes_home(app: &FrankApp, ctx: &egui::Context) -> bool {
    let state = &app.dashboard_ui;
    let is_something_on_top = state.dialog.is_some()
        || state.rename.is_some()
        || state.confirm_delete.is_some()
        || crate::search::covers_canvas(app)
        || egui::Popup::is_any_open(ctx);
    !is_something_on_top && ctx.input(|input| input.key_pressed(Key::Escape))
}

/// The open section: its header, then its projects or templates.
fn content(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let full = ui.max_rect();
    let inner = Rect::from_min_max(full.min + vec2(PAGE_MARGIN, PAGE_MARGIN), full.max - vec2(PAGE_MARGIN, 0.0));
    ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
        header(app, ui, actions);
        ui.add_space(HEADER_GAP);
        match app.dashboard_ui.section {
            HomeSection::Recent | HomeSection::AllProjects => projects(app, ui, actions),
            HomeSection::Templates => views::templates(app, ui, actions),
        }
    });
}

fn title(section: HomeSection) -> &'static str {
    match section {
        HomeSection::Recent => "Recent",
        HomeSection::AllProjects => "All projects",
        HomeSection::Templates => "Templates",
    }
}

/// The section's title on the left; for the project sections the status filter, the order and the view on the
/// right (pen: `Estado: todos`, `Último uso`, grid | list).
fn header(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let section = app.dashboard_ui.section;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEADER_HEIGHT), egui::Sense::hover());
    let font = theme::semibold(TITLE_SIZE);
    let title_pos = pos2(rect.left(), rect.center().y);
    ui.painter().text(title_pos, egui::Align2::LEFT_CENTER, title(section), font, theme::text_primary());
    let has_projects = !app.ws.projects.is_empty();
    if section == HomeSection::Templates || !has_projects {
        return;
    }
    let mut controls = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::right_to_left(Align::Center)));
    controls.spacing_mut().item_spacing.x = CONTROL_GAP;
    let mut view = app.dashboard_ui.view;
    let segments = [
        Segment { value: DashboardView::Grid, content: SegmentContent::Icon(Icon::SquaresFour, "Grid") },
        Segment { value: DashboardView::Table, content: SegmentContent::Icon(Icon::List, "List") },
        Segment { value: DashboardView::Kanban, content: SegmentContent::Icon(Icon::Kanban, "Kanban by status") },
    ];
    // In its own child: `segmented` allocates each segment after the track, which in a right-to-left row moves
    // the cursor back over its own left segments. The row then steps over the whole track.
    let row = controls.available_rect_before_wrap();
    let mut segment_ui = controls.new_child(UiBuilder::new().max_rect(row).layout(Layout::right_to_left(Align::Center)));
    let segmented = widgets::segmented(&mut segment_ui, &mut view, &segments);
    controls.advance_cursor_after_rect(segmented.rect);
    if segmented.changed() {
        actions.push(Action::SetView(view));
    }
    menu::order_menu(&mut controls, &app.dashboard_ui, actions);
    menu::status_filter(&mut controls, app, actions);
}

/// Recent or All projects: the first-use empty state, an empty section, or the projects in the chosen view.
fn projects(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    if app.ws.projects.is_empty() {
        start::first_project(app, ui, actions);
        return;
    }
    let projects = listing::take(app);
    if projects.is_empty() {
        start::empty_section(app, ui, actions);
    } else {
        views::show(ui, app, &projects, unix_ms_now(), actions);
    }
    listing::put_back(app, projects);
}
