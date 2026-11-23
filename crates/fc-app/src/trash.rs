//! The trash window (DR11.4): what was deleted, newest first and grouped by day, with tabs for what I deleted and
//! what others (agents) deleted, Restore and Delete forever on each row, Empty trash, and the project's retention.
//!
//! Opened from the sidebar's trash button. It reads `fc_core::trash::list` each frame while open (a short list) and
//! changes the trash only through `Command::Trash` and `project_update` (MCP: `trash_*`, `project_update`).

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use eframe::egui::{self, RichText, Sense, vec2};
use fc_core::author::unix_ms_now;
use fc_core::ids::TrashId;
use fc_core::project_info::{ProjectCommand, ProjectUpdate};
use fc_core::trash::{
    self, DEFAULT_RETENTION_DAYS, DeletedBy, RestoreTarget, TrashCommand, TrashDelete, TrashEmpty, TrashKind,
    TrashListArgs, TrashRestore, TrashRow,
};
use fc_core::{BoardId, Command};

const WINDOW_WIDTH: f32 = 420.0;
const WINDOW_HEIGHT: f32 = 520.0;
const ICON_SIZE: f32 = 16.0;
const ROW_GAP: f32 = 4.0;
const SMALL_TEXT: f32 = 12.0;
const MS_PER_DAY: u64 = 24 * 60 * 60 * 1_000;
/// Retentions offered in the window. Any 1–3650 days works over MCP.
// ponytail: my choice of steps (Storyflow's 7 days, a month, Milanote's 3 months, a year).
const RETENTION_CHOICES: [u32; 4] = [7, 30, 90, 365];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    All,
    Mine,
    Others,
}

impl Tab {
    fn deleted_by(self) -> Option<DeletedBy> {
        match self {
            Tab::All => None,
            Tab::Mine => Some(DeletedBy::Me),
            Tab::Others => Some(DeletedBy::Others),
        }
    }
}

/// Which projects the window lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Scope {
    /// The open board's project.
    #[default]
    ThisProject,
    Everything,
}

#[derive(Debug, Default)]
pub struct TrashState {
    is_open: bool,
    tab: Tab,
    scope: Scope,
    /// "Empty trash" was clicked once; the second click empties.
    is_confirming_empty: bool,
}

/// Opens or closes the window (sidebar button).
pub fn toggle(app: &mut FrankApp) {
    app.trash_ui.is_open = !app.trash_ui.is_open;
    app.trash_ui.is_confirming_empty = false;
}

/// What the user did in the window this frame.
enum Action {
    Restore(TrashId),
    DeleteForever(TrashId),
    Empty { project: Option<BoardId>, deleted_by: Option<DeletedBy> },
    SetRetention(BoardId, u32),
}

pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    if !app.trash_ui.is_open {
        return;
    }
    let project = app.ws.project_of(app.current);
    let scope_project = match app.trash_ui.scope {
        Scope::ThisProject => Some(project),
        Scope::Everything => None,
    };
    let args = TrashListArgs { project: scope_project, deleted_by: app.trash_ui.tab.deleted_by() };
    let rows = trash::list(&app.ws, &args);
    let project_name = app.ws.board(project).map(|root| root.name.clone()).unwrap_or_default();
    let retention = app.ws.project_info(project).trash_retention_days.unwrap_or(DEFAULT_RETENTION_DAYS);
    let mut is_open = true;
    let mut actions = Vec::new();
    let state = &mut app.trash_ui;
    egui::Window::new("Trash")
        .id(egui::Id::unique("fc-trash-window"))
        .open(&mut is_open)
        .collapsible(false)
        .default_width(WINDOW_WIDTH)
        .default_height(WINDOW_HEIGHT)
        .show(ctx, |ui| {
            header(ui, state, &project_name);
            ui.separator();
            retention_row(ui, project, retention, &mut actions);
            ui.add_space(8.0);
            list(ui, &rows, state.tab, &mut actions);
            ui.separator();
            empty_row(ui, state, &rows, scope_project, &mut actions);
        });
    app.trash_ui.is_open = is_open;
    for action in actions {
        run(app, action);
    }
}

fn header(ui: &mut egui::Ui, state: &mut TrashState, project_name: &str) {
    ui.horizontal(|ui| {
        for (tab, label) in [(Tab::All, "All"), (Tab::Mine, "Deleted by me"), (Tab::Others, "Deleted by others")] {
            if ui.selectable_label(state.tab == tab, label).clicked() {
                state.tab = tab;
                state.is_confirming_empty = false;
            }
        }
    });
    ui.horizontal(|ui| {
        let this_project = format!("“{project_name}”");
        for (scope, label) in [(Scope::ThisProject, this_project.as_str()), (Scope::Everything, "Every project")] {
            if ui.selectable_label(state.scope == scope, label).clicked() {
                state.scope = scope;
                state.is_confirming_empty = false;
            }
        }
    });
}

fn retention_row(ui: &mut egui::Ui, project: BoardId, retention: u32, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Keep deleted things for").size(SMALL_TEXT).color(theme::text_secondary()));
        egui::ComboBox::from_id_salt("fc-trash-retention").selected_text(days_label(retention)).show_ui(ui, |ui| {
            for days in RETENTION_CHOICES {
                if ui.selectable_label(days == retention, days_label(days)).clicked() && days != retention {
                    actions.push(Action::SetRetention(project, days));
                }
            }
        });
    });
}

fn list(ui: &mut egui::Ui, rows: &[TrashRow], tab: Tab, actions: &mut Vec<Action>) {
    if rows.is_empty() {
        let empty = match tab {
            Tab::Others => {
                "Nothing deleted by others. Agents' deletes land here; other people's will once boards are shared."
            }
            Tab::All | Tab::Mine => "The trash is empty.",
        };
        ui.label(RichText::new(empty).color(theme::text_secondary()));
        return;
    }
    let now_ms = unix_ms_now();
    egui::ScrollArea::vertical()
        .id_salt("fc-trash-rows")
        .auto_shrink([false, false])
        .max_height(ui.available_height() - 40.0)
        .show(ui, |ui| {
            let mut last_group = None;
            for row in rows {
                let group = day_group(row.deleted.at_ms, now_ms);
                if last_group != Some(group) {
                    last_group = Some(group);
                    ui.add_space(4.0);
                    ui.label(RichText::new(group.label()).size(SMALL_TEXT).strong().color(theme::text_secondary()));
                }
                row_ui(ui, row, now_ms, actions);
                ui.add_space(ROW_GAP);
            }
        });
}

fn row_ui(ui: &mut egui::Ui, row: &TrashRow, now_ms: u64, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(vec2(ICON_SIZE, ICON_SIZE), Sense::hover());
        icons::paint(ui.painter(), icon_rect, kind_icon(row.kind), theme::text_secondary());
        ui.vertical(|ui| {
            ui.label(RichText::new(&row.label).color(theme::text_primary()));
            ui.label(RichText::new(detail(row, now_ms)).size(SMALL_TEXT).color(theme::text_secondary()));
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Delete").on_hover_text("Delete forever").clicked() {
                actions.push(Action::DeleteForever(row.entry));
            }
            let can_restore = row.restores_to != RestoreTarget::NeedsProject;
            let restore = ui.add_enabled(can_restore, egui::Button::new("Restore").small());
            let restore = restore.on_hover_text(restore_hint(row)).on_disabled_hover_text(restore_hint(row));
            if restore.clicked() {
                actions.push(Action::Restore(row.entry));
            }
        });
    });
}

fn empty_row(
    ui: &mut egui::Ui,
    state: &mut TrashState,
    rows: &[TrashRow],
    project: Option<BoardId>,
    actions: &mut Vec<Action>,
) {
    ui.horizontal(|ui| {
        let is_empty = rows.is_empty();
        if !state.is_confirming_empty {
            if ui.add_enabled(!is_empty, egui::Button::new("Empty trash")).clicked() {
                state.is_confirming_empty = true;
            }
            return;
        }
        let count = rows.len();
        let question =
            if count == 1 { "Delete 1 thing for good?".to_owned() } else { format!("Delete {count} things for good?") };
        ui.label(RichText::new(question).color(theme::text_primary()));
        if ui.button(RichText::new("Delete for good").color(theme::danger())).clicked() {
            actions.push(Action::Empty { project, deleted_by: state.tab.deleted_by() });
            state.is_confirming_empty = false;
        }
        if ui.button("Cancel").clicked() {
            state.is_confirming_empty = false;
        }
    });
}

fn run(app: &mut FrankApp, action: Action) {
    let command = match action {
        Action::Restore(entry) => Command::Trash(TrashCommand::Restore(TrashRestore { entries: vec![entry] })),
        Action::DeleteForever(entry) => Command::Trash(TrashCommand::Delete(TrashDelete { entries: vec![entry] })),
        Action::Empty { project, deleted_by } => {
            Command::Trash(TrashCommand::Empty(TrashEmpty { project, deleted_by }))
        }
        Action::SetRetention(project, days) => {
            let update = ProjectUpdate { project, trash_retention_days: Some(days), ..Default::default() };
            Command::Project(ProjectCommand::Update(update))
        }
    };
    let is_restore = matches!(command, Command::Trash(TrashCommand::Restore(_)));
    if let Ok(outcome) = app.dispatch(command)
        && is_restore
    {
        app.status = restored_status(app, &outcome);
    }
}

/// "Restored on “Moodboard”", so the user knows where to look.
fn restored_status(app: &FrankApp, outcome: &fc_core::Outcome) -> String {
    let board = outcome.boards.first().and_then(|board| app.ws.board(*board));
    match board {
        Some(found) if found.parent.is_none() => format!("Restored project “{}”", found.name),
        Some(found) => format!("Restored “{}”", found.name),
        None => "Restored".to_owned(),
    }
}

fn kind_icon(kind: TrashKind) -> Icon {
    match kind {
        TrashKind::Items => Icon::Note,
        TrashKind::Board => Icon::SquaresFour,
        TrashKind::Project => Icon::FolderSimple,
    }
}

/// "From “Cellar” · You via kiro · 5 min ago · goes in 29 days".
fn detail(row: &TrashRow, now_ms: u64) -> String {
    let who = crate::versions::author_name(&row.deleted.by);
    let when = crate::versions::ago(row.deleted.at_ms, now_ms);
    let days_left = row.expires_at_ms.saturating_sub(now_ms).div_ceil(MS_PER_DAY);
    let goes = if days_left <= 1 { "goes within a day".to_owned() } else { format!("goes in {days_left} days") };
    match row.kind {
        TrashKind::Project => format!("{who} · {when} · {goes}"),
        TrashKind::Items | TrashKind::Board => format!("From “{}” · {who} · {when} · {goes}", row.board_name),
    }
}

fn restore_hint(row: &TrashRow) -> String {
    match row.restores_to {
        RestoreTarget::OriginalPlace => "Put it back where it was".to_owned(),
        RestoreTarget::ProjectRoot => {
            format!("“{}” is gone: it goes to the root of “{}”", row.board_name, row.project_name)
        }
        RestoreTarget::NeedsProject => format!("Restore the project “{}” first", row.project_name),
    }
}

fn days_label(days: u32) -> String {
    match days {
        7 => "1 week".to_owned(),
        30 => "30 days".to_owned(),
        90 => "3 months".to_owned(),
        365 => "1 year".to_owned(),
        days => format!("{days} days"),
    }
}

/// The day groups of the list (DR11.4.3), by UTC day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DayGroup {
    Today,
    Yesterday,
    ThisWeek,
    Earlier,
}

impl DayGroup {
    fn label(self) -> &'static str {
        match self {
            DayGroup::Today => "Today",
            DayGroup::Yesterday => "Yesterday",
            DayGroup::ThisWeek => "Earlier this week",
            DayGroup::Earlier => "Earlier",
        }
    }
}

// ponytail: UTC days, because the app has no time zone database.
fn day_group(at_ms: u64, now_ms: u64) -> DayGroup {
    let days_ago = (now_ms / MS_PER_DAY).saturating_sub(at_ms / MS_PER_DAY);
    match days_ago {
        0 => DayGroup::Today,
        1 => DayGroup::Yesterday,
        2..=6 => DayGroup::ThisWeek,
        _ => DayGroup::Earlier,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_group_by_utc_day() {
        let now = 10 * MS_PER_DAY + 1_000;
        assert_eq!(day_group(now - 500, now), DayGroup::Today);
        assert_eq!(day_group(now - MS_PER_DAY, now), DayGroup::Yesterday);
        assert_eq!(day_group(now - 3 * MS_PER_DAY, now), DayGroup::ThisWeek);
        assert_eq!(day_group(now - 9 * MS_PER_DAY, now), DayGroup::Earlier);
    }

    #[test]
    fn retention_choices_read_as_weeks_months_and_years() {
        let labels: Vec<String> = RETENTION_CHOICES.into_iter().map(days_label).collect();
        assert_eq!(labels, ["1 week", "30 days", "3 months", "1 year"]);
        assert_eq!(days_label(12), "12 days");
    }
}
