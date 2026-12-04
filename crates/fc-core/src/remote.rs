//! Live-mode protocol between `fc-mcp` and a running app (MCP parity).
//!
//! The app listens on a Unix socket at `<project>/.frankencanvas.sock`. Each connection sends
//! newline-delimited JSON [`Request`]s and gets one [`Response`] line back per request.
//! The app applies requests on its UI thread (next frame), so the user sees the agent work.

use crate::command::Command;
use crate::math::V2;
use crate::model::Id;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const SOCKET_FILE: &str = ".frankencanvas.sock";

/// Where the project's socket file is: `<project>/.frankencanvas.sock`. A path too long for a Unix socket address
/// still names the file; [`bind_socket`] and [`connect_socket`] open it (`socket.rs`).
pub fn socket_path(root: &Path) -> PathBuf {
    root.join(SOCKET_FILE)
}

#[cfg(unix)]
mod socket;
#[cfg(unix)]
pub use socket::{bind_socket, connect_socket};

/// Opaque Windows pipe identity; external links and MCP request payloads never supply this name.
#[cfg(windows)]
pub fn windows_pipe_key(root: &Path) -> std::io::Result<String> {
    use std::os::windows::ffi::OsStrExt;
    let canonical = root.canonicalize()?;
    let mut hasher = blake3::Hasher::new();
    for word in canonical.as_os_str().encode_wide() {
        hasher.update(&word.to_le_bytes());
    }
    Ok(hasher.finalize().to_hex().to_string())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant, reason = "one request at a time goes through the socket; boxing buys nothing")]
pub enum Request {
    /// Apply a command (the app saves it within a second). With `agent`, the command is the agent's and joins its
    /// turn's transaction (one undo step per turn); without, it is the user's own step.
    Apply {
        command: Command,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<AgentTurn>,
    },
    /// Applies several commands as the agent `agent`, all of them or none, in its turn: one request, so they land
    /// together in one frame, and the answer is a `Vec<Outcome>`, one per command in order (`media_import` of many
    /// files). A command that deletes asks the user first, as an `Apply` of it would. An app from before this
    /// request answers [`INVALID_REQUEST`]; the sender then falls back to one `Apply` per command.
    ApplyBatch { commands: Vec<Command>, agent: AgentTurn },
    /// The agent's turn is over: close its transaction, so its next command starts a new undo step.
    Checkpoint,
    Undo,
    Redo,
    /// Undoes `client`'s own last turn (`history_undo`); answers a `journal::UndoReport`.
    UndoOwn { client: String },
    /// Redoes what `client` undid last (`history_redo`); answers a `journal::UndoReport`.
    RedoOwn { client: String },
    /// Undoes one transaction by id, whoever made it (`history_transaction_undo`, the history panel). `client` asks.
    UndoTransaction { transaction: crate::ids::TransactionId, client: String },
    /// `Journal::history` of the app (`history_list`).
    History,
    /// Saves the app's workspace as a named version (`version_save`); answers a `versions::VersionInfo`.
    VersionSave {
        name: String,
        client: String,
        /// Save only this board (`version_save` `board`).
        #[serde(default)]
        board: Option<BoardId>,
    },
    /// `versions::compare` of a version with the app's workspace (`version_compare`).
    VersionCompare { args: crate::versions::VersionCompare },
    /// Restores a version in the app, in the agent's turn (`version_restore`).
    VersionRestore { args: crate::versions::VersionRestore, agent: AgentTurn },
    /// `query::workspace_tree` of the live workspace.
    Tree,
    /// `query::board_read`.
    Read { board: BoardId },
    /// `query::board_search`.
    Search { query: String },
    /// `search::run` over the app's search index (the search box, DR12).
    SearchItems { args: Box<crate::search::SearchArgs> },
    /// `project_dashboard::project_list` (the projects dashboard).
    ProjectList { args: crate::project_dashboard::ProjectListArgs },
    /// `trash::list` (the trash window).
    TrashList { args: crate::trash::TrashListArgs },
    /// `branch::answer`: the branches of a project, or the review of one (`branch_list`, `branch_review`).
    Branch { read: crate::branch::BranchRead },
    /// `tasks::task_list` (My tasks and the calendar).
    TaskList { args: crate::tasks::TaskListArgs },
    /// `templates::query::run`: the template library, one template, or a board's guides (DR9).
    Templates { query: crate::templates::query::TemplateQuery },
    /// Things only a running app has: what's on screen, selection, camera.
    View { view: ViewCommand },
    /// Current board, selection, zoom.
    Status,
    /// `organisation::read`: labels, a board's tray, favourites.
    Organisation { read: crate::organisation::OrganisationRead },
    /// fc-mcp says it is there: when its agent starts and every [`HELLO_INTERVAL`] after. The app answers at once,
    /// without waiting for a frame, with a [`HelloReply`]. The line carries `from` (see [`RequestFrom`]), which is
    /// how the app lists connected agents. An app from before this request answers "invalid request", which fc-mcp
    /// ignores.
    Hello,
}

impl Request {
    /// What the commands of this request would delete, if it applies commands and one of them deletes (the first,
    /// for a batch): the question "Ask before an agent deletes" puts to the user.
    pub fn deletion(&self) -> Option<Deletion> {
        if let Request::Apply { command, .. } = self {
            return deletion(command);
        }
        if let Request::ApplyBatch { commands, .. } = self {
            return commands.iter().find_map(deletion);
        }
        None
    }
}

/// What the app answers to a line that isn't a request it knows, followed by `: ` and why.
pub const INVALID_REQUEST: &str = "invalid request";

/// How often fc-mcp says hello while its agent runs. The app shows an agent as connected while hellos keep coming.
pub const HELLO_INTERVAL: std::time::Duration = std::time::Duration::from_secs(20);

/// How long an agent's deletion waits for the user to answer "Ask before an agent deletes" (Settings › Agent and
/// MCP). After that the deletion is refused. Only requests that carry `from` wait this long; an older fc-mcp gives
/// up sooner, and the app refuses its deletion when it does.
pub const ASK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

/// Longest client name and fc-mcp version the app keeps from a [`ClientHello`] (the rest is cut).
pub const MAX_CLIENT_TEXT: usize = 64;

/// Who sends a request line: fc-mcp adds it to every line as the key `from`, next to `op`. Optional, so lines from
/// an older fc-mcp or a script still parse, and an older app ignores it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ClientHello {
    /// The MCP client's name from `initialize` (`clientInfo.name`), such as "Kiro" or "T3 Code".
    pub client: String,
    /// One fc-mcp process: the same client in two sessions shows twice.
    pub session: u64,
    /// fc-mcp's version, `MAJOR.MINOR.PATCH+commit`. The app flags a client whose version is older than its own.
    pub fc_mcp_version: String,
}

impl ClientHello {
    /// The hello with its texts cut to [`MAX_CLIENT_TEXT`] characters, as the app keeps it.
    pub fn capped(mut self) -> Self {
        self.client = self.client.chars().take(MAX_CLIENT_TEXT).collect();
        self.fc_mcp_version = self.fc_mcp_version.chars().take(MAX_CLIENT_TEXT).collect();
        self
    }
}

/// The `from` of a request line, read apart from the request itself (every other key is ignored).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct RequestFrom {
    #[serde(default)]
    pub from: Option<ClientHello>,
}

/// The app's answer to [`Request::Hello`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HelloReply {
    /// The app's version, `MAJOR.MINOR.PATCH`.
    pub app_version: String,
    /// The user started the server for agents (Settings › Agent and MCP); when stopped, every other request is
    /// refused.
    pub is_accepting: bool,
}

/// Whether fc-mcp `version` (`MAJOR.MINOR.PATCH`, maybe `+commit`) is older than the app's `app_version`. A version
/// that doesn't parse counts as older: it comes from a build that predates versioned hellos.
pub fn is_older_version(version: &str, app_version: &str) -> bool {
    fn parse(version: &str) -> Option<(u64, u64, u64)> {
        let plain = version.split('+').next()?.trim();
        let mut parts = plain.split('.').map(|part| part.parse::<u64>().ok());
        let triple = (parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(triple)
    }
    match (parse(version), parse(app_version)) {
        (Some(client), Some(app)) => client < app,
        (None, _) => true,
        (Some(_), None) => false,
    }
}

/// What a command of an agent would delete, for "Ask before an agent deletes". Deleting items, a board, a link,
/// and deleting from the trash for good ask; edits that only change content don't.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deletion {
    /// Items on `board` (to the trash).
    Items { board: BoardId, count: usize },
    /// A board and everything inside it (to the trash).
    Board { board: BoardId },
    /// One link on `board`.
    Link { board: BoardId },
    /// Entries of the trash, for good. `count`: `None` empties the whole trash.
    FromTrash { count: Option<usize> },
}

/// The deletion `command` would make, or `None` when it deletes nothing.
pub fn deletion(command: &Command) -> Option<Deletion> {
    use crate::trash::TrashCommand;
    match command {
        Command::ItemsDelete(delete) => Some(Deletion::Items { board: delete.board, count: delete.items.len() }),
        Command::BoardDelete(delete) => Some(Deletion::Board { board: delete.board }),
        Command::LinkDelete(delete) => Some(Deletion::Link { board: delete.board }),
        Command::Trash(TrashCommand::Delete(delete)) => Some(Deletion::FromTrash { count: Some(delete.entries.len()) }),
        Command::Trash(TrashCommand::Empty(_)) => Some(Deletion::FromTrash { count: None }),
        // A branch is a project: deleting it trashes the whole tree.
        Command::Branch(crate::branch::BranchCommand::Delete(delete)) => Some(Deletion::Board { board: delete.branch }),
        // Every other command keeps what it touches (moves, edits, creates) or deletes a part inside a card that
        // undo brings back with the card's content (a task, a row, a stroke, a key).
        Command::Trash(TrashCommand::Restore(_))
        | Command::ProjectCreate(_)
        | Command::BoardCreate(_)
        | Command::BoardRename(_)
        | Command::BoardMove(_)
        | Command::ItemCreate(_)
        | Command::PathCreate(_)
        | Command::ItemUpdate(_)
        | Command::ItemTransform(_)
        | Command::ItemsMove(_)
        | Command::ItemStyle(_)
        | Command::ItemsDuplicate(_)
        | Command::ItemsReorder(_)
        | Command::WallInsert(_)
        | Command::WallDetach(_)
        | Command::LinkCreate(_)
        | Command::LinkUpdate(_)
        | Command::KeySet(_)
        | Command::KeyRemove(_)
        | Command::Project(_)
        | Command::Board(_)
        | Command::Items(_)
        | Command::Arrange(_)
        | Command::LineCreate(_)
        | Command::FrameCreate(_)
        | Command::LinkStyle(_)
        | Command::ImageStackCreate(_)
        | Command::ImageStackSplit(_)
        | Command::Page(_)
        | Command::Bookmark(_)
        | Command::Map(_)
        | Command::File(_)
        | Command::Swatch(_)
        | Command::Font(_)
        | Command::Todo(_)
        | Command::Table(_)
        | Command::Kanban(_)
        | Command::Drawing(_)
        | Command::Comment(_)
        | Command::Audio(_)
        | Command::Link(_)
        | Command::Image(_)
        | Command::ImageStack(_)
        | Command::Place(_)
        | Command::RichText(_)
        | Command::SwatchCreate(_)
        | Command::People(_)
        | Command::ItemDescribe(_)
        | Command::Label(_)
        | Command::Tray(_)
        | Command::Reaction(_)
        | Command::Favourite(_)
        | Command::Task(_)
        | Command::Template(_)
        | Command::Guide(_)
        | Command::Frame(_)
        | Command::Layer(_)
        | Command::FreeWall(_)
        | Command::Zone(_)
        | Command::TextTypography(_)
        | Command::Layout(_)
        | Command::RulerGuide(_)
        | Command::Group(_)
        | Command::Polygon(_)
        | Command::Paint(_)
        | Command::Vector(_)
        | Command::Variables(_)
        | Command::Design(_)
        | Command::DesignPages(_)
        | Command::Branch(_)
        | Command::Motion(_) => None,
    }
}

/// Which agent sends a command, and which of its turns it belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentTurn {
    /// The MCP client's name, such as "kiro".
    pub client: String,
    /// Counted by fc-mcp; a new number starts a new transaction.
    pub turn: u64,
}

/// Opens a board on screen (double-click a board card, breadcrumb, sidebar). Live mode only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardOpen {
    pub board: BoardId,
}


/// Selects items on the open board (click, Shift+click, marquee). Live mode only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SelectionSet {
    /// Board the items are on. It is opened first if it isn't the current one.
    pub board: BoardId,
    /// Empty = clear the selection.
    #[serde(default)]
    pub items: Vec<Id>,
}

/// Camera and panels (zoom pill, Shift+1 fit, Shift+2 fit selection, sidebar toggle, the canvas menu's view
/// toggles). Live mode only. Zoom is applied first, then the center, then the fits on the next frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ViewSet {
    /// 0.05 .. 8 (1 = 100 %, the zoom pill's percentage).
    #[serde(default)]
    pub zoom: Option<f32>,
    /// World point to center on screen (scrolling, dragging the minimap or a scrollbar).
    #[serde(default)]
    pub center: Option<V2>,
    /// Zoom to fit the whole board (Shift+1).
    #[serde(default)]
    pub fit: bool,
    /// Zoom to fit the selected items (Shift+2). Nothing happens when nothing is selected.
    #[serde(default)]
    pub fit_selection: bool,
    #[serde(default)]
    pub sidebar: Option<bool>,
    #[serde(default)]
    pub inspector: Option<bool>,
    /// Show the minimap in the canvas corner (canvas menu, "Show minimap").
    #[serde(default)]
    pub minimap: Option<bool>,
    /// Double-clicking empty canvas adds a note (canvas menu, "Double-click adds a note"). On by default.
    #[serde(default)]
    pub double_click_creates_note: Option<bool>,
    /// A card that grows while it is edited pushes the neighbours it would cover, and a wall dropped into a row of
    /// walls opens the row (item menu, Arrange › "Avoid overlaps"). On by default.
    #[serde(default)]
    pub avoids_overlaps: Option<bool>,
    /// Light or dark interface (the moon/sun button in the top bar and on Home, or the app menu's theme toggle).
    /// It is the user's preference for every project: the app saves it outside the project folder and starts in it
    /// next time. Board content keeps its own colours in both themes.
    #[serde(default)]
    pub theme: Option<ThemeMode>,
    /// Hide the interface: the top bar and both panels go away and only the board, its toolbar and a small pill to
    /// bring them back stay (Ctrl+\, or the app menu's "Hide interface"). `false` brings back the panels that were
    /// open before. Applied after `sidebar` and `inspector`.
    #[serde(default)]
    pub interface_hidden: Option<bool>,
    /// Lock editing of the open board for the user at this window (DR13.4, canvas menu "Lock editing"): the board
    /// can be panned, zoomed and presented, but clicks and keys don't move or change anything. Agents can still
    /// edit it. Kept in this window's view state, not in the project.
    #[serde(default)]
    pub editing_locked: Option<bool>,
    /// Hide every comment thread and the comment marks on items (canvas menu, "Hide comments"; DR10.5.6). The
    /// threads stay on the board and still count; they are only not drawn or clicked. Kept in this window's view
    /// state, not in the project.
    #[serde(default)]
    pub comments_hidden: Option<bool>,
    /// Motion: opens this composition (`composition_list`'s `id`) in a tab and shows it, entering Motion on the
    /// composition's board first (the browser's rows, the tabs). The playhead goes to 0.
    #[serde(default)]
    pub motion_open_composition: Option<Id>,
    /// Motion: closes this composition's tab (Ctrl+W). The composition stays.
    #[serde(default)]
    pub motion_close_composition: Option<Id>,
    /// Motion: zooms the timeline's time axis to this many pixels per second (the footer's slider, `=` and `-`),
    /// kept between the fitted zoom and 64 times closer. `motion_time_fit` wins when both are set.
    #[serde(default)]
    pub motion_time_zoom_px_per_second: Option<f32>,
    /// Motion: zooms the time axis to show the whole composition (Shift+`;`).
    #[serde(default)]
    pub motion_time_fit: bool,
    /// Motion: the panel that has the keyboard (a click in a panel, or `\` between the viewer and the timeline).
    /// Shortcuts of a panel only fire while it has focus. `none` lets every panel's shortcuts fire.
    #[serde(default)]
    pub motion_focus: Option<MotionFocus>,
    /// Motion: the viewer's view aids (MO4.3.1, MO4.4, MO4.5, MO2.5): preview resolution, safe areas, grid, rulers,
    /// guides, snapping, the transparency grid, drawing outside the frame, motion paths and the onion skin. What
    /// is left out stays; `app_status` reports the result as `motion_viewer`.
    #[serde(default)]
    pub motion_viewer: Option<crate::motion::viewer_view::MotionViewerSet>,
    /// Shows this earlier version (`version_list`) of the open board on the canvas, read only, like View in the
    /// History window's Versions tab. The board isn't touched; `leave_version` or any edit ends it, and
    /// `version_restore` with `board` restores it. `app_status` reports `viewing_version`.
    #[serde(default)]
    pub view_version: Option<crate::ids::VersionId>,
    /// Ends the view of a version: the board comes back as it is.
    #[serde(default)]
    pub leave_version: bool,
}

/// A Motion panel for keyboard focus (MO27.1.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MotionFocus {
    Viewer,
    Timeline,
    Browser,
    /// The render queue tab of the bottom panel.
    Queue,
    /// No panel: every panel's shortcuts fire, as before anything was clicked.
    None,
}

/// Moves Motion's playhead (MO5.3, `playhead_set`): to a time, or by what a person would type in the time code.
/// Live mode only; the playhead is view state, not part of the project.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlayheadSet {
    /// The time to go to, in milliseconds from the composition's start. Clamped to the composition.
    #[serde(default)]
    pub time_ms: Option<f32>,
    /// A time as typed in the time code field (Alt+Shift+J): `1.5s`, `500ms`, `36f`, `0:00:01:12`, a bare number
    /// in the user's time units (`prefs_set` `time_units`: seconds for `time`, frames otherwise), and any of
    /// those after `+` or `-` to move from the playhead (`+10`, `-0.5s`). Used when `time_ms` is absent.
    #[serde(default)]
    pub entry: Option<String>,
    /// The composition to move the playhead of (its `id`). Default: the one shown.
    #[serde(default)]
    pub composition: Option<Id>,
}

/// Where Motion's playhead is, as `playhead_set` answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlayheadState {
    /// The composition shown.
    pub composition: Id,
    pub time_ms: f32,
    /// The frame number at `time_ms`.
    pub frame: u64,
    /// The time as the user's time units show it.
    pub label: String,
    pub duration_ms: f32,
}

/// Starts, steers or stops a presentation (DR13.1–DR13.3; canvas menu "Present", Ctrl+Alt+P): full screen with no
/// bars or grid, the arrow keys go through the slides and Esc ends it. Live mode only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PresentSet {
    /// What to present. `stop` ends the presentation. Absent: keep the current one (to change `slide`).
    #[serde(default)]
    pub mode: Option<PresentMode>,
    /// The board to present, opened first. Default: the open board.
    #[serde(default)]
    pub board: Option<BoardId>,
    /// The slide to show, 0 first. Out of range goes to the last one.
    #[serde(default)]
    pub slide: Option<usize>,
    /// The free wall to present, for the `wall` mode (DR7.1.7; item menu "Present wall step by step").
    #[serde(default)]
    pub item: Option<Id>,
}

/// What a presentation shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresentMode {
    /// The whole board as one slide.
    Board,
    /// Only the selected items, as one slide (DR13.2).
    Selection,
    /// The board's zone frames as slides, in their slide order (DR13.3, `zone_move`).
    Zones,
    /// One free wall, step by step (DR7.1.7): the whole wall first, then each card in it in reading order (top to
    /// bottom, left to right), with only the wall's content drawn. Pass the wall as `item`.
    Wall,
    /// End the presentation.
    Stop,
}

/// Changes the user's preferences (DR18; the Settings window, `Ctrl+,`). They are the user's for every project and
/// are saved outside the project folder. Absent fields stay as they are. Answers every preference. Live mode only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PrefsSet {
    /// Undo and redo buttons in the canvas's top-left corner. On by default.
    #[serde(default)]
    pub shows_undo_redo: Option<bool>,
    /// Times read 21:30 (true, the default) or 9:30 PM (false).
    #[serde(default)]
    pub uses_24_hour_clock: Option<bool>,
    /// New boards show the dot grid (Settings › Canvas › Show the dot grid). On by default.
    #[serde(default)]
    pub new_board_shows_grid: Option<bool>,
    /// The zoom new boards open with (0.05–8, 1 = 100 %; Settings › Canvas › Start zoom). `null` (the default):
    /// fitted to their content.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub new_board_start_zoom: Option<Option<f32>>,
    // Each Settings track adds its fields under its own heading, so parallel work merges cleanly.
    // -- General, Appearance, About --
    /// What the app shows when it opens (Settings › General › Open on start): the board open last (default) or
    /// Home.
    #[serde(default)]
    pub opens_on_start: Option<StartPlace>,
    /// Each board opens with the zoom and position it had last time (Settings › General › Restore zoom and
    /// position). On by default; off, boards open fitted to their content.
    #[serde(default)]
    pub restores_board_view: Option<bool>,
    /// The folder that holds every project, used from the next start (Settings › General › Projects folder ›
    /// Change…). An absolute path to an existing folder. `null`: the default (`~/Documents/Frankencanvas`).
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub projects_folder: Option<Option<String>>,
    /// Look for a newer version when the app opens (Settings › General › Check for updates automatically). On by
    /// default.
    #[serde(default)]
    pub checks_for_updates: Option<bool>,
    /// The interface follows the computer's light or dark setting (Settings › Appearance › Theme › System). Picking
    /// Light or Dark (here or with `view_set` `theme`) turns it off.
    #[serde(default)]
    pub theme_follows_system: Option<bool>,
    /// Size of panels, menus and text, 0.9–1.25 (Settings › Appearance › Interface scale: 90, 100, 110 or 125 %).
    /// 1 by default.
    #[serde(default)]
    pub interface_scale: Option<f32>,
    /// Animations of the interface (Settings › Appearance › Reduce motion). `follow_system` by default.
    #[serde(default)]
    pub reduce_motion: Option<ReduceMotion>,

    // -- Keyboard shortcuts --
    /// Which keyboard shortcuts are in use (Settings › Keyboard shortcuts, the select at the top):
    /// `after_effects` (the default set: After Effects' keys in Motion, the app's own keys in Draft and Design) or
    /// `custom` (the default set with the user's changes in `custom_shortcuts` and `shortcuts_on`, kept while the
    /// default set is in use). Changing a shortcut switches to `custom`, unless this field says otherwise in the same
    /// call.
    #[serde(default)]
    pub shortcut_set: Option<ShortcutSet>,
    /// New keys for shortcuts, by shortcut id (Settings › Keyboard shortcuts: click a row's keys and press new
    /// ones), such as `{"edit.duplicate": ["Ctrl+J"]}`. Each id gets every combination that fires it, at most 4,
    /// written like `Ctrl+Shift+D`, `Alt+Up`, `F9`, `Shift+/` (Ctrl is Cmd on a Mac); `[]` leaves it with no keys and
    /// `null` gives it back its default keys. Ids not named keep theirs. Keys another shortcut that is on already
    /// uses are refused: give that one other keys, or turn it off, in the same call. `lists_shortcuts` lists every id.
    #[serde(default)]
    pub custom_shortcuts: Option<BTreeMap<String, Option<Vec<String>>>>,
    /// Turns shortcuts on (`true`) or off (`false`) by id (Settings › Keyboard shortcuts, the switch on each row).
    /// An off shortcut keeps its keys and does nothing; its keys reach the rest of the app. Ids not named stay.
    #[serde(default)]
    pub shortcuts_on: Option<BTreeMap<String, bool>>,
    /// `true` restores every shortcut (Settings › Keyboard shortcuts › Restore defaults): the `after_effects` set,
    /// every shortcut on with its default keys, the user's changes gone. Applied before the other shortcut fields of
    /// the same call.
    #[serde(default)]
    pub restores_default_shortcuts: Option<bool>,
    /// `true` makes the answer list every shortcut in `shortcuts` (its id, name, group, the keys in use, whether it
    /// is on and whether it has its default keys), to find the ids. Changes nothing.
    #[serde(default)]
    pub lists_shortcuts: Option<bool>,
    /// Switches to the shortcut set with this name (Settings › Keyboard shortcuts, the set select): `After Effects`
    /// (the default set), the set in use, or one saved with `saves_shortcut_set_as`. The set in use keeps its
    /// changes under its name. The answer's `shortcut_sets` lists the names.
    #[serde(default)]
    pub active_shortcut_set: Option<String>,
    /// Saves the shortcut set in use under this name and switches to the copy (Settings › Keyboard shortcuts, the set
    /// select › Save as…, and `shortcut_preset_save`). At most 40 characters; a name another set has, or
    /// `After Effects`, is refused. The set it was copied from stays as it was.
    #[serde(default)]
    pub saves_shortcut_set_as: Option<String>,
    /// Renames the set in use (Settings › Keyboard shortcuts, the set select › Rename…). The default set can't be
    /// renamed.
    #[serde(default)]
    pub renames_shortcut_set: Option<String>,
    /// Deletes the set with this name (Settings › Keyboard shortcuts, the set select › Delete). Deleting the set in
    /// use goes back to the default set. The default set can't be deleted.
    #[serde(default)]
    pub deletes_shortcut_set: Option<String>,
    /// Interpret app shortcuts using the system labels or the physical key positions of the US layout (MO27.1.10).
    /// The Spanish and Latin American choices match like the US one and only draw each key's own character.
    #[serde(default)]
    pub keyboard_layout: Option<KeyboardLayout>,
    /// The longest gap, in milliseconds, between the two presses of a double press ("U U", UU and SS in Motion)
    /// (MO27.1.8). 150–1000; 400 by default.
    #[serde(default)]
    pub double_press_ms: Option<u32>,

    // -- Canvas, Media, Storage --
    /// The minimap shows in the board's corner (Settings › Canvas › Show the minimap). On by default. The toolbar's,
    /// the View menu's and the board inspector's toggles write this too; `view_set` `minimap` hides it for the session.
    #[serde(default)]
    pub shows_minimap: Option<bool>,
    /// Snap to grid (Settings › Canvas › Snap to grid, or the app menu's Preferences ›): new boards snap moved
    /// items to their dot grid. The app also sets the open board's own setting (`board_update` `snaps_to_grid`),
    /// which this field doesn't touch. On by default.
    #[serde(default)]
    pub new_board_snaps_to_grid: Option<bool>,
    /// Moved items snap to the edges and centres of the items around them, with guide lines (Settings › Canvas ›
    /// Snap to other items). On by default.
    #[serde(default)]
    pub snaps_to_items: Option<bool>,
    /// Round Design moves and sizes to whole pixels instead of the board's dot-grid spacing.
    #[serde(default)]
    pub snaps_to_pixels: Option<bool>,
    /// Show Design's pixel grid from 600% zoom. On by default.
    #[serde(default)]
    pub shows_pixel_grid: Option<bool>,
    /// Show Design's rulers on the canvas's top and left edges. Off by default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shows_rulers: Option<bool>,
    /// Rasterize the visible Design artwork at one pixel per world unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shows_pixel_preview: Option<bool>,
    /// Draw Design layers as outlines instead of their contents. Off by default.
    #[serde(default)]
    pub shows_design_outlines: Option<bool>,
    /// Draw the hover outline in Design. On by default.
    #[serde(default)]
    pub highlights_design_layers: Option<bool>,
    /// Open the Design canvas context menu on Ctrl+click. Off by default.
    #[serde(default)]
    pub opens_context_menu_on_ctrl_click: Option<bool>,
    /// Double-clicking empty canvas adds a note (Settings › Canvas › Double-click adds a note). On by default.
    #[serde(default)]
    pub double_click_adds_note: Option<bool>,
    /// A creation tool (note, shape, pen…) stays picked after it adds something, to add several in a row
    /// (Settings › Canvas › Keep the tool after use). Off by default: the tool goes back to Select.
    #[serde(default)]
    pub keeps_tool_after_use: Option<bool>,
    /// A card that grows (while you type in it) pushes the cards below it, and a wall dropped between cards opens
    /// its row (Settings › Canvas › Avoid overlaps, also the item menu's Arrange › Avoid overlaps). On by default.
    /// `view_set` `avoids_overlaps` changes it for the open window only.
    #[serde(default)]
    pub avoids_overlaps: Option<bool>,
    /// A note longer than 150 words offers to become a page, in its format bar and its menu (Settings › Canvas ›
    /// Helpers › Suggest a page for long notes). On by default.
    #[serde(default)]
    pub suggests_page_for_long_notes: Option<bool>,
    /// An untitled to-do list shows a title made from its tasks, which Enter in the title fills in (Settings ›
    /// Canvas › Helpers › Suggest a to-do list title). On by default.
    #[serde(default)]
    pub suggests_todo_title: Option<bool>,
    /// A to-do list with done tasks shows a bin in its title row that deletes them (Settings › Canvas › Helpers ›
    /// Bin for done tasks). On by default. The card's inspector keeps its "Delete completed tasks" button.
    #[serde(default)]
    pub shows_done_tasks_bin: Option<bool>,
    /// How far one arrow key moves the selection, in world units, 0.1–1000 (Settings › Canvas › Nudge, first
    /// field). 1 by default.
    #[serde(default)]
    pub nudge_small_px: Option<f32>,
    /// How far Shift + an arrow key moves the selection, in world units, 0.1–1000 (Settings › Canvas › Nudge,
    /// second field). 10 by default.
    #[serde(default)]
    pub nudge_big_px: Option<f32>,
    /// How many videos play at once, 1–12 (Settings › Media › Videos playing at once); the rest show a still. The
    /// video under the pointer always plays. 6 by default.
    #[serde(default)]
    pub max_playing_videos: Option<u32>,
    /// When GIFs move (Settings › Media › Play GIFs). `always` by default.
    #[serde(default)]
    pub gif_playback: Option<GifPlayback>,
    /// Whether a video's sound plays (Settings › Media › Video sound). `muted_until_clicked` by default.
    #[serde(default)]
    pub video_sound: Option<VideoSound>,
    /// What happens to big images dropped, pasted or picked in the app (Settings › Media › Images on import).
    /// `keep_original` by default. `media_import` over MCP always keeps the original.
    #[serde(default)]
    pub image_import: Option<ImageImport>,

    // -- Agent and MCP, Notifications, Language and region --
    /// The server for agents (Settings › Agent and MCP › Server for agents: Start, Stop). On by default; stopped,
    /// agents can't reach the open project. Only the user changes it: a `prefs_set` from an agent that carries it
    /// is refused, so it is not in this tool's schema.
    #[serde(default)]
    #[schemars(skip)]
    pub is_agent_server_on: Option<bool>,
    /// Agents may change the project (Settings › Agent and MCP › Let agents edit). On by default; off, agents can
    /// read but every change is refused. Only the user changes it (refused from an agent, not in the schema).
    #[serde(default)]
    #[schemars(skip)]
    pub agents_can_edit: Option<bool>,
    /// The app asks the user before an agent deletes items, a board, a link or trash entries (Settings › Agent and
    /// MCP › Ask before an agent deletes). On by default. Only the user changes it (refused from an agent, not in
    /// the schema).
    #[serde(default)]
    #[schemars(skip)]
    pub asks_before_agent_deletes: Option<bool>,
    /// Show where an agent works: a labelled pointer at the items it just changed (Settings › Agent and MCP › Show
    /// the agent's cursor). On by default.
    #[serde(default)]
    pub shows_agent_cursor: Option<bool>,
    /// A notice when a reminder of a task assigned to the user (or to nobody) comes, and when an agent assigns one
    /// to them (Settings › Notifications › Task reminders). On by default.
    #[serde(default)]
    pub notifies_task_reminders: Option<bool>,
    /// A notice when an agent ends its turn after changing something (`history_checkpoint`; Settings ›
    /// Notifications › Agent finished). On by default.
    #[serde(default)]
    pub notifies_agent_finished: Option<bool>,
    /// A notice when someone else (an agent) comments on a board (Settings › Notifications › Comments and
    /// mentions). On by default.
    #[serde(default)]
    pub notifies_comments: Option<bool>,
    /// A notice when a render of the queue ends, done or failed (Settings › Notifications › Render finished, MO23.5.1).
    /// On by default.
    #[serde(default)]
    pub notifies_render_finished: Option<bool>,
    /// A short chime with every notice (Settings › Notifications › Play a sound). Off by default.
    #[serde(default)]
    pub plays_notification_sound: Option<bool>,
    /// Notices also go to the computer's notifications, so they show when the app is in the background (Settings ›
    /// Notifications › Desktop notifications). On by default.
    #[serde(default)]
    pub shows_desktop_notifications: Option<bool>,
    /// The interface language (Settings › Language and region › Interface language): `english` (default) or
    /// `spanish`. It changes the app's own words only: what people write (notes, names, file names) is never
    /// translated, and neither are MCP tool names and results.
    #[serde(default)]
    pub language: Option<Language>,
    /// How dates read (Settings › Language and region › Date format): `day_month_year` "30 Nov 2026" (default),
    /// `month_day_year` "Nov 30, 2026", `day_month_year_numeric` "30/11/2026", `month_day_year_numeric`
    /// "11/30/2026", `iso` "2026-11-30".
    #[serde(default)]
    pub date_format: Option<DateFormat>,
    /// The day weeks start on in the calendar of My tasks (Settings › Language and region › First day of the
    /// week). `monday` by default.
    #[serde(default)]
    pub week_start: Option<WeekStart>,
    /// How numbers read in tables that have no format of their own, and in the counts the app writes (Settings ›
    /// Language and region › Number format): `same_as_computer` (default, the computer's region), `point_decimal`
    /// "1,234.56", `comma_decimal` "1.234,56" or `space_comma_decimal` "1 234,56".
    #[serde(default)]
    pub number_format: Option<NumberFormat>,
    /// The currency a table column gets when it becomes a currency column (Settings › Language and region ›
    /// Default currency): a three-letter ISO 4217 code such as `EUR` or `COP`. `null` (the default): the currency
    /// of the number format's region (`USD` for `1,234.56`). Columns that already have a currency keep it.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub currency: Option<Option<String>>,

    // -- Draft: duplicating, drawing and presenting --
    /// Duplicating items offers to make them synced copies instead (Settings › Canvas › Helpers › Offer a synced
    /// copy when you duplicate). On by default.
    #[serde(default)]
    pub offers_synced_copy_on_duplicate: Option<bool>,
    /// Draw mode starts with the ink effect on: the pencil thins as it speeds up (Settings › Canvas › Drawing ›
    /// Ink effect). On by default. The draw bar's pen button still turns it on or off for the current drawing.
    #[serde(default)]
    pub draws_with_ink_effect: Option<bool>,
    /// Draw mode starts with the magnet on: a new drawing sticks to the card under it (Settings › Canvas › Drawing ›
    /// Magnet). On by default. The draw bar's magnet button still turns it on or off for the current drawing.
    #[serde(default)]
    pub draws_with_magnet: Option<bool>,
    /// How a presentation moves from one slide to the next (Settings › Canvas › Presenting › Slide transition):
    /// `glide` (default), `fade` or `cut`. Reduced motion always cuts.
    #[serde(default)]
    pub slide_transition: Option<SlideTransition>,

    // -- Motion --
    /// How Motion shows times (Settings › Motion › Time units): `timecode` (default, `0:00:01:12`), `time`
    /// (`1.5 s`) or `frames` (`36`). Also what a bare number means in `playhead_set`'s `entry`.
    #[serde(default)]
    pub time_units: Option<crate::motion::time_entry::TimeUnits>,
    /// Length of a composition the app makes from a frame (browser "Animate", Ctrl+N), in milliseconds, 100 to
    /// 3 600 000 (Settings › Motion › New compositions). 2000 by default. `composition_create` without a duration
    /// still makes 2000.
    #[serde(default)]
    pub default_composition_duration_ms: Option<f32>,
    /// Frames per second of a composition the app makes from a frame, 1 to 240 (Settings › Motion › New
    /// compositions). 60 by default. `composition_create` without `fps` still makes 60.
    #[serde(default)]
    pub default_composition_fps: Option<f32>,
    /// Whether dragging in Motion's timeline sticks to the playhead, keys, layer ends and markers without Shift
    /// (Settings › Motion › Snapping; Shift flips it for one drag). Off by default. The timeline footer's magnet is
    /// the per-session switch over it.
    #[serde(default)]
    pub snaps_in_time: Option<bool>,

    // -- You (the onboarding's Make it yours) --
    /// Your colour: your cursor's when you share a board live, and the one the Join window starts with (onboarding
    /// › Make it yours). One of the twelve person colours, 0 (default, blue) to 11, in the palette's solid order.
    /// Your name is the people list's first person (`people_rename` on person 0).
    #[serde(default)]
    pub cursor_color: Option<u8>,
}

impl PrefsSet {
    /// The fields only the user may change, in Settings, that this change carries (refused when an agent sends
    /// them): the server for agents, letting agents edit, asking before an agent deletes.
    pub fn agent_access_fields(&self) -> Vec<&'static str> {
        let fields = [
            ("is_agent_server_on", self.is_agent_server_on.is_some()),
            ("agents_can_edit", self.agents_can_edit.is_some()),
            ("asks_before_agent_deletes", self.asks_before_agent_deletes.is_some()),
        ];
        fields.into_iter().filter(|(_, is_set)| *is_set).map(|(name, _)| name).collect()
    }
}

/// The interface language.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    #[default]
    English,
    Spanish,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::English, Language::Spanish];

    /// The language as its own speakers write its name: the labels of the language select, which never change with
    /// the interface language, so a person who ended up in the wrong one can find theirs.
    pub fn native_name(self) -> &'static str {
        match self {
            Language::English => "English",
            Language::Spanish => "Español",
        }
    }
}

/// How numbers are written: the mark before the decimals and the one between groups of thousands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum NumberFormat {
    /// As the computer's region writes them (`LANG`, `LC_NUMERIC`).
    #[default]
    SameAsComputer,
    /// 1,234.56
    PointDecimal,
    /// 1.234,56
    CommaDecimal,
    /// 1 234,56
    SpaceCommaDecimal,
}

/// How a date reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DateFormat {
    /// 30 Nov 2026.
    #[default]
    DayMonthYear,
    /// Nov 30, 2026.
    MonthDayYear,
    /// 30/11/2026.
    DayMonthYearNumeric,
    /// 11/30/2026.
    MonthDayYearNumeric,
    /// 2026-11-30.
    Iso,
}

/// The first day of the week.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WeekStart {
    #[default]
    Monday,
    Sunday,
    Saturday,
}

impl WeekStart {
    /// Days from Monday: 0 for Monday, 6 for Sunday (as `tasks::weekday` counts).
    pub fn days_from_monday(self) -> u8 {
        match self {
            WeekStart::Monday => 0,
            WeekStart::Saturday => 5,
            WeekStart::Sunday => 6,
        }
    }
}

/// What the app shows when it opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StartPlace {
    /// The board that was open when the app closed.
    #[default]
    LastBoard,
    /// Home, the projects dashboard.
    Home,
    /// A new, empty board in the project opened last (Home when there is no project yet).
    NewBoard,
}

/// Whether the interface animates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReduceMotion {
    /// Animations stay off when the computer asks for less motion, on otherwise.
    #[default]
    FollowSystem,
    /// Animations off.
    On,
    /// Animations on.
    Off,
}

/// What the presentation shows now, the answer of `present`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PresentStatus {
    pub is_presenting: bool,
    pub slide: usize,
    pub slides: usize,
}

/// Exports a board as a picture (DR14.1.1, DR14.1.2; top bar Export ▸ Board as PNG / PDF): what the canvas shows,
/// without the interface, at the size and zoom that fits the board, the selection or one zone. The app draws it, so
/// it needs the app running. Answers with the file written.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardExport {
    pub board: BoardId,
    /// Absolute path of the file to write. Its folder must exist.
    pub path: String,
    #[serde(default)]
    pub format: ExportFormat,
    /// Export only these items' area. Empty: the whole board (or `zone`).
    #[serde(default)]
    pub items: Vec<Id>,
    /// Export this zone frame's area.
    #[serde(default)]
    pub zone: Option<Id>,
    /// High quality: twice the pixels (PDF: a less compressed picture).
    #[serde(default)]
    pub is_high_quality: bool,
    /// For a document or a zip: also read the boards inside this one (the boards its board cards open, and the
    /// ones inside those), each under a heading with its name; the zip holds their files too. Default false.
    #[serde(default)]
    pub include_boards: bool,
    /// Replace the file at `path` when it already exists. Default false: an existing file is an error, and a path
    /// inside the project folder is always refused.
    #[serde(default)]
    pub overwrite: bool,
}

/// The file type of a board export. The first three are pictures the app draws; the rest are documents and files
/// made from the board's data (no drawing, so they work without the app too).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    Png,
    Jpeg,
    /// One page holding the picture.
    Pdf,
    /// The board's words in reading order, as Markdown (DR14.1.3).
    Markdown,
    /// The board's words in reading order, without markup.
    PlainText,
    /// The board's words in reading order, as a Word file.
    Word,
    /// Every file of the board (pictures, GIFs, videos, sounds, attachments) in one zip, under the cards' names
    /// (DR14.1.4).
    Zip,
}

impl ExportFormat {
    /// Whether the app draws the board to make this file (pictures), as against writing it from the data.
    pub fn is_picture(self) -> bool {
        match self {
            ExportFormat::Png | ExportFormat::Jpeg | ExportFormat::Pdf => true,
            ExportFormat::Markdown | ExportFormat::PlainText | ExportFormat::Word | ExportFormat::Zip => false,
        }
    }

    /// The file name extension, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Png => "png",
            ExportFormat::Jpeg => "jpg",
            ExportFormat::Pdf => "pdf",
            ExportFormat::Markdown => "md",
            ExportFormat::PlainText => "txt",
            ExportFormat::Word => "docx",
            ExportFormat::Zip => "zip",
        }
    }
}

/// What a board export wrote.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardExported {
    pub path: String,
    pub width_px: u32,
    pub height_px: u32,
}

/// Light or dark interface. A user preference of the app, not part of any project.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
}

mod collab;
pub use collab::{CollabJoin, CollabRequest, REPLICA_FILE, ShareServer, ShareStart};
mod document_tabs;
pub use document_tabs::{DocumentTabs, DocumentTabsStatus};

// ponytail: `PrefsSet` (every preference, all optional) is the large variant; a view command is read once per
// request, so it isn't boxed. Box it if view commands are ever kept in bulk.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ViewCommand {
    BoardOpen(BoardOpen),
    LinkOpen(crate::board_info::LinkOpen),
    DocumentTabs(DocumentTabs),
    SelectionSet(SelectionSet),
    ViewSet(ViewSet),
    /// The large page editor (DR5.3.3).
    PageOpen(crate::kinds::page::PageOpen),

    /// The search box with a search in it (DR12).
    SearchOpen(Box<crate::search::SearchOpen>),
    /// Takes a project off the user's recent list (Home's project menu); answers a `view_state::RecentRemoved`.
    RecentRemove(crate::view_state::RecentRemove),
    /// Marks comment threads read for the user (opening a thread, "Mark all as read"); answers a
    /// `kinds::comment::inbox::CommentsMarked`.
    CommentsRead(crate::kinds::comment::inbox::CommentsRead),
    /// Presentation mode (DR13); answers a [`PresentStatus`].
    Present(PresentSet),
    /// Board export drawn by the app (DR14.1); answers a [`BoardExported`] once the file is written.
    BoardExport(BoardExport),
    /// The user's preferences (DR18); answers them all.
    PrefsSet(PrefsSet),
    /// Motion's playhead (MO5.3); answers a [`PlayheadState`].
    PlayheadSet(PlayheadSet),
    /// Live collaboration: share, join, members, invite links, presence, host (`collab_*` tools).
    Collab(CollabRequest),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Status {
    pub current_board: BoardId,
    pub selection: Vec<Id>,
    pub zoom: f32,
    /// The interface theme the app shows now.
    #[serde(default)]
    pub theme: ThemeMode,
    /// The interface is hidden (Ctrl+\): no top bar and no panels.
    #[serde(default)]
    pub interface_hidden: bool,
    /// Editing is locked locally for this board, independently of agent access.
    #[serde(default)]
    pub editing_locked: bool,
    /// The earlier version of the open board that is on the canvas instead of it, if any.
    #[serde(default)]
    pub viewing_version: Option<crate::ids::VersionId>,
    /// While Motion is open: the viewer's view aids as they are now (`view_set`'s `motion_viewer`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion_viewer: Option<crate::motion::viewer_view::ViewerAids>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub result: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Response {
    pub fn ok(result: impl Serialize) -> Self {
        Response { ok: true, result: serde_json::to_value(result).unwrap_or(serde_json::Value::Null), error: None }
    }

    pub fn err(msg: impl Into<String>) -> Self {
        Response { ok: false, result: serde_json::Value::Null, error: Some(msg.into()) }
    }
}

/// Sends one request to a running app. `Err` = no app listening (use offline mode).
pub fn call(root: &Path, req: &Request, timeout: std::time::Duration) -> std::io::Result<Response> {
    call_from(root, req, None, timeout)
}

/// The line [`call_from`] sends: the request's JSON object, with `from` added when there is one.
pub fn request_line(req: &Request, from: Option<&ClientHello>) -> serde_json::Result<String> {
    let mut value = serde_json::to_value(req)?;
    if let (Some(from), Some(object)) = (from, value.as_object_mut()) {
        object.insert("from".to_owned(), serde_json::to_value(from)?);
    }
    let mut line = serde_json::to_string(&value)?;
    line.push('\n');
    Ok(line)
}

/// [`call`] as the agent `from` (fc-mcp), so the app lists it in Settings › Agent and MCP.
#[cfg(unix)]
pub fn call_from(
    root: &Path,
    req: &Request,
    from: Option<&ClientHello>,
    timeout: std::time::Duration,
) -> std::io::Result<Response> {
    use std::io::{BufRead, BufReader, Write};
    let mut s = connect_socket(root)?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    let line = request_line(req, from).map_err(std::io::Error::other)?;
    s.write_all(line.as_bytes())?;
    let mut out = String::new();
    BufReader::new(&s).read_line(&mut out)?;
    serde_json::from_str(&out).map_err(std::io::Error::other)
}

#[cfg(not(unix))]
pub fn call_from(
    _root: &Path,
    _req: &Request,
    _from: Option<&ClientHello>,
    _timeout: std::time::Duration,
) -> std::io::Result<Response> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "live mode needs Unix sockets"))
}

// The preference types of Settings › Keyboard shortcuts (`PrefsSet`).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum KeyboardLayout {
    #[default]
    System,
    PhysicalUs,
    /// The keys of the US layout by position, drawn with the characters of a Spanish (ISO) keyboard.
    PhysicalSpanish,
    /// The keys of the US layout by position, drawn with the characters of a Latin American keyboard.
    PhysicalLatam,
}

impl KeyboardLayout {
    /// Whether shortcuts name keys by where they sit (the US layout's positions) and not by what they type.
    pub fn is_physical(self) -> bool {
        self != KeyboardLayout::System
    }
}

/// A set of keyboard shortcuts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutSet {
    /// The default keys: After Effects' in Motion, the app's own in Draft and Design. It can't be edited: a change
    /// goes into `custom`, as "Save as" does in After Effects.
    #[default]
    AfterEffects,
    /// The default keys with the user's changes.
    Custom,
}

// The preference types of Settings › Canvas, Media and Storage (`PrefsSet`).

/// How a presentation moves between slides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SlideTransition {
    /// The view glides from one slide to the next.
    #[default]
    Glide,
    /// The view dims, jumps to the next slide and comes back.
    Fade,
    /// The next slide shows at once.
    Cut,
}

/// When GIFs on the board move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GifPlayback {
    /// Every GIF on screen plays.
    #[default]
    Always,
    /// A GIF plays while the pointer is over it; the others show their first frame.
    WhenHovered,
    /// GIFs show their first frame.
    Never,
}

/// Whether videos play their sound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VideoSound {
    /// Videos play muted; the one video you click (select alone) plays its sound.
    #[default]
    MutedUntilClicked,
    /// Videos never play their sound.
    AlwaysMuted,
}

/// What the app does with big images it imports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ImageImport {
    /// The file is copied as it is.
    #[default]
    KeepOriginal,
    /// A photo longer than 4096 px on its long side is scaled down to 4096 px before it is copied.
    ShrinkLarge,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_json_shape() {
        let r = Request::Apply { command: Command::BoardDelete(crate::command::BoardDelete { board: 4 }), agent: None };
        let j = serde_json::to_string(&r).unwrap();
        assert!(j.contains("\"op\":\"apply\"") && j.contains("\"type\":\"board_delete\""), "{j}");
        assert_eq!(serde_json::from_str::<Request>(&j).unwrap(), r);
        let turn = AgentTurn { client: "kiro".into(), turn: 3 };
        let delete = Command::BoardDelete(crate::command::BoardDelete { board: 4 });
        let from_agent = Request::Apply { command: delete, agent: Some(turn) };
        let j = serde_json::to_string(&from_agent).unwrap();
        assert!(j.contains("\"turn\":3"), "{j}");
        assert_eq!(serde_json::from_str::<Request>(&j).unwrap(), from_agent);
        let v = Request::View { view: ViewCommand::ViewSet(ViewSet { fit: true, ..Default::default() }) };
        assert_eq!(serde_json::from_str::<Request>(&serde_json::to_string(&v).unwrap()).unwrap(), v);
    }
}

#[cfg(test)]
mod client_tests {
    use super::*;

    fn kiro() -> ClientHello {
        ClientHello { client: "Kiro".into(), session: 7, fc_mcp_version: "0.1.2+abc".into() }
    }

    #[test]
    fn a_line_with_from_still_parses_as_the_same_request_so_older_apps_accept_it() {
        for request in [Request::Status, Request::Tree, Request::Hello, Request::Read { board: 3 }] {
            let line = request_line(&request, Some(&kiro())).unwrap();
            assert_eq!(serde_json::from_str::<Request>(&line).unwrap(), request, "{line}");
            assert_eq!(serde_json::from_str::<RequestFrom>(&line).unwrap().from, Some(kiro()));
        }
    }

    #[test]
    fn a_line_without_from_has_no_client() {
        let line = request_line(&Request::Status, None).unwrap();
        assert_eq!(line, "{\"op\":\"status\"}\n");
        assert_eq!(serde_json::from_str::<RequestFrom>(&line).unwrap().from, None);
    }

    #[test]
    fn a_hello_keeps_at_most_64_characters_of_each_text() {
        let long = ClientHello { client: "é".repeat(100), session: 1, fc_mcp_version: "9".repeat(100) }.capped();
        assert_eq!(long.client.chars().count(), MAX_CLIENT_TEXT);
        assert_eq!(long.fc_mcp_version.len(), MAX_CLIENT_TEXT);
    }

    #[test]
    fn an_fc_mcp_older_than_the_app_is_flagged_and_a_newer_or_equal_one_is_not() {
        assert!(is_older_version("0.1.1+abc", "0.1.2"));
        assert!(is_older_version("0.9.9", "1.0.0"));
        assert!(!is_older_version("0.1.2+abc", "0.1.2"));
        assert!(!is_older_version("0.2.0", "0.1.2"));
        assert!(is_older_version("", "0.1.2"), "no version: from before versioned hellos");
        assert!(is_older_version("one.two.three", "0.1.2"));
        assert!(!is_older_version("0.1.2", "not a version"));
    }

    #[test]
    fn deleting_items_a_board_a_link_or_from_the_trash_asks_and_editing_does_not() {
        let delete = Command::ItemsDelete(crate::command::ItemsDelete { board: 2, items: vec![4, 5] });
        assert_eq!(deletion(&delete), Some(Deletion::Items { board: 2, count: 2 }));
        let board = Command::BoardDelete(crate::command::BoardDelete { board: 9 });
        assert_eq!(deletion(&board), Some(Deletion::Board { board: 9 }));
        let empty: Command = serde_json::from_str(r#"{"type":"trash","op":"empty"}"#).unwrap();
        assert_eq!(deletion(&empty), Some(Deletion::FromTrash { count: None }));
        let rename = Command::BoardRename(crate::command::BoardRename { board: 9, name: "Crypt".into() });
        assert_eq!(deletion(&rename), None);
    }

    #[test]
    fn a_batch_request_is_one_json_line_with_every_command_and_the_turn() {
        let board = Command::BoardRename(crate::command::BoardRename { board: 2, name: "Crypt".into() });
        let again = Command::BoardRename(crate::command::BoardRename { board: 2, name: "Vault".into() });
        let turn = AgentTurn { client: "kiro".into(), turn: 4 };
        let batch = Request::ApplyBatch { commands: vec![board, again], agent: turn };
        let line = request_line(&batch, Some(&kiro())).unwrap();
        assert!(line.contains("\"op\":\"apply_batch\"") && line.contains("\"turn\":4"), "{line}");
        assert_eq!(serde_json::from_str::<Request>(&line).unwrap(), batch);
        assert_eq!(serde_json::from_str::<RequestFrom>(&line).unwrap().from, Some(kiro()));
    }

    #[test]
    fn a_batch_asks_before_deleting_when_any_of_its_commands_deletes() {
        let turn = AgentTurn { client: "kiro".into(), turn: 4 };
        let rename = Command::BoardRename(crate::command::BoardRename { board: 2, name: "Crypt".into() });
        let delete = Command::ItemsDelete(crate::command::ItemsDelete { board: 2, items: vec![4] });
        let harmless = Request::ApplyBatch { commands: vec![rename.clone(), rename.clone()], agent: turn.clone() };
        assert_eq!(harmless.deletion(), None);
        let risky = Request::ApplyBatch { commands: vec![rename.clone(), delete.clone()], agent: turn.clone() };
        assert_eq!(risky.deletion(), Some(Deletion::Items { board: 2, count: 1 }));
        let single = Request::Apply { command: delete, agent: Some(turn) };
        assert_eq!(single.deletion(), Some(Deletion::Items { board: 2, count: 1 }));
        assert_eq!(Request::Status.deletion(), None);
    }

    #[test]
    fn only_the_access_fields_count_as_agent_access() {
        let set = PrefsSet { agents_can_edit: Some(false), shows_agent_cursor: Some(false), ..Default::default() };
        assert_eq!(set.agent_access_fields(), vec!["agents_can_edit"]);
        let region = PrefsSet { week_start: Some(WeekStart::Sunday), ..Default::default() };
        assert!(region.agent_access_fields().is_empty());
    }

    #[test]
    fn the_prefs_set_schema_hides_the_fields_only_the_user_may_change() {
        let schema = serde_json::to_value(schemars::schema_for!(PrefsSet)).unwrap();
        let properties = &schema["properties"];
        assert!(properties.get("shows_agent_cursor").is_some());
        assert!(properties.get("date_format").is_some());
        for hidden in ["is_agent_server_on", "agents_can_edit", "asks_before_agent_deletes"] {
            assert!(properties.get(hidden).is_none(), "{hidden} is in the schema");
        }
        // They still parse, so a hand-written call gets a clear refusal instead of a silent no-op.
        let set: PrefsSet = serde_json::from_str(r#"{"agents_can_edit": true}"#).unwrap();
        assert_eq!(set.agents_can_edit, Some(true));
    }

    #[test]
    fn an_agent_sees_and_sets_avoid_overlaps_and_the_helpers() {
        let schema = serde_json::to_value(schemars::schema_for!(PrefsSet)).unwrap();
        let fields = ["avoids_overlaps", "suggests_page_for_long_notes", "suggests_todo_title", "shows_done_tasks_bin"];
        for field in fields {
            assert!(schema["properties"].get(field).is_some(), "{field} is in prefs_set's schema");
        }
        let json = r#"{"avoids_overlaps": false, "suggests_todo_title": false}"#;
        let set: PrefsSet = serde_json::from_str(json).unwrap();
        assert_eq!((set.avoids_overlaps, set.suggests_todo_title), (Some(false), Some(false)));
        assert_eq!(set.shows_done_tasks_bin, None, "a field left out changes nothing");
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;

    #[test]
    fn view_set_reads_the_canvas_view_fields_and_defaults_the_rest() {
        let json = r#"{"op":"view","view":{"type":"view_set","fit_selection":true,"minimap":false,
            "double_click_creates_note":false}}"#;
        let Request::View { view: ViewCommand::ViewSet(view) } = serde_json::from_str(json).unwrap() else {
            panic!("not a view_set")
        };
        let expected = ViewSet {
            fit_selection: true,
            minimap: Some(false),
            double_click_creates_note: Some(false),
            ..Default::default()
        };
        assert_eq!(view, expected);
    }

    #[test]
    fn view_set_takes_the_theme_as_a_snake_case_name() {
        let json = r#"{"op":"view","view":{"type":"view_set","theme":"dark"}}"#;
        let Request::View { view: ViewCommand::ViewSet(view) } = serde_json::from_str(json).unwrap() else {
            panic!("not a view_set")
        };
        assert_eq!(view.theme, Some(ThemeMode::Dark));
        let sepia = r#"{"op":"view","view":{"type":"view_set","theme":"sepia"}}"#;
        assert!(serde_json::from_str::<Request>(sepia).is_err());
    }

    #[test]
    fn view_set_takes_interface_hidden_as_a_bool_and_leaves_it_alone_when_absent() {
        let json = r#"{"op":"view","view":{"type":"view_set","interface_hidden":true}}"#;
        let Request::View { view: ViewCommand::ViewSet(view) } = serde_json::from_str(json).unwrap() else {
            panic!("not a view_set")
        };
        assert_eq!(view.interface_hidden, Some(true));
        assert_eq!(ViewSet::default().interface_hidden, None);
        let wrong = r#"{"op":"view","view":{"type":"view_set","interface_hidden":"yes"}}"#;
        assert!(serde_json::from_str::<Request>(wrong).is_err());
    }

    #[test]
    fn a_status_without_a_theme_reads_as_light_with_the_interface_shown() {
        let status: Status = serde_json::from_str(r#"{"current_board":1,"selection":[],"zoom":1.0}"#).unwrap();
        assert_eq!(status.theme, ThemeMode::Light);
        assert!(!status.interface_hidden);
        assert!(!status.editing_locked);
    }
}
