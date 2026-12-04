//! The History window (DR11): the Changes tab lists recent transactions with an Undo on each, so an agent's turn
//! undoes on its own even after the user edited since (DR11.2); the Versions tab saves, compares and restores
//! versions of the project folder (DR11.3). Ctrl+Z stays the user's own undo (DR11.1, `FrankApp::undo`).
//!
//! [`tick`] runs every frame: it takes the automatic versions (before an agent's big turn, at most hourly while the
//! user edits) and collects what the workers finished. Versions are written and read on worker threads
//! (`snapshots.rs`); the window never waits on the disk. Undo and restore go through `FrankApp::with_history`.
//! MCP: `history_list`, `history_transaction_undo`, `version_*` (live requests land in [`live_save`],
//! [`live_compare`] and [`live_restore`]).

mod branches;
mod changes;
pub mod preview;
mod snapshots;
mod versions_tab;

use crate::app::FrankApp;
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::theme;
use crate::widgets::{self, Tab as KitTab};
use eframe::egui::{self, Align2, Key, KeyboardShortcut, Modifiers, Rect, Sense, pos2, vec2};
use fc_core::author::unix_ms_now;
use fc_core::ids::{TransactionId, VersionId};
use fc_core::journal::UndoReport;
use fc_core::versions::{self, VersionCompare, VersionDiff, VersionInfo, VersionReason, VersionRestore};
use fc_core::{Author, Stamp, TransactionKey, Workspace};
use snapshots::Workers;
use std::sync::Arc;
use std::time::Duration;

/// Ctrl+Alt+Z undoes the newest agent turn, whatever the user did since (DR11.2).
pub const BINDINGS: &[Binding] = &[Binding {
    id: "edit.undo_agent_turn",
    name: "Undo the agent's last turn",
    group: Group::Edit,
    keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), Key::Z)]),
    scope: Scope::App,
    run: undo_last_agent_turn,
}];

/// Width of the window's content, and the height its lists scroll in (points).
const CONTENT_WIDTH: f32 = 400.0;
const LIST_HEIGHT: f32 = 420.0;
/// Where the window first opens: over the canvas's top-right corner, clear of the top bar and the right panel.
const WINDOW_INSET: f32 = 16.0;
/// A two-line list row (title, detail) and its insets.
pub(super) const ROW_HEIGHT: f32 = 44.0;
const ROW_PADDING_X: f32 = 8.0;
/// Gap between the window's controls.
pub(super) const CONTROL_GAP: f32 = 12.0;
/// How often a frame comes while a worker runs, to pick up its result.
const WORKER_POLL: Duration = Duration::from_millis(200);
const MS_PER_MINUTE: u64 = 60 * 1_000;
const MS_PER_HOUR: u64 = 60 * MS_PER_MINUTE;
const MS_PER_DAY: u64 = 24 * MS_PER_HOUR;
/// Times older than this show their date instead of "3 days ago".
const RELATIVE_DAYS: u64 = 7;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Changes,
    Versions,
    Branches,
}

/// What the History window and the automatic versions remember between frames.
#[derive(Default)]
pub struct VersionsState {
    is_open: bool,
    tab: Tab,
    /// What the last undo from the window did, shown at the top of the Changes tab.
    last_report: Option<UndoReport>,
    /// The saved versions, newest first; `None` until read.
    versions: Option<Vec<VersionInfo>>,
    selected: Option<VersionId>,
    /// The selected version's workspace, once a worker has read it.
    loaded: Option<(VersionId, Arc<Workspace>)>,
    /// The comparison of the loaded version with now, and the journal revision it was made at.
    diff: Option<(VersionId, u64, VersionDiff)>,
    name_draft: String,
    error: Option<String>,
    /// When the newest automatic version was taken, in this session or an earlier one. `None` until the saved list
    /// has been read (the first frame asks for it), so "at most hourly" holds across restarts.
    last_auto_ms: Option<u64>,
    /// The saved list was asked for to learn `last_auto_ms`.
    has_asked_for_last_auto: bool,
    /// The journal revision seen last frame, to tell whether the user edited since the last automatic version.
    /// `None` before the first frame: opening the project is not an edit.
    seen_revision: Option<u64>,
    has_edits_since_auto: bool,
    /// The agent turn a version was taken before, so a big turn gets one version.
    snapshot_taken_for: Option<TransactionId>,
    workers: Workers,
    /// The Changes tab's filters, and the rows last read for them.
    changes_filter: changes::ChangesFilter,
    /// What the Versions tab lists and saves: the project or the open board.
    scope: versions_tab::VersionScope,
    listed: Option<changes::Listed>,
    /// An earlier version of the open board shown on the canvas (`preview.rs`).
    preview: Option<preview::Preview>,
    /// The version being renamed in the Versions tab and the name typed so far.
    renaming: Option<(VersionId, String)>,
    /// The Branches tab and the branch review window (`branches.rs`).
    branches: branches::BranchesUi,
}

/// Opens or closes the window (sidebar button).
pub fn toggle(app: &mut FrankApp) {
    app.versions_ui.is_open = !app.versions_ui.is_open;
}

/// Automatic versions and finished workers. Called once per frame, open window or not.
pub fn tick(app: &mut FrankApp, ctx: &egui::Context) {
    let now = unix_ms_now();
    take_automatic_versions(app, now);
    let finished = app.versions_ui.workers.poll();
    snapshots::apply_finished(&mut app.versions_ui, finished);
    if app.versions_ui.workers.is_busy() {
        ctx.request_repaint_after(WORKER_POLL);
    }
}

pub fn show(app: &mut FrankApp, ctx: &egui::Context) {
    preview::bar(app, ctx);
    branches::show_review(app, ctx);
    if !app.versions_ui.is_open {
        return;
    }
    let mut is_open = true;
    let mut actions = Vec::new();
    let screen = ctx.content_rect();
    let right_inset = if app.show_inspector { theme::PANEL_RIGHT_WIDTH } else { 0.0 };
    let corner = pos2(screen.right() - right_inset - WINDOW_INSET, screen.top() + theme::TOPBAR_HEIGHT + WINDOW_INSET);
    // A window, not a modal: the board stays usable while you undo an agent's turn and look at the result.
    egui::Window::new("History")
        .id(egui::Id::unique("fc-history-window"))
        .title_bar(false)
        .frame(widgets::modal_frame())
        .collapsible(false)
        .resizable(false)
        .pivot(Align2::RIGHT_TOP)
        .default_pos(corner)
        // Under the top bar, never over it.
        .constrain_to(screen.with_min_y(screen.top() + theme::TOPBAR_HEIGHT))
        .show(ctx, |ui| {
            ui.set_width(CONTENT_WIDTH);
            if widgets::modal_title_bar(ui, "History").clicked() {
                is_open = false;
            }
            contents(app, ui, &mut actions);
        });
    if ctx.input(|input| input.key_pressed(Key::Escape)) && !ctx.egui_wants_keyboard_input() {
        is_open = false;
    }
    app.versions_ui.is_open = is_open;
    for action in actions {
        run(app, action);
    }
}

/// What the user did in the window this frame.
enum Action {
    UndoTransaction(TransactionId),
    SaveVersion(String),
    Select(VersionId),
    RestoreProject(VersionId, fc_core::BoardId),
    RestoreBoard(VersionId, fc_core::BoardId),
    RestoreItem(VersionId, fc_core::BoardId, fc_core::Id),
    DeleteVersion(VersionId),
    /// Show the version's state of the open board on the canvas, read only.
    View { version: VersionId, title: String, saved_ms: u64 },
    /// Add the version's board or project as a new one, named `name`.
    Duplicate { version: VersionId, project: Option<fc_core::BoardId>, board: Option<fc_core::BoardId>, name: String },
    Rename(VersionId, String),
}

fn contents(app: &mut FrankApp, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let tabs = [
        KitTab { value: Tab::Changes, label: "Changes", count: None, tooltip: "" },
        KitTab { value: Tab::Versions, label: "Versions", count: None, tooltip: "" },
        KitTab { value: Tab::Branches, label: "Branches", count: None, tooltip: "Copies of this project to try something on, then merge back" },
    ];
    widgets::tabs(ui, &mut app.versions_ui.tab, &tabs);
    ui.add_space(CONTROL_GAP);
    match app.versions_ui.tab {
        Tab::Changes => changes::show(app, ui, actions),
        Tab::Versions => versions_tab::show(app, ui, actions),
        Tab::Branches => branches::show(app, ui),
    }
}

fn run(app: &mut FrankApp, action: Action) {
    match action {
        Action::UndoTransaction(transaction) => undo_transaction(app, transaction),
        Action::SaveVersion(name) => save_named_version(app, name),
        Action::Select(version) => {
            app.versions_ui.selected = Some(version);
            app.versions_ui.diff = None;
            app.versions_ui.workers.load(&app.root, version);
        }
        Action::RestoreProject(version, project) => {
            let request = VersionRestore { version, project: Some(project), ..Default::default() };
            restore_loaded(app, &request);
        }
        Action::RestoreBoard(version, board) => {
            let request = VersionRestore { version, board: Some(board), ..Default::default() };
            restore_loaded(app, &request);
        }
        Action::RestoreItem(version, board, item) => {
            let request = VersionRestore { version, board: Some(board), item: Some(item), ..Default::default() };
            restore_loaded(app, &request);
        }
        Action::View { version, title, saved_ms } => view_loaded(app, version, title, saved_ms),
        Action::Duplicate { version, project, board, name } => {
            let request = VersionRestore { version, project, board, item: None, duplicate_as: Some(name) };
            duplicate_loaded(app, &request);
        }
        Action::Rename(version, name) => {
            app.versions_ui.renaming = None;
            app.versions_ui.workers.rename(&app.root, version, name);
        }
        Action::DeleteVersion(version) => {
            app.versions_ui.workers.delete(&app.root, version);
            if app.versions_ui.selected == Some(version) {
                app.versions_ui.selected = None;
                app.versions_ui.loaded = None;
                app.versions_ui.diff = None;
            }
        }
    }
}

/// Saves the Versions tab's name as a version of the open board or of the whole project, by its scope.
fn save_named_version(app: &mut FrankApp, name: String) {
    let stamp = Stamp::now(Author::User);
    let board = match app.versions_ui.scope {
        versions_tab::VersionScope::Project => None,
        versions_tab::VersionScope::Board => Some(app.current),
    };
    let snapshot = match board {
        None => Some(app.snapshot()),
        Some(board) => app.read_workspace(|ws| versions::board_snapshot(ws, board)),
    };
    let Some(snapshot) = snapshot else { return };
    app.versions_ui.workers.save(&app.root, snapshot, board, name, VersionReason::Named, stamp);
    app.versions_ui.name_draft.clear();
}

/// A scrolling list of [`LIST_HEIGHT`] for the tabs.
pub(super) fn list_area(ui: &mut egui::Ui, id_salt: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::ScrollArea::vertical()
        .id_salt(id_salt)
        .auto_shrink([false, true])
        .max_height(LIST_HEIGHT)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui);
        });
}

/// One list row: `title` over `detail`, each cut with "…" before the `actions_width` the caller fills on the right
/// (with the returned child `Ui`). Grey on hover, `accent_subtle` when selected.
pub(super) fn two_line_row(
    ui: &mut egui::Ui,
    title: &str,
    detail: &str,
    is_selected: bool,
    actions_width: f32,
) -> (egui::Response, egui::Ui) {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let fill = match (is_selected, response.hovered()) {
        (true, _) => Some(theme::accent_subtle()),
        (false, true) => Some(theme::bg_hover()),
        (false, false) => None,
    };
    if let Some(fill) = fill {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, fill);
    }
    let text_left = rect.left() + ROW_PADDING_X;
    let text_width = (rect.right() - actions_width - ROW_PADDING_X - text_left).max(0.0);
    let title_font = theme::medium(theme::UI_MD);
    let title = crate::projects::truncated(ui, title, title_font, theme::text_primary(), text_width);
    let detail_font = theme::regular(theme::UI_SM);
    let detail = crate::projects::truncated(ui, detail, detail_font, theme::text_secondary(), text_width);
    ui.painter().galley(pos2(text_left, rect.top() + 5.0), title, theme::text_primary());
    ui.painter().galley(pos2(text_left, rect.top() + 24.0), detail, theme::text_secondary());
    let actions_left = rect.right() - actions_width - ROW_PADDING_X;
    let actions_rect = Rect::from_min_max(pos2(actions_left, rect.top()), rect.right_bottom());
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let actions = ui.new_child(egui::UiBuilder::new().max_rect(actions_rect).layout(layout));
    (response, actions)
}

// ------------------------------------------------------------------ undo

/// Whether a status line follows an undo or a redo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoMove {
    Undo,
    Redo,
}

/// The status line after Ctrl+Z or Ctrl+Shift+Z.
pub fn undo_status(report: &UndoReport, undo_move: UndoMove) -> String {
    let verb = match undo_move {
        UndoMove::Undo => "Undone",
        UndoMove::Redo => "Redone",
    };
    match (report.transaction, report.kept.len(), undo_move) {
        (None, _, UndoMove::Undo) => "Nothing of yours to undo; agent turns undo from History (Ctrl+Alt+Z)".to_owned(),
        (None, _, UndoMove::Redo) => "Nothing to redo".to_owned(),
        (Some(_), 0, _) => verb.to_owned(),
        (Some(_), 1, _) => format!("{verb}; kept 1 change made since: {}", report.kept[0].reason),
        (Some(_), kept, _) => format!("{verb}; kept {kept} changes made since (see History)"),
    }
}

/// Undoes one transaction from the window, as the user.
fn undo_transaction(app: &mut FrankApp, transaction: TransactionId) {
    if crate::collab::refuses_history(app) {
        return;
    }
    if crate::present::has_edit_locks(app) {
        app.end_agent_turn();
        let step = app.journal.steps().find(|step| step.info.transaction == transaction);
        if let Some(error) = crate::present::local_edit_refusal_for(app, step.into_iter().flat_map(|step| step.boards())) {
            app.status = error.to_string();
            return;
        }
    }
    let result = app.with_history(|ws, journal| journal.undo_transaction(ws, transaction, &Author::User));
    match result {
        Ok(report) => {
            app.status = undo_status(&report, UndoMove::Undo);
            app.versions_ui.last_report = Some(report);
        }
        Err(error) => app.status = error.to_string(),
    }
}

/// Ctrl+Alt+Z: the newest agent turn, even after the user edited since.
fn undo_last_agent_turn(app: &mut FrankApp) {
    let is_agent = |author: &Author| matches!(author, Author::Agent { .. });
    let newest = app.journal.history().into_iter().find(|row| is_agent(&row.info.author) && !row.is_undone);
    match newest {
        Some(row) => undo_transaction(app, row.info.transaction),
        None => app.status = "No agent turn to undo".to_owned(),
    }
}

// ------------------------------------------------------------------ automatic versions

/// Takes a version before an agent's big turn (the project as it was before the turn), and one at most hourly
/// while the user edits.
fn take_automatic_versions(app: &mut FrankApp, now_ms: u64) {
    let state = &mut app.versions_ui;
    if !state.has_asked_for_last_auto {
        state.has_asked_for_last_auto = true;
        state.workers.list(&app.root);
    }
    let revision = app.journal.revision();
    if state.seen_revision.replace(revision).is_some_and(|seen| seen != revision) {
        state.has_edits_since_auto = true;
    }
    let open = app.journal.open_transaction();
    if open.is_some()
        && open != state.snapshot_taken_for
        && let Some(client) = versions::wants_snapshot_before_turn(&app.journal)
    {
        state.snapshot_taken_for = open;
        let before_turn = app.journal.before_open_transaction().clone();
        let stamp = Stamp::now(Author::Agent { client: client.clone() });
        let reason = VersionReason::BeforeAgentTurn { client };
        state.workers.save(&app.root, before_turn, None, String::new(), reason, stamp);
    }
    let is_hourly_due = state.last_auto_ms.is_some_and(|last| now_ms.saturating_sub(last) >= versions::AUTO_EVERY_MS);
    if state.has_edits_since_auto && is_hourly_due {
        state.has_edits_since_auto = false;
        state.last_auto_ms = Some(now_ms);
        let baseline = app.journal.before_open_transaction().clone();
        let stamp = Stamp::now(Author::User);
        state.workers.save(&app.root, baseline, None, String::new(), VersionReason::Hourly, stamp);
    }
}

// ------------------------------------------------------------------ restore

/// Restores from the loaded version, after saving the workspace as it is as an automatic version.
fn restore_loaded(app: &mut FrankApp, request: &VersionRestore) {
    if let Some(error) = crate::present::local_edit_refusal(app, request.board) {
        app.status = error.to_string();
        return;
    }
    if request.project.is_some_and(|root| crate::present::subtree_has_lock(app, root)) {
        app.status = "Editing is locked for a board this action changes".into();
        return;
    }
    let Some((loaded_id, version)) = app.versions_ui.loaded.clone() else { return };
    if loaded_id != request.version {
        return;
    }
    let before = app.snapshot();
    app.versions_ui.workers.save(
        &app.root,
        before,
        None,
        String::new(),
        VersionReason::BeforeRestore,
        Stamp::now(Author::User),
    );
    let result = restore_into(app, &version, request, Author::User, TransactionKey::Gesture);
    app.status = match result {
        Ok(_) => "Restored from the version".to_owned(),
        Err(error) => error,
    };
}

/// Runs a restore (or a duplicate) in the journal, so it undoes like any change. Returns the boards it restored or
/// added.
fn restore_into(
    app: &mut FrankApp,
    version: &Workspace,
    request: &VersionRestore,
    author: Author,
    key: TransactionKey,
) -> Result<Vec<fc_core::BoardId>, String> {
    // A live room has no version restore yet: it would change this copy alone.
    if crate::collab::refuses_history(app) {
        return Err(app.status.clone());
    }
    let stamp = Stamp::now(author);
    let result = app.with_history(|ws, journal| {
        let restore = |ws: &mut Workspace| versions::restore(ws, version, request);
        journal.apply_change(ws, versions::RESTORE_NAME, &stamp, key, restore)
    });
    result.map_err(|error| error.to_string())
}

// ------------------------------------------------------------------ live requests (MCP)

/// "View this version": shows the loaded version's state of the open board on the canvas.
fn view_loaded(app: &mut FrankApp, version: VersionId, title: String, saved_ms: u64) {
    let Some((loaded, workspace)) = app.versions_ui.loaded.clone() else { return };
    if loaded != version {
        return;
    }
    if let Err(error) = preview::start(app, version, title, saved_ms, workspace) {
        app.status = error;
    }
}

/// "Duplicate as a new board/project" from the loaded version. Nothing is replaced, so no automatic version is taken;
/// the new board opens.
fn duplicate_loaded(app: &mut FrankApp, request: &VersionRestore) {
    let Some((loaded, workspace)) = app.versions_ui.loaded.clone() else { return };
    if loaded != request.version {
        return;
    }
    duplicate_with(app, &workspace, request);
}

/// Duplicates the open `board` of `workspace` (a version) as a new board named `name`, and opens it.
fn duplicate_as_board(
    app: &mut FrankApp,
    workspace: &Workspace,
    version: VersionId,
    board: fc_core::BoardId,
    name: &str,
) {
    let duplicate_as = Some(name.to_owned());
    let request = VersionRestore { version, board: Some(board), duplicate_as, ..Default::default() };
    duplicate_with(app, workspace, &request);
}

fn duplicate_with(app: &mut FrankApp, workspace: &Workspace, request: &VersionRestore) {
    if let Some(error) = crate::present::local_edit_refusal(app, request.board) {
        app.status = error.to_string();
        return;
    }
    match restore_into(app, workspace, request, Author::User, TransactionKey::Gesture) {
        Ok(boards) => {
            app.status = "Added the version as a new board".to_owned();
            if let Some(&new_board) = boards.first() {
                app.open_board(new_board);
            }
        }
        Err(error) => app.status = error,
    }
}

/// `version_save` from an agent while the app runs. Writes on the UI thread: agents save versions rarely.
// ponytail: a large project blocks one frame (~10–50 ms per MB of JSON); move it to the worker if agents save often.
pub fn live_save(
    app: &mut FrankApp,
    name: &str,
    board: Option<fc_core::BoardId>,
    author: Author,
) -> Result<VersionInfo, String> {
    let root = app.root.clone();
    let stamp = Stamp::now(author);
    let save = |ws: &Workspace| versions::save_scoped(&root, ws, board, name, VersionReason::Named, &stamp);
    let info = app.read_workspace(save)?;
    app.versions_ui.versions = None;
    Ok(info)
}

/// `version_compare` from an agent while the app runs.
pub fn live_compare(app: &mut FrankApp, compare: &VersionCompare) -> Result<VersionDiff, String> {
    let version = versions::load(&app.root, compare.version)?;
    Ok(app.read_workspace(|ws| match compare.board {
        Some(board) => versions::compare_board(&version, ws, board),
        None => versions::compare(&version, ws, compare.project),
    }))
}

/// `version_restore` from an agent while the app runs, in the agent's turn.
pub fn live_restore(
    app: &mut FrankApp,
    request: &VersionRestore,
    agent: fc_core::remote::AgentTurn,
) -> Result<Vec<fc_core::BoardId>, String> {
    let version = versions::load(&app.root, request.version)?;
    let author = Author::Agent { client: agent.client };
    let root = app.root.clone();
    let stamp = Stamp::now(author.clone());
    app.read_workspace(|ws| versions::save(&root, ws, "", VersionReason::BeforeRestore, &stamp))?;
    let key = TransactionKey::AgentTurn { turn: agent.turn };
    let boards = restore_into(app, &version, request, author, key)?;
    app.versions_ui.versions = None;
    Ok(boards)
}

// ------------------------------------------------------------------ shared labels

/// "You", or "You via kiro" for an agent working for the user.
pub(crate) fn author_name(author: &Author) -> String {
    match author {
        Author::User => "You".to_owned(),
        Author::Agent { client } => format!("You via {client}"),
        // ponytail: no people list here; a live room's names come with the collaboration UI (collab-server.md).
        Author::Member { person } => format!("Person {person}"),
        Author::MemberAgent { client, person } => format!("Person {person} via {client}"),
    }
}

/// "just now", "5 min ago", "3 h ago", "yesterday", "4 days ago", then the date (UTC).
pub(crate) fn ago(at_ms: u64, now_ms: u64) -> String {
    let age = now_ms.saturating_sub(at_ms);
    match age {
        age if age < MS_PER_MINUTE => "just now".to_owned(),
        age if age < MS_PER_HOUR => format!("{} min ago", age / MS_PER_MINUTE),
        age if age < MS_PER_DAY => format!("{} h ago", age / MS_PER_HOUR),
        age if age < 2 * MS_PER_DAY => "yesterday".to_owned(),
        age if age < RELATIVE_DAYS * MS_PER_DAY => format!("{} days ago", age / MS_PER_DAY),
        _ => utc_date(at_ms),
    }
}

/// `2026-11-22` (UTC) for a time in ms since the Unix epoch (Howard Hinnant's civil-from-days algorithm).
// ponytail: UTC, because the app has no time zone database (the inspector and comments do the same).
pub(crate) fn utc_date(at_ms: u64) -> String {
    let days = i64::try_from(at_ms / MS_PER_DAY).unwrap_or(0) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// "1.2 MB", "340 KB".
fn size_label(bytes: u64) -> String {
    const KB: u64 = 1_024;
    const MB: u64 = 1_024 * KB;
    if bytes >= MB {
        let tenths = (bytes * 10 + MB / 2) / MB;
        format!("{} MB", crate::i18n::numbers::number_label(tenths as f64 / 10.0, 1))
    } else {
        format!("{} KB", bytes.div_ceil(KB))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::history::Kept;

    #[test]
    fn the_activity_survives_a_restart_and_earlier_sessions_cannot_be_undone() {
        use fc_core::command::{Command, ItemCreate};
        use fc_core::journal::record::ActivityFilter;
        let dir = std::env::temp_dir().join(format!("fc-activity-restart-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let kind = fc_core::ItemKind::Note { text: "before the restart".into() };
        let create = ItemCreate {
            board: app.current,
            kind,
            pos: Some(fc_core::v2(0.0, 0.0)),
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(create)).unwrap();
        app.commit_history();
        eframe::App::on_exit(&mut app);
        drop(app);

        let reopened = FrankApp::new(Some(dir.clone()));
        let rows = reopened.journal.activity(&ActivityFilter::default());
        let created = rows.iter().find(|row| row.info.commands.iter().any(|command| command.name == "item_create"));
        let created = created.expect("the change of the earlier session is listed");
        assert!(!created.is_undoable, "undo steps don't survive a restart");
        assert_eq!(created.info.author, Author::User);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An app on a temp project that has one automatic version saved `age_ms` ago, as after a restart.
    fn app_with_an_automatic_version(name: &str, age_ms: u64) -> (FrankApp, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("fc-auto-version-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let app = FrankApp::new(Some(dir.clone()));
        let stamp = Stamp::new(Author::User, unix_ms_now() - age_ms);
        versions::save(&dir, &app.snapshot(), "", VersionReason::Hourly, &stamp).unwrap();
        (app, dir)
    }

    /// Runs frames until the version workers (listing, saving) are done.
    fn settle_workers(app: &mut FrankApp, ctx: &egui::Context) {
        for _ in 0..500 {
            tick(app, ctx);
            if !app.versions_ui.workers.is_busy() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the version workers never finished");
    }

    fn user_adds_a_note(app: &mut FrankApp) {
        use fc_core::command::{Command, ItemCreate};
        let kind = fc_core::ItemKind::Note { text: "an edit".into() };
        let pos = Some(fc_core::v2(0.0, 0.0));
        let create = ItemCreate { board: app.current, kind, pos, size: None, name: None, wall: None, index: None };
        app.dispatch(Command::ItemCreate(create)).unwrap();
    }

    #[test]
    fn an_automatic_version_is_not_taken_again_within_the_hour_after_a_restart() {
        let (mut app, dir) = app_with_an_automatic_version("recent", 10 * MS_PER_MINUTE);
        let ctx = egui::Context::default();
        settle_workers(&mut app, &ctx);
        user_adds_a_note(&mut app);
        settle_workers(&mut app, &ctx);
        assert_eq!(versions::list(&dir).unwrap().len(), 1, "the version of ten minutes ago still counts");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_first_edit_after_a_restart_saves_the_project_as_it_was_when_the_last_version_is_over_an_hour_old() {
        let (mut app, dir) = app_with_an_automatic_version("old", 2 * MS_PER_HOUR);
        let ctx = egui::Context::default();
        settle_workers(&mut app, &ctx);
        assert_eq!(versions::list(&dir).unwrap().len(), 1, "opening the project is not an edit");
        let items_before: usize = app.snapshot().boards.values().map(|board| board.doc.items.len()).sum();

        user_adds_a_note(&mut app);
        settle_workers(&mut app, &ctx);

        let listed = versions::list(&dir).unwrap();
        assert_eq!(listed.len(), 2, "one more automatic version");
        assert_eq!(listed[0].reason, VersionReason::Hourly, "newest first");
        assert_eq!(listed[0].item_count, items_before, "the project as it was before the edit");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn renaming_a_version_in_the_window_names_it_on_disk_and_makes_the_list_read_again() {
        let dir = std::env::temp_dir().join(format!("fc-version-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let stamp = Stamp::new(Author::User, 10);
        let hourly = versions::save(&dir, &app.snapshot(), "", VersionReason::Hourly, &stamp).unwrap();
        app.versions_ui.versions = Some(Vec::new());
        run(&mut app, Action::Rename(hourly.id, "Before the fog".to_owned()));
        for _ in 0..500 {
            let finished = app.versions_ui.workers.poll();
            let is_done = !finished.is_empty();
            snapshots::apply_finished(&mut app.versions_ui, finished);
            if is_done {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(app.versions_ui.versions.is_none(), "the list is read again");
        let listed = versions::list(&dir).unwrap();
        assert_eq!((listed[0].name.as_str(), listed[0].reason.is_automatic()), ("Before the fog", false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn times_read_as_how_long_ago_then_as_a_date() {
        let now = 1_795_000_000_000;
        assert_eq!(ago(now - 5_000, now), "just now");
        assert_eq!(ago(now - 5 * MS_PER_MINUTE, now), "5 min ago");
        assert_eq!(ago(now - 3 * MS_PER_HOUR, now), "3 h ago");
        assert_eq!(ago(now - 30 * MS_PER_HOUR, now), "yesterday");
        assert_eq!(ago(now - 4 * MS_PER_DAY, now), "4 days ago");
        assert_eq!(utc_date(0), "1970-01-01");
        assert_eq!(utc_date(1_795_000_000_000), "2026-11-18");
    }

    #[test]
    fn sizes_read_in_kilobytes_then_megabytes() {
        assert_eq!(size_label(1), "1 KB");
        assert_eq!(size_label(340 * 1_024), "340 KB");
        assert_eq!(size_label(1_258_291), "1.2 MB");
    }

    #[test]
    fn the_status_after_an_undo_says_what_was_kept() {
        let nothing = UndoReport::default();
        assert!(undo_status(&nothing, UndoMove::Undo).contains("Ctrl+Alt+Z"));
        let kept = Kept { board: None, item: Some(3), reason: "Note 3: it was changed later".into() };
        let report =
            UndoReport { transaction: Some(TransactionId(1)), reverted: 2, kept: vec![kept], ..Default::default() };
        assert_eq!(
            undo_status(&report, UndoMove::Undo),
            "Undone; kept 1 change made since: Note 3: it was changed later"
        );
    }
}
