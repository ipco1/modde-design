//! App state and frame loop. OWNER: lead (integration). Agents: do not edit; ask the lead.
//!
//! Workspace / current board contract:
//! - `ws` holds every board. The board being shown is `current`.
//! - While a board is shown, its `Document` lives in `self.doc` (taken out of `ws`),
//!   so the canvas code can borrow it freely. `ws.boards[current].doc` is stale meanwhile.
//! - **MCP parity:** every user action is a `fc_core::Command` applied with [`FrankApp::dispatch`]
//!   (see `.kiro/skills/mcp-parity/SKILL.md`). UI code must not mutate `doc`/`ws` directly.
//! - Undo history is workspace-wide and per transaction (`fc_core::Journal`): the user's commands
//!   join one gesture until the user is at rest; an agent's commands join its turn.
//! - Each area keeps its UI state in its own `*State` struct, one field here (`projects_ui`,
//!   `dashboard_ui`, ...), and has one entry the frame loop calls (`dashboard::show`, ...). An area
//!   adds fields to its own struct, not to `FrankApp`.

use crate::autosave::{Autosave, LocalFile};
use crate::canvas::CanvasState;
use crate::media::MediaCache;
use crate::shortcuts::{Binding, Keys, Scope, command, command_shift};
use crate::tool::Tool;
use crate::{
    boards, canvas, clipboard, dashboard, demo, image_viewer, import, inspector, page_editor, projects,
    remote, resume, search, shortcuts, story, theme, toast, toolbar, topbar, web, widgets,
};
use eframe::egui::{self, Key};
use fc_core::{
    Author, BoardId, Command, CommandError, Document, Id, Journal, Outcome, Stamp, TransactionKey, Workspace,
    project,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;
use crate::i18n::trf;

/// Save, undo and redo. Redo is also Ctrl+Y.
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "app.save",
        name: "Save",
        group: crate::shortcuts::Group::App,
        keys: Keys::Consume(&[command(Key::S)]),
        scope: Scope::Always,
        run: FrankApp::save,
    },
    Binding {
        id: "edit.undo",
        name: "Undo",
        group: crate::shortcuts::Group::Edit,
        keys: Keys::Consume(&[command(Key::Z)]),
        scope: Scope::App,
        run: FrankApp::undo,
    },
    Binding {
        id: "edit.redo",
        name: "Redo",
        group: crate::shortcuts::Group::Edit,
        keys: Keys::Consume(&[command_shift(Key::Z), command(Key::Y)]),
        scope: Scope::App,
        run: FrankApp::redo,
    },
];

#[derive(Default)]
pub struct Selection {
    pub items: Vec<Id>,
    pub link: Option<Id>,
}

impl Selection {
    pub fn set(&mut self, id: Id) {
        self.items = vec![id];
        self.link = None;
    }
    pub fn clear(&mut self) {
        self.items.clear();
        self.link = None;
    }
    pub fn single(&self) -> Option<Id> {
        (self.items.len() == 1).then(|| self.items[0])
    }
}

pub struct FrankApp {
    /// Project folder (workspace.json + assets/).
    pub root: PathBuf,
    pub ws: Workspace,
    pub current: BoardId,
    /// The current board's canvas (see module docs).
    pub doc: Document,
    pub journal: Journal,
    /// Bumped every time `doc` is (re)taken from the workspace, so after every command, undo, redo and board
    /// switch. Caches of the open board (the canvas's spatial index) rebuild when it changes.
    pub doc_revision: u64,
    /// The last feedback for the user ("Copied 3 cards", a refused command). Every new message shows once as a
    /// toast ([`Self::show_status`]).
    pub status: String,
    /// The message the last status toast showed, so each message is raised once.
    status_shown: String,
    /// The status is a failure the user must see (a save that failed): it raises an error toast, which stays.
    is_status_an_error: bool,
    pub sel: Selection,
    pub tool: Tool,
    pub canvas: CanvasState,
    pub media: MediaCache,
    pub projects_ui: projects::ProjectsState,
    pub import_ui: import::ImportState,
    pub web: web::WebState,
    pub dashboard_ui: dashboard::DashboardState,
    pub my_tasks_ui: crate::my_tasks::MyTasksState,
    pub reminders_ui: crate::reminders::RemindersState,
    pub boards_ui: boards::BoardsState,
    pub clipboard_ui: clipboard::ClipboardState,
    pub page_editor_ui: page_editor::PageEditorState,
    pub image_viewer_ui: image_viewer::ImageViewerState,
    pub swatch_font_ui: crate::swatch_font::SwatchFontState,
    pub search_ui: search::SearchState,
    pub organise_ui: crate::organise::OrganiseState,
    pub trash_ui: crate::trash::TrashState,
    pub versions_ui: crate::versions::VersionsState,
    pub templates_ui: crate::templates::TemplatesState,
    pub topbar_ui: topbar::TopBarState,
    /// Live collaboration: the room this window is a copy of, the server it hosts, the Share and Join windows
    /// (`collab/`).
    pub collab: crate::collab::CollabState,
    /// Design mode: frame containment cache and the layers panel (`design/`).
    pub design_ui: crate::design::DesignState,
    /// Motion mode: the open compositions, playhead, timeline and render queue (`motion/`).
    pub motion_ui: crate::motion::MotionState,
    /// Presentation and editing locks (DR13, `present.rs`).
    pub present_ui: crate::present::PresentState,
    /// Board export in progress (DR14.1, `board_export.rs`).
    pub export_ui: crate::board_export::ExportState,
    /// The Preferences and shortcuts windows (DR18, `prefs_window.rs`).
    pub prefs_ui: crate::prefs_window::PrefsWindowState,
    /// The Settings window (`settings/`).
    pub settings: crate::settings::SettingsState,
    /// The first-run onboarding and the tips after it (`onboarding/`).
    pub onboarding_ui: crate::onboarding::OnboardingState,
    pub show_inspector: bool,
    pub show_projects: bool,
    /// Animation clock (kept for animated props; the Motion timeline UI is parked).
    pub time: f32,
    pub record: bool,
    pub story: Option<story::StoryState>,
    /// MCP live-mode socket. Started on the first frame (needs the egui context), see `remote.rs`.
    pub remote: Option<remote::RemoteServer>,
    /// Writes the project on its own thread (see `autosave.rs`).
    autosave: Autosave,
    /// Set by every change to the model; cleared when a snapshot goes to the save thread.
    dirty_since_save: bool,
    /// Set by every change to the model since the last undo commit. While it is false, `at_rest` skips the commit,
    /// whose comparison with the last snapshot walks the whole workspace (and idle frames keep coming while videos
    /// and GIFs play).
    has_uncommitted_changes: bool,
}

impl FrankApp {
    pub fn new(root: Option<PathBuf>) -> Self {
        let root = root.unwrap_or_else(project::default_root);
        let loaded = project::load(&root);
        let unreadable = loaded.as_ref().err().cloned();
        let mut is_first_run_sample = false;
        let (ws, status) = match loaded {
            Ok(Some(ws)) if !ws.projects.is_empty() => (ws, format!("Opened {}", root.display())),
            Ok(_) => {
                let first_run = crate::sample::first_run(&project::assets_dir(&root));
                is_first_run_sample = first_run.is_sample;
                (first_run.ws, first_run.status)
            }
            Err(e) => (
                demo::workspace(),
                format!("Could not open {}: {e}. This window shows a sample and saves nothing there.", root.display()),
            ),
        };
        let current = ws.projects[0];
        let assets = project::assets_dir(&root);
        let mut autosave = Autosave::start(root.clone());
        // A project the app can't read (a newer build's, a broken file) must not be replaced by the sample.
        if let Some(reason) = &unreadable {
            autosave.refuse_writes(reason.clone());
        }
        let mut app = FrankApp {
            media: MediaCache::new(assets),
            root,
            journal: Journal::new(&Workspace::default()),
            doc: Document::default(),
            doc_revision: 0,
            ws,
            current,
            // The start-up message ("Opened …") isn't news; only later messages raise a toast.
            status_shown: status.clone(),
            status,
            // Except a project that couldn't be opened: that stays on screen as an error.
            is_status_an_error: unreadable.is_some(),
            sel: Selection::default(),
            tool: Tool::Select,
            canvas: CanvasState::default(),
            projects_ui: projects::ProjectsState::default(),
            import_ui: import::ImportState::default(),
            web: web::WebState::default(),
            dashboard_ui: dashboard::DashboardState::default(),
            my_tasks_ui: crate::my_tasks::MyTasksState::default(),
            reminders_ui: crate::reminders::RemindersState::default(),
            boards_ui: boards::BoardsState::default(),
            clipboard_ui: clipboard::ClipboardState::default(),
            page_editor_ui: page_editor::PageEditorState::default(),
            image_viewer_ui: image_viewer::ImageViewerState::default(),
            swatch_font_ui: crate::swatch_font::SwatchFontState::default(),
            search_ui: search::SearchState::default(),
            organise_ui: crate::organise::OrganiseState::default(),
            trash_ui: crate::trash::TrashState::default(),
            versions_ui: crate::versions::VersionsState::default(),
            templates_ui: crate::templates::TemplatesState::default(),
            topbar_ui: topbar::TopBarState::default(),
            collab: crate::collab::CollabState::default(),
            design_ui: crate::design::DesignState::default(),
            motion_ui: crate::motion::MotionState::default(),
            present_ui: crate::present::PresentState::default(),
            export_ui: crate::board_export::ExportState::default(),
            prefs_ui: crate::prefs_window::PrefsWindowState::default(),
            settings: crate::settings::SettingsState::default(),
            onboarding_ui: crate::onboarding::OnboardingState::at_start(is_first_run_sample),
            show_inspector: false,
            show_projects: true,
            time: 0.0,
            record: false,
            story: None,
            remote: None,
            autosave,
            // The sample project isn't on disk yet; the first autosave writes it.
            dirty_since_save: is_first_run_sample,
            has_uncommitted_changes: false,
        };
        app.journal.reset(&app.ws);
        if unreadable.is_none() {
            app.load_record();
        }
        app.take_doc();
        // Normalize walls of files written by older builds (derived layout, not a user action).
        fc_core::wall::layout(&mut app.doc);
        app.has_uncommitted_changes = true;
        resume::start(&mut app);
        app
    }

    fn take_doc(&mut self) {
        self.doc_revision = self.doc_revision.wrapping_add(1);
        if let Some(b) = self.ws.board_mut(self.current) {
            self.doc = std::mem::take(&mut b.doc);
        }
    }

    fn put_doc(&mut self) {
        // A version on screen is not the board: it ends before anything is written to the workspace.
        crate::versions::preview::leave_for_change(self);
        if let Some(b) = self.ws.board_mut(self.current) {
            b.doc = std::mem::take(&mut self.doc);
        }
    }

    /// Applies a user action. The single path that changes the model (UI and MCP live mode).
    /// On error nothing changes and the message goes to the status line.
    pub fn dispatch(&mut self, cmd: Command) -> Result<Outcome, CommandError> {
        if self.versions_ui.is_previewing() {
            // No status: cards that fit their size to their text send commands while painting, and the bar over the
            // canvas already says the version is read only.
            return Err(CommandError("A version is on screen, read only. Restore it or go Back to edit".to_owned()));
        }
        if let Some(error) = crate::present::local_edit_refusal(self, cmd.board()) {
            self.status = error.to_string();
            return Err(error);
        }
        self.dispatch_inner(cmd, Author::User, TransactionKey::Gesture, true)
    }

    /// [`FrankApp::dispatch`] for a command from someone else (an MCP agent), in its transaction.
    pub fn dispatch_as(&mut self, cmd: Command, author: Author, key: TransactionKey) -> Result<Outcome, CommandError> {
        self.dispatch_inner(cmd, author, key, false)
    }

    /// [`FrankApp::dispatch_as`] for several commands that apply together or not at all (an agent's batch): one
    /// frame, one transaction. On error nothing changes and the message goes to the status line.
    pub fn dispatch_all_as(
        &mut self, cmds: &[Command], author: Author, key: TransactionKey,
    ) -> Result<Vec<Outcome>, CommandError> {
        // In a live room the replica takes the change (`collab::dispatch`).
        if let Some(result) = crate::collab::dispatch(self, cmds, &author) {
            return result;
        }
        let path_before = self.ws.path(self.current);
        self.put_doc();
        let stamp = Stamp::now(author);
        let result = self.journal.apply_all(&mut self.ws, cmds, &stamp, key);
        self.after_ws_change(&path_before);
        match &result {
            Ok(_) => self.dirty_since_save = true,
            Err(error) => self.status = error.to_string(),
        }
        result
    }

    fn dispatch_inner(
        &mut self, cmd: Command, author: Author, key: TransactionKey, respects_edit_locks: bool,
    ) -> Result<Outcome, CommandError> {
        // In a live room the replica takes the change (`collab::dispatch`).
        if let Some(result) = crate::collab::dispatch(self, std::slice::from_ref(&cmd), &author) {
            return result.map(|mut outcomes| outcomes.remove(0));
        }
        let path_before = self.ws.path(self.current);
        self.put_doc();
        let stamp = Stamp::now(author);
        let r = if respects_edit_locks {
            let locked = crate::present::locked_boards(&self.present_ui);
            self.journal.apply_outside_locked_boards(&mut self.ws, &cmd, &stamp, key, locked)
        } else {
            self.journal.apply(&mut self.ws, &cmd, &stamp, key)
        };
        self.after_ws_change(&path_before);
        match &r {
            Ok(_) => self.dirty_since_save = true,
            Err(e) => self.status = e.to_string(),
        }
        r
    }

    /// After the workspace changed under the current doc (command, undo, redo): re-take the current
    /// doc, or leave a board that no longer exists for its nearest surviving ancestor.
    fn after_ws_change(&mut self, path_before: &[BoardId]) {
        self.has_uncommitted_changes = true;
        if self.ws.board(self.current).is_none() {
            let fallback = path_before.iter().rev().copied().find(|b| self.ws.board(*b).is_some());
            let first_project = fallback.or_else(|| self.ws.projects.first().copied());
            let target = first_project.unwrap_or_else(|| self.ws.add_project("Untitled"));
            self.current = target;
            self.take_doc();
            self.sel.clear();
            self.story = None;
            self.canvas.editing = None;
            self.canvas.pen.clear();
            self.canvas.restore_camera(target);
        } else {
            self.take_doc();
        }
        let doc = &self.doc;
        if !self.sel.items.is_empty() {
            let existing: HashSet<Id> = doc.items.iter().map(|item| item.id).collect();
            self.sel.items.retain(|id| existing.contains(id));
        }
        self.sel.link = self.sel.link.filter(|l| doc.links.iter().any(|x| x.id == *l));
    }

    /// Shows `ws`, the room's copy with this person's own pending changes on top (`collab/`), in place of the
    /// workspace: the open board's canvas is taken again, and the board is left if the room no longer has it. The
    /// room's changes are not this person's undo steps, so nothing is recorded for undo.
    pub(crate) fn adopt_room_workspace(&mut self, ws: Workspace) {
        let path_before = self.ws.path(self.current);
        self.ws = ws;
        self.after_ws_change(&path_before);
        self.has_uncommitted_changes = false;
        self.dirty_since_save = true;
    }

    /// Opens another project folder in this window (a live room's copy, or the project the window had before it).
    /// The old project is saved first; the MCP socket, the server this app hosts and the Share and Join windows
    /// carry over, so agents connected to the old folder keep working in the new one.
    pub(crate) fn switch_project(&mut self, root: PathBuf) {
        self.finish_project();
        let collab = std::mem::take(&mut self.collab).carried();
        let remote = self.remote.take();
        *self = FrankApp::new(Some(root));
        self.collab = collab;
        if remote.is_some() {
            self.remote = remote;
        }
    }

    /// Closes the user's open gesture as one undo step (an agent's open turn stays open).
    pub fn commit_history(&mut self) {
        // A room keeps no local undo steps: its changes are the room's.
        if self.collab.is_in_room() {
            self.has_uncommitted_changes = false;
            return;
        }
        self.put_doc();
        if self.journal.settle(&self.ws) {
            self.dirty_since_save = true;
        }
        self.take_doc();
        // An open agent turn stays open; `end_agent_turn` closes it when the agent's checkpoint arrives.
        self.has_uncommitted_changes = false;
    }

    /// Ends the open transaction, whoever's it is (an agent called `history_checkpoint`).
    pub fn end_agent_turn(&mut self) {
        if let Some(session) = self.collab.session() {
            session.send(crate::collab::engine::ToWorker::Checkpoint);
            self.has_uncommitted_changes = false;
            return;
        }
        self.put_doc();
        if self.journal.end_turn(&self.ws) {
            self.dirty_since_save = true;
        }
        self.take_doc();
        self.has_uncommitted_changes = false;
    }

    /// Switches the canvas to another board (keeps a camera per board).
    pub fn open_board(&mut self, id: BoardId) {
        // A project's documents board is never a canvas: its pages open in the page editor (project_pages.rs).
        let is_canvas = self.ws.board(id).is_some_and(|board| board.kind != fc_core::BoardKind::Pages);
        if id == self.current || !is_canvas {
            return;
        }
        self.canvas.remember_camera(self.current);
        self.put_doc();
        self.current = id;
        self.take_doc();
        fc_core::wall::layout(&mut self.doc);
        self.has_uncommitted_changes = true;
        self.sel.clear();
        self.story = None;
        self.canvas.editing = None;
        self.canvas.pen.clear();
        self.canvas.restore_camera(id);
    }

    /// Opens the parent board, if any.
    pub fn go_up(&mut self) {
        if let Some(p) = self.ws.board(self.current).and_then(|b| b.parent) {
            self.open_board(p);
        }
    }

    /// Runs `read` on the whole workspace with the open board's doc in place, without copying anything: the doc is
    /// moved into `ws` for the call and back out after. For reads that only need `&Workspace` (live MCP queries,
    /// comparing or saving a version). Doesn't bump `doc_revision`, since nothing changed.
    pub fn read_workspace<T>(&mut self, read: impl FnOnce(&Workspace) -> T) -> T {
        // A version on screen stays: the read sees the board's own canvas, which waits aside.
        if let Some(live) = self.versions_ui.take_live_doc() {
            if let Some(board) = self.ws.board_mut(self.current) {
                board.doc = live;
            }
            let result = read(&self.ws);
            if let Some(board) = self.ws.board_mut(self.current) {
                self.versions_ui.hold_live_doc(std::mem::take(&mut board.doc));
            }
            return result;
        }
        self.put_doc();
        let result = read(&self.ws);
        if let Some(board) = self.ws.board_mut(self.current) {
            self.doc = std::mem::take(&mut board.doc);
        }
        result
    }

    /// A full copy of the workspace with the current doc in place, for work that must own it (the save thread, a
    /// version written by a worker). To only read it, use [`Self::read_workspace`].
    pub fn snapshot(&self) -> Workspace {
        let mut ws = self.ws.clone();
        // While a version is shown in its place, the board's own canvas is what saves.
        let board_doc = self.versions_ui.live_doc().unwrap_or(&self.doc);
        if let Some(b) = ws.board_mut(self.current) {
            b.doc = board_doc.clone();
        }
        ws
    }

    /// Writes the project now and waits for it (Ctrl+S). Changes otherwise save on their own, see [`Self::autosave`].
    pub fn save(&mut self) {
        let snapshot = self.snapshot();
        self.dirty_since_save = false;
        match self.autosave.flush(snapshot) {
            Ok(()) => self.status = trf("Saved to {}", &[&self.root.display()]),
            Err(error) => self.report_save_failure(&error),
        }
    }

    /// A save that failed: the changes stay unsaved (the next autosave retries) and an error toast says why.
    fn report_save_failure(&mut self, error: &dyn std::fmt::Display) {
        self.dirty_since_save = true;
        self.status = trf("Save failed: {}", &[&error]);
        self.is_status_an_error = true;
    }

    /// Raises a new status message as a toast, once: an error toast (it stays until closed) for a failed save, an
    /// info toast for anything else. A save that keeps failing raises its toast again, so it can't be closed away.
    fn show_status(&mut self, ctx: &egui::Context) {
        if self.is_status_an_error {
            self.is_status_an_error = false;
            self.status_shown = self.status.clone();
            toast::push(ctx, toast::Toast::error(self.status.clone()));
            return;
        }
        if self.status.is_empty() || self.status == self.status_shown {
            return;
        }
        self.status_shown = self.status.clone();
        toast::push(ctx, toast::Toast::info(self.status.clone()));
    }

    /// Hands a snapshot to the save thread when there are unsaved changes, at most every `SAVE_INTERVAL`, whether or
    /// not the user is at rest, so a long drag or a focused text field doesn't hold the save back. Successful saves
    /// are silent; a failure raises an error toast and the next frame past the interval retries.
    fn autosave(&mut self, ctx: &egui::Context) {
        if let Some(error) = self.autosave.take_failure() {
            self.report_save_failure(&error);
        }
        self.save_record();
        if !self.dirty_since_save {
            return;
        }
        let now = Instant::now();
        if let Some(wait) = self.autosave.wait_before_next(now) {
            ctx.request_repaint_after(wait);
            return;
        }
        let snapshot = self.snapshot();
        self.autosave.send(snapshot, now);
        self.dirty_since_save = false;
    }

    /// Reads the project's operation record into the journal, so History's Changes tab and history_list remember
    /// earlier sessions (A0.4.1). Once, at start, before the first transaction closes (ids continue after the saved
    /// ones). A record that can't be read is logged: it is history, and the project opens without it.
    fn load_record(&mut self) {
        let loaded = if fc_core::journal::record::record_path(&self.root).exists() {
            // Loading compacts a long record, which replaces its file: only with the project lock, since an
            // offline `fc-mcp` appends to it under the same lock. While the project stays busy, read it as it is.
            match fc_core::project::ProjectLock::take(&self.root, crate::autosave::LOCK_HOLDER) {
                Ok(_lock) => fc_core::journal::record::load(&self.root),
                Err(_busy) => fc_core::journal::record::read(&self.root),
            }
        } else {
            Ok(Vec::new())
        };
        match loaded {
            Ok(saved) => self.journal.load_record(saved),
            Err(error) => eprintln!("modde: could not read the operation record: {error}"),
        }
    }

    /// Hands the transactions the journal closed since the last call to the save thread, which appends them to the
    /// operation record.
    fn save_record(&mut self) {
        if self.journal.has_unsaved() {
            self.autosave.append_record(self.journal.take_unsaved());
        }
    }

    /// Queues the whole text of a small local file (the view state, the reminders shown) for the save thread, which
    /// quitting waits for.
    pub(crate) fn write_local_file(&mut self, file: LocalFile, text: String) {
        self.autosave.write_local(file, text);
    }

    /// Ctrl+Z: undoes the user's own last transaction. An agent's turns undo from the History panel.
    pub fn undo(&mut self) {
        self.undo_reported();
    }

    /// [`FrankApp::undo`], saying whether anything changed back.
    pub fn undo_reported(&mut self) -> bool {
        if self.local_history_blocked(false) {
            return false;
        }
        let report = self.with_history(|ws, journal| journal.undo_own(ws, &Author::User));
        self.status = crate::versions::undo_status(&report, crate::versions::UndoMove::Undo);
        report.is_changed()
    }

    /// Ctrl+Shift+Z: redoes what the user undid last.
    pub fn redo(&mut self) {
        self.redo_reported();
    }

    /// [`FrankApp::redo`], saying whether anything changed back.
    pub fn redo_reported(&mut self) -> bool {
        if self.local_history_blocked(true) {
            return false;
        }
        let report = self.with_history(|ws, journal| journal.redo_own(ws, &Author::User));
        self.status = crate::versions::undo_status(&report, crate::versions::UndoMove::Redo);
        report.is_changed()
    }

    fn local_history_blocked(&mut self, is_redo: bool) -> bool {
        if crate::collab::refuses_history(self) {
            return true;
        }
        if self.versions_ui.is_previewing() {
            self.status = "A version is on screen, read only. Go Back first".to_owned();
            return true;
        }
        if !crate::present::has_edit_locks(self) {
            return false;
        }
        if let Some(error) = crate::present::local_edit_refusal(self, None) {
            self.status = error.to_string();
            return true;
        }
        self.end_agent_turn();
        let step = if is_redo {
            self.journal.next_redo_step(&Author::User)
        } else {
            self.journal.steps().rev().find(|step| step.info.author == Author::User)
        };
        if let Some(error) = crate::present::local_edit_refusal_for(self, step.into_iter().flat_map(|step| step.boards())) {
            self.status = error.to_string();
            return true;
        }
        false
    }

    /// Changes the workspace through the journal outside a command (undo, redo, undoing an agent's turn, restoring
    /// a version), then takes the current doc again, or leaves a board that is gone.
    pub fn with_history<T>(&mut self, change: impl FnOnce(&mut Workspace, &mut Journal) -> T) -> T {
        let path = self.ws.path(self.current);
        self.put_doc();
        let result = change(&mut self.ws, &mut self.journal);
        self.after_ws_change(&path);
        // A stale edit buffer would write the undone text back.
        canvas::stop_editing(self);
        // These paths write boards back without a new `changed` stamp, so the board cards' thumbnails can't tell.
        self.media.board_thumbnails.mark_all_stale();
        self.dirty_since_save = true;
        result
    }

    pub fn set_tool(&mut self, tool: Tool) {
        if self.tool == Tool::Pen && tool != Tool::Pen {
            canvas::finish_pen(self, canvas::PathEnd::Open);
        }
        // Picking any tool ends comment mode (`canvas::comment_mode::enter` sets Select first, then turns it on).
        self.canvas.view.comment_mode.deactivate();
        self.tool = tool;
    }

    /// Records an undo step when the user is at rest.
    fn at_rest(&mut self, ctx: &egui::Context) {
        // A draw session is one undo step, committed when it ends (`canvas/draw_mode.rs`).
        let busy = ctx.input(|i| i.pointer.any_down())
            || ctx.egui_wants_keyboard_input()
            || self.canvas.draw.is_in_session();
        if busy {
            return;
        }
        if self.has_uncommitted_changes {
            self.commit_history();
        }
    }
}

impl FrankApp {
    /// The Draft screen: top bar, side panels, canvas and its floating bars. Returns the canvas rect, where the
    /// toasts go.
    fn draft_shell(&mut self, ui: &mut egui::Ui) -> egui::Rect {
        // E-05: in a compact window the panels aren't docked; they open as sheets over the canvas.
        // A presentation or a board export takes the whole window (DR13, DR14.1).
        if let Some(rect) = crate::present::show_instead(self, ui) {
            return rect;
        }
        let is_compact = theme::is_compact(ui.ctx());
        topbar::follow_window_width(self, is_compact);
        // D-13: Ctrl+\ hides the top bar and both panels; a small pill in the corner brings them back.
        if topbar::is_interface_hidden(self) {
            topbar::show_restore_pill(self, ui);
        } else {
            egui::Panel::top("topbar")
                .exact_size(theme::TOPBAR_HEIGHT)
                .resizable(false)
                .frame(widgets::docked_frame())
                .show(ui, |ui| topbar::show(self, ui));
        }
        crate::web::show_offline_banner(self, ui);
        if self.show_projects && !is_compact {
            egui::Panel::left("projects")
                .default_size(theme::PANEL_LEFT_WIDTH)
                .min_size(200.0)
                .frame(widgets::docked_frame())
                .show(ui, |ui| left_panel(self, ui));
        }
        if self.show_inspector && !is_compact {
            egui::Panel::right("inspector")
                .resizable(false)
                .exact_size(right_panel_width(self))
                .frame(widgets::docked_frame())
                .show(ui, |ui| right_panel(self, ui));
        }
        let mut canvas_rect = ui.max_rect();
        egui::CentralPanel::no_frame().show(ui, |ui| {
            canvas_rect = ui.max_rect();
            if dashboard::covers_canvas(self, ui) || crate::my_tasks::covers_canvas(self, ui) {
                return;
            }
            canvas::show(self, ui);
            let rect = self.canvas.rect;
            canvas_rect = rect;
            if !crate::present::is_locked(self) {
                toolbar::show(self, ui, rect);
            }
            crate::present::show_lock_pill(self, ui, rect);
            // A design space has rulers on the top and left edges, and no Unsorted tray (a Draft board's).
            let is_design = crate::design::is_design_board(self);
            let chrome_rect = if is_design { crate::design::rulers::inside_rulers(rect) } else { rect };
            crate::prefs_window::show_undo_redo(self, ui, chrome_rect);
            crate::design::empty::show(self, ui, rect);
            if !is_design {
                crate::organise::tray::show(self, ui, rect);
            }
            if is_compact {
                self.panel_sheets(ui.ctx(), rect);
            }
            import::paint_drop_overlay(self, ui, rect);
        });
        canvas_rect
    }

    /// The side panels of a compact window (E-05): sheets floating over the top corners of the canvas, above the
    /// toolbar's row, opened and closed by the top bar's panel toggles.
    fn panel_sheets(&mut self, ctx: &egui::Context, canvas: egui::Rect) {
        let height = (canvas.height() - 2.0 * SHEET_MARGIN - SHEET_BOTTOM_CLEARANCE).max(theme::TOPBAR_HEIGHT);
        if self.show_projects {
            let corner = canvas.left_top() + egui::Vec2::splat(SHEET_MARGIN);
            let size = egui::vec2(theme::PANEL_LEFT_WIDTH, height);
            sheet(ctx, "fc-sheet-projects", egui::Rect::from_min_size(corner, size), |ui| left_panel(self, ui));
        }
        if self.show_inspector {
            let width = right_panel_width(self);
            let left = canvas.right() - SHEET_MARGIN - width;
            let corner = egui::pos2(left, canvas.top() + SHEET_MARGIN);
            let size = egui::vec2(width, height);
            sheet(ctx, "fc-sheet-inspector", egui::Rect::from_min_size(corner, size), |ui| right_panel(self, ui));
        }
    }
}

/// The right panel: the inspector, or in comment mode the list of the board's comment threads
/// (`canvas::comment_mode::panel`).
fn right_panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    if canvas::comment_mode::panel::replaces_inspector(app) {
        canvas::comment_mode::panel::show(app, ui);
    } else {
        inspector::show(app, ui);
    }
}

/// The right panel's width: the comment list is wider than the inspector.
fn right_panel_width(app: &FrankApp) -> f32 {
    if canvas::comment_mode::panel::replaces_inspector(app) {
        canvas::comment_mode::panel::WIDTH
    } else {
        theme::PANEL_RIGHT_WIDTH
    }
}

/// The left panel: the layers in a design space (kit G-02), the projects everywhere else.
fn left_panel(app: &mut FrankApp, ui: &mut egui::Ui) {
    if crate::design::is_design_board(app) {
        crate::design::layers::show(app, ui);
    } else {
        projects::show(app, ui);
    }
}

/// Gap between a panel sheet and the canvas edges (E-05).
const SHEET_MARGIN: f32 = 8.0;
/// Room a sheet leaves at the bottom of the canvas for the toolbar and the zoom pill: 48 tall, 16 from the edge.
const SHEET_BOTTOM_CLEARANCE: f32 = 16.0 + 48.0;

/// One panel sheet at `rect`: the panel fill, `radius/xl`, a hairline and `shadow/lg`, over the canvas.
fn sheet(ctx: &egui::Context, id: &str, rect: egui::Rect, add: impl FnOnce(&mut egui::Ui)) {
    let frame = egui::Frame::new()
        .fill(theme::bg_panel())
        .corner_radius(theme::RADIUS_XL)
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .shadow(theme::shadow_lg());
    egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Foreground)
        .fixed_pos(rect.min)
        .constrain(false)
        .show(ctx, |ui| {
            frame.show(ui, |ui| {
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                // The panels paint edge to edge; the clip keeps them inside the rounded corners' box.
                ui.set_clip_rect(rect);
                add(ui);
            });
        });
}

impl eframe::App for FrankApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.frame_ui(ui);
        // Dialogs that sit over the native window, which only eframe's `Frame` names.
        crate::settings::after_frame(self, frame);
    }

    /// Closing the window: queue the last changes and wait until everything queued is on disk.
    fn on_exit(&mut self) {
        self.finish_project();
        // The server and the tunnel this app started stop with it.
        crate::collab::shutdown(self);
    }
}

impl FrankApp {
    /// Saves the open project and waits until it is on disk (closing the window, or switching to another project).
    fn finish_project(&mut self) {
        // The open turn closes, so it joins the operation record.
        self.end_agent_turn();
        self.save_record();
        if self.dirty_since_save {
            let snapshot = self.snapshot();
            self.autosave.send(snapshot, Instant::now());
            self.dirty_since_save = false;
        }
        // Where the person leaves the project goes out before the save thread is joined, not a second later.
        resume::save_on_exit(self);
        self.autosave.finish();
    }
}

impl FrankApp {
    /// One frame of the whole window. Tests run it headless; eframe calls it through [`eframe::App::ui`].
    pub(crate) fn frame_ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        crate::prefs::apply_to_context(&ctx);
        crate::settings::poll(self, &ctx);
        // Canvas colour behind the floating islands (no dark strips in the panel margins).
        ui.painter().rect_filled(ui.max_rect(), 0.0, theme::bg_canvas());
        image_viewer::take_keys(self, &ctx);
        shortcuts::handle(self, &ctx);
        topbar::close_if_quit_requested(self, &ctx);
        clipboard::handle(self, &ctx);
        import::handle_os_drops(self, &ctx);
        import::poll(self, &ctx);
        remote::poll(self, &ctx);
        crate::collab::poll(self, &ctx);
        crate::swatch_font::poll(self, &ctx);
        crate::board_export::poll(self);

        // Shell (pen `Barras y paneles`): a 44 px top bar across the window, docked 240 px side panels, the canvas
        // in the middle with the floating toolbar and zoom. Home (the dashboard) replaces the whole Draft shell.
        self.media.frame_previews.begin_frame(self.doc_revision);
        self.media.glasses.begin_frame(self.doc_revision);
        let toast_area = if crate::onboarding::covers_window(self) {
            egui::CentralPanel::no_frame().show(ui, |ui| crate::onboarding::show(self, ui));
            ctx.content_rect()
        } else if dashboard::covers_window(self) {
            egui::CentralPanel::no_frame().show(ui, |ui| dashboard::show_home(self, ui));
            ctx.content_rect()
        } else if crate::motion::is_active(self) {
            crate::motion::shell(self, ui)
        } else {
            self.draft_shell(ui)
        };
        crate::motion::lightbox::show(self, &ctx);
        topbar::show_share(self, &ctx);
        crate::collab::show(self, &ctx);

        story::window(self, &ctx);
        dashboard::show(self, &ctx);
        crate::my_tasks::show(self, &ctx);
        crate::reminders::show(self, &ctx);
        boards::show(self, &ctx);
        crate::organise::show(self, &ctx);
        page_editor::show(self, &ctx);
        web::show(self, &ctx);
        image_viewer::show(self, &ctx);
        search::show(self, &ctx);
        crate::trash::show(self, &ctx);
        crate::versions::show(self, &ctx);
        crate::versions::tick(self, &ctx);
        crate::templates::show(self, &ctx);
        crate::prefs_window::show(self, &ctx);
        crate::settings::show(self, &ctx);
        crate::onboarding::show_tips(self, &ctx);
        // Toasts last, over every window, on Home as on a board (E-03). The import progress sits at their foot.
        self.show_status(&ctx);
        let import_progress = import::progress(self);
        // While Settings is open its toasts (Clear cache's) sit inside its window, as the pen draws them.
        let toast_anchor = crate::settings::toast_anchor(self).unwrap_or_else(|| toast::board_anchor(toast_area));
        toast::show(&ctx, toast_anchor, import_progress.as_deref());
        self.media.end_frame();
        self.at_rest(&ctx);
        self.autosave(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::{ItemKind, command};

    #[test]
    fn at_rest_commits_an_undo_step_only_after_a_change() {
        let dir = std::env::temp_dir().join(format!("fc-app-at-rest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let ctx = egui::Context::default();
        app.at_rest(&ctx); // commits whatever loading normalised
        let loaded = app.snapshot();
        app.journal.reset(&loaded);

        app.at_rest(&ctx);
        assert!(!app.journal.can_undo(), "an idle frame records nothing");
        assert!(!app.has_uncommitted_changes);

        let note = command::ItemCreate {
            board: app.current,
            kind: ItemKind::Note { text: "Hi".into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(note)).unwrap();
        assert!(app.has_uncommitted_changes);
        app.at_rest(&ctx);
        assert!(app.journal.can_undo(), "the command became an undo step");
        assert!(!app.has_uncommitted_changes);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn note_on(board: BoardId, text: &str) -> Command {
        Command::ItemCreate(command::ItemCreate {
            board,
            kind: ItemKind::Note { text: text.into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        })
    }

    #[test]
    fn a_refused_agent_command_leaves_no_empty_turn_in_the_history() {
        let dir = std::env::temp_dir().join(format!("fc-app-refused-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let ctx = egui::Context::default();
        app.at_rest(&ctx);
        let loaded = app.snapshot();
        app.journal.reset(&loaded);
        let agent = Author::Agent { client: "kiro".into() };
        let key = TransactionKey::AgentTurn { turn: 1 };

        let refused = app.dispatch_as(note_on(app.current + 1_000, "nowhere"), agent, key);

        assert!(refused.is_err(), "the board doesn't exist");
        assert!(app.journal.history().is_empty(), "no row for a command that did nothing");
        assert!(!app.journal.can_undo(), "nothing to undo");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn closing_the_window_saves_a_change_made_inside_the_save_interval() {
        let dir = std::env::temp_dir().join(format!("fc-app-quit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let ctx = egui::Context::default();
        let board = app.current;
        app.dispatch(note_on(board, "first")).unwrap();
        app.autosave(&ctx);
        app.dispatch(note_on(board, "second")).unwrap();
        app.autosave(&ctx);
        assert!(app.dirty_since_save, "the second change waits for the interval, as a signal would find it");

        eframe::App::on_exit(&mut app);

        let saved = project::load(&dir).unwrap().expect("the project was saved");
        let texts: Vec<String> = saved
            .board(board)
            .unwrap()
            .doc
            .items
            .iter()
            .filter_map(|item| match &item.kind {
                ItemKind::Note { text } => Some(text.clone()),
                _ => None,
            })
            .collect();
        assert!(texts.contains(&"first".to_owned()) && texts.contains(&"second".to_owned()), "{texts:?}");
        let record = fc_core::journal::record::read(&dir).unwrap();
        assert_eq!(record.len(), 1, "the user's gesture closed on the way out and joined the record");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn read_workspace_sees_the_open_board_and_leaves_it_open() {
        let dir = std::env::temp_dir().join(format!("fc-app-read-workspace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir.clone()));
        let note = command::ItemCreate {
            board: app.current,
            kind: ItemKind::Note { text: "Read me".into() },
            pos: None,
            size: None,
            name: None,
            wall: None,
            index: None,
        };
        let created = app.dispatch(Command::ItemCreate(note)).unwrap().items[0];
        let revision = app.doc_revision;
        let items_before = app.doc.items.len();

        let current = app.current;
        let seen = app.read_workspace(|ws| ws.board(current).is_some_and(|board| board.doc.item(created).is_some()));

        assert!(seen, "the read sees the open board's live doc, not the stale copy in ws");
        assert_eq!(app.doc.items.len(), items_before, "the doc is back on the canvas");
        assert!(app.doc.item(created).is_some());
        assert_eq!(app.doc_revision, revision, "a read doesn't rebuild the canvas caches");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
