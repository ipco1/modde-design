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
use std::path::{Path, PathBuf};

pub const SOCKET_FILE: &str = ".frankencanvas.sock";

pub fn socket_path(root: &Path) -> PathBuf {
    root.join(SOCKET_FILE)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
#[expect(clippy::large_enum_variant, reason = "one request at a time goes through the socket; boxing buys nothing")]
pub enum Request {
    /// Apply a command (the app saves it within a second). With `agent`, the command is the agent's and joins its
    /// turn's transaction (one undo step per turn); without, it is the user's own step.
    Apply {
        command: Command,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        agent: Option<AgentTurn>,
    },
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
    VersionSave { name: String, client: String },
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
    /// The shortcuts turned off, as the shortcuts window (`?`) writes their keys ("Ctrl+D", "N"). Replaces the list;
    /// `[]` turns every shortcut back on.
    #[serde(default)]
    pub disabled_shortcuts: Option<Vec<String>>,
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

    // -- Canvas, Media, Storage --
    /// The minimap shows in the board's corner (Settings › Canvas › Show the minimap). On by default. The toolbar's
    /// and the View menu's minimap toggle (`view_set` `minimap`) still hide it for the moment.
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
    /// Double-clicking empty canvas adds a note (Settings › Canvas › Double-click adds a note). On by default.
    #[serde(default)]
    pub double_click_adds_note: Option<bool>,
    /// A creation tool (note, shape, pen…) stays picked after it adds something, to add several in a row
    /// (Settings › Canvas › Keep the tool after use). Off by default: the tool goes back to Select.
    #[serde(default)]
    pub keeps_tool_after_use: Option<bool>,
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
}

/// The file type of a board export.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    Png,
    Jpeg,
    /// One page holding the picture.
    Pdf,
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ViewCommand {
    BoardOpen(BoardOpen),
    SelectionSet(SelectionSet),
    ViewSet(ViewSet),
    /// The large page editor (DR5.3.3).
    PageOpen(crate::kinds::page::PageOpen),
    /// The search box with a search in it (DR12).
    SearchOpen(Box<crate::search::SearchOpen>),
    /// Takes a project off the user's recent list (Home's project menu); answers a `view_state::RecentRemoved`.
    RecentRemove(crate::view_state::RecentRemove),
    /// Presentation mode (DR13); answers a [`PresentStatus`].
    Present(PresentSet),
    /// Board export drawn by the app (DR14.1); answers a [`BoardExported`] once the file is written.
    BoardExport(BoardExport),
    /// The user's preferences (DR18); answers them all.
    PrefsSet(PrefsSet),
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
#[cfg(unix)]
pub fn call(root: &Path, req: &Request, timeout: std::time::Duration) -> std::io::Result<Response> {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixStream;
    let mut s = UnixStream::connect(socket_path(root))?;
    s.set_read_timeout(Some(timeout))?;
    s.set_write_timeout(Some(timeout))?;
    let mut line = serde_json::to_string(req).map_err(std::io::Error::other)?;
    line.push('\n');
    s.write_all(line.as_bytes())?;
    let mut out = String::new();
    BufReader::new(&s).read_line(&mut out)?;
    serde_json::from_str(&out).map_err(std::io::Error::other)
}

#[cfg(not(unix))]
pub fn call(_root: &Path, _req: &Request, _timeout: std::time::Duration) -> std::io::Result<Response> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "live mode needs Unix sockets"))
}

// The preference types of Settings › Canvas, Media and Storage (`PrefsSet`).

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
    }
}
