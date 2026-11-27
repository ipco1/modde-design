//! The History window's Changes tab: the recent transactions, newest first, with who made each one, when and
//! which commands, and an Undo on each one that isn't undone (`history_list`, `history_transaction_undo`).

use super::{Action, CONTROL_GAP, ago, author_name, list_area, two_line_row};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, RichText};
use fc_core::author::unix_ms_now;
use fc_core::journal::{HistoryRow, UndoReport};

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

pub(super) fn show(app: &mut FrankApp, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    if let Some(report) = &app.versions_ui.last_report {
        report_box(ui, report);
        ui.add_space(CONTROL_GAP);
    }
    let hint = "Ctrl+Z undoes your own changes. Undo an agent's turn here, or with Ctrl+Alt+Z.";
    let hint = RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
    ui.add(egui::Label::new(hint).wrap());
    ui.add_space(CONTROL_GAP);
    let rows = app.journal.history();
    if rows.is_empty() {
        let text = "Changes you and your agents make show here.";
        widgets::empty_state(ui, Icon::ClockCounterClockwise, "Nothing changed yet", text, "");
        return;
    }
    let now_ms = unix_ms_now();
    list_area(ui, "fc-history-changes", |ui| {
        for row in rows.iter().take(MAX_ROWS) {
            row_ui(ui, row, now_ms, actions);
        }
    });
}

fn row_ui(ui: &mut egui::Ui, row: &HistoryRow, now_ms: u64, actions: &mut Vec<Action>) {
    let who = author_name(&row.info.author);
    let when = ago(row.info.ended_ms, now_ms);
    let title = format!("{who} \u{b7} {when}");
    let (_, mut buttons) = two_line_row(ui, &title, &commands_label(row), false, ROW_ACTIONS_WIDTH);
    if row.is_undone {
        let tag = RichText::new("Undone").font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
        buttons.label(tag);
    } else if widgets::button(&mut buttons, ButtonKind::Secondary, ButtonSize::Small, None, "Undo").clicked() {
        actions.push(Action::UndoTransaction(row.info.transaction));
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
        };
        HistoryRow { info, is_undone: false, is_open }
    }

    #[test]
    fn a_row_names_its_most_used_commands_and_counts_the_rest() {
        let many = row(&[("item_create", 12), ("items_move", 3), ("item_update", 1), ("link_create", 1)], false);
        assert_eq!(commands_label(&many), "12 × item create, 3 × items move, item update, 1 more");
        assert_eq!(commands_label(&row(&[], true)), "In progress");
        assert_eq!(commands_label(&row(&[("item_create", 1)], true)), "item create (in progress)");
    }
}
