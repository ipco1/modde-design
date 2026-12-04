//! Every user action as plain data (MCP parity, see `.kiro/skills/mcp-parity/SKILL.md`).
//!
//! The UI emits a [`Command`] for each action and `fc-mcp` turns each MCP tool call into the
//! same [`Command`]. Both go through [`apply`], the single code path that mutates a [`Workspace`].
//! Callers apply through a [`Journal`](crate::journal::Journal), which records each command as an
//! operation and groups them into transactions for undo.
//!
//! `apply` takes the [`Stamp`] (author and time) of the change and writes it on what changed:
//! `created` and `edited` on items, `created` and `changed` on boards and their project.
//!
//! Kinds with their own edits (`kinds/<kind>.rs`) get one variant wrapping that kind's command
//! enum, such as `Command::Todo(TodoCommand)`; the kind's file applies it. Areas do the same:
//! `Command::Project` (`project_info.rs`), `Command::Board` (`board.rs`), `Command::Items` (`items.rs`)
//! and `Command::Arrange` (`arrange.rs`). A new edit in one of them is a variant of that file's enum, so
//! this file doesn't change. The MCP tool of such an op is `<type>_<op>` (`board_move_items`).
//!
//! Commands address boards by `BoardId` and items/links by their `Id` (unique per board).
//! Positions are world units, item positions are the item's **center**.
//! Each args struct is also the JSON input schema of its MCP tool (doc comments become descriptions).

use crate::arrange::{self, ArrangeCommand};
use crate::auto_layout::FrameSizing;
use crate::kinds::frame::Frame;
use crate::author::Stamp;
use crate::board::{self, BoardCommand};
use crate::color::ColorRef;
use crate::ids::{ColorId, FontId, LabelId};
use crate::kinds::{
    self, AudioCommand, BookmarkCommand, CommentCommand, DrawingCommand, FileCommand, FontCommand, ImageCommand,
    ImageStackCommand, ImageStackCreate, ImageStackSplit, KanbanCommand, MapCommand, PageCommand, SwatchCommand, TableCommand, TodoCommand,
};
use crate::link::{self, Anchor, Arrowhead, Endpoint, LineStyle, Link, LinkCommand, Routing};
use crate::kinds::swatch::SwatchCreate;
use crate::people::PeopleCommand;
use crate::tasks::TaskCommand;
use crate::math::{V2, v2};
use crate::model::{Document, Id, ItemKind, MAX_NOTE_FONT_SIZE, MIN_NOTE_FONT_SIZE, NOTE_FONT_SIZE, PathPoint, Rgba};
use crate::motion::{Ease, Prop};
use crate::patch;
use crate::place::{self, PlaceCommand};
use crate::items::{self, ItemsCommand};
use crate::project_info::{self, ProjectCommand};
use crate::richtext::{self, RichTextCommand};
use crate::trash::TrashCommand;
use crate::wall;
use crate::workspace::{BOARD_CARD_SIZE, BoardId, BoardKind, Workspace};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Gap between the existing content and an item placed without a position (world units).
const FREE_SPOT_GAP: f32 = 48.0;
/// Link widths a link accepts (world units).
const MIN_LINK_WIDTH: f32 = 0.5;
const MAX_LINK_WIDTH: f32 = 64.0;
/// A note whose text size is this close to the standard one has none of its own, so a size set and set back isn't
/// stored (`Item::font_size`).
const NOTE_FONT_SIZE_TOLERANCE: f32 = 0.01;

/// One user action. Serialized as `{"type": "board_create", ...fields}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    ProjectCreate(ProjectCreate),
    BoardCreate(BoardCreate),
    BoardRename(BoardRename),
    BoardDelete(BoardDelete),
    BoardMove(BoardMove),
    ItemCreate(ItemCreate),
    PathCreate(PathCreate),
    ItemUpdate(ItemUpdate),
    ItemTransform(ItemTransform),
    ItemsMove(ItemsMove),
    ItemStyle(ItemStyle),
    ItemsDuplicate(ItemsDuplicate),
    ItemsDelete(ItemsDelete),
    ItemsReorder(ItemsReorder),
    WallInsert(WallInsert),
    WallDetach(WallDetach),
    LinkCreate(LinkCreate),
    LinkUpdate(LinkUpdate),
    LinkDelete(LinkDelete),
    KeySet(KeySet),
    KeyRemove(KeyRemove),
    Project(ProjectCommand),
    Board(BoardCommand),
    Items(ItemsCommand),
    Arrange(ArrangeCommand),
    LineCreate(LineCreate),
    FrameCreate(crate::kinds::frame::FrameCreate),
    LinkStyle(LinkStyle),
    ImageStackCreate(ImageStackCreate),
    ImageStackSplit(ImageStackSplit),
    Page(PageCommand),
    Bookmark(BookmarkCommand),
    Map(MapCommand),
    File(FileCommand),
    Swatch(SwatchCommand),
    Font(FontCommand),
    Todo(TodoCommand),
    Table(TableCommand),
    Kanban(KanbanCommand),
    Drawing(DrawingCommand),
    Comment(CommentCommand),
    Audio(AudioCommand),
    Link(LinkCommand),
    Image(ImageCommand),
    ImageStack(ImageStackCommand),
    Place(PlaceCommand),
    RichText(RichTextCommand),
    SwatchCreate(SwatchCreate),
    People(PeopleCommand),
    ItemDescribe(crate::search::ItemDescribe),
    Label(crate::labels::LabelCommand),
    Tray(crate::tray::TrayCommand),
    Reaction(crate::reactions::ReactionCommand),
    Favourite(crate::favourites::FavouriteCommand),
    Trash(TrashCommand),
    Task(TaskCommand),
    Template(crate::templates::TemplateCommand),
    Guide(crate::kinds::GuideCommand),
    Frame(crate::kinds::FrameCommand),
    Layer(crate::layers::LayerCommand),
    FreeWall(crate::kinds::FreeWallCommand),
    Zone(crate::kinds::ZoneCommand),
    TextTypography(crate::typography::TextTypography),
    Layout(crate::auto_layout::LayoutCommand),
    RulerGuide(crate::ruler_guides::RulerGuideCommand),
    Group(crate::kinds::GroupCommand),
    Polygon(crate::kinds::PolygonCommand),
    Paint(crate::paint::PaintCommand),
    Vector(crate::vector::VectorCommand),
    Variables(crate::variables::VariablesCommand),
    Design(crate::design_tree::DesignCommand),
    #[serde(rename = "design_page")]
    DesignPages(crate::design_pages::PagesCommand),
    Motion(crate::motion::MotionCommand),
    Branch(crate::branch::BranchCommand),
}

// ------------------------------------------------------------------ boards

/// Creates a top-level project (sidebar "+" next to Projects).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectCreate {
    pub name: String,
}

/// Creates a board or design space inside `parent` and drops its card on the parent canvas
/// (toolbar Board tool, canvas context menu, sidebar "New board inside"). Folders are not created any more.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardCreate {
    pub parent: BoardId,
    pub name: String,
    #[serde(default)]
    pub kind: BoardKind,
    /// Center of the new card on the parent canvas. Default: right of the existing content.
    #[serde(default)]
    pub at: Option<V2>,
    /// Stack the card in this wall of the parent board.
    #[serde(default)]
    pub wall: Option<Id>,
    /// Position inside `wall` (0 = top). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
}

/// Renames a board (also updates its card label on the parent).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardRename {
    pub board: BoardId,
    pub name: String,
}

/// Deletes a board, everything inside it, and its card on the parent. A top-level board deletes the project. It all
/// goes to the trash (`trash_list`, `trash_restore`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardDelete {
    pub board: BoardId,
}

/// Moves a board inside another board, or to the top level with `parent: null` (sidebar drag).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoardMove {
    pub board: BoardId,
    #[serde(default)]
    pub parent: Option<BoardId>,
    /// Card center on the new parent. Default: right of its content.
    #[serde(default)]
    pub at: Option<V2>,
}

// ------------------------------------------------------------------ items

/// Adds an item of any kind to a board with all its data: note, text, wall, scene, rectangle,
/// ellipse, a media card for an imported asset, page, link card (`Bookmark`), map, file, image
/// stack, swatch (of a colour from `project_color_create`), font card (of a font from
/// `project_font_create`), to-do, table, kanban, drawing, comment card or audio. Parts inside the
/// item (tasks, columns, rows, tickets, comments) get their ids from the board; comments are signed
/// by whoever creates them. Boards are created with `board_create`, pen paths with `path_create`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemCreate {
    pub board: BoardId,
    pub kind: ItemKind,
    /// Center of the item. Default: right of the existing content.
    #[serde(default)]
    pub pos: Option<V2>,
    /// Default depends on the kind (e.g. note 220×120, wall 288×120).
    #[serde(default)]
    pub size: Option<V2>,
    #[serde(default)]
    pub name: Option<String>,
    /// Stack the new item in this wall.
    #[serde(default)]
    pub wall: Option<Id>,
    /// Position inside `wall` (0 = top). Default: end.
    #[serde(default)]
    pub index: Option<usize>,
}

/// Adds a pen path from world-space points (Pen tool).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PathCreate {
    pub board: BoardId,
    /// At least 2 points. `handle` = outgoing bezier handle relative to `p` (zero = corner).
    pub points: Vec<PathPoint>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub name: Option<String>,
}

/// Edits an item's content (inline editing, inspector). Only fields that fit the item's kind are allowed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemUpdate {
    pub board: BoardId,
    pub item: Id,
    /// Layer name. On a board card this renames the board.
    #[serde(default)]
    pub name: Option<String>,
    /// Note or text label text, as Markdown (rich text, see `richtext`).
    #[serde(default)]
    pub text: Option<String>,
    /// Wall, free wall, zone or scene title.
    #[serde(default)]
    pub title: Option<String>,
    /// Scene body.
    #[serde(default)]
    pub body: Option<String>,
    /// Text under the item. Every kind has one.
    #[serde(default)]
    pub caption: Option<String>,
    /// Text size in world units. On a text label: 4–1000, and a value outside is clamped. On a note: its body text
    /// size, 8–96, and a value outside is refused; the standard size, 14, takes the note back to the default.
    /// The inspector's "Text size" field of a note sends this.
    #[serde(default)]
    pub font_size: Option<f32>,
    /// Rectangle corner radius.
    #[serde(default)]
    pub radius: Option<f32>,
    /// Path closed or open.
    #[serde(default)]
    pub closed: Option<bool>,
    /// Turns a rectangle, ellipse, polygon or star into another of these shapes (the selection bar's Shape list).
    /// The box, style and text stay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<ShapeKind>,
    /// Where the item's content came from, shown as "From …" (any kind). `null` removes it.
    #[serde(default, deserialize_with = "crate::patch::clearable", skip_serializing_if = "Option::is_none")]
    pub origin: Option<Option<crate::origin::Origin>>,
}

/// A shape an `item_update` can turn a rectangle, ellipse, polygon or star into.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Rectangle,
    Ellipse,
    /// A regular three-corner polygon.
    Triangle,
    /// The Star tool's five-point star.
    Star,
}

impl ShapeKind {
    /// The item kind this shape is.
    pub fn item_kind(self) -> ItemKind {
        match self {
            ShapeKind::Rectangle => ItemKind::Rect { radius: 0.0 },
            ShapeKind::Ellipse => ItemKind::Ellipse,
            ShapeKind::Triangle => ItemKind::Polygon(kinds::Polygon::regular(3)),
            ShapeKind::Star => ItemKind::Polygon(kinds::Polygon::star()),
        }
    }

    /// The shape `kind` is, if it is one of these.
    pub fn of(kind: &ItemKind) -> Option<ShapeKind> {
        match kind {
            ItemKind::Rect { .. } => Some(ShapeKind::Rectangle),
            ItemKind::Ellipse => Some(ShapeKind::Ellipse),
            ItemKind::Polygon(polygon) if polygon.is_star() => Some(ShapeKind::Star),
            ItemKind::Polygon(polygon) if polygon.corners == 3 => Some(ShapeKind::Triangle),
            _ => None,
        }
    }
}

/// Moves, resizes, rotates, scales or fades one item (drag, resize/rotate handles, inspector).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemTransform {
    pub board: BoardId,
    pub item: Id,
    /// New center.
    #[serde(default)]
    pub pos: Option<V2>,
    /// New center x alone (the inspector's X field). Wins over `pos`'s x. Only this coordinate changes, so an
    /// animated item records one key and the other coordinate stays as it is.
    #[serde(default)]
    pub x: Option<f32>,
    /// New center y alone (the inspector's Y field). Wins over `pos`'s y.
    #[serde(default)]
    pub y: Option<f32>,
    #[serde(default)]
    pub size: Option<V2>,
    /// Radians, clockwise.
    #[serde(default)]
    pub rotation: Option<f32>,
    #[serde(default)]
    pub scale: Option<f32>,
    /// 0..1
    #[serde(default)]
    pub opacity: Option<f32>,
    /// When resizing, also scale path points and text font size (like dragging a resize handle).
    #[serde(default)]
    pub scale_content: bool,
    /// Animation time. Animated properties are written as keyframes at this time.
    #[serde(default)]
    pub time: f32,
    /// Write every changed property as a keyframe at `time` (Record mode).
    #[serde(default)]
    pub record: bool,
}

/// One target position for `items_move`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemPos {
    pub item: Id,
    /// New center.
    pub pos: V2,
}

/// Moves several items at once (dragging a selection). Cards in a moved wall follow it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsMove {
    pub board: BoardId,
    pub moves: Vec<ItemPos>,
    #[serde(default)]
    pub time: f32,
    #[serde(default)]
    pub record: bool,
}

/// Changes colours and stroke (inspector Style section).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemStyle {
    pub board: BoardId,
    pub item: Id,
    #[serde(default)]
    pub fill: Option<Rgba>,
    #[serde(default)]
    pub stroke: Option<Rgba>,
    #[serde(default)]
    pub stroke_width: Option<f32>,
    #[serde(default)]
    pub text_color: Option<Rgba>,
    /// Text label font family ("Inter"). An empty string goes back to the app font. Text labels only.
    #[serde(default)]
    pub font_family: Option<String>,
    /// Text label font weight, 100–900 in steps of 100 (400 regular, 600 semibold, 700 bold). Text labels only.
    #[serde(default)]
    pub font_weight: Option<u16>,
}

/// Duplicates items (Ctrl+D). Board cards are skipped (a board has exactly one card).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsDuplicate {
    pub board: BoardId,
    pub items: Vec<Id>,
    /// Offset of the copies. Default 24, 24.
    #[serde(default)]
    pub offset: Option<V2>,
}

/// Deletes items (Delete key): they go to the trash with the cards of deleted walls, the drawings stuck to them and
/// their links (`trash_list`, `trash_restore`). Deleting a board card deletes that board and everything inside it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsDelete {
    pub board: BoardId,
    pub items: Vec<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// One step towards the front.
    Forward,
    /// One step towards the back.
    Backward,
    /// On top of everything.
    Front,
    /// Behind everything.
    Back,
}

/// Changes stacking order (context menu Bring forward / Send backward; dragging brings to front).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ItemsReorder {
    pub board: BoardId,
    pub items: Vec<Id>,
    pub to: Order,
}

/// Stacks cards in a wall at `index` (dropping cards on a wall), in the given order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WallInsert {
    pub board: BoardId,
    pub wall: Id,
    pub items: Vec<Id>,
    /// 0 = top. Default: end.
    #[serde(default)]
    pub index: Option<usize>,
}

/// Takes cards out of their wall; they stay where they are (dragging a card out of a wall).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WallDetach {
    pub board: BoardId,
    pub items: Vec<Id>,
}

// ------------------------------------------------------------------ links

/// Connects two items with an arrow (Connect tool).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkCreate {
    pub board: BoardId,
    pub from: Id,
    pub to: Id,
    #[serde(default)]
    pub label: Option<String>,
}

/// Changes a link's label (inspector, story choice text).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkUpdate {
    pub board: BoardId,
    pub link: Id,
    /// The label as Markdown (rich text): `**bold**`, links and project colours work, and a plain label that starts
    /// like markup (`- step`, `1. there`) needs its first character escaped with `\`.
    pub label: String,
}

/// Deletes a link.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkDelete {
    pub board: BoardId,
    pub link: Id,
}

/// Draws a line or arrow whose ends are items or free points (line tool, DR5.16). An end attached
/// to an item follows it. Returns the link id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LineCreate {
    pub board: BoardId,
    /// `{"item": 5}` (optionally with `"anchor"`) or `{"point": {"x": 0, "y": 0}}`.
    pub from: Endpoint,
    pub to: Endpoint,
    #[serde(default)]
    pub label: Option<String>,
}

/// Changes how a link looks and runs: line style, routing, width, colour, arrowheads, waypoints
/// and where its ends attach (line inspector).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LinkStyle {
    pub board: BoardId,
    pub link: Id,
    #[serde(default)]
    pub style: Option<LineStyle>,
    #[serde(default)]
    pub routing: Option<Routing>,
    /// 0.5–64 world units.
    #[serde(default)]
    pub width: Option<f32>,
    /// `null` = the default link colour.
    #[serde(default, deserialize_with = "patch::clearable", skip_serializing_if = "Option::is_none")]
    pub color: Option<Option<ColorRef>>,
    #[serde(default)]
    pub start_head: Option<Arrowhead>,
    #[serde(default)]
    pub end_head: Option<Arrowhead>,
    /// Replaces the points the line passes through (world units). `[]` = direct.
    #[serde(default)]
    pub waypoints: Option<Vec<V2>>,
    /// Where the start attaches, if it is on an item.
    #[serde(default)]
    pub from_anchor: Option<Anchor>,
    #[serde(default)]
    pub to_anchor: Option<Anchor>,
    /// Moves a free start point (world units). Refused if the start is on an item.
    #[serde(default)]
    pub from_point: Option<V2>,
    #[serde(default)]
    pub to_point: Option<V2>,
}

// ------------------------------------------------------------------ motion (parked UI)

/// Sets a keyframe (inspector ◆ toggle). Creates the track if needed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeySet {
    pub board: BoardId,
    pub item: Id,
    pub prop: Prop,
    pub time: f32,
    pub value: f32,
    #[serde(default)]
    pub ease: Option<Ease>,
}

/// Removes the keyframe of `prop` at `time`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeyRemove {
    pub board: BoardId,
    pub item: Id,
    pub prop: Prop,
    pub time: f32,
}

// ------------------------------------------------------------------ results

/// What a command created, so callers (and agents) can chain calls.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Outcome {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boards: Vec<BoardId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Id>,
    /// Project colours created.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colors: Vec<ColorId>,
    /// Project fonts created.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<FontId>,
    /// Parts created inside an item: a task, table column or row, kanban column or ticket,
    /// comment, or drawing stroke index.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<u64>,
    /// People added to the people list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub people: Vec<crate::ids::PersonId>,
    /// Project labels created (or, for a label pack, the pack's labels).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<LabelId>,
    /// Templates saved (`template_save`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub templates: Vec<crate::ids::TemplateId>,
    /// Nodes `design_apply` created, by the local name (`key`) the call gave them.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub names: std::collections::BTreeMap<String, Id>,
    /// What the command left undone and why, for the caller to read (a variant transition's differences that no
    /// Motion property animates).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// The parts of a batch that were refused, each with its reason (`items_create`). The rest was applied.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<Skipped>,
}

/// One refused part of a batch command, and why. Partial success is data: the other parts were applied.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Skipped {
    /// `item`, `link` or `layout`.
    pub part: SkippedPart,
    /// Its position in the call's `items` or `links` list, from 0 (always 0 for the one `layout`).
    pub index: usize,
    /// The item's `key`, when the call gave it one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub reason: String,
}

/// Which list of a batch a [`Skipped`] entry comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkippedPart {
    Item,
    Link,
    /// The call's `layout`: its items were made but not arranged.
    Layout,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandError(pub String);

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CommandError {}

fn err<T>(msg: impl Into<String>) -> Result<T, CommandError> {
    Err(CommandError(msg.into()))
}

// ------------------------------------------------------------------ apply

impl Command {
    /// Workspace and shared-content commands can change boards other than [`Self::board`].
    pub(crate) fn can_change_other_boards(&self, ws: &Workspace) -> bool {
        use Command::*;
        if matches!(self, Board(_) | BoardRename(_) | BoardDelete(_) | BoardMove(_) | ItemsDelete(_)
            | Project(_) | DesignPages(_) | Place(_) | Label(_) | Trash(_) | Template(_) | Variables(_) | Branch(_)
            | Todo(_) | Kanban(_) | Task(_) | People(PeopleCommand::Remove(_))
            | Items(items::ItemsCommand::SyncedCopy(_) | items::ItemsCommand::Unsync(_)))
        {
            return true;
        }
        if !items::sync::changes_content(self) {
            return false;
        }
        let Some(doc) = self.board().and_then(|board| ws.board(board)).map(|board| &board.doc) else { return false };
        let edited = self.edited_items();
        doc.items.iter().any(|item| item.synced.is_some() && edited.contains(&item.id)
            || matches!(self, ItemUpdate(update) if update.name.is_some() && update.item == item.id
                && matches!(item.kind, ItemKind::BoardRef { .. })))
    }

    /// The board a command acts on, if it is board-local (used by the app to pick the canvas).
    pub fn board(&self) -> Option<BoardId> {
        use Command::*;
        Some(match self {
            ProjectCreate(_) => return None,
            BoardCreate(c) => c.parent,
            BoardRename(c) => c.board,
            BoardDelete(c) => c.board,
            BoardMove(c) => c.board,
            ItemCreate(c) => c.board,
            PathCreate(c) => c.board,
            ItemUpdate(c) => c.board,
            ItemTransform(c) => c.board,
            ItemsMove(c) => c.board,
            ItemStyle(c) => c.board,
            ItemsDuplicate(c) => c.board,
            ItemsDelete(c) => c.board,
            ItemsReorder(c) => c.board,
            WallInsert(c) => c.board,
            WallDetach(c) => c.board,
            LinkCreate(c) => c.board,
            LinkUpdate(c) => c.board,
            LinkDelete(c) => c.board,
            KeySet(c) => c.board,
            KeyRemove(c) => c.board,
            Project(c) => return c.board(),
            Board(c) => c.board(),
            Items(c) => c.board(),
            Arrange(c) => c.board(),
            LineCreate(c) => c.board,
            FrameCreate(c) => c.board,
            LinkStyle(c) => c.board,
            ImageStackCreate(c) => c.board,
            ImageStackSplit(c) => c.board,
            Page(c) => c.board(),
            Bookmark(c) => c.board(),
            Map(c) => c.board(),
            File(c) => c.board(),
            Swatch(c) => c.board(),
            Font(c) => c.board(),
            Todo(c) => c.board(),
            Table(c) => c.board(),
            Kanban(c) => c.board(),
            Drawing(c) => c.board(),
            Comment(c) => c.board(),
            Audio(c) => c.board(),
            Link(c) => c.board(),
            Image(c) => c.board(),
            ImageStack(c) => c.board(),
            Place(c) => c.board(),
            RichText(c) => c.board(),
            SwatchCreate(c) => c.board,
            People(_) => return None,
            ItemDescribe(c) => c.board,
            Label(c) => return c.board(),
            Tray(c) => c.board(),
            Reaction(c) => c.board(),
            Favourite(_) => return None,
            Trash(c) => return c.board(),
            Task(c) => c.board(),
            Template(c) => return c.board(),
            Guide(c) => c.board(),
            Frame(c) => c.board(),
            Layer(c) => c.board(),
            FreeWall(c) => c.board(),
            Zone(c) => c.board(),
            TextTypography(c) => c.board,
            Layout(c) => c.board(),
            RulerGuide(c) => c.board(),
            Group(c) => c.board(),
            Polygon(c) => c.board(),
            Paint(c) => c.board(),
            Vector(c) => c.board(),
            Variables(c) => c.board(),
            Design(c) => c.board(),
            DesignPages(c) => c.board(),
            Motion(c) => c.board(),
            Branch(c) => return c.board(),
        })
    }

    /// Items whose content, place or look the command changes (stamped `edited`). Items it
    /// creates come from its `Outcome`.
    pub(crate) fn edited_items(&self) -> Vec<Id> {
        use Command::*;
        match self {
            ItemUpdate(c) => vec![c.item],
            ItemTransform(c) => vec![c.item],
            ItemsMove(c) => c.moves.iter().map(|m| m.item).collect(),
            ItemStyle(c) => vec![c.item],
            WallInsert(c) => c.items.clone(),
            WallDetach(c) => c.items.clone(),
            KeySet(c) => vec![c.item],
            KeyRemove(c) => vec![c.item],
            Items(c) => c.items().to_vec(),
            Arrange(c) => c.items().to_vec(),
            Page(c) => vec![c.item()],
            Bookmark(c) => vec![c.item()],
            Map(c) => vec![c.item()],
            File(c) => vec![c.item()],
            Swatch(c) => vec![c.item()],
            Font(c) => vec![c.item()],
            Todo(c) => c.edited_items(),
            Table(c) => vec![c.item()],
            Kanban(c) => vec![c.item()],
            Drawing(c) => vec![c.item()],
            Comment(c) => c.item().into_iter().collect(),
            Audio(c) => vec![c.item()],
            Image(c) => vec![c.item()],
            ImageStack(c) => vec![c.item()],
            Place(c) => c.items().to_vec(),
            RichText(c) => vec![c.item()],
            ItemDescribe(c) => vec![c.item],
            Label(c) => c.edited_items(),
            Tray(c) => c.items().to_vec(),
            Task(c) => vec![c.item()],
            Guide(c) => c.edited_items(),
            Frame(c) => vec![c.item()],
            Layer(c) => c.items().to_vec(),
            FreeWall(c) => c.edited_items(),
            Zone(c) => vec![c.item()],
            TextTypography(c) => vec![c.item],
            Layout(c) => c.items(),
            RulerGuide(_) => Vec::new(),
            Group(c) => c.items().to_vec(),
            Polygon(c) => vec![c.item()],
            Paint(c) => c.items(),
            Vector(c) => c.items(),
            Design(c) => c.items(),
            ProjectCreate(_) | BoardCreate(_) | BoardRename(_) | BoardDelete(_) | BoardMove(_) | ItemCreate(_)
            | PathCreate(_) | ItemsDuplicate(_) | ItemsDelete(_) | ItemsReorder(_) | LinkCreate(_) | LinkUpdate(_)
            | LinkDelete(_) | Project(_) | Board(_) | LineCreate(_) | FrameCreate(_) | LinkStyle(_) | ImageStackCreate(_)
            | ImageStackSplit(_) | Link(_) => Vec::new(),
            SwatchCreate(_) | People(_) | Reaction(_) | Favourite(_) | Trash(_) | Template(_) => Vec::new(),
            Variables(_) | Motion(_) | DesignPages(_) | Branch(_) => Vec::new(),
        }
    }

    /// Whether the items in its outcome are new (stamped `created`). Moved items keep their `created` stamp, and so
    /// does an item converted in place (a conversion stamps the cards it adds itself). A duplicated board's card is
    /// on the parent board, so `board::duplicate` stamps it itself.
    fn creates_outcome_items(&self) -> bool {
        !matches!(
            self,
            Command::Board(BoardCommand::MoveItems(_) | BoardCommand::Duplicate(_))
                | Command::Arrange(ArrangeCommand::Convert(_))
                | Command::Tray(_)
        )
    }
}

/// Applies a command made by `stamp.by` at `stamp.at_ms`, and stamps what it created or changed.
/// On error nothing is changed.
pub fn apply(ws: &mut Workspace, cmd: &Command, stamp: &Stamp) -> Result<Outcome, CommandError> {
    crate::references::check(ws, cmd)?;
    crate::project_pages::check_documents_board(ws, cmd)?;
    items::check_unlocked(ws, cmd)?;
    let mut also_changed = crate::stamps::changed_before(ws, cmd);
    let watch = workspace_level_watch(ws, cmd);
    let outcome = apply_unstamped_hiding_parts(ws, cmd, stamp)?;
    if let Some(watch) = watch {
        finish_workspace_level_watch(ws, cmd, watch, &outcome)?;
    }
    also_changed.extend(crate::stamps::changed_after(ws, cmd));
    kinds::free_wall::after_apply(ws, cmd, &outcome);
    // Deletes and other workspace-level commands change members too: every group fits its members again.
    if let Some(doc) = cmd.board().and_then(|board| ws.board_mut(board)).map(|board| &mut board.doc) {
        kinds::group::refit(doc);
        // Anchored comment threads follow their item (DR10.5.1).
        kinds::comment::follow_anchors(doc);
    }
    crate::tasks::sync_after(ws, cmd, &outcome, stamp);
    items::propagate_synced(ws, cmd, stamp);
    stamp_changes(ws, cmd, &outcome, stamp);
    crate::stamps::mark_changed(ws, &also_changed, stamp);
    Ok(outcome)
}

/// Whether `apply_unstamped` runs the command through its board-local arm, which keeps the board's components in
/// step itself (note, record, sync, then layout). Every other command that has a board is watched by [`apply`].
fn runs_in_board_local_arm(cmd: &Command) -> bool {
    use Command as C;
    !matches!(
        cmd,
        C::ProjectCreate(_)
            | C::Project(_)
            | C::Board(_)
            | C::DesignPages(_)
            | C::Items(_)
            | C::Place(_)
            | C::SwatchCreate(_)
            | C::People(_)
            | C::Label(_)
            | C::Tray(_)
            | C::Reaction(_)
            | C::Favourite(_)
            | C::Trash(_)
            | C::Task(_)
            | C::Template(_)
            | C::Guide(_)
            | C::RulerGuide(_)
            | C::Variables(_)
            | C::Branch(_)
            | C::BoardCreate(_)
            | C::BoardRename(_)
            | C::BoardDelete(_)
            | C::BoardMove(_)
            | C::ItemsDelete(_)
            | C::ItemUpdate(_)
    ) && !matches!(cmd, C::Motion(motion) if !motion.edits_design())
}

/// The items a command names, for the note of what it touched in the components of its board.
fn component_touched(cmd: &Command) -> Vec<Id> {
    use Command as C;
    match cmd {
        C::ItemsDelete(c) => c.items.clone(),
        C::ItemsDuplicate(c) => c.items.clone(),
        C::ItemsReorder(c) => c.items.clone(),
        other => other.edited_items(),
    }
}

/// Whether the command can put new items on the board (so one might land inside an instance).
fn creates_items(cmd: &Command) -> bool {
    use Command as C;
    matches!(
        cmd,
        C::ItemCreate(_)
            | C::PathCreate(_)
            | C::LineCreate(_)
            | C::FrameCreate(_)
            | C::ItemsDuplicate(_)
            | C::ImageStackCreate(_)
            | C::Items(_)
            | C::Place(_)
            | C::Tray(_)
            | C::Template(_)
            | C::DesignPages(_)
            | C::Board(_)
            | C::Trash(_)
    )
}

/// The note of a command that doesn't run in the board-local arm (a text edit, a delete, a paste, a restore).
fn workspace_level_watch(ws: &Workspace, cmd: &Command) -> Option<crate::components::watch::Watch> {
    if runs_in_board_local_arm(cmd) {
        return None;
    }
    let board = cmd.board()?;
    let doc = &ws.board(board)?.doc;
    crate::components::watch::Watch::start(doc, &component_touched(cmd), creates_items(cmd))
}

/// Records the overrides such a command made, refuses what an instance can't take, and rebuilds the instances of
/// the mains it changed.
fn finish_workspace_level_watch(
    ws: &mut Workspace, cmd: &Command, watch: crate::components::watch::Watch, outcome: &Outcome,
) -> Result<(), CommandError> {
    let Some(doc) = cmd.board().and_then(|board| ws.board_mut(board)).map(|board| &mut board.doc) else {
        return Ok(());
    };
    let dirty = watch.finish(doc, &outcome.items)?;
    if !crate::design_tree::apply::sync_components(doc, &dirty).is_empty() {
        crate::design_tree::apply::place_component_parts(doc);
    }
    Ok(())
}

/// Runs the command; a delete of nodes inside an instance hides them instead (they are the main's structure).
fn apply_unstamped_hiding_parts(ws: &mut Workspace, cmd: &Command, stamp: &Stamp) -> Result<Outcome, CommandError> {
    let Command::ItemsDelete(delete) = cmd else { return apply_unstamped(ws, cmd, stamp) };
    let Some(doc) = ws.board_mut(delete.board).map(|board| &mut board.doc) else {
        return apply_unstamped(ws, cmd, stamp);
    };
    let rest = crate::components::watch::hide_parts(doc, &delete.items);
    if rest.len() == delete.items.len() {
        return apply_unstamped(ws, cmd, stamp);
    }
    if rest.is_empty() {
        return Ok(Outcome::default());
    }
    apply_unstamped(ws, &Command::ItemsDelete(ItemsDelete { board: delete.board, items: rest }), stamp)
}

pub(crate) fn apply_unstamped(ws: &mut Workspace, cmd: &Command, stamp: &Stamp) -> Result<Outcome, CommandError> {
    use Command as C;
    match cmd {
        C::ProjectCreate(create) => {
            let project = ws.add_project(non_empty(&create.name, "Untitled project"));
            Ok(Outcome { boards: vec![project], ..Default::default() })
        }
        C::Project(project) => project_info::apply(ws, project, stamp),
        C::Board(board) => board::apply(ws, board, stamp),
        C::DesignPages(crate::design_pages::PagesCommand::Import(import)) => {
            crate::design_import::apply(ws, import, stamp)
        }
        C::DesignPages(pages) => crate::design_pages::apply(ws, pages),
        C::Items(items) => items::apply(ws, items, stamp),
        C::Place(place) => place::apply(ws, place, stamp),
        C::SwatchCreate(create) => kinds::swatch::create(ws, create),
        C::People(people) => crate::people::apply(ws, people),
        C::Label(label) => crate::labels::apply(ws, label),
        C::Tray(tray) => crate::tray::apply(ws, tray, stamp),
        C::Reaction(reaction) => crate::reactions::apply(ws, reaction),
        C::Favourite(favourite) => crate::favourites::apply(ws, favourite),
        C::Trash(trash) => crate::trash::apply(ws, trash, stamp),
        C::Task(task) => crate::tasks::apply(ws, task, stamp),
        C::Template(template) => crate::templates::command::apply(ws, template, stamp),
        C::Guide(guide) => kinds::guide::apply(ws, guide),
        C::RulerGuide(guide) => crate::ruler_guides::apply(ws, guide),
        C::Variables(variables) => crate::variables::apply(ws, variables, stamp),
        C::Branch(branch) => crate::branch::apply(ws, branch, stamp),
        // Motion changes the board's compositions only, so none of the item follow-ups below apply; a nest also
        // places instances, so it takes the Design path below.
        C::Motion(motion) if !motion.edits_design() => {
            let palette = crate::variables::Palette::of(ws, motion.board());
            let (outcome, deleted) = crate::motion::apply::apply(doc_mut(ws, motion.board())?, motion, &palette)?;
            crate::trash::trash_compositions(ws, motion.board(), deleted, stamp);
            Ok(outcome)
        }
        C::BoardCreate(c) => board_create(ws, c),
        C::BoardRename(c) => {
            board(ws, c.board)?;
            ws.rename(c.board, non_empty(&c.name, "Untitled"));
            Ok(Outcome::default())
        }
        // Deleting moves to the trash (DR11.4).
        C::BoardDelete(c) => crate::trash::delete_board(ws, c.board, stamp),
        C::BoardMove(c) => {
            board(ws, c.board)?;
            if let Some(p) = c.parent {
                board(ws, p)?;
                if ws.is_descendant(p, c.board) {
                    return err(format!("can't move board {} into itself or one of its boards", c.board));
                }
            }
            let at = match (c.at, c.parent) {
                (Some(at), _) => at,
                (None, Some(p)) => free_spot(&board(ws, p)?.doc),
                (None, None) => V2::ZERO,
            };
            ws.move_board(c.board, c.parent, at);
            Ok(Outcome::default())
        }
        C::ItemsDelete(c) => {
            // A collapsed free wall shows its content again before it goes (DR7.1.3).
            kinds::free_wall::expand_all(doc_mut(ws, c.board)?, &c.items);
            crate::trash::delete_items(ws, c.board, &c.items, stamp)
        }
        C::ItemUpdate(c) => {
            // A board card's name is the board's name.
            if let (Some(name), Some(ItemKind::BoardRef { board })) = (&c.name, doc(ws, c.board)?.item(c.item).map(|i| i.kind.clone())) {
                ws.rename(board, non_empty(name, "Untitled"));
                let rest = ItemUpdate { name: None, ..c.clone() };
                return item_update(doc_mut(ws, c.board)?, &rest);
            }
            item_update(doc_mut(ws, c.board)?, c)
        }
        _ => {
            let board = cmd.board().expect("board-local command");
            // `component_link` copies components of other pages first, as it needs them (`components/linked.rs`).
            let link_backup = crate::design_tree::apply::prepare_links(ws, cmd)?;
            let palette = crate::variables::Palette::of(ws, board);
            let draft_frames = matches!(cmd, C::Design(design) if design.ungroups_frames()).then(|| {
                ws.boards.values().flat_map(|board| &board.doc.items).filter_map(|item| match &item.kind {
                    ItemKind::FramePreview(preview) if preview.board == board => Some(preview.frame),
                    _ => None,
                }).collect()
            });
            let doc = doc_mut(ws, board)?;
            // Drawings stuck to an item follow it, whatever command moved it (DR5.17.5). So does a frame's content,
            // first, so drawings stuck to that content follow it too.
            let stuck = kinds::drawing::magnet::StuckDrawings::before(doc);
            let framed = kinds::frame::Contents::before(doc);
            let walled = kinds::free_wall::Contents::before(doc);
            let laid_out = crate::auto_layout::Before::note(doc);
            let grouped = kinds::group::Members::before(doc);
            // `design_apply` keeps its edits inside instances itself (`design_tree/apply.rs`); Motion rebuilds them
            // all, as it can change any node a main holds.
            let component_watch = match cmd {
                C::Design(_) | C::Motion(_) => None,
                _ => {
                    crate::components::watch::refuse_on_parts(doc, cmd)?;
                    crate::components::watch::Watch::start(doc, &component_touched(cmd), creates_items(cmd))
                }
            };
            let mut deleted_compositions = Vec::new();
            let mut fitted_frames = crate::design_tree::apply::FittedFrames::new();
            let outcome = match cmd {
                C::Design(design) => {
                    let applied = crate::design_tree::apply::apply_with_fits(
                        doc,
                        design,
                        &palette,
                        &mut fitted_frames,
                        draft_frames.as_ref(),
                    );
                    match (applied, link_backup) {
                        (Ok(outcome), _) => outcome,
                        (Err(error), Some(backup)) => {
                            *doc = backup;
                            return Err(error);
                        }
                        (Err(error), None) => return Err(error),
                    }
                }
                C::Motion(motion) => {
                    let (outcome, deleted) = crate::motion::apply::apply(doc, motion, &palette)?;
                    deleted_compositions = deleted;
                    outcome
                }
                _ => apply_doc(doc, cmd, stamp, &palette)?,
            };
            // Bound values first, so a gap or padding variable is in place for the layout.
            crate::variables::resolve(doc, &palette);
            // What the command did to parts and instances: refused, or kept as overrides; the mains it changed.
            let component_dirty = match (component_watch, cmd) {
                (Some(watch), _) => Some(watch.finish(doc, &outcome.items)?),
                (None, C::Motion(_)) => Some(crate::components::watch::all_mains(doc)),
                (None, _) => None,
            };
            // A group's members follow it before a frame's content follows the frame, so a frame in a moved group
            // brings its content.
            if let Some(grouped) = grouped {
                grouped.follow(doc);
            }
            if let Some(walled) = walled {
                walled.follow(doc);
            }
            if let Some(framed) = framed {
                framed.follow(doc, &fitted_frames);
            }
            // Instances follow their mains, keeping what the command changed in them (`components.rs`).
            if let Some(dirty) = &component_dirty {
                crate::design_tree::apply::sync_components(doc, dirty);
            }
            // Auto layout and constraints after the frames' content followed them (`auto_layout.rs`).
            laid_out.reflow_with_fits(doc, frame_adoption(cmd), fitted_frames);
            crate::design_tree::apply::place_component_parts(doc);
            // A frame's mode reaches the items that joined it.
            crate::variables::resolve(doc, &palette);
            kinds::drawing::magnet::follow(doc, stuck);
            crate::trash::trash_compositions(ws, board, deleted_compositions, stamp);
            // Linked copies of this page's components on the other pages follow it.
            crate::design_tree::apply::propagate_links(ws, board);
            Ok(outcome)
        }
    }
}

/// How a board command's new and moved items find their frame: by where they land (gestures and the older tools),
/// or only as the command says (explicit Design edits). See `kinds/frame.rs`.
fn frame_adoption(cmd: &Command) -> kinds::frame::Adoption {
    if matches!(cmd, Command::Arrange(ArrangeCommand::SmartReflow(_) | ArrangeCommand::Tidy(_))) {
        return kinds::frame::Adoption::Explicit;
    }
    if matches!(cmd, Command::Design(_) | Command::Motion(_)) {
        return kinds::frame::Adoption::Explicit;
    }
    kinds::frame::Adoption::ByGeometry
}

/// Board-local commands that only touch one canvas.
fn apply_doc(
    doc: &mut Document, cmd: &Command, stamp: &Stamp, palette: &crate::variables::Palette,
) -> Result<Outcome, CommandError> {
    use Command as C;
    match cmd {
        C::ItemCreate(c) => {
            if matches!(c.kind, ItemKind::BoardRef { .. }) {
                return err("create boards with board_create");
            }
            if let ItemKind::Path { .. } = c.kind {
                return err("create pen paths with path_create");
            }
            if let Some(w) = c.wall {
                wall_id(doc, w)?;
            }
            let size = c.size.unwrap_or_else(|| default_size(&c.kind));
            if size.x <= 0.0 || size.y <= 0.0 || !size.x.is_finite() || !size.y.is_finite() {
                return err("size must be positive");
            }
            if c.pos.is_some_and(|pos| !pos.x.is_finite() || !pos.y.is_finite()) {
                return err("pos must be finite numbers");
            }
            let mut kind = c.kind.clone();
            kinds::prepare_new(&mut kind, stamp)?;
            let pos = c.pos.unwrap_or_else(|| free_spot(doc) + size * 0.5);
            let id = doc.add_item(kind, pos, size);
            if let Some(name) = c.name.as_deref().filter(|n| !n.is_empty())
                && let Some(it) = doc.item_mut(id)
            {
                it.name = name.to_owned();
            }
            if let Some(w) = c.wall {
                let n = wall::children(doc, w).len();
                wall::insert(doc, w, id, c.index.unwrap_or(n).min(n));
            } else if matches!(c.kind, ItemKind::Wall { .. }) {
                wall::layout(doc);
            }
            Ok(Outcome { items: vec![id], ..Default::default() })
        }
        C::PathCreate(c) => {
            let Some(id) = doc.add_path(c.points.clone(), c.closed) else { return err("a path needs at least 2 points") };
            if c.closed
                && let Some(it) = doc.item_mut(id)
            {
                it.style.fill = Rgba([124, 252, 138, 90]);
            }
            if let Some(name) = c.name.as_deref().filter(|n| !n.is_empty())
                && let Some(it) = doc.item_mut(id)
            {
                it.name = name.to_owned();
            }
            Ok(Outcome { items: vec![id], ..Default::default() })
        }
        C::ItemTransform(c) => {
            let it = item(doc, c.item)?;
            let old = it.transform.size;
            let in_wall = it.parent.is_some() || matches!(it.kind, ItemKind::Wall { .. });
            if let Some(size) = c.size {
                if size.x <= 0.0 || size.y <= 0.0 || !size.x.is_finite() || !size.y.is_finite() {
                    return err("size must be positive");
                }
                let it = doc.item_mut(c.item).expect("checked");
                it.transform.size = size;
                // Sizing a frame by hand ends hugging on the axes that changed (Figma: a Hug side you drag becomes
                // Fixed), or the layout would hand the old size back.
                if let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &mut it.kind {
                    if size.x != old.x {
                        layout.width = FrameSizing::Fixed;
                    }
                    if size.y != old.y {
                        layout.height = FrameSizing::Fixed;
                    }
                }
                if c.scale_content {
                    let k = v2(size.x / old.x.max(1e-3), size.y / old.y.max(1e-3));
                    match &mut it.kind {
                        ItemKind::Path { points, .. } => {
                            for p in points.iter_mut() {
                                p.p = v2(p.p.x * k.x, p.p.y * k.y);
                                p.handle = v2(p.handle.x * k.x, p.handle.y * k.y);
                            }
                        }
                        ItemKind::Text { font_size, .. } => *font_size = (*font_size * k.y).max(4.0),
                        ItemKind::Drawing(drawing) => drawing.stretch(k),
                        _ => {}
                    }
                }
            }
            let props = [
                (Prop::X, c.x.or(c.pos.map(|p| p.x))),
                (Prop::Y, c.y.or(c.pos.map(|p| p.y))),
                (Prop::Rotation, c.rotation),
                (Prop::Scale, c.scale),
                (Prop::Opacity, c.opacity),
            ];
            for (prop, v) in props {
                if let Some(v) = v.filter(|v| v.is_finite()) {
                    doc.set_prop(c.item, prop, v, c.time, c.record);
                }
            }
            if in_wall {
                wall::layout(doc);
            }
            Ok(Outcome::default())
        }
        C::ItemsMove(c) => {
            let mut walls = false;
            for m in &c.moves {
                let it = item(doc, m.item)?;
                walls |= it.parent.is_some() || matches!(it.kind, ItemKind::Wall { .. });
            }
            for m in &c.moves {
                doc.set_prop(m.item, Prop::X, m.pos.x, c.time, c.record);
                doc.set_prop(m.item, Prop::Y, m.pos.y, c.time, c.record);
            }
            if walls {
                wall::layout(doc);
            }
            Ok(Outcome::default())
        }
        C::ItemStyle(c) => {
            item(doc, c.item)?;
            set_typeface(doc, c)?;
            let styled = doc.item_mut(c.item).expect("checked");
            if c.stroke_width.is_some() {
                // One width for the whole stroke replaces the width per side.
                crate::paint::clear_side_widths(styled);
            }
            let st = &mut styled.style;
            if let Some(v) = c.fill {
                st.fill = v;
            }
            if let Some(v) = c.stroke {
                st.stroke = v;
            }
            if let Some(v) = c.stroke_width {
                st.stroke_width = v.clamp(0.0, 200.0);
            }
            if let Some(v) = c.text_color {
                st.text_color = v;
            }
            // A colour set on purpose shows, and a width of 0 removes the stroke: neither keeps a hidden colour.
            let is_stroke_removed = c.stroke_width.is_some_and(|width| width <= 0.0);
            crate::paint::forget_hidden(styled, c.fill.is_some(), c.stroke.is_some() || is_stroke_removed);
            // No fill or no stroke can't follow a variable: the binding would paint the colour back.
            if let Some(tokens) = &mut styled.tokens {
                if c.fill.is_some_and(|fill| fill.0[3] == 0) {
                    tokens.fill = None;
                }
                if is_stroke_removed {
                    tokens.stroke = None;
                    tokens.stroke_width = None;
                }
            }
            if styled.tokens.as_ref().is_some_and(|tokens| tokens.is_empty()) {
                styled.tokens = None;
            }
            Ok(Outcome::default())
        }
        C::ItemsDuplicate(duplicate) => items::duplicate(doc, duplicate),
        C::ItemsReorder(c) => {
            for id in &c.items {
                item(doc, *id)?;
            }
            match c.to {
                Order::Forward => c.items.iter().rev().for_each(|id| doc.reorder(*id, 1)),
                Order::Backward => c.items.iter().for_each(|id| doc.reorder(*id, -1)),
                Order::Front | Order::Back => {
                    let (mut moved, rest): (Vec<_>, Vec<_>) =
                        std::mem::take(&mut doc.items).into_iter().partition(|i| c.items.contains(&i.id));
                    doc.items = if c.to == Order::Front {
                        let mut v = rest;
                        v.append(&mut moved);
                        v
                    } else {
                        moved.extend(rest);
                        moved
                    };
                }
            }
            Ok(Outcome::default())
        }
        C::WallInsert(c) => {
            wall_id(doc, c.wall)?;
            for id in &c.items {
                if wall::is_wall(doc, *id) {
                    return err(format!("item {id} is a wall; walls can't go in walls"));
                }
                item(doc, *id)?;
            }
            let n = wall::children(doc, c.wall).iter().filter(|id| !c.items.contains(id)).count();
            let first = c.index.unwrap_or(n).min(n);
            for (k, id) in c.items.iter().enumerate() {
                wall::insert(doc, c.wall, *id, first + k);
            }
            Ok(Outcome::default())
        }
        C::WallDetach(c) => {
            for id in &c.items {
                item(doc, *id)?;
            }
            for id in &c.items {
                wall::detach(doc, *id);
            }
            Ok(Outcome::default())
        }
        C::LinkCreate(c) => {
            item(doc, c.from)?;
            item(doc, c.to)?;
            if c.from == c.to {
                return err("a link needs two different items");
            }
            let Some(id) = doc.add_link(c.from, c.to) else { return err("these items are already linked") };
            if let Some(label) = &c.label
                && let Some(l) = doc.links.iter_mut().find(|l| l.id == id)
            {
                l.label = label.clone();
            }
            Ok(Outcome { links: vec![id], ..Default::default() })
        }
        C::LineCreate(create) => line_create(doc, create),
        C::FrameCreate(create) => kinds::frame::create(doc, create),
        C::LinkStyle(style) => link_style(doc, style),
        C::ImageStackCreate(create) => kinds::image_stack::create(doc, create),
        C::ImageStackSplit(split) => kinds::image_stack::split(doc, split),
        C::Page(page) => {
            let outcome = kinds::page::apply(doc, page)?;
            // A row's page and the row's first cell keep the same title (DR5.14.6).
            if let kinds::PageCommand::Update(update) = page
                && update.title.is_some()
            {
                kinds::table::page_title_changed(doc, update.item);
            }
            Ok(outcome)
        }
        C::Bookmark(bookmark) => kinds::bookmark::apply(doc, bookmark),
        C::Map(map) => kinds::map::apply(doc, map),
        C::File(file) => kinds::file::apply(doc, file),
        C::Swatch(swatch) => kinds::swatch::apply(doc, swatch),
        C::Font(font) => kinds::font::apply(doc, font),
        C::Todo(todo) => kinds::todo::apply(doc, todo),
        C::Table(table) => kinds::table::apply(doc, table),
        C::Kanban(kanban) => kinds::kanban::apply(doc, kanban),
        C::Drawing(drawing) => kinds::drawing::apply(doc, drawing),
        C::Comment(comment) => kinds::comment::apply(doc, comment, stamp),
        C::Audio(audio) => kinds::audio::apply(doc, audio),
        C::Link(link) => link::apply(doc, link),
        C::Image(image) => kinds::image::apply(doc, image),
        C::ImageStack(stack) => kinds::image_stack::apply(doc, stack),
        C::RichText(rich_text) => richtext::command::apply(doc, rich_text),
        C::ItemDescribe(describe) => crate::search::describe::apply(doc, describe),
        C::Frame(frame) => kinds::frame::apply(doc, frame),
        C::TextTypography(update) => crate::typography::apply(doc, update),
        C::Layout(layout) => crate::auto_layout::apply(doc, layout),
        C::Layer(layer) => crate::layers::apply(doc, layer),
        C::FreeWall(free_wall) => kinds::free_wall::apply(doc, free_wall),
        C::Zone(zone) => kinds::zone::apply(doc, zone),
        C::Group(group) => kinds::group::apply(doc, group),
        C::Polygon(polygon) => kinds::polygon::apply(doc, polygon),
        C::Paint(paint) => crate::paint::apply(doc, paint),
        C::Vector(vector) => crate::vector::apply(doc, vector),
        C::Arrange(arrange) => arrange::apply(doc, arrange, stamp, palette),
        C::LinkUpdate(c) => {
            let Some(l) = doc.links.iter_mut().find(|l| l.id == c.link) else { return err(format!("link {} does not exist", c.link)) };
            l.label = c.label.clone();
            Ok(Outcome::default())
        }
        C::LinkDelete(c) => {
            if !doc.links.iter().any(|l| l.id == c.link) {
                return err(format!("link {} does not exist", c.link));
            }
            doc.remove_link(c.link);
            Ok(Outcome::default())
        }
        C::KeySet(c) => {
            item(doc, c.item)?;
            if !c.time.is_finite() || !c.value.is_finite() {
                return err("time and value must be numbers");
            }
            doc.timeline.set_key(c.item, c.prop, c.time.max(0.0), c.value);
            if let Some(ease) = c.ease
                && let Some(t) = doc.timeline.track_mut(c.item, c.prop)
                && let Some(i) = t.key_at(c.time.max(0.0))
            {
                t.keys[i].ease = ease;
            }
            Ok(Outcome::default())
        }
        C::KeyRemove(c) => {
            item(doc, c.item)?;
            doc.timeline.remove_key(c.item, c.prop, c.time);
            Ok(Outcome::default())
        }
        C::Motion(_)
        | C::ProjectCreate(_)
        | C::BoardCreate(_)
        | C::BoardRename(_)
        | C::BoardDelete(_)
        | C::BoardMove(_)
        | C::ItemsDelete(_)
        | C::ItemUpdate(_)
        | C::Project(_)
        | C::Board(_)
        | C::DesignPages(_)
        | C::Items(_)
        | C::Place(_)
        | C::SwatchCreate(_)
        | C::People(_)
        | C::Label(_)
        | C::Tray(_)
        | C::Reaction(_)
        | C::Favourite(_)
        | C::Trash(_)
        | C::Task(_)
        | C::Template(_)
        | C::Guide(_)
        | C::RulerGuide(_)
        | C::Variables(_)
        | C::Branch(_) => {
            unreachable!("workspace-level command")
        }
        C::Design(_) => {
            unreachable!("applied with its palette by apply_unstamped")
        }
    }
}

/// Applies `item_style`'s font family and weight to a text label. Checked before anything changes.
fn set_typeface(doc: &mut Document, style: &ItemStyle) -> Result<(), CommandError> {
    if style.font_family.is_none() && style.font_weight.is_none() {
        return Ok(());
    }
    let family = style.font_family.as_deref().map(crate::typeface::check_family).transpose()?;
    let weight = style.font_weight.map(crate::typeface::check_weight).transpose()?;
    let target = item(doc, style.item)?;
    if !matches!(target.kind, ItemKind::Text { .. }) {
        return err(format!("item {} is a {}; font family and weight are for text labels", style.item, target.kind.label()));
    }
    let target = doc.item_mut(style.item).expect("checked");
    let typeface = target.typeface.get_or_insert_with(Default::default);
    if let Some(family) = family {
        typeface.family = family;
    }
    if let Some(weight) = weight {
        typeface.weight = weight;
    }
    Ok(())
}

fn board_create(ws: &mut Workspace, c: &BoardCreate) -> Result<Outcome, CommandError> {
    let parent = doc(ws, c.parent)?;
    if let Some(w) = c.wall {
        wall_id(parent, w)?;
    }
    let at = c.at.unwrap_or_else(|| free_spot(parent) + BOARD_CARD_SIZE * 0.5);
    let default_name = match c.kind {
        BoardKind::Board => "Untitled board",
        BoardKind::Folder => return err("folders are not created any more: a folder does the same as a board; create a board"),
        BoardKind::Design => "Untitled design space",
        BoardKind::Pages => return err("documents live in a project's hidden board; use project_page_create"),
    };
    let name = non_empty(&c.name, default_name);
    let Some(id) = ws.add_child(c.parent, name, c.kind, at) else { return err(format!("board {} does not exist", c.parent)) };
    let doc = doc_mut(ws, c.parent)?;
    let card = doc.items.iter().find(|i| i.kind == (ItemKind::BoardRef { board: id })).map(|i| i.id);
    if let (Some(w), Some(card)) = (c.wall, card) {
        let n = wall::children(doc, w).len();
        wall::insert(doc, w, card, c.index.unwrap_or(n).min(n));
    }
    Ok(Outcome { boards: vec![id], items: card.into_iter().collect(), ..Default::default() })
}

fn item_update(doc: &mut Document, c: &ItemUpdate) -> Result<Outcome, CommandError> {
    let it = doc.item_mut(c.item).ok_or_else(|| CommandError(format!("item {} does not exist on board {}", c.item, c.board)))?;
    let label = it.kind.label();
    let bad = |field: &str| CommandError(format!("a {label} has no `{field}`"));
    // Validate first so an error changes nothing.
    match &it.kind {
        ItemKind::Note { .. } if c.title.is_some() || c.body.is_some() => return Err(bad("title/body")),
        ItemKind::Text { .. } | ItemKind::Note { .. } => {}
        _ if c.text.is_some() => return Err(bad("text")),
        _ => {}
    }
    let has_title = matches!(it.kind, ItemKind::Wall { .. } | ItemKind::Scene { .. } | ItemKind::FreeWall(_) | ItemKind::Zone(_));
    if c.title.is_some() && !has_title {
        return Err(bad("title"));
    }
    if c.body.is_some() && !matches!(it.kind, ItemKind::Scene { .. }) {
        return Err(bad("body"));
    }
    if c.font_size.is_some() && !matches!(it.kind, ItemKind::Text { .. } | ItemKind::Note { .. }) {
        return Err(bad("font_size"));
    }
    if let (ItemKind::Note { .. }, Some(size)) = (&it.kind, c.font_size) {
        check_note_font_size(size)?;
    }
    if c.radius.is_some() && !matches!(it.kind, ItemKind::Rect { .. }) {
        return Err(bad("radius"));
    }
    if c.closed.is_some() && !matches!(it.kind, ItemKind::Path { .. }) {
        return Err(bad("closed"));
    }
    let is_shape = matches!(it.kind, ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Polygon(_));
    if c.shape.is_some() && !is_shape {
        return Err(bad("shape"));
    }
    let origin = match &c.origin {
        Some(Some(origin)) => Some(Some(origin.checked()?)),
        Some(None) => Some(None),
        None => None,
    };
    patch::set(&mut it.origin, &origin);
    if let Some(n) = &c.name {
        it.name = n.clone();
    }
    patch::set(&mut it.caption, &c.caption);
    match &mut it.kind {
        ItemKind::Note { text } | ItemKind::Text { text, .. } if c.text.is_some() => *text = c.text.clone().expect("checked"),
        _ => {}
    }
    match &mut it.kind {
        ItemKind::Wall { title } | ItemKind::Scene { title, .. } if c.title.is_some() => *title = c.title.clone().expect("checked"),
        _ => {}
    }
    if let (ItemKind::FreeWall(kinds::FreeWall { title, .. }) | ItemKind::Zone(kinds::Zone { title, .. }), Some(new_title)) =
        (&mut it.kind, &c.title)
    {
        *title = new_title.clone();
    }
    if let (ItemKind::Note { .. }, Some(size)) = (&it.kind, c.font_size) {
        it.font_size = if (size - NOTE_FONT_SIZE).abs() < NOTE_FONT_SIZE_TOLERANCE { None } else { Some(size) };
    }
    match &mut it.kind {
        ItemKind::Scene { body, .. } if c.body.is_some() => *body = c.body.clone().expect("checked"),
        ItemKind::Text { font_size, .. } if c.font_size.is_some() => *font_size = c.font_size.expect("checked").clamp(4.0, 1000.0),
        ItemKind::Rect { radius } if c.radius.is_some() => *radius = c.radius.expect("checked").max(0.0),
        ItemKind::Path { closed, .. } if c.closed.is_some() => *closed = c.closed.expect("checked"),
        _ => {}
    }
    if let Some(shape) = c.shape
        && ShapeKind::of(&it.kind) != Some(shape)
    {
        it.kind = shape.item_kind();
        // Per-corner radii belong to the rectangle that had them.
        it.corners = None;
    }
    if c.radius.is_some() {
        // One radius for the whole rectangle replaces the four corners.
        it.corners = None;
    }
    Ok(Outcome::default())
}

// ------------------------------------------------------------------ helpers

/// A note's text size within [`MIN_NOTE_FONT_SIZE`]–[`MAX_NOTE_FONT_SIZE`]. A refusal says the range, so an agent
/// that sent 200 learns it and doesn't get 96 silently.
fn check_note_font_size(size: f32) -> Result<(), CommandError> {
    if size.is_finite() && (MIN_NOTE_FONT_SIZE..=MAX_NOTE_FONT_SIZE).contains(&size) {
        return Ok(());
    }
    Err(CommandError(format!("a note's text size is {MIN_NOTE_FONT_SIZE}–{MAX_NOTE_FONT_SIZE}, not {size}")))
}

/// Default size of a new item of this kind.
pub fn default_size(kind: &ItemKind) -> V2 {
    match kind {
        ItemKind::Note { .. } => v2(220.0, 120.0),
        ItemKind::Scene { .. } => v2(240.0, 140.0),
        ItemKind::Text { .. } => v2(60.0, 30.0),
        ItemKind::Wall { .. } => v2(wall::DEFAULT_WIDTH, wall::EMPTY_HEIGHT),
        ItemKind::Media { .. } => v2(280.0, 210.0),
        ItemKind::BoardRef { .. } => BOARD_CARD_SIZE,
        ItemKind::BoardShortcut { .. } => BOARD_CARD_SIZE,
        ItemKind::Rect { .. } | ItemKind::Ellipse | ItemKind::Path { .. } | ItemKind::Polygon(_) => v2(120.0, 120.0),
        // ponytail: sizes of the new kinds are the lead's guesses on the 4 px grid; phase 2 tunes them.
        ItemKind::Page(_) => v2(240.0, 160.0),
        ItemKind::Bookmark(_) => v2(280.0, 240.0),
        ItemKind::Map(_) => v2(280.0, 200.0),
        ItemKind::File(_) => v2(240.0, 72.0),
        ItemKind::ImageStack(_) => v2(280.0, 210.0),
        ItemKind::Swatch(_) => v2(160.0, 200.0),
        ItemKind::Font(_) => v2(280.0, 160.0),
        ItemKind::Todo(_) => v2(260.0, 160.0),
        ItemKind::Table(_) => v2(480.0, 240.0),
        ItemKind::Kanban(_) => v2(720.0, 400.0),
        ItemKind::Ticket(_) => kinds::kanban::TICKET_CARD_SIZE,
        ItemKind::Drawing(_) => v2(120.0, 120.0),
        ItemKind::Comment(_) => v2(280.0, 160.0),
        ItemKind::Audio(_) => v2(280.0, 96.0),
        ItemKind::GuideStep(_) => kinds::guide::STEP_SIZE,
        ItemKind::Frame(_) => kinds::frame::DEFAULT_SIZE,
        ItemKind::FreeWall(_) => kinds::free_wall::DEFAULT_SIZE,
        ItemKind::Zone(_) => v2(960.0, 540.0),
        ItemKind::Group(_) => v2(1.0, 1.0),
        ItemKind::Icon(_) => v2(kinds::icon::DEFAULT_SIZE, kinds::icon::DEFAULT_SIZE),
        ItemKind::FramePreview(_) => v2(kinds::frame_preview::CARD_WIDTH, kinds::frame_preview::CARD_WIDTH * 0.75),
    }
}

/// Top-left corner of free space: `FREE_SPOT_GAP` right of the top-level content, top-aligned.
pub fn free_spot(doc: &Document) -> V2 {
    let mut bb: Option<(V2, V2)> = None;
    for it in doc.items.iter().filter(|i| i.parent.is_none()) {
        let a = it.transform.aabb();
        bb = Some(match bb {
            None => (a.min, a.max),
            Some((lo, hi)) => (lo.min(a.min), hi.max(a.max)),
        });
    }
    match bb {
        Some((lo, hi)) => v2(hi.x + FREE_SPOT_GAP, lo.y),
        None => V2::ZERO,
    }
}

fn non_empty<'a>(s: &'a str, fallback: &'a str) -> &'a str {
    let t = s.trim();
    if t.is_empty() { fallback } else { t }
}

fn board(ws: &Workspace, id: BoardId) -> Result<&crate::workspace::Board, CommandError> {
    ws.board(id).ok_or_else(|| CommandError(format!("board {id} does not exist")))
}

fn doc(ws: &Workspace, id: BoardId) -> Result<&Document, CommandError> {
    board(ws, id).map(|b| &b.doc)
}

fn doc_mut(ws: &mut Workspace, id: BoardId) -> Result<&mut Document, CommandError> {
    ws.board_mut(id).map(|b| &mut b.doc).ok_or_else(|| CommandError(format!("board {id} does not exist")))
}

fn item(doc: &Document, id: Id) -> Result<&crate::model::Item, CommandError> {
    doc.item(id).ok_or_else(|| CommandError(format!("item {id} does not exist on this board")))
}

fn wall_id(doc: &Document, id: Id) -> Result<(), CommandError> {
    if wall::is_wall(doc, id) { Ok(()) } else { err(format!("item {id} is not a wall")) }
}

// ------------------------------------------------------------------ links, references, stamps

fn line_create(doc: &mut Document, create: &LineCreate) -> Result<Outcome, CommandError> {
    for end in [&create.from, &create.to] {
        check_endpoint(doc, end)?;
    }
    if let (Some(from), Some(to)) = (create.from.item_id(), create.to.item_id())
        && from == to
    {
        return err("a line needs two different items, or a free point");
    }
    let id = doc.next_id;
    doc.next_id += 1;
    let mut link = Link::new(id, create.from, create.to);
    link.label = create.label.clone().unwrap_or_default();
    doc.links.push(link);
    Ok(Outcome { links: vec![id], ..Default::default() })
}

fn check_endpoint(doc: &Document, end: &Endpoint) -> Result<(), CommandError> {
    match end {
        Endpoint::Item { item: id, .. } => item(doc, *id).map(drop),
        Endpoint::Point { point } if point.x.is_finite() && point.y.is_finite() => Ok(()),
        Endpoint::Point { .. } => err("a line's points must be finite"),
    }
}

fn link_style(doc: &mut Document, style: &LinkStyle) -> Result<Outcome, CommandError> {
    if let Some(width) = style.width
        && !(MIN_LINK_WIDTH..=MAX_LINK_WIDTH).contains(&width)
    {
        return err(format!("a link width must be {MIN_LINK_WIDTH}–{MAX_LINK_WIDTH}"));
    }
    let all_points = style.waypoints.iter().flatten().chain(&style.from_point).chain(&style.to_point);
    if !all_points.into_iter().all(|p| p.x.is_finite() && p.y.is_finite()) {
        return err("link points must be finite");
    }
    let Some(link) = doc.links.iter_mut().find(|l| l.id == style.link) else {
        return err(format!("link {} does not exist", style.link));
    };
    // Check both ends before changing anything.
    let mut from = link.from;
    let mut to = link.to;
    set_end(&mut from, style.from_anchor, style.from_point, "start")?;
    set_end(&mut to, style.to_anchor, style.to_point, "end")?;
    link.from = from;
    link.to = to;
    patch::set(&mut link.style, &style.style);
    patch::set(&mut link.routing, &style.routing);
    patch::set(&mut link.width, &style.width);
    patch::set(&mut link.color, &style.color);
    patch::set(&mut link.start_head, &style.start_head);
    patch::set(&mut link.end_head, &style.end_head);
    patch::set(&mut link.waypoints, &style.waypoints);
    Ok(Outcome::default())
}

/// Changes an anchor (item end) or a point (free end); the other kind of change is refused.
fn set_end(
    end: &mut Endpoint,
    new_anchor: Option<Anchor>,
    new_point: Option<V2>,
    which: &str,
) -> Result<(), CommandError> {
    match end {
        Endpoint::Item { anchor, .. } => {
            if new_point.is_some() {
                return err(format!("the link's {which} is on an item; it has no free point to move"));
            }
            patch::set(anchor, &new_anchor);
        }
        Endpoint::Point { point } => {
            if new_anchor.is_some() {
                return err(format!("the link's {which} is a free point; it has no anchor"));
            }
            patch::set(point, &new_point);
        }
    }
    Ok(())
}

/// `items` plus the drawings stuck to them, which are deleted with them (DR4.7, DR5.17.5).
pub(crate) fn with_attached_drawings(doc: &Document, items: &[Id]) -> Vec<Id> {
    let doomed: HashSet<Id> = items.iter().copied().collect();
    let mut all = items.to_vec();
    for item in &doc.items {
        if let ItemKind::Drawing(drawing) = &item.kind
            && drawing.attached_to.is_some_and(|target| doomed.contains(&target))
            && !doomed.contains(&item.id)
        {
            all.push(item.id);
        }
    }
    all
}

/// Writes `stamp` on what `cmd` created (`created` and `edited`) and changed (`edited`), and as the
/// last change of its board and that board's project.
fn stamp_changes(ws: &mut Workspace, cmd: &Command, outcome: &Outcome, stamp: &Stamp) {
    // Restored boards keep who created them; `trash::apply` stamps where they landed. A new document may reuse its
    // project's documents board, which `project_pages::create` stamps itself when it makes it.
    let keeps_board_stamps = matches!(cmd, Command::Trash(_) | Command::Project(ProjectCommand::PageCreate(_)));
    for board in outcome.boards.iter().filter(|_| !keeps_board_stamps) {
        if let Some(created) = ws.board_mut(*board) {
            created.created = Some(stamp.clone());
            created.changed = Some(stamp.clone());
        }
    }
    let Some(board) = cmd.board() else { return };
    let project = ws.project_of(board);
    let created: HashSet<Id> =
        if cmd.creates_outcome_items() { outcome.items.iter().copied().collect() } else { HashSet::new() };
    let edited: HashSet<Id> = cmd.edited_items().into_iter().collect();
    if let Some(doc) = ws.board_mut(board).map(|b| &mut b.doc)
        && !(created.is_empty() && edited.is_empty())
    {
        for item in &mut doc.items {
            if created.contains(&item.id) {
                item.created = Some(stamp.clone());
            }
            if created.contains(&item.id) || edited.contains(&item.id) {
                item.edited = Some(stamp.clone());
            }
        }
    }
    for changed in [board, project] {
        if let Some(changed) = ws.board_mut(changed) {
            changed.changed = Some(stamp.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws() -> (Workspace, BoardId) {
        let mut ws = Workspace::default();
        let p = ws.add_project("P");
        (ws, p)
    }

    fn user() -> Stamp {
        Stamp::new(crate::author::Author::User, 1_000)
    }

    fn apply_as_user(ws: &mut Workspace, cmd: &Command) -> Result<Outcome, CommandError> {
        apply(ws, cmd, &user())
    }

    fn run(ws: &mut Workspace, c: Command) -> Outcome {
        apply_as_user(ws, &c).unwrap_or_else(|e| panic!("{c:?}: {e}"))
    }

    #[test]
    fn json_shape_is_tagged() {
        let c = Command::BoardRename(BoardRename { board: 3, name: "X".into() });
        let j = serde_json::to_value(&c).unwrap();
        assert_eq!(j["type"], "board_rename");
        assert_eq!(serde_json::from_value::<Command>(j).unwrap(), c);
    }

    #[test]
    fn area_commands_are_tagged_by_type_and_op_and_keep_their_tool_names() {
        let update = project_info::ProjectUpdate { project: 3, ..Default::default() };
        let json = serde_json::to_value(Command::Project(ProjectCommand::Update(update))).unwrap();
        assert_eq!((&json["type"], &json["op"]), (&"project".into(), &"update".into()), "project_update");
        let lock = items::ItemsLock { board: 3, items: vec![1], is_locked: true };
        let cmd = Command::Items(ItemsCommand::Lock(lock));
        let json = serde_json::to_value(&cmd).unwrap();
        assert_eq!((&json["type"], &json["op"]), (&"items".into(), &"lock".into()), "items_lock");
        assert_eq!(serde_json::from_value::<Command>(json).unwrap(), cmd);
    }

    #[test]
    fn boards_create_rename_move_delete() {
        let (mut w, p) = ws();
        let a = run(&mut w, Command::BoardCreate(BoardCreate { parent: p, name: "A".into(), kind: BoardKind::Board, at: None, wall: None, index: None }));
        let a_id = a.boards[0];
        assert_eq!(a.items.len(), 1, "card on the parent");
        let f = run(&mut w, Command::BoardCreate(BoardCreate { parent: a_id, name: "".into(), kind: BoardKind::Board, at: None, wall: None, index: None })).boards[0];
        assert_eq!(w.board(f).unwrap().name, "Untitled board");
        run(&mut w, Command::BoardRename(BoardRename { board: f, name: "Refs".into() }));
        assert!(apply_as_user(&mut w, &Command::BoardMove(BoardMove { board: a_id, parent: Some(f), at: None })).is_err(), "cycle refused");
        run(&mut w, Command::BoardMove(BoardMove { board: f, parent: Some(p), at: None }));
        assert_eq!(w.children(p).len(), 2);
        run(&mut w, Command::BoardDelete(BoardDelete { board: a_id }));
        assert!(w.board(a_id).is_none());
        assert!(apply_as_user(&mut w, &Command::BoardDelete(BoardDelete { board: 999 })).is_err());
    }

    #[test]
    fn a_folder_is_not_created_any_more_but_a_board_is() {
        let (mut w, p) = ws();
        let create = |kind| Command::BoardCreate(BoardCreate { parent: p, name: "Refs".into(), kind, at: None, wall: None, index: None });
        let error = apply_as_user(&mut w, &create(BoardKind::Folder)).unwrap_err();
        assert!(error.0.contains("folders are not created"), "{}", error.0);
        assert_eq!(w.children(p).len(), 0, "nothing was made");
        run(&mut w, create(BoardKind::Board));
        assert_eq!(w.children(p).len(), 1);
        // The wire form an agent would send is refused the same way.
        let json = serde_json::json!({ "type": "board_create", "parent": p, "name": "Refs", "kind": "Folder" });
        let folder: Command = serde_json::from_value(json).unwrap();
        assert!(apply_as_user(&mut w, &folder).is_err());
    }

    #[test]
    fn items_and_walls() {
        let (mut w, p) = ws();
        let wall = run(&mut w, Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::Wall { title: "Mood".into() }, pos: Some(V2::ZERO), size: None, name: None, wall: None, index: None })).items[0];
        let n1 = run(&mut w, Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::Note { text: "a".into() }, pos: None, size: None, name: None, wall: Some(wall), index: None })).items[0];
        let n2 = run(&mut w, Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::Note { text: "b".into() }, pos: None, size: None, name: None, wall: Some(wall), index: Some(0) })).items[0];
        let doc = &w.board(p).unwrap().doc;
        assert_eq!(wall::children(doc, wall), vec![n2, n1]);
        run(&mut w, Command::WallDetach(WallDetach { board: p, items: vec![n2] }));
        assert_eq!(wall::children(&w.board(p).unwrap().doc, wall), vec![n1]);
        run(&mut w, Command::ItemUpdate(ItemUpdate { board: p, item: n2, text: Some("hello".into()), ..Default::default() }));
        run(&mut w, Command::ItemUpdate(ItemUpdate { board: p, item: n2, caption: Some("x".into()), ..Default::default() }));
        assert_eq!(w.board(p).unwrap().doc.item(n2).unwrap().caption, "x", "every kind has a caption");
        assert!(apply_as_user(&mut w, &Command::ItemUpdate(ItemUpdate { board: p, item: n2, title: Some("x".into()), ..Default::default() })).is_err());
        run(&mut w, Command::ItemsMove(ItemsMove { board: p, moves: vec![ItemPos { item: n2, pos: v2(500.0, 10.0) }], time: 0.0, record: false }));
        assert_eq!(w.board(p).unwrap().doc.item(n2).unwrap().transform.pos, v2(500.0, 10.0));
        let dup = run(&mut w, Command::ItemsDuplicate(ItemsDuplicate { board: p, items: vec![n2], offset: None })).items;
        assert_eq!(dup.len(), 1);
        run(&mut w, Command::WallInsert(WallInsert { board: p, wall, items: vec![n2, dup[0]], index: Some(0) }));
        assert_eq!(wall::children(&w.board(p).unwrap().doc, wall), vec![n2, dup[0], n1]);
        run(&mut w, Command::ItemsDelete(ItemsDelete { board: p, items: vec![wall] }));
        assert!(w.board(p).unwrap().doc.items.iter().all(|i| i.parent.is_none()));
        assert!(apply_as_user(&mut w, &Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::BoardRef { board: p }, pos: None, size: None, name: None, wall: None, index: None })).is_err());
    }

    #[test]
    fn deleting_a_board_card_deletes_the_board_and_duplicate_skips_it() {
        let (mut w, p) = ws();
        let out = run(&mut w, Command::BoardCreate(BoardCreate { parent: p, name: "Child".into(), kind: BoardKind::Board, at: None, wall: None, index: None }));
        let (child, card) = (out.boards[0], out.items[0]);
        assert!(run(&mut w, Command::ItemsDuplicate(ItemsDuplicate { board: p, items: vec![card], offset: None })).items.is_empty());
        run(&mut w, Command::ItemUpdate(ItemUpdate { board: p, item: card, name: Some("Renamed".into()), ..Default::default() }));
        assert_eq!(w.board(child).unwrap().name, "Renamed");
        run(&mut w, Command::ItemsDelete(ItemsDelete { board: p, items: vec![card] }));
        assert!(w.board(child).is_none());
    }

    #[test]
    fn links_paths_style_order_keys() {
        let (mut w, p) = ws();
        let a = run(&mut w, Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::Ellipse, pos: Some(V2::ZERO), size: None, name: None, wall: None, index: None })).items[0];
        let b = run(&mut w, Command::PathCreate(PathCreate { board: p, points: vec![PathPoint { p: V2::ZERO, handle: V2::ZERO }, PathPoint { p: v2(10.0, 0.0), handle: V2::ZERO }], closed: false, name: None })).items[0];
        let l = run(&mut w, Command::LinkCreate(LinkCreate { board: p, from: a, to: b, label: Some("go".into()) })).links[0];
        assert!(apply_as_user(&mut w, &Command::LinkCreate(LinkCreate { board: p, from: a, to: b, label: None })).is_err(), "duplicate link");
        run(&mut w, Command::LinkUpdate(LinkUpdate { board: p, link: l, label: "went".into() }));
        run(&mut w, Command::ItemStyle(ItemStyle { board: p, item: a, fill: Some(Rgba::rgb(1, 2, 3)), ..Default::default() }));
        run(&mut w, Command::ItemsReorder(ItemsReorder { board: p, items: vec![b], to: Order::Back }));
        let doc = &w.board(p).unwrap().doc;
        assert_eq!(doc.items[0].id, b);
        assert_eq!(doc.item(a).unwrap().style.fill, Rgba::rgb(1, 2, 3));
        run(&mut w, Command::KeySet(KeySet { board: p, item: a, prop: Prop::X, time: 1.0, value: 5.0, ease: Some(Ease::Linear) }));
        assert!(w.board(p).unwrap().doc.timeline.is_animated(a));
        run(&mut w, Command::KeyRemove(KeyRemove { board: p, item: a, prop: Prop::X, time: 1.0 }));
        run(&mut w, Command::LinkDelete(LinkDelete { board: p, link: l }));
        assert!(w.board(p).unwrap().doc.links.is_empty());
    }

    #[test]
    fn transform_scales_content_only_when_asked() {
        let (mut w, p) = ws();
        let t = run(&mut w, Command::ItemCreate(ItemCreate { board: p, kind: ItemKind::Text { text: "Hi".into(), font_size: 20.0 }, pos: Some(V2::ZERO), size: Some(v2(40.0, 20.0)), name: None, wall: None, index: None })).items[0];
        run(&mut w, Command::ItemTransform(ItemTransform { board: p, item: t, size: Some(v2(80.0, 40.0)), ..Default::default() }));
        assert!(matches!(w.board(p).unwrap().doc.item(t).unwrap().kind, ItemKind::Text { font_size, .. } if font_size == 20.0));
        run(&mut w, Command::ItemTransform(ItemTransform { board: p, item: t, size: Some(v2(160.0, 80.0)), scale_content: true, ..Default::default() }));
        assert!(matches!(w.board(p).unwrap().doc.item(t).unwrap().kind, ItemKind::Text { font_size, .. } if font_size == 40.0));
    }

    #[test]
    fn transform_moves_one_coordinate_and_writes_no_key_for_the_other() {
        let (mut w, p) = ws();
        let create = ItemCreate { board: p, kind: ItemKind::Ellipse, pos: Some(v2(10.0, 20.0)), size: None, name: None, wall: None, index: None };
        let a = run(&mut w, Command::ItemCreate(create)).items[0];
        // Only y is animated, so a write to y at another time would add a key to its track.
        run(&mut w, Command::KeySet(KeySet { board: p, item: a, prop: Prop::Y, time: 0.0, value: 20.0, ease: None }));
        run(&mut w, Command::ItemTransform(ItemTransform { board: p, item: a, x: Some(50.0), time: 1.0, ..Default::default() }));
        let doc = &w.board(p).unwrap().doc;
        assert_eq!(doc.item(a).unwrap().transform.pos.x, 50.0);
        assert_eq!(doc.timeline.track(a, Prop::Y).unwrap().keys.len(), 1, "no key for the coordinate that wasn't edited");
        // A `pos` carries both coordinates, so it still keys y.
        run(&mut w, Command::ItemTransform(ItemTransform { board: p, item: a, pos: Some(v2(60.0, 20.0)), time: 1.0, ..Default::default() }));
        assert_eq!(w.board(p).unwrap().doc.timeline.track(a, Prop::Y).unwrap().keys.len(), 2);
    }

    #[test]
    fn transform_x_and_y_win_over_the_same_coordinate_of_pos() {
        let (mut w, p) = ws();
        let create = ItemCreate { board: p, kind: ItemKind::Ellipse, pos: Some(V2::ZERO), size: None, name: None, wall: None, index: None };
        let a = run(&mut w, Command::ItemCreate(create)).items[0];
        let x_over_pos = ItemTransform { board: p, item: a, pos: Some(v2(1.0, 2.0)), x: Some(9.0), ..Default::default() };
        run(&mut w, Command::ItemTransform(x_over_pos));
        assert_eq!(w.board(p).unwrap().doc.item(a).unwrap().transform.pos, v2(9.0, 2.0));
        let y_over_pos = ItemTransform { board: p, item: a, pos: Some(v2(1.0, 2.0)), y: Some(7.0), ..Default::default() };
        run(&mut w, Command::ItemTransform(y_over_pos));
        assert_eq!(w.board(p).unwrap().doc.item(a).unwrap().transform.pos, v2(1.0, 7.0));
        let not_a_number = ItemTransform { board: p, item: a, x: Some(f32::NAN), ..Default::default() };
        run(&mut w, Command::ItemTransform(not_a_number));
        assert_eq!(w.board(p).unwrap().doc.item(a).unwrap().transform.pos, v2(1.0, 7.0), "a coordinate that isn't a number is ignored");
    }

    #[test]
    fn a_locked_item_refuses_a_move_of_one_coordinate() {
        use crate::items::{ItemsCommand, ItemsLock};
        let (mut w, p) = ws();
        let create = ItemCreate { board: p, kind: ItemKind::Ellipse, pos: Some(V2::ZERO), size: None, name: None, wall: None, index: None };
        let a = run(&mut w, Command::ItemCreate(create)).items[0];
        run(&mut w, Command::Items(ItemsCommand::Lock(ItemsLock { board: p, items: vec![a], is_locked: true })));
        for (x, y) in [(Some(5.0), None), (None, Some(5.0))] {
            let move_one = ItemTransform { board: p, item: a, x, y, ..Default::default() };
            let error = apply_as_user(&mut w, &Command::ItemTransform(move_one)).unwrap_err();
            assert!(error.0.contains("locked"), "{error}");
        }
        assert_eq!(w.board(p).unwrap().doc.item(a).unwrap().transform.pos, V2::ZERO);
    }

    #[test]
    fn item_create_refuses_a_position_that_is_not_a_finite_number() {
        let (mut w, p) = ws();
        for pos in [v2(f32::NAN, 0.0), v2(0.0, f32::INFINITY), v2(f32::NEG_INFINITY, f32::NAN)] {
            let create = ItemCreate { board: p, kind: ItemKind::Ellipse, pos: Some(pos), size: None, name: None, wall: None, index: None };
            let error = apply_as_user(&mut w, &Command::ItemCreate(create)).unwrap_err();
            assert!(error.0.contains("pos must be finite"), "{error}");
        }
        assert!(w.board(p).unwrap().doc.items.is_empty());
    }

    #[test]
    fn item_create_refuses_an_asset_that_is_a_path() {
        let (mut ws, board) = ws();
        let create = |kind| {
            Command::ItemCreate(ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None })
        };
        let media = |asset: &str| ItemKind::Media { asset: asset.into(), media: crate::MediaKind::Image };
        let error = apply_as_user(&mut ws, &create(media("../../workspace.json"))).unwrap_err();
        assert!(error.0.contains("not an asset id"), "{error}");
        let file = crate::kinds::Attachment { asset: Some("/etc/passwd".into()), ..Default::default() };
        assert!(apply_as_user(&mut ws, &create(ItemKind::File(file))).is_err());
        apply_as_user(&mut ws, &create(media("ab12.png"))).unwrap();
    }

    #[test]
    fn a_shape_turns_into_another_shape_and_keeps_its_style() {
        let (mut w, p) = ws();
        let create = |kind| Command::ItemCreate(ItemCreate { board: p, kind, pos: Some(V2::ZERO), size: None, name: None, wall: None, index: None });
        let shape = run(&mut w, create(ItemKind::Rect { radius: 8.0 })).items[0];
        let note = run(&mut w, create(ItemKind::Note { text: "a".into() })).items[0];
        let fill = w.board(p).unwrap().doc.item(shape).unwrap().style.fill;
        let turn = |item, shape| Command::ItemUpdate(ItemUpdate { board: p, item, shape: Some(shape), ..Default::default() });
        run(&mut w, turn(shape, ShapeKind::Star));
        let item = w.board(p).unwrap().doc.item(shape).unwrap();
        assert_eq!(ShapeKind::of(&item.kind), Some(ShapeKind::Star));
        assert_eq!(item.style.fill, fill, "the style stays");
        run(&mut w, turn(shape, ShapeKind::Ellipse));
        assert_eq!(w.board(p).unwrap().doc.item(shape).unwrap().kind, ItemKind::Ellipse);
        assert!(apply_as_user(&mut w, &turn(note, ShapeKind::Triangle)).is_err(), "a note is not a shape");
    }
}
