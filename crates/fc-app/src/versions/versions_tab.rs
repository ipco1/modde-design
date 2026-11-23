//! The History window's Versions tab: save a named version, list the versions (named and automatic), and for the
//! selected one see what changed since in the open project and restore the project or one item
//! (`version_save`, `version_list`, `version_compare`, `version_restore`, `version_delete`).

use super::{Action, ago, author_name, size_label};
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, RichText};
use fc_core::BoardId;
use fc_core::author::unix_ms_now;
use fc_core::ids::VersionId;
use fc_core::versions::{self, ItemRow, VersionDiff, VersionInfo};

/// Items listed per group of the comparison, at most.
const MAX_ITEMS_SHOWN: usize = 20;
const SMALL_TEXT: f32 = 12.0;
const ROW_GAP: f32 = 4.0;

pub(super) fn show(app: &mut FrankApp, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    save_row(app, ui, actions);
    ui.add_space(8.0);
    if let Some(error) = app.versions_ui.error.take() {
        ui.label(RichText::new(error).size(SMALL_TEXT).color(theme::danger()));
    }
    if app.versions_ui.versions.is_none() && !app.versions_ui.workers.is_listing() {
        let root = app.root.clone();
        app.versions_ui.workers.list(&root);
    }
    let Some(listed) = app.versions_ui.versions.clone() else {
        ui.label(RichText::new("Reading versions…").color(theme::text_secondary()));
        return;
    };
    if listed.is_empty() {
        ui.label(RichText::new("No versions yet. They are also saved hourly while you edit.").color(theme::text_secondary()));
        return;
    }
    let project = app.ws.project_of(app.current);
    let diff = current_diff(app, project);
    let project_name = app.ws.board(project).map(|root| root.name.clone()).unwrap_or_default();
    let now_ms = unix_ms_now();
    let selected = app.versions_ui.selected;
    let is_loading = selected.is_some_and(|version| app.versions_ui.workers.is_loading(version));
    egui::ScrollArea::vertical().id_salt("fc-history-versions").auto_shrink([false, false]).show(ui, |ui| {
        for version in &listed {
            let is_selected = selected == Some(version.id);
            version_row(ui, version, is_selected, now_ms, actions);
            if is_selected {
                selected_details(ui, version.id, project, &project_name, diff.as_ref(), is_loading, actions);
            }
            ui.add_space(ROW_GAP);
        }
    });
}

fn save_row(app: &mut FrankApp, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        let field = egui::TextEdit::singleline(&mut app.versions_ui.name_draft).hint_text("Version name");
        let response = ui.add(field);
        let name = app.versions_ui.name_draft.trim().to_owned();
        let is_entered = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let is_clicked = ui.add_enabled(!name.is_empty(), egui::Button::new("Save version")).clicked();
        if (is_entered || is_clicked) && !name.is_empty() {
            actions.push(Action::SaveVersion(name));
        }
    });
}

/// The comparison of the loaded version with now for `project`, cached until the history changes.
fn current_diff(app: &mut FrankApp, project: BoardId) -> Option<VersionDiff> {
    let (version_id, version) = app.versions_ui.loaded.clone()?;
    let revision = app.journal.revision();
    let is_fresh = app.versions_ui.diff.as_ref().is_some_and(|(id, at, _)| *id == version_id && *at == revision);
    if !is_fresh {
        // The baseline holds the workspace as of the last closed transaction, with the open board's canvas.
        let now = app.journal.before_open_transaction();
        let diff = versions::compare(&version, now, Some(project));
        app.versions_ui.diff = Some((version_id, revision, diff));
    }
    app.versions_ui.diff.as_ref().map(|(_, _, diff)| diff.clone())
}

fn version_row(ui: &mut egui::Ui, version: &VersionInfo, is_selected: bool, now_ms: u64, actions: &mut Vec<Action>) {
    let title = version.title();
    let detail = format!(
        "{} · {} · {} · {} items",
        ago(version.saved.at_ms, now_ms),
        author_name(&version.saved.by),
        size_label(version.bytes),
        version.item_count,
    );
    ui.horizontal(|ui| {
        let response = ui.vertical(|ui| {
            let label = ui.selectable_label(is_selected, RichText::new(title).color(theme::text_primary()));
            ui.label(RichText::new(detail).size(SMALL_TEXT).color(theme::text_secondary()));
            label
        });
        if response.inner.clicked() && !is_selected {
            actions.push(Action::Select(version.id));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Delete").on_hover_text("Delete this version for good").clicked() {
                actions.push(Action::DeleteVersion(version.id));
            }
        });
    });
}

fn selected_details(
    ui: &mut egui::Ui,
    version: VersionId,
    project: BoardId,
    project_name: &str,
    diff: Option<&VersionDiff>,
    is_loading: bool,
    actions: &mut Vec<Action>,
) {
    egui::Frame::new().fill(theme::bg_hover()).corner_radius(6.0).inner_margin(8.0).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let Some(diff) = diff.filter(|_| !is_loading) else {
            ui.label(RichText::new("Reading the version…").size(SMALL_TEXT).color(theme::text_secondary()));
            return;
        };
        ui.label(RichText::new(summary(diff, project_name)).size(SMALL_TEXT).color(theme::text_primary()));
        if ui.button(format!("Restore project “{project_name}”")).clicked() {
            actions.push(Action::RestoreProject(version, project));
        }
        item_group(ui, "Deleted since", &diff.items_removed, version, actions);
        item_group(ui, "Changed since", &diff.items_changed, version, actions);
    });
}

/// "Since this version, in “Manor”: 3 cards added, 2 deleted, 1 changed; 1 board added."
fn summary(diff: &VersionDiff, project_name: &str) -> String {
    if diff.is_empty() {
        return format!("“{project_name}” hasn't changed since this version.");
    }
    let cards = [
        ("added", diff.items_added.len()),
        ("deleted", diff.items_removed.len()),
        ("changed", diff.items_changed.len()),
    ];
    let boards = [
        ("added", diff.boards_added.len()),
        ("deleted", diff.boards_removed.len()),
        ("changed", diff.boards_changed.len()),
    ];
    let parts = |noun: &str, counts: &[(&str, usize)]| -> Option<String> {
        let listed: Vec<String> =
            counts.iter().filter(|(_, count)| *count > 0).map(|(verb, count)| format!("{count} {verb}")).collect();
        if listed.is_empty() { None } else { Some(format!("{noun}: {}", listed.join(", "))) }
    };
    let groups: Vec<String> = [parts("cards", &cards), parts("boards", &boards)].into_iter().flatten().collect();
    format!("Since this version, in “{project_name}”: {}.", groups.join("; "))
}

fn item_group(ui: &mut egui::Ui, title: &str, rows: &[ItemRow], version: VersionId, actions: &mut Vec<Action>) {
    if rows.is_empty() {
        return;
    }
    ui.add_space(4.0);
    ui.label(RichText::new(title).size(SMALL_TEXT).color(theme::text_secondary()));
    for row in rows.iter().take(MAX_ITEMS_SHOWN) {
        ui.horizontal(|ui| {
            let label = format!("{} on “{}”", row.label, row.board_name);
            ui.label(RichText::new(label).size(SMALL_TEXT).color(theme::text_primary()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Restore").clicked() {
                    actions.push(Action::RestoreItem(version, row.board, row.item));
                }
            });
        });
    }
    let more = rows.len().saturating_sub(MAX_ITEMS_SHOWN);
    if more > 0 {
        ui.label(
            RichText::new(format!("{more} more (version_compare lists them all)"))
                .size(SMALL_TEXT)
                .color(theme::text_secondary()),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::versions::BoardRow;

    #[test]
    fn the_summary_counts_cards_and_boards_and_says_when_nothing_changed() {
        let row = |item| ItemRow { board: 1, board_name: "Manor".into(), item, label: "Note".into() };
        let diff = VersionDiff {
            items_added: vec![row(1), row(2)],
            items_removed: vec![row(3)],
            boards_added: vec![BoardRow { board: 2, name: "Cellar".into() }],
            ..Default::default()
        };
        assert_eq!(
            summary(&diff, "Manor"),
            "Since this version, in “Manor”: cards: 2 added, 1 deleted; boards: 1 added."
        );
        assert_eq!(summary(&VersionDiff::default(), "Manor"), "“Manor” hasn't changed since this version.");
    }
}
