//! The trash window (DR11.4): what was deleted, newest first and grouped by day, with tabs for what I deleted and
//! what others (agents) deleted, Restore and Delete forever on each row, Empty trash, and the project's retention.
//!
//! Opened from the sidebar's trash button. It reads `fc_core::trash::list` each frame while open (a short list) and
//! changes the trash only through `Command::Trash` and `project_update` (MCP: `trash_*`, `project_update`).

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{
    self, ButtonKind, ButtonSize, IconButtonSize, Segment, SegmentContent, SelectOption, Tab as KitTab,
};
use eframe::egui::{self, Align2, Rect, RichText, Sense, pos2, vec2};
use fc_core::author::unix_ms_now;
use fc_core::ids::TrashId;
use fc_core::project_info::{ProjectCommand, ProjectUpdate};
use fc_core::trash::{
    self, DEFAULT_RETENTION_DAYS, DeletedBy, RestoreTarget, TrashCommand, TrashDelete, TrashEmpty, TrashKind,
    TrashListArgs, TrashRestore, TrashRow,
};
use fc_core::{BoardId, Command};
use crate::i18n::tr;

/// Width of the modal's content and the height of its list (points).
const CONTENT_WIDTH: f32 = 440.0;
const LIST_HEIGHT: f32 = 320.0;
/// One row: the name line and the detail line under it.
const ROW_HEIGHT: f32 = 44.0;
const ROW_PADDING_X: f32 = 8.0;
const ROW_ICON_GAP: f32 = 12.0;
/// Room the row's two icon buttons take on the right.
const ROW_ACTIONS_WIDTH: f32 = 56.0;
/// A day group's title row.
const GROUP_HEADER_HEIGHT: f32 = 28.0;
/// Space between the controls of the modal.
const CONTROL_GAP: f32 = 12.0;
/// Width of the retention select.
const RETENTION_WIDTH: f32 = 120.0;
const MS_PER_DAY: u64 = 24 * 60 * 60 * 1_000;
/// Retentions offered in the window. Any 1–3650 days works over MCP.
// ponytail: my choice of steps (Storyflow's 7 days, a month, Milanote's 3 months, a year).
pub(crate) const RETENTION_CHOICES: [u32; 4] = [7, 30, 90, 365];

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

/// The trash as a kit modal: title bar, tabs, scope and retention, the list, and Empty trash in the footer.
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
    let retention = app.ws.project_info(project).trash_retention_days.unwrap_or(DEFAULT_RETENTION_DAYS);
    let mut is_open = true;
    let mut actions = Vec::new();
    let state = &mut app.trash_ui;
    let modal = egui::Modal::new(egui::Id::unique("fc-trash-window"))
        .frame(widgets::modal_frame())
        .backdrop_color(theme::overlay_scrim());
    let shown = modal.show(ctx, |ui| {
        ui.set_width(CONTENT_WIDTH);
        if widgets::modal_title_bar(ui, "Trash").clicked() {
            is_open = false;
        }
        header(ui, state);
        ui.add_space(CONTROL_GAP);
        retention_row(ui, project, retention, &mut actions);
        ui.add_space(CONTROL_GAP);
        list(ui, &rows, state.tab, &mut actions);
        footer(ui, state, &rows, scope_project, &mut actions);
    });
    if shown.should_close() {
        is_open = false;
    }
    app.trash_ui.is_open = is_open;
    for action in actions {
        run(app, action);
    }
}

/// The tabs (who deleted it) and, under them, which projects.
fn header(ui: &mut egui::Ui, state: &mut TrashState) {
    let tabs = [
        KitTab { value: Tab::All, label: "All", count: None, tooltip: "" },
        KitTab { value: Tab::Mine, label: "Deleted by me", count: None, tooltip: "" },
        KitTab { value: Tab::Others, label: "Deleted by others", count: None, tooltip: "" },
    ];
    if widgets::tabs(ui, &mut state.tab, &tabs).changed() {
        state.is_confirming_empty = false;
    }
    ui.add_space(CONTROL_GAP);
    let scopes = [
        Segment::new(Scope::ThisProject, SegmentContent::Text("This project")),
        Segment::new(Scope::Everything, SegmentContent::Text("Every project")),
    ];
    if widgets::segmented(ui, &mut state.scope, &scopes).changed() {
        state.is_confirming_empty = false;
    }
}

fn retention_row(ui: &mut egui::Ui, project: BoardId, retention: u32, actions: &mut Vec<Action>) {
    let labels = RETENTION_CHOICES.map(days_label);
    let mut options: Vec<SelectOption<'_, u32>> =
        RETENTION_CHOICES.iter().zip(&labels).map(|(days, label)| SelectOption { value: *days, label }).collect();
    // A retention set over MCP that isn't one of the steps still shows as itself.
    let custom = days_label(retention);
    if !RETENTION_CHOICES.contains(&retention) {
        options.push(SelectOption { value: retention, label: &custom });
    }
    ui.horizontal(|ui| {
        let label = RichText::new(tr("Keep deleted things for")).font(theme::regular(theme::UI_MD));
        ui.label(label.color(theme::text_primary()));
        let mut days = retention;
        if widgets::select(ui, "fc-trash-retention", &mut days, &options, RETENTION_WIDTH).changed() {
            actions.push(Action::SetRetention(project, days));
        }
    });
}

fn list(ui: &mut egui::Ui, rows: &[TrashRow], tab: Tab, actions: &mut Vec<Action>) {
    if rows.is_empty() {
        let text = match tab {
            Tab::Others => "Agents' deletes land here; other people's will once boards are shared.",
            Tab::All | Tab::Mine => "Deleted boards and cards stay here until the time above runs out.",
        };
        let (rect, _) = ui.allocate_exact_size(vec2(CONTENT_WIDTH, LIST_HEIGHT), Sense::hover());
        let mut empty = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(0.0, LIST_HEIGHT / 4.0))));
        widgets::empty_state(&mut empty, Icon::Trash, "The trash is empty", text, "");
        return;
    }
    let now_ms = unix_ms_now();
    egui::ScrollArea::vertical()
        .id_salt("fc-trash-rows")
        .auto_shrink([false, false])
        .max_height(LIST_HEIGHT)
        .min_scrolled_height(LIST_HEIGHT)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut last_group = None;
            for row in rows {
                let group = day_group(row.deleted.at_ms, now_ms);
                if last_group != Some(group) {
                    last_group = Some(group);
                    group_header(ui, group.label());
                }
                row_ui(ui, row, now_ms, actions);
            }
        });
}

fn group_header(ui: &mut egui::Ui, label: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), GROUP_HEADER_HEIGHT), Sense::hover());
    let pos = pos2(rect.left() + ROW_PADDING_X, rect.center().y);
    let font = theme::semibold(theme::UI_SM);
    ui.painter().text(pos, Align2::LEFT_CENTER, label, font, theme::text_secondary());
}

/// One deleted thing: its kind's icon, its name and where it came from on two lines (cut with "…" before the
/// buttons), and Restore and Delete forever on the right.
fn row_ui(ui: &mut egui::Ui, row: &TrashRow, now_ms: u64, actions: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    if response.contains_pointer() {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let icon_center = pos2(rect.left() + ROW_PADDING_X + theme::ICON_SIZE / 2.0, rect.center().y);
    let icon_rect = Rect::from_center_size(icon_center, vec2(theme::ICON_SIZE, theme::ICON_SIZE));
    icons::paint(ui.painter(), icon_rect, kind_icon(row.kind), theme::icon_secondary());
    let text_left = icon_rect.right() + ROW_ICON_GAP;
    let text_width = (rect.right() - ROW_ACTIONS_WIDTH - text_left).max(0.0);
    let name_font = theme::medium(theme::UI_MD);
    let name = crate::projects::truncated(ui, &row.label, name_font, theme::text_primary(), text_width);
    let detail_text = detail(row, now_ms);
    let font = theme::regular(theme::UI_SM);
    let detail = crate::projects::truncated(ui, &detail_text, font, theme::text_secondary(), text_width);
    ui.painter().galley(pos2(text_left, rect.top() + 5.0), name, theme::text_primary());
    ui.painter().galley(pos2(text_left, rect.top() + 24.0), detail, theme::text_secondary());

    let actions_rect = Rect::from_min_max(pos2(rect.right() - ROW_ACTIONS_WIDTH, rect.top()), rect.right_bottom());
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let buttons_rect = actions_rect.shrink2(vec2(4.0, 0.0));
    let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(buttons_rect).layout(layout));
    buttons.spacing_mut().item_spacing.x = 0.0;
    let delete = widgets::icon_button(&mut buttons, Icon::Trash, IconButtonSize::Small, false, "Delete forever");
    if delete.clicked() {
        actions.push(Action::DeleteForever(row.entry));
    }
    let can_restore = !matches!(row.restores_to, RestoreTarget::NeedsProject | RestoreTarget::NeedsFrame);
    let restore_tip = restore_hint(row);
    let restore = buttons.add_enabled_ui(can_restore, |ui| {
        widgets::icon_button(ui, Icon::ArrowCounterClockwise, IconButtonSize::Small, false, &restore_tip)
    });
    if restore.inner.clicked() {
        actions.push(Action::Restore(row.entry));
    }
}

/// Empty trash (danger), and after a first click the question with "Delete for good" and Cancel.
fn footer(
    ui: &mut egui::Ui,
    state: &mut TrashState,
    rows: &[TrashRow],
    project: Option<BoardId>,
    actions: &mut Vec<Action>,
) {
    widgets::modal_footer(ui, |ui| {
        let is_empty = rows.is_empty();
        if !state.is_confirming_empty {
            let empty = ui.add_enabled_ui(!is_empty, |ui| {
                widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, Some(Icon::Trash), "Empty trash")
            });
            if empty.inner.clicked() {
                state.is_confirming_empty = true;
            }
            return;
        }
        if widgets::button(ui, ButtonKind::Danger, ButtonSize::Medium, None, "Delete for good").clicked() {
            actions.push(Action::Empty { project, deleted_by: state.tab.deleted_by() });
            state.is_confirming_empty = false;
        }
        if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Medium, None, "Cancel").clicked() {
            state.is_confirming_empty = false;
        }
        let count = rows.len();
        let question =
            if count == 1 { "Delete 1 thing for good?".to_owned() } else { format!("Delete {count} things for good?") };
        ui.label(RichText::new(question).font(theme::regular(theme::UI_MD)).color(theme::text_primary()));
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
        TrashKind::Composition => Icon::FilmStrip,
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
        TrashKind::Items | TrashKind::Board | TrashKind::Composition if row.from_tray => {
            format!("From the Unsorted tray of “{}” · {who} · {when} · {goes}", row.board_name)
        }
        TrashKind::Items | TrashKind::Board | TrashKind::Composition => {
            format!("From “{}” · {who} · {when} · {goes}", row.board_name)
        }
    }
}

fn restore_hint(row: &TrashRow) -> String {
    match row.restores_to {
        RestoreTarget::OriginalPlace if row.from_tray => "Put it back in the Unsorted tray".to_owned(),
        RestoreTarget::OriginalPlace => "Put it back where it was".to_owned(),
        RestoreTarget::ProjectRoot => {
            format!("“{}” is gone: it goes to the root of “{}”", row.board_name, row.project_name)
        }
        RestoreTarget::NeedsProject => format!("Restore the project “{}” first", row.project_name),
        RestoreTarget::NeedsFrame => "Its frame is gone: restore the frame first".to_owned(),
    }
}

/// A retention as the selects show it: "1 week", "30 days", "3 months", "1 year", else "12 days".
pub(crate) fn days_label(days: u32) -> String {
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
