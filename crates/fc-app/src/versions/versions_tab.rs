//! The History window's Versions tab: save a named version, list the versions (named and automatic), and for the
//! selected one see what changed since in the open project and restore the project or one item
//! (`version_save`, `version_list`, `version_compare`, `version_restore`, `version_delete`).

use super::{Action, CONTROL_GAP, ago, author_name, list_area, size_label, two_line_row};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, TooltipExt};
use eframe::egui::{self, RichText};
use fc_core::BoardId;
use fc_core::author::unix_ms_now;
use fc_core::ids::VersionId;
use fc_core::versions::{self, ItemRow, VersionDiff, VersionInfo};

/// Items listed per group of the comparison, at most.
const MAX_ITEMS_SHOWN: usize = 20;
/// Room for a version row's delete button.
const ROW_ACTIONS_WIDTH: f32 = 28.0;
/// Room for an item row's Restore button in the comparison.
const ITEM_ACTIONS_WIDTH: f32 = 72.0;
/// Inner padding of the selected version's details.
const DETAILS_PADDING: i8 = 8;
const DETAILS_GAP: f32 = 8.0;
/// One item of the comparison: its name on one line.
const ITEM_ROW_HEIGHT: f32 = 28.0;

fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).font(theme::regular(theme::UI_SM))
}

pub(super) fn show(app: &mut FrankApp, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    save_row(app, ui, actions);
    ui.add_space(CONTROL_GAP);
    if let Some(error) = app.versions_ui.error.take() {
        ui.add(egui::Label::new(small(error).color(theme::danger())).wrap());
    }
    if app.versions_ui.versions.is_none() && !app.versions_ui.workers.is_listing() {
        let root = app.root.clone();
        app.versions_ui.workers.list(&root);
    }
    let Some(listed) = app.versions_ui.versions.clone() else {
        // E-02: the list's shape while the worker reads the folder.
        for _ in 0..3 {
            widgets::skeleton_block(ui, egui::vec2(ui.available_width(), super::ROW_HEIGHT - 8.0));
            ui.add_space(8.0);
        }
        return;
    };
    if listed.is_empty() {
        let text = "Name one above. They are also saved hourly while you edit, and before an agent's big turn.";
        widgets::empty_state(ui, Icon::ClockCounterClockwise, "No versions yet", text, "");
        return;
    }
    let project = app.ws.project_of(app.current);
    let diff = current_diff(app, project);
    let project_name = app.ws.board(project).map(|root| root.name.clone()).unwrap_or_default();
    let now_ms = unix_ms_now();
    let selected = app.versions_ui.selected;
    let is_loading = selected.is_some_and(|version| app.versions_ui.workers.is_loading(version));
    list_area(ui, "fc-history-versions", |ui| {
        for version in &listed {
            let is_selected = selected == Some(version.id);
            version_row(ui, version, is_selected, now_ms, actions);
            if is_selected {
                selected_details(ui, version.id, project, &project_name, diff.as_ref(), is_loading, actions);
            }
        }
    });
}

fn save_row(app: &mut FrankApp, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        let name = app.versions_ui.name_draft.trim().to_owned();
        let save = ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let save = ui.add_enabled_ui(!name.is_empty(), |ui| {
                widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, None, "Save version")
            });
            let width = ui.available_width();
            let field = widgets::Input::new(&mut app.versions_ui.name_draft).hint("Version name").width(width);
            (save.inner, field.id_salt("fc-version-name").show(ui))
        });
        let (save, field) = save.inner;
        let is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        if (is_entered || save.clicked()) && !name.is_empty() {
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
    let (row, mut buttons) = two_line_row(ui, &title, &detail, is_selected, ROW_ACTIONS_WIDTH);
    let delete_tip = "Delete this version for good";
    let delete = widgets::icon_button(&mut buttons, Icon::Trash, IconButtonSize::Small, false, delete_tip);
    if delete.clicked() {
        actions.push(Action::DeleteVersion(version.id));
    } else if row.clicked() && !is_selected {
        actions.push(Action::Select(version.id));
    }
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
    let frame = egui::Frame::new().fill(theme::bg_hover()).corner_radius(theme::RADIUS_MD);
    frame.inner_margin(DETAILS_PADDING).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = DETAILS_GAP;
        let Some(diff) = diff.filter(|_| !is_loading) else {
            ui.label(small("Reading the version\u{2026}").color(theme::text_secondary()));
            return;
        };
        ui.add(egui::Label::new(small(summary(diff, project_name)).color(theme::text_primary())).wrap());
        let restore = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, "Restore the project")
            .tooltip(&format!("Put \u{201c}{project_name}\u{201d} back as it was in this version"));
        if restore.clicked() {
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
    ui.label(RichText::new(title).font(theme::semibold(theme::UI_SM)).color(theme::text_secondary()));
    for row in rows.iter().take(MAX_ITEMS_SHOWN) {
        let size = egui::vec2(ui.available_width(), ITEM_ROW_HEIGHT);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let label = format!("{} on \u{201c}{}\u{201d}", row.label, row.board_name);
        let text_width = (rect.width() - ITEM_ACTIONS_WIDTH).max(0.0);
        let galley =
            crate::projects::truncated(ui, &label, theme::regular(theme::UI_SM), theme::text_primary(), text_width);
        let text_pos = egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0);
        ui.painter().galley(text_pos, galley, theme::text_primary());
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
        if widgets::button(&mut buttons, ButtonKind::Secondary, ButtonSize::Small, None, "Restore").clicked() {
            actions.push(Action::RestoreItem(version, row.board, row.item));
        }
    }
    let more = rows.len().saturating_sub(MAX_ITEMS_SHOWN);
    if more > 0 {
        ui.label(small(format!("{more} more (version_compare lists them all)")).color(theme::text_secondary()));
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
