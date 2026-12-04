//! The History window's Changes tab (board activity, DR10.8): the transactions of this and earlier sessions, newest
//! first, with who made each one, when and which commands, and an Undo on each one of this session that isn't
//! undone. Three filters narrow the list: who, kind of change and period. They build the same [`ActivityFilter`]
//! that `history_list` takes, so the window and an agent read the same record.

use super::{Action, CONTROL_GAP, ago, author_name, list_area, two_line_row};
use crate::app::FrankApp;
use crate::i18n::tr;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, SelectOption};
use eframe::egui::{self, RichText};
use fc_core::author::unix_ms_now;
use fc_core::journal::record::{ActivityFilter, AuthorFilter, ChangeKind, TimePoint};
use fc_core::journal::{HistoryRow, UndoReport};
use fc_core::workspace::{BoardId, Workspace};

/// Rows shown at most; older transactions stay undoable over MCP.
const MAX_ROWS: usize = 100;
/// Command names listed per row, at most.
const MAX_COMMANDS: usize = 3;
/// Reasons listed under the last undo's report, at most.
const MAX_KEPT_SHOWN: usize = 8;
/// Room for a row's Undo button or its "Undone" tag.
const ROW_ACTIONS_WIDTH: f32 = 64.0;
/// Inner padding of the last undo's report box.
const REPORT_PADDING: i8 = 8;
/// Width of each filter, so the three fit the window's content width on one line.
const FILTER_WIDTH: f32 = 120.0;
const FILTER_GAP: f32 = 8.0;
/// The list is read again after this long even if nothing changed, so "Last hour" keeps moving.
const REFRESH_AFTER_MS: u64 = 60_000;
const MS_PER_HOUR: u64 = 60 * 60 * 1_000;

/// Whose changes the list shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Who {
    #[default]
    Anyone,
    You,
    Agents,
}

/// How far back the list reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Period {
    #[default]
    AllTime,
    LastHour,
    LastDay,
    LastWeek,
}

impl Period {
    fn length_ms(self) -> Option<u64> {
        match self {
            Period::AllTime => None,
            Period::LastHour => Some(MS_PER_HOUR),
            Period::LastDay => Some(24 * MS_PER_HOUR),
            Period::LastWeek => Some(7 * 24 * MS_PER_HOUR),
        }
    }
}

/// The filters as the user set them. `kind` is `None` for every kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct ChangesFilter {
    who: Who,
    kind: Option<ChangeKind>,
    period: Period,
}

impl ChangesFilter {
    /// What `history_list` would be asked for the same view, with the period counted back from `now_ms`.
    fn to_activity(self, now_ms: u64) -> ActivityFilter {
        let author = match self.who {
            Who::Anyone => None,
            Who::You => Some(AuthorFilter::User),
            Who::Agents => Some(AuthorFilter::Agents),
        };
        let since = self.period.length_ms().map(|length| TimePoint { unix_ms: now_ms.saturating_sub(length) });
        let kinds = self.kind.into_iter().collect();
        ActivityFilter { since, author, kinds, limit: Some(MAX_ROWS), ..Default::default() }
    }
}

/// The rows last read, and what they were read for.
pub(super) struct Listed {
    filter: ChangesFilter,
    journal_revision: u64,
    read_at_ms: u64,
    rows: Vec<HistoryRow>,
}

pub(super) fn show(app: &mut FrankApp, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    if let Some(report) = &app.versions_ui.last_report {
        report_box(ui, report);
        ui.add_space(CONTROL_GAP);
    }
    let hint = "Ctrl+Z undoes your own changes. Undo an agent's turn here, or with Ctrl+Alt+Z.";
    let hint = RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
    ui.add(egui::Label::new(hint).wrap());
    ui.add_space(CONTROL_GAP);
    filters_ui(app, ui);
    ui.add_space(CONTROL_GAP);
    let now_ms = unix_ms_now();
    refresh_listed(app, now_ms);
    let Some(listed) = &app.versions_ui.listed else { return };
    if listed.rows.is_empty() {
        let (title, text) = if listed.filter == ChangesFilter::default() {
            ("Nothing changed yet", "Changes you and your agents make show here.")
        } else {
            ("No changes match", "Try another person, kind of change or period.")
        };
        widgets::empty_state(ui, Icon::ClockCounterClockwise, title, text, "");
        return;
    }
    let ws = &app.ws;
    list_area(ui, "fc-history-changes", |ui| {
        for row in &listed.rows {
            row_ui(ui, row, ws, now_ms, actions);
        }
    });
}

/// Reads the activity again when the filters, the journal or the clock moved on. Frames in between reuse it, so a
/// board with thousands of saved transactions costs nothing per frame.
fn refresh_listed(app: &mut FrankApp, now_ms: u64) {
    let filter = app.versions_ui.changes_filter;
    let revision = app.journal.revision();
    let is_current = app.versions_ui.listed.as_ref().is_some_and(|listed| {
        listed.filter == filter
            && listed.journal_revision == revision
            && now_ms.saturating_sub(listed.read_at_ms) < REFRESH_AFTER_MS
    });
    if is_current {
        return;
    }
    let rows = app.journal.activity(&filter.to_activity(now_ms));
    app.versions_ui.listed = Some(Listed { filter, journal_revision: revision, read_at_ms: now_ms, rows });
}

fn filters_ui(app: &mut FrankApp, ui: &mut egui::Ui) {
    let filter = &mut app.versions_ui.changes_filter;
    let who = [
        SelectOption { value: Who::Anyone, label: "Anyone" },
        SelectOption { value: Who::You, label: "You" },
        SelectOption { value: Who::Agents, label: "Agents" },
    ];
    let mut kinds = vec![SelectOption { value: None, label: "Any change" }];
    kinds.extend(ChangeKind::ALL.iter().map(|kind| SelectOption { value: Some(*kind), label: kind_label(*kind) }));
    let period = [
        SelectOption { value: Period::AllTime, label: "All time" },
        SelectOption { value: Period::LastHour, label: "Last hour" },
        SelectOption { value: Period::LastDay, label: "Last 24 hours" },
        SelectOption { value: Period::LastWeek, label: "Last 7 days" },
    ];
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = FILTER_GAP;
        widgets::select(ui, "fc-changes-who", &mut filter.who, &who, FILTER_WIDTH);
        widgets::select(ui, "fc-changes-kind", &mut filter.kind, &kinds, FILTER_WIDTH);
        widgets::select(ui, "fc-changes-period", &mut filter.period, &period, FILTER_WIDTH);
    });
}

fn kind_label(kind: ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Create => "Added",
        ChangeKind::Edit => "Edited",
        ChangeKind::Arrange => "Moved",
        ChangeKind::Style => "Styled",
        ChangeKind::Delete => "Deleted",
        ChangeKind::Comment => "Comments",
        ChangeKind::Board => "Boards",
        ChangeKind::Undo => "Undo and restore",
    }
}

fn row_ui(ui: &mut egui::Ui, row: &HistoryRow, ws: &Workspace, now_ms: u64, actions: &mut Vec<Action>) {
    let who = author_name(&row.info.author);
    let when = ago(row.info.ended_ms, now_ms);
    let title = match board_label(ws, &row.info.boards) {
        Some(place) => format!("{who} \u{b7} {when} \u{b7} {place}"),
        None => format!("{who} \u{b7} {when}"),
    };
    let (_, mut buttons) = two_line_row(ui, &title, &commands_label(row), false, ROW_ACTIONS_WIDTH);
    if row.is_undone {
        let tag = RichText::new(tr("Undone")).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
        buttons.label(tag);
    } else if row.is_undoable
        && widgets::button(&mut buttons, ButtonKind::Secondary, ButtonSize::Small, None, "Undo").clicked()
    {
        actions.push(Action::UndoTransaction(row.info.transaction));
    }
}

/// Where a row's changes happened: the board's name, or "3 boards". `None` when it changed no board, or its one
/// board is gone since.
// ponytail: the kit's Activity row (`Collab/ActivityRow`) has no place for it; it joins the title line so a record
// that spans many boards and days says which board each row is about.
fn board_label(ws: &Workspace, boards: &[BoardId]) -> Option<String> {
    match boards {
        [] => None,
        [board] => ws.board(*board).map(|found| found.name.clone()),
        several => Some(format!("{} boards", several.len())),
    }
}

/// "12 × item create, 3 × items move" (the most used first), or "In progress" for an open turn with nothing yet.
fn commands_label(row: &HistoryRow) -> String {
    let mut parts: Vec<String> = row
        .info
        .commands
        .iter()
        .take(MAX_COMMANDS)
        .map(|command| {
            let name = command.name.replace('_', " ");
            if command.count == 1 { name } else { format!("{} × {name}", command.count) }
        })
        .collect();
    let more = row.info.commands.len().saturating_sub(MAX_COMMANDS);
    if more > 0 {
        parts.push(format!("{more} more"));
    }
    if parts.is_empty() {
        return "In progress".to_owned();
    }
    let label = parts.join(", ");
    if row.is_open { format!("{label} (in progress)") } else { label }
}

fn report_box(ui: &mut egui::Ui, report: &UndoReport) {
    let frame = egui::Frame::new().fill(theme::bg_hover()).corner_radius(theme::RADIUS_MD);
    frame.inner_margin(REPORT_PADDING).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let who = report.author.as_ref().map(author_name).unwrap_or_default();
        let headline = format!("Undid {who}: {} changes back", report.reverted);
        ui.label(RichText::new(headline).font(theme::medium(theme::UI_MD)).color(theme::text_primary()));
        if report.kept.is_empty() {
            return;
        }
        let count = report.kept.len();
        let kept = if count == 1 {
            "Kept 1 change made since:".to_owned()
        } else {
            format!("Kept {count} changes made since:")
        };
        let small = theme::regular(theme::UI_SM);
        ui.label(RichText::new(kept).font(small.clone()).color(theme::text_secondary()));
        for kept in report.kept.iter().take(MAX_KEPT_SHOWN) {
            let reason = RichText::new(format!("\u{2022} {}", kept.reason)).font(small.clone());
            ui.add(egui::Label::new(reason.color(theme::text_secondary())).wrap());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::Author;
    use fc_core::ids::TransactionId;
    use fc_core::journal::{CommandCount, TransactionInfo};

    fn row(commands: &[(&str, usize)], is_open: bool) -> HistoryRow {
        let commands =
            commands.iter().map(|(name, count)| CommandCount { name: (*name).into(), count: *count }).collect();
        let info = TransactionInfo {
            transaction: TransactionId(1),
            author: Author::User,
            started_ms: 0,
            ended_ms: 0,
            operation_count: 1,
            commands,
            ..Default::default()
        };
        HistoryRow { info, is_undone: false, is_open, is_undoable: !is_open }
    }

    #[test]
    fn a_row_names_its_most_used_commands_and_counts_the_rest() {
        let many = row(&[("item_create", 12), ("items_move", 3), ("item_update", 1), ("link_create", 1)], false);
        assert_eq!(commands_label(&many), "12 × item create, 3 × items move, item update, 1 more");
        assert_eq!(commands_label(&row(&[], true)), "In progress");
        assert_eq!(commands_label(&row(&[("item_create", 1)], true)), "item create (in progress)");
    }

    #[test]
    fn a_row_says_which_board_it_changed() {
        let mut ws = Workspace::default();
        let manor = ws.add_project("Manor");
        let cellar = ws.add_child(manor, "Cellar", fc_core::BoardKind::Board, fc_core::V2::ZERO).unwrap();
        assert_eq!(board_label(&ws, &[cellar]), Some("Cellar".to_owned()));
        assert_eq!(board_label(&ws, &[cellar, manor]), Some("2 boards".to_owned()));
        assert_eq!(board_label(&ws, &[]), None, "a change to no board names none");
        assert_eq!(board_label(&ws, &[cellar + 1_000]), None, "a board deleted since has no name to show");
    }

    #[test]
    fn the_filters_become_the_activity_filter_history_list_takes() {
        let unfiltered = ChangesFilter::default().to_activity(1_000);
        assert_eq!(unfiltered, ActivityFilter { limit: Some(MAX_ROWS), ..Default::default() });
        let filter = ChangesFilter { who: Who::Agents, kind: Some(ChangeKind::Delete), period: Period::LastHour };
        let activity = filter.to_activity(10 * MS_PER_HOUR);
        assert_eq!(activity.author, Some(AuthorFilter::Agents));
        assert_eq!(activity.kinds, vec![ChangeKind::Delete]);
        assert_eq!(activity.since, Some(TimePoint { unix_ms: 9 * MS_PER_HOUR }));
        let early = ChangesFilter { period: Period::LastWeek, ..Default::default() }.to_activity(1_000);
        assert_eq!(early.since, Some(TimePoint { unix_ms: 0 }), "a period longer than the clock stops at zero");
    }
}
