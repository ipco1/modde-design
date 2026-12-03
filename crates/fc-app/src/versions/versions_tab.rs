//! The History window's Versions tab: save a named version, list the versions (named and automatic), and for the
//! selected one see what changed since in the open project or board and restore the project, the board or one item
//! (`version_save`, `version_list`, `version_compare`, `version_restore`, `version_delete`). A switch picks
//! the scope (DR11.3): the whole project, or just the open board, which keeps its own, lighter versions.

use super::{Action, CONTROL_GAP, ago, author_name, list_area, size_label, two_line_row};
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, IconButtonSize, Segment, SegmentContent, TooltipExt};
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

/// What the Versions tab lists and saves: the whole project folder, or the open board alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum VersionScope {
    #[default]
    Project,
    Board,
}

fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).font(theme::regular(theme::UI_SM))
}

pub(super) fn show(app: &mut FrankApp, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    scope_row(app, ui);
    ui.add_space(CONTROL_GAP);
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
    let scope = app.versions_ui.scope;
    let board = app.current;
    let in_scope = |version: &&VersionInfo| match scope {
        VersionScope::Project => version.board.is_none(),
        VersionScope::Board => version.board == Some(board),
    };
    let listed: Vec<VersionInfo> = listed.iter().filter(in_scope).cloned().collect();
    if listed.is_empty() {
        let text = match scope {
            VersionScope::Project => {
                "Name one above. They are also saved hourly while you edit, and before an agent's big turn."
            }
            VersionScope::Board => "Name one above to keep this board's canvas as it is now.",
        };
        widgets::empty_state(ui, Icon::ClockCounterClockwise, "No versions yet", text, "");
        return;
    }
    let project = app.ws.project_of(app.current);
    let selected = app.versions_ui.selected;
    let selected_board = listed.iter().find(|version| Some(version.id) == selected).and_then(|version| version.board);
    let diff = current_diff(app, project, selected_board);
    let scope_id = selected_board.unwrap_or(project);
    let project_name = app.ws.board(scope_id).map(|held| held.name.clone()).unwrap_or_default();
    let now_ms = unix_ms_now();
    let selected = app.versions_ui.selected;
    let is_loading = selected.is_some_and(|version| app.versions_ui.workers.is_loading(version));
    list_area(ui, "fc-history-versions", |ui| {
        for version in &listed {
            let is_selected = selected == Some(version.id);
            version_row(ui, version, is_selected, now_ms, actions);
            if is_selected {
                let scope = Scope { id: scope_id, name: &project_name, is_board: selected_board.is_some() };
                let renaming = &mut app.versions_ui.renaming;
                selected_details(ui, version, &scope, diff.as_ref(), is_loading, renaming, actions);
            }
        }
    });
}

/// Project | This board.
fn scope_row(app: &mut FrankApp, ui: &mut egui::Ui) {
    let scopes = [
        Segment::new(VersionScope::Project, SegmentContent::Text("Project")),
        Segment::new(VersionScope::Board, SegmentContent::Text("This board")),
    ];
    let mut scope = app.versions_ui.scope;
    if widgets::segmented(ui, &mut scope, &scopes).changed() {
        app.versions_ui.scope = scope;
        app.versions_ui.selected = None;
        app.versions_ui.loaded = None;
        app.versions_ui.diff = None;
    }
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

/// The comparison of the loaded version with now, for its board if it is a version of one board and else for
/// `project`; cached until the history changes.
fn current_diff(app: &mut FrankApp, project: BoardId, board: Option<BoardId>) -> Option<VersionDiff> {
    let (version_id, version) = app.versions_ui.loaded.clone()?;
    let revision = app.journal.revision();
    let is_fresh = app.versions_ui.diff.as_ref().is_some_and(|(id, at, _)| *id == version_id && *at == revision);
    if !is_fresh {
        // The baseline holds the workspace as of the last closed transaction, with the open board's canvas.
        let now = app.journal.before_open_transaction();
        let diff = match board {
            Some(board) => versions::compare_board(&version, now, board),
            None => versions::compare(&version, now, Some(project)),
        };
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

/// What a selected version is compared in: a project or a board, by id and name.
struct Scope<'a> {
    id: BoardId,
    name: &'a str,
    is_board: bool,
}

fn selected_details(
    ui: &mut egui::Ui,
    info: &VersionInfo,
    scope: &Scope<'_>,
    diff: Option<&VersionDiff>,
    is_loading: bool,
    renaming: &mut Option<(VersionId, String)>,
    actions: &mut Vec<Action>,
) {
    let version = info.id;
    let frame = egui::Frame::new().fill(theme::bg_hover()).corner_radius(theme::RADIUS_MD);
    frame.inner_margin(DETAILS_PADDING).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = DETAILS_GAP;
        let Some(diff) = diff.filter(|_| !is_loading) else {
            ui.label(small("Reading the version\u{2026}").color(theme::text_secondary()));
            return;
        };
        ui.add(egui::Label::new(small(summary(diff, scope.name)).color(theme::text_primary())).wrap());
        let (label, noun) = match scope.is_board {
            true => ("Restore the board", "board"),
            false => ("Restore the project", "project"),
        };
        let name = scope.name;
        let restore = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, None, label)
            .tooltip(&format!("Put the {noun} \u{201c}{name}\u{201d} back as it was in this version"));
        if restore.clicked() {
            let action = match scope.is_board {
                true => Action::RestoreBoard(version, scope.id),
                false => Action::RestoreProject(version, scope.id),
            };
            actions.push(action);
        }
        version_actions(ui, info, scope, renaming, actions);
        item_group(ui, "Deleted since", &diff.items_removed, version, actions);
        item_group(ui, "Changed since", &diff.items_changed, version, actions);
    });
}

/// View on the canvas, duplicate as something new, rename: what a version offers besides restoring it.
fn version_actions(
    ui: &mut egui::Ui,
    info: &VersionInfo,
    scope: &Scope<'_>,
    renaming: &mut Option<(VersionId, String)>,
    actions: &mut Vec<Action>,
) {
    let version = info.id;
    let title = info.title();
    ui.horizontal_wrapped(|ui| {
        let view = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::Eye), "View")
            .tooltip("Look at the open board as it was in this version, read only. Back or Restore ends it");
        if view.clicked() {
            actions.push(Action::View { version, title: title.clone(), saved_ms: info.saved.at_ms });
        }
        let (label, noun) =
            if scope.is_board { ("Duplicate as a new board", "board") } else { ("Duplicate as a new project", "project") };
        let copy = widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::Copy), label)
            .tooltip(&format!("Add this version's {noun} as a new one and keep the current one as it is"));
        if copy.clicked() {
            let name = format!("{} \u{b7} {title}", scope.name);
            let (project, board) = if scope.is_board { (None, Some(scope.id)) } else { (Some(scope.id), None) };
            actions.push(Action::Duplicate { version, project, board, name });
        }
        let rename = widgets::button(ui, ButtonKind::Ghost, ButtonSize::Small, Some(Icon::PencilSimple), "Rename");
        if rename.clicked() {
            *renaming = Some((version, info.name.clone()));
        }
    });
    let Some((_, draft)) = renaming.as_mut().filter(|(renamed, _)| *renamed == version) else { return };
    let field = widgets::Input::new(draft).hint("Version name").width(ui.available_width());
    let response = field.id_salt("fc-version-rename").show(ui);
    let is_entered = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    let is_escaped = ui.input(|input| input.key_pressed(egui::Key::Escape));
    if is_entered && !draft.trim().is_empty() {
        let name = draft.trim().to_owned();
        actions.push(Action::Rename(version, name));
    } else if is_escaped {
        *renaming = None;
    }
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
