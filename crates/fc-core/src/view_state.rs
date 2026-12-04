//! Where each person left each project (DR1.2), what they opened lately (DR1.4.4) and which boards they locked for
//! editing (DR13.4).
//!
//! This is view state, not content: it lives in its own file next to `workspace.json`
//! (`<root>/view-state.json`), outside undo and outside the commands. Opening a project goes back to the board
//! and the camera the person left it at; the dashboard's Recent row reads the recent list.
//!
//! Positions are world units. A camera is stored as the world point at the centre of the canvas and the zoom, so it
//! means the same thing in any window size. The file is disposable: a missing or broken one reads as empty.
//! Fields are only ever added, each with `#[serde(default)]`, so a file from an older build still loads.

use crate::ids::{CommentId, PersonId};
use crate::math::V2;
use crate::model::Id;
use crate::workspace::{BoardId, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const VIEW_STATE_FILE: &str = "view-state.json";
/// Cameras kept per person. Each takes about 60 bytes of JSON, so a full list is ~30 KB.
pub const MAX_CAMERAS: usize = 500;
/// Entries in the recent list per person (the dashboard shows the first few).
pub const MAX_RECENT: usize = 24;
/// Comment threads whose read mark is kept per person. A mark is ~50 bytes of JSON, so a full list is ~100 KB; past
/// this the least recently read thread is forgotten and shows as unread again.
pub const MAX_COMMENT_READS: usize = 2_000;
/// Boards a person can keep locked at once. Each takes ~8 bytes of JSON. Nobody locks this many by hand; past it
/// the boards with the highest ids are not remembered.
pub const MAX_LOCKED_BOARDS: usize = 500;

pub fn view_state_path(root: &Path) -> PathBuf {
    root.join(VIEW_STATE_FILE)
}

/// Every person's view state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ViewState {
    #[serde(default)]
    pub people: Vec<PersonView>,
}

/// A mode of a project. Only Draft exists today; Design and Motion come later.
/// Rule (spec): switching mode doesn't reload the project; it is the same workspace with another view and tools.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    #[default]
    Draft,
}

/// One person's view state.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PersonView {
    pub person: PersonId,
    /// The project open last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_project: Option<BoardId>,
    /// Where the person left each project.
    #[serde(default)]
    pub projects: Vec<ProjectView>,
    /// The camera of each board the person looked at, most recently used last.
    #[serde(default)]
    pub cameras: Vec<BoardCamera>,
    /// Boards and documents opened lately, newest first.
    #[serde(default)]
    pub recent: Vec<Recent>,
    /// How far the person has read each comment thread, the least recently read first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comment_reads: Vec<CommentRead>,
    /// Boards this person locked for editing (DR13.4): they pan, zoom and select there, but the canvas takes no
    /// edit input. Sorted, without repeats. It is a setting of this person's window, not of the board, so agents
    /// and other people are not stopped by it.
    #[serde(default)]
    pub locked_boards: Vec<BoardId>,
    /// The side panels as the person left them.
    #[serde(default, skip_serializing_if = "SidebarView::is_default")]
    pub sidebar: SidebarView,
}

/// How far a person has read one comment thread: every message up to `last_read` is read, later ones are unread
/// (`kinds::comment::inbox`). Local state: it never travels with the project.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommentRead {
    pub board: BoardId,
    /// The thread's comment card.
    pub thread: Id,
    pub last_read: CommentId,
}

/// The side panels as a person left them, so the next run opens them the same way: which boards of the projects tree
/// show the boards inside them, and which panels are open. A panel the person never touched is `None`, and the app's
/// own default applies.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SidebarView {
    /// The boards whose row is open in the projects tree, in id order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expanded: Vec<BoardId>,
    /// The projects panel on the left is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_projects_open: Option<bool>,
    /// The properties panel on the right is open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_inspector_open: Option<bool>,
}

impl SidebarView {
    fn is_default(&self) -> bool {
        *self == SidebarView::default()
    }
}

/// Where a person left one project.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectView {
    pub project: BoardId,
    #[serde(default)]
    pub mode: Mode,
    /// The board open last in this project (the project itself or a board inside it).
    pub last_board: BoardId,
}

/// The camera of one board: the world point at the centre of the canvas, and the zoom (1 = 100 %).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardCamera {
    pub board: BoardId,
    pub center: V2,
    pub zoom: f32,
}

/// Something the person opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RecentTarget {
    /// A board, folder or project.
    Board { board: BoardId },
    /// A page (document) item, opened in the large editor.
    Document { board: BoardId, item: Id },
}

impl RecentTarget {
    /// The board it is on.
    pub fn board(self) -> BoardId {
        match self {
            RecentTarget::Board { board } | RecentTarget::Document { board, .. } => board,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Recent {
    pub target: RecentTarget,
    /// When it was opened, ms since the Unix epoch.
    pub at_ms: u64,
}

impl ViewState {
    /// Reads `<root>/view-state.json`. A missing or unreadable file is an empty state (it is only view state).
    pub fn load(root: &Path) -> ViewState {
        let Ok(text) = std::fs::read_to_string(view_state_path(root)) else { return ViewState::default() };
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("view state is always serializable")
    }

    /// The view state of `person`, if they have one.
    pub fn person(&self, person: PersonId) -> Option<&PersonView> {
        self.people.iter().find(|view| view.person == person)
    }

    /// The view state of `person`, created empty if missing.
    pub fn person_mut(&mut self, person: PersonId) -> &mut PersonView {
        let index = match self.people.iter().position(|view| view.person == person) {
            Some(index) => index,
            None => {
                self.people.push(PersonView { person, ..Default::default() });
                self.people.len() - 1
            }
        };
        &mut self.people[index]
    }

    /// Forgets boards and documents that no longer exist in `ws`.
    pub fn prune(&mut self, ws: &Workspace) {
        for view in &mut self.people {
            view.prune(ws);
        }
    }
}

/// Atomically writes `json` (a [`ViewState::to_json`]) to `<root>/view-state.json`. Call it off the UI thread.
pub fn write(root: &Path, json: &str) -> std::io::Result<()> {
    let path = view_state_path(root);
    let tmp = root.join(format!("{VIEW_STATE_FILE}.tmp"));
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, &path)
}

impl PersonView {
    /// Records that `board` (in `project`) was opened at `at_ms`: it becomes the project's last board and the newest
    /// recent entry.
    pub fn record_open(&mut self, project: BoardId, board: BoardId, at_ms: u64) {
        self.last_project = Some(project);
        match self.projects.iter_mut().find(|view| view.project == project) {
            Some(view) => view.last_board = board,
            None => self.projects.push(ProjectView { project, mode: Mode::Draft, last_board: board }),
        }
        self.record_recent(RecentTarget::Board { board }, at_ms);
    }

    /// Records that a document (a page item) was opened. Called by the page editor.
    pub fn record_document(&mut self, board: BoardId, item: Id, at_ms: u64) {
        self.record_recent(RecentTarget::Document { board, item }, at_ms);
    }

    fn record_recent(&mut self, target: RecentTarget, at_ms: u64) {
        self.recent.retain(|recent| recent.target != target);
        self.recent.insert(0, Recent { target, at_ms });
        self.recent.truncate(MAX_RECENT);
    }

    /// Takes `project` off the recent list: every recent board and document inside it (Home's "Remove from
    /// recents"). Where the person left the project stays, so opening it again still resumes there. Returns how many
    /// entries went.
    pub fn forget_recent_project(&mut self, ws: &Workspace, project: BoardId) -> usize {
        let before = self.recent.len();
        self.recent.retain(|recent| ws.project_of(recent.target.board()) != project);
        before - self.recent.len()
    }

    /// Stores the camera of a board, dropping the least recently used one past [`MAX_CAMERAS`].
    pub fn set_camera(&mut self, camera: BoardCamera) {
        self.cameras.retain(|known| known.board != camera.board);
        self.cameras.push(camera);
        let overflow = self.cameras.len().saturating_sub(MAX_CAMERAS);
        self.cameras.drain(..overflow);
    }

    pub fn camera(&self, board: BoardId) -> Option<BoardCamera> {
        self.cameras.iter().find(|camera| camera.board == board).copied()
    }

    /// Records that the person has read `thread` of `board` up to message `last_read`. A mark never moves back, and
    /// the list keeps at most [`MAX_COMMENT_READS`] marks. Returns whether anything changed.
    pub fn mark_comment_read(&mut self, board: BoardId, thread: Id, last_read: CommentId) -> bool {
        let known = self.comment_reads.iter().position(|read| read.board == board && read.thread == thread);
        if let Some(index) = known {
            if self.comment_reads[index].last_read >= last_read {
                return false;
            }
            self.comment_reads.remove(index);
        }
        self.comment_reads.push(CommentRead { board, thread, last_read });
        let overflow = self.comment_reads.len().saturating_sub(MAX_COMMENT_READS);
        self.comment_reads.drain(..overflow);
        true
    }

    /// Moves the read mark of `thread` back to `before`, so every message after it is unread again ("Mark as
    /// unread"). `CommentId(0)` (before every message) forgets the mark. A mark that is already at or before `before`
    /// stays. Returns whether anything changed.
    pub fn mark_comment_unread(&mut self, board: BoardId, thread: Id, before: CommentId) -> bool {
        let Some(index) = self.comment_reads.iter().position(|read| read.board == board && read.thread == thread)
        else {
            return false;
        };
        if self.comment_reads[index].last_read <= before {
            return false;
        }
        if before == CommentId(0) {
            self.comment_reads.remove(index);
        } else {
            self.comment_reads[index].last_read = before;
        }
        true
    }

    /// Replaces the locked boards: sorted, without repeats, at most [`MAX_LOCKED_BOARDS`] (the lowest ids stay).
    /// Returns whether the saved list changed.
    pub fn set_locked_boards(&mut self, boards: impl IntoIterator<Item = BoardId>) -> bool {
        let mut locked: Vec<BoardId> = boards.into_iter().collect();
        locked.sort_unstable();
        locked.dedup();
        locked.truncate(MAX_LOCKED_BOARDS);
        let is_changed = locked != self.locked_boards;
        self.locked_boards = locked;
        is_changed
    }

    /// The board to open for `project`: the one left open last, if it still exists inside the project, else the
    /// project's root board.
    pub fn resume_board(&self, ws: &Workspace, project: BoardId) -> BoardId {
        let last = self.projects.iter().find(|view| view.project == project).map(|view| view.last_board);
        match last {
            Some(board) if ws.board(board).is_some() && ws.project_of(board) == project => board,
            _ => project,
        }
    }

    fn prune(&mut self, ws: &Workspace) {
        let exists = |board: BoardId| ws.board(board).is_some();
        self.last_project = self.last_project.filter(|project| exists(*project));
        self.projects.retain(|view| exists(view.project) && exists(view.last_board));
        self.cameras.retain(|camera| exists(camera.board));
        let has_thread = |read: &CommentRead| {
            ws.board(read.board).is_some_and(|board| board.doc.item(read.thread).is_some())
        };
        self.comment_reads.retain(has_thread);
        self.recent.retain(|recent| match recent.target {
            RecentTarget::Board { board } => exists(board),
            RecentTarget::Document { board, item } => ws.board(board).is_some_and(|b| b.doc.item(item).is_some()),
        });
        let still_there: Vec<BoardId> = self.locked_boards.iter().copied().filter(|board| exists(*board)).collect();
        self.set_locked_boards(still_there);
        self.sidebar.expanded.retain(|board| exists(*board));
    }
}

/// Takes a project off the user's recent list, like "Remove from recents" in the project menu on Home: its boards
/// and documents leave Home's Recent section and the search box's recents. Nothing in the project changes, and
/// opening it again puts it back. Answers how many recent entries were removed (0 if it wasn't recent).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RecentRemove {
    /// The project (its root board id).
    pub project: BoardId,
}

/// What `recent_remove` answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecentRemoved {
    /// Recent boards and documents taken off the list.
    pub removed: usize,
}

/// Arguments of `view_state_read` (none).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ViewStateReadArgs {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::v2;
    use crate::workspace::BoardKind;

    fn manor() -> (Workspace, BoardId, BoardId) {
        let mut ws = Workspace::default();
        let project = ws.add_project("Manor");
        let cellar = ws.add_child(project, "Cellar", BoardKind::Board, V2::ZERO).unwrap();
        (ws, project, cellar)
    }

    #[test]
    fn opening_a_board_makes_it_the_project_s_resume_board_and_the_newest_recent() {
        let (ws, project, cellar) = manor();
        let mut view = PersonView::default();
        assert_eq!(view.resume_board(&ws, project), project, "a new project opens at its root");
        view.record_open(project, project, 1);
        view.record_open(project, cellar, 2);
        view.record_open(project, project, 3);
        view.record_open(project, cellar, 4);
        assert_eq!(view.resume_board(&ws, project), cellar);
        let targets: Vec<RecentTarget> = view.recent.iter().map(|recent| recent.target).collect();
        assert_eq!(targets, vec![RecentTarget::Board { board: cellar }, RecentTarget::Board { board: project }]);
        assert_eq!(view.last_project, Some(project));
    }

    #[test]
    fn a_deleted_or_moved_away_last_board_resumes_at_the_project_root() {
        let (mut ws, project, cellar) = manor();
        let other = ws.add_project("Lighthouse");
        let mut view = PersonView::default();
        view.record_open(project, cellar, 1);
        ws.move_board(cellar, Some(other), V2::ZERO);
        assert_eq!(view.resume_board(&ws, project), project);
        ws.delete(cellar);
        view.prune(&ws);
        assert!(view.recent.is_empty() && view.projects.is_empty());
    }

    #[test]
    fn the_recent_list_and_the_cameras_stay_within_their_budgets() {
        let mut view = PersonView::default();
        for board in 0..(MAX_RECENT as u64 + 5) {
            view.record_open(1, board, board);
        }
        assert_eq!(view.recent.len(), MAX_RECENT);
        for board in 0..(MAX_CAMERAS as u64 + 5) {
            view.set_camera(BoardCamera { board, center: V2::ZERO, zoom: 1.0 });
        }
        assert_eq!(view.cameras.len(), MAX_CAMERAS);
        assert!(view.camera(0).is_none(), "the least recently used camera goes first");
        assert!(view.camera(MAX_CAMERAS as u64 + 4).is_some());
    }

    #[test]
    fn the_sidebar_state_round_trips_loses_deleted_boards_and_an_old_file_reads_without_it() {
        let (mut ws, project, cellar) = manor();
        let mut state = ViewState::default();
        state.person_mut(PersonId::LOCAL).sidebar =
            SidebarView { expanded: vec![project, cellar], is_projects_open: Some(false), is_inspector_open: None };
        let json = state.to_json();
        assert_eq!(serde_json::from_str::<ViewState>(&json).unwrap(), state);
        ws.delete(cellar);
        state.prune(&ws);
        assert_eq!(state.person(PersonId::LOCAL).unwrap().sidebar.expanded, vec![project]);
        let untouched = ViewState::default().to_json();
        assert!(!untouched.contains("sidebar"), "a person who never touched the panels has nothing to save");
        let old_file = r#"{ "people": [ { "person": 0, "cameras": [], "recent": [] } ] }"#;
        let loaded: ViewState = serde_json::from_str(old_file).unwrap();
        assert_eq!(loaded.person(PersonId::LOCAL).unwrap().sidebar, SidebarView::default());
    }

    #[test]
    fn the_file_round_trips_and_a_broken_file_reads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = ViewState::default();
        state.person_mut(PersonId::LOCAL).set_camera(BoardCamera { board: 3, center: v2(10.0, -4.0), zoom: 0.5 });
        write(dir.path(), &state.to_json()).unwrap();
        assert_eq!(ViewState::load(dir.path()), state);
        std::fs::write(view_state_path(dir.path()), "{ broken").unwrap();
        assert_eq!(ViewState::load(dir.path()), ViewState::default());
    }

    #[test]
    fn locked_boards_are_kept_sorted_without_repeats_and_within_their_budget() {
        let mut view = PersonView::default();
        assert!(view.set_locked_boards([9, 3, 9, 5]));
        assert_eq!(view.locked_boards, vec![3, 5, 9]);
        assert!(!view.set_locked_boards([5, 3, 9]), "the same boards in another order change nothing");
        assert!(view.set_locked_boards([]));
        assert!(view.locked_boards.is_empty());

        let too_many = (0..MAX_LOCKED_BOARDS as u64 + 50).rev();
        view.set_locked_boards(too_many);
        assert_eq!(view.locked_boards.len(), MAX_LOCKED_BOARDS);
        assert_eq!(view.locked_boards.first(), Some(&0), "the lowest ids stay");
    }

    #[test]
    fn locks_survive_the_file_and_a_board_that_no_longer_exists_is_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let (mut ws, project, cellar) = manor();
        let attic = ws.add_child(project, "Attic", BoardKind::Board, V2::ZERO).unwrap();
        let mut state = ViewState::default();
        state.person_mut(PersonId::LOCAL).set_locked_boards([attic, cellar]);
        write(dir.path(), &state.to_json()).unwrap();

        let mut loaded = ViewState::load(dir.path());
        assert_eq!(loaded.person(PersonId::LOCAL).unwrap().locked_boards, vec![cellar, attic]);
        ws.delete(attic);
        loaded.prune(&ws);
        assert_eq!(loaded.person(PersonId::LOCAL).unwrap().locked_boards, vec![cellar]);
    }

    #[test]
    fn a_file_written_before_locks_existed_loads_with_none() {
        let old = serde_json::json!({
            "people": [{ "person": 0, "last_project": 1, "projects": [], "cameras": [], "recent": [] }]
        });
        let state: ViewState = serde_json::from_value(old).unwrap();
        let person = state.person(PersonId::LOCAL).expect("the person is read");
        assert_eq!(person.last_project, Some(1));
        assert!(person.locked_boards.is_empty());
    }

    #[test]
    fn hand_edited_locks_cannot_break_the_file_or_grow_it_without_limit() {
        let dir = tempfile::tempdir().unwrap();
        let wrong_type = r#"{ "people": [ { "person": 0, "locked_boards": ["cellar", -1, null] } ] }"#;
        std::fs::write(view_state_path(dir.path()), wrong_type).unwrap();
        assert_eq!(ViewState::load(dir.path()), ViewState::default(), "a broken file reads as empty, no panic");

        let (ws, project, cellar) = manor();
        let ids: Vec<u64> = (0..MAX_LOCKED_BOARDS as u64 * 20).chain([project, cellar, cellar]).collect();
        let huge = serde_json::json!({ "people": [{ "person": 0, "locked_boards": ids }] });
        let mut state: ViewState = serde_json::from_value(huge).unwrap();
        state.prune(&ws);
        let mut expected = vec![project, cellar];
        expected.sort_unstable();
        assert_eq!(state.person(PersonId::LOCAL).unwrap().locked_boards, expected, "only boards that exist, once");
    }

    #[test]
    fn removing_a_project_from_recents_drops_its_boards_and_documents_but_keeps_where_it_was_left() {
        let (mut ws, project, cellar) = manor();
        let other = ws.add_project("Lighthouse");
        let mut view = PersonView::default();
        view.record_open(project, project, 1);
        view.record_open(other, other, 2);
        view.record_open(project, cellar, 3);
        view.record_document(cellar, 99, 4);
        assert_eq!(view.forget_recent_project(&ws, project), 3);
        assert_eq!(view.recent.len(), 1);
        assert_eq!(view.recent[0].target, RecentTarget::Board { board: other });
        assert_eq!(view.resume_board(&ws, project), cellar, "opening it again still resumes in the cellar");
        assert_eq!(view.forget_recent_project(&ws, project), 0, "a second removal finds nothing");
    }
}
