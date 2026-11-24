//! The History window (DR11): the Changes tab lists recent transactions with an Undo on each, so an agent's turn
//! undoes on its own even after the user edited since (DR11.2); the Versions tab saves, compares and restores
//! versions of the project folder (DR11.3). Ctrl+Z stays the user's own undo (DR11.1, `FrankApp::undo`).
//!
//! [`tick`] runs every frame: it takes the automatic versions (before an agent's big turn, at most hourly while the
//! user edits) and collects what the workers finished. Versions are written and read on worker threads
//! (`snapshots.rs`); the window never waits on the disk. Undo and restore go through `FrankApp::with_history`.
//! MCP: `history_list`, `history_transaction_undo`, `version_*` (live requests land in [`live_save`],
//! [`live_compare`] and [`live_restore`]).

mod changes;
mod snapshots;
mod versions_tab;

use crate::app::FrankApp;
use crate::shortcuts::{Binding, Keys, Scope};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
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
    keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::ALT), Key::Z)]),
    scope: Scope::App,
    run: undo_last_agent_turn,
}];

const WINDOW_WIDTH: f32 = 420.0;
const WINDOW_HEIGHT: f32 = 520.0;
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
    /// When the last automatic version was taken (this session; starts at the first frame).
    last_auto_ms: Option<u64>,
    /// The journal revision seen last frame, to tell whether the user edited since the last automatic version.
    seen_revision: u64,
    has_edits_since_auto: bool,
    /// The agent turn a version was taken before, so a big turn gets one version.
    snapshot_taken_for: Option<TransactionId>,
    workers: Workers,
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
    if !app.versions_ui.is_open {
        return;
    }
    let mut is_open = true;
    let mut actions = Vec::new();
    egui::Window::new("History")
        .id(egui::Id::unique("fc-history-window"))
        .open(&mut is_open)
        .collapsible(false)
        .default_width(WINDOW_WIDTH)
        .default_height(WINDOW_HEIGHT)
        .show(ctx, |ui| contents(app, ui, &mut actions));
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
    RestoreItem(VersionId, fc_core::BoardId, fc_core::Id),
    DeleteVersion(VersionId),
}

fn contents(app: &mut FrankApp, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        for (tab, label) in [(Tab::Changes, "Changes"), (Tab::Versions, "Versions")] {
            if ui.selectable_label(app.versions_ui.tab == tab, label).clicked() {
                app.versions_ui.tab = tab;
            }
        }
    });
    ui.separator();
    match app.versions_ui.tab {
        Tab::Changes => changes::show(app, ui, actions),
        Tab::Versions => versions_tab::show(app, ui, actions),
    }
}

fn run(app: &mut FrankApp, action: Action) {
    match action {
        Action::UndoTransaction(transaction) => undo_transaction(app, transaction),
        Action::SaveVersion(name) => {
            let snapshot = app.snapshot();
            let stamp = Stamp::now(Author::User);
            app.versions_ui.workers.save(&app.root, snapshot, name, VersionReason::Named, stamp);
            app.versions_ui.name_draft.clear();
        }
        Action::Select(version) => {
            app.versions_ui.selected = Some(version);
            app.versions_ui.diff = None;
            app.versions_ui.workers.load(&app.root, version);
        }
        Action::RestoreProject(version, project) => {
            let request = VersionRestore { version, project: Some(project), board: None, item: None };
            restore_loaded(app, &request);
        }
        Action::RestoreItem(version, board, item) => {
            let request = VersionRestore { version, project: None, board: Some(board), item: Some(item) };
            restore_loaded(app, &request);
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
    let last_auto = *state.last_auto_ms.get_or_insert(now_ms);
    if app.journal.revision() != state.seen_revision {
        state.seen_revision = app.journal.revision();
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
        state.workers.save(&app.root, before_turn, String::new(), VersionReason::BeforeAgentTurn { client }, stamp);
    }
    if state.has_edits_since_auto && now_ms.saturating_sub(last_auto) >= versions::AUTO_EVERY_MS {
        state.has_edits_since_auto = false;
        state.last_auto_ms = Some(now_ms);
        let baseline = app.journal.before_open_transaction().clone();
        state.workers.save(&app.root, baseline, String::new(), VersionReason::Hourly, Stamp::now(Author::User));
    }
}

// ------------------------------------------------------------------ restore

/// Restores from the loaded version, after saving the workspace as it is as an automatic version.
fn restore_loaded(app: &mut FrankApp, request: &VersionRestore) {
    let Some((loaded_id, version)) = app.versions_ui.loaded.clone() else { return };
    if loaded_id != request.version {
        return;
    }
    let before = app.snapshot();
    app.versions_ui.workers.save(
        &app.root,
        before,
        String::new(),
        VersionReason::BeforeRestore,
        Stamp::now(Author::User),
    );
    let result = restore_into(app, &version, request, Author::User, TransactionKey::Gesture);
    app.status = match result {
        Ok(()) => "Restored from the version".to_owned(),
        Err(error) => error,
    };
}

fn restore_into(
    app: &mut FrankApp,
    version: &Workspace,
    request: &VersionRestore,
    author: Author,
    key: TransactionKey,
) -> Result<(), String> {
    let stamp = Stamp::now(author);
    let result = app.with_history(|ws, journal| {
        let restore = |ws: &mut Workspace| versions::restore(ws, version, request);
        journal.apply_change(ws, versions::RESTORE_NAME, &stamp, key, restore)
    });
    result.map_err(|error| error.to_string())
}

// ------------------------------------------------------------------ live requests (MCP)

/// `version_save` from an agent while the app runs. Writes on the UI thread: agents save versions rarely.
// ponytail: a large project blocks one frame (~10–50 ms per MB of JSON); move it to the worker if agents save often.
pub fn live_save(app: &mut FrankApp, name: &str, author: Author) -> Result<VersionInfo, String> {
    let root = app.root.clone();
    let stamp = Stamp::now(author);
    let info = app.read_workspace(|ws| versions::save(&root, ws, name, VersionReason::Named, &stamp))?;
    app.versions_ui.versions = None;
    Ok(info)
}

/// `version_compare` from an agent while the app runs.
pub fn live_compare(app: &mut FrankApp, compare: &VersionCompare) -> Result<VersionDiff, String> {
    let version = versions::load(&app.root, compare.version)?;
    Ok(app.read_workspace(|ws| versions::compare(&version, ws, compare.project)))
}

/// `version_restore` from an agent while the app runs, in the agent's turn.
pub fn live_restore(
    app: &mut FrankApp,
    request: &VersionRestore,
    agent: fc_core::remote::AgentTurn,
) -> Result<(), String> {
    let version = versions::load(&app.root, request.version)?;
    let author = Author::Agent { client: agent.client };
    let root = app.root.clone();
    let stamp = Stamp::now(author.clone());
    app.read_workspace(|ws| versions::save(&root, ws, "", VersionReason::BeforeRestore, &stamp))?;
    let key = TransactionKey::AgentTurn { turn: agent.turn };
    restore_into(app, &version, request, author, key)?;
    app.versions_ui.versions = None;
    Ok(())
}

// ------------------------------------------------------------------ shared labels

/// "You", or "You via kiro" for an agent working for the user.
pub(crate) fn author_name(author: &Author) -> String {
    match author {
        Author::User => "You".to_owned(),
        Author::Agent { client } => format!("You via {client}"),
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
        format!("{}.{} MB", tenths / 10, tenths % 10)
    } else {
        format!("{} KB", bytes.div_ceil(KB))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::history::Kept;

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
