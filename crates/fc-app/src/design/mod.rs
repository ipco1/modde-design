//! Design mode (DR5.21, spec Requirement 6): a design space is a board of `BoardKind::Design`. Opening one puts the
//! app in Design: the top bar's mode switcher shows Design with "Back to Draft", the left panel lists the layers
//! (`layers.rs`) instead of the projects, the right panel shows the design properties (`inspector/design.rs`) and
//! the toolbar is the Design toolbar (`toolbar::DESIGN_BAR`). It is the same canvas: the mode is only which board is
//! open, so there is no mode state to keep in step with navigation.
//!
//! Frames (`fc_core::kinds::frame`) hold what is drawn over them. `frames.rs` caches who is inside which frame per
//! board revision, for the paint loop (clipping, hidden frames) and the layers panel. `empty.rs` is the empty space's
//! frame presets (kit G-01); `export.rs` the SVG export actions.
//!
//! Everything here changes the model only through Commands (`app.dispatch`).

pub mod assets;
pub mod empty;
pub mod export;
pub mod flyouts;
pub mod font_picker;
pub mod frames;
pub mod groups;
pub mod layers;
pub mod overlay;
pub mod rulers;
pub mod typefaces;
pub mod vector_edit;
#[cfg(test)]
mod canvas_tests;

use crate::app::FrankApp;
use crate::canvas;
use crate::shortcuts::{Binding, Keys, Scope};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use fc_core::auto_layout::{LayoutCommand, LayoutSet, LayoutWrap};
use crate::tool::Tool;
use fc_core::command::{self, ItemStyle, PathCreate};
use fc_core::kinds::frame::FramePreset;
use fc_core::{BoardId, BoardKind, Command, Id, ItemKind, PathPoint, Rgba, V2, Workspace};

/// A line shorter than this is a slip of the mouse, not a line (world units).
const MIN_LINE_LENGTH: f32 = 2.0;
/// How a new line looks: the kit's `text/primary` grey, 2 units wide.
// ponytail: the kit has no default line style for Design; dark grey 2 px is the lead's choice.
const LINE_COLOR: Rgba = Rgba::rgb(24, 24, 27);
const LINE_WIDTH: f32 = 2.0;
/// Gap between a frame made from a preset and the content beside it (world units).
const PRESET_GAP: f32 = 80.0;

/// Design's keys, Figma's and Pencil's: Shift+A adds auto layout, Ctrl+Shift+K places an image or video.
pub const BINDINGS: &[Binding] = &[
    Binding {
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::A)]),
        scope: Scope::Canvas,
        run: add_auto_layout,
    },
    Binding {
        keys: Keys::Consume(&[crate::shortcuts::command_shift(Key::K)]),
        scope: Scope::Canvas,
        run: place_image,
    },
];

/// Ctrl+Shift+K in a design space: the upload picker, as the Shapes group's "Image or video".
fn place_image(app: &mut FrankApp) {
    if is_design_board(app) {
        crate::import::open_file_dialog(app);
    }
}

/// Shift+A in a design space: one selected frame without auto layout gets it; any other selection is wrapped in a
/// new frame with auto layout (`layout_wrap`), which is then selected.
pub fn add_auto_layout(app: &mut FrankApp) {
    if !is_design_board(app) || app.sel.items.is_empty() {
        return;
    }
    if let Some(id) = app.sel.single()
        && let Some(ItemKind::Frame(frame)) = app.doc.item(id).map(|item| &item.kind)
    {
        if frame.layout.is_none() {
            let set = LayoutSet { board: app.current, item: id, ..Default::default() };
            canvas::emit(app, Command::Layout(LayoutCommand::Set(set)));
        }
        return;
    }
    let items = app.sel.items.clone();
    let wrap = LayoutWrap { board: app.current, items, direction: None };
    let Ok(outcome) = app.dispatch(Command::Layout(LayoutCommand::Wrap(wrap))) else { return };
    if let Some(&frame) = outcome.items.first() {
        app.sel.set(frame);
    }
}

/// Design mode's UI state (`FrankApp::design_ui`).
#[derive(Default)]
pub struct DesignState {
    pub frames: frames::FrameCache,
    pub layers: layers::LayersState,
    pub rulers: rulers::RulerState,
    pub assets: assets::AssetsState,
    /// The left panel's tab: the layers or the assets.
    pub left_tab: LeftTab,
    /// The group a double-click went into: clicks pick its members (`groups.rs`).
    pub entered_group: Option<Id>,
    pub masks: groups::MaskCache,
    /// The path whose points are being edited (`vector_edit.rs`).
    pub vector_edit: Option<vector_edit::VectorEditState>,
}

/// The tabs of a design space's left panel (kit G-02).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LeftTab {
    #[default]
    Layers,
    Assets,
}

/// What Design draws and takes over a design space's canvas each frame, after the cards: the auto layout,
/// measurement and pixel grid overlays, the rulers and guides, and assets dropped from the Assets tab.
pub fn canvas_layer(app: &mut FrankApp, ui: &mut egui::Ui, painter: &egui::Painter, rect: egui::Rect) {
    if !is_design_board(app) {
        return;
    }
    overlay::paint(app, ui, painter, rect);
    rulers::show(app, ui, rect);
    assets::accept_drop(app, ui, rect);
}

/// Whether resizing a text label sets its box (auto height, fixed) instead of scaling its font (auto width).
pub fn text_resizes_its_box(item: &fc_core::Item) -> bool {
    let resize = item.typeface.as_ref().map(|typeface| typeface.typography.resize).unwrap_or_default();
    matches!(item.kind, ItemKind::Text { .. }) && resize != fc_core::typography::TextResize::AutoWidth
}

/// Whether the open board is a design space.
pub fn is_design_board(app: &FrankApp) -> bool {
    is_design_space(&app.ws, app.current)
}

/// Whether `board` is a design space.
pub fn is_design_space(ws: &Workspace, board: BoardId) -> bool {
    ws.board(board).is_some_and(|found| found.kind == BoardKind::Design)
}

/// Whether the toolbar of the open board offers `tool`, so its key picks it: Design keeps its own tools, Draft
/// leaves Design's out.
pub fn offers_tool(app: &FrankApp, tool: Tool) -> bool {
    if !is_design_board(app) {
        return !tool.is_design_only();
    }
    matches!(
        tool,
        Tool::Select
            | Tool::Hand
            | Tool::Frame
            | Tool::Rect
            | Tool::Ellipse
            | Tool::Polygon
            | Tool::Star
            | Tool::Line
            | Tool::Pen
            | Tool::Text
    )
}

/// The Draft board a design space returns to ("Back to Draft"): the nearest board above it that isn't a design
/// space. `None` on a Draft board.
pub fn draft_board(app: &FrankApp) -> Option<BoardId> {
    if !is_design_board(app) {
        return None;
    }
    let mut board = app.ws.board(app.current)?.parent?;
    while is_design_space(&app.ws, board) {
        board = app.ws.board(board)?.parent?;
    }
    Some(board)
}

/// "Back to Draft": opens the board the design space lives on.
pub fn back_to_draft(app: &mut FrankApp) {
    if let Some(board) = draft_board(app) {
        app.set_tool(Tool::Select);
        app.open_board(board);
    }
}

/// The first design space on the open Draft board, which the mode switcher's Design opens.
pub fn design_space_here(app: &FrankApp) -> Option<BoardId> {
    app.doc.items.iter().find_map(|item| match item.kind {
        ItemKind::BoardRef { board } if is_design_space(&app.ws, board) => Some(board),
        _ => None,
    })
}

/// Opens a design space, starting on the Move tool.
pub fn open_design_space(app: &mut FrankApp, board: BoardId) {
    app.set_tool(Tool::Select);
    app.open_board(board);
}

/// Creates the Line tool's line from `start` to `end` as a two-point pen path, and selects it.
pub fn create_line(app: &mut FrankApp, start: V2, end: V2) {
    app.tool = Tool::Select;
    if (end - start).length() < MIN_LINE_LENGTH {
        return;
    }
    let corner = |p: V2| PathPoint { p, handle: V2::ZERO };
    let points = vec![corner(start), corner(end)];
    let create = PathCreate { board: app.current, points, closed: false, name: Some("Line".into()) };
    let Ok(outcome) = app.dispatch(Command::PathCreate(create)) else { return };
    let Some(&line) = outcome.items.first() else { return };
    let style = ItemStyle {
        board: app.current,
        item: line,
        stroke: Some(LINE_COLOR),
        stroke_width: Some(LINE_WIDTH),
        ..Default::default()
    };
    canvas::emit(app, Command::ItemStyle(style));
    app.sel.set(line);
}

/// Adds a frame of a preset's size right of the board's content (or at the centre of an empty board), selects it
/// and brings it into view.
pub fn add_preset_frame(app: &mut FrankApp, preset: &FramePreset) {
    let pos = preset_position(app, preset.size);
    let create = command::ItemCreate {
        board: app.current,
        kind: ItemKind::Frame(Default::default()),
        pos: Some(pos),
        size: Some(preset.size),
        name: Some(preset.name.to_owned()),
        wall: None,
        index: None,
    };
    let Ok(outcome) = app.dispatch(Command::ItemCreate(create)) else { return };
    let Some(&frame) = outcome.items.first() else { return };
    app.set_tool(Tool::Select);
    app.sel.set(frame);
    app.canvas.view.fit_selection_requested = true;
}

/// Where a new preset frame goes: its top edge level with the content's, `PRESET_GAP` right of it.
fn preset_position(app: &FrankApp, size: V2) -> V2 {
    let bounds = app.doc.items.iter().map(|item| item.transform.aabb()).reduce(|all, bounds| fc_core::Aabb {
        min: all.min.min(bounds.min),
        max: all.max.max(bounds.max),
    });
    match bounds {
        Some(bounds) => fc_core::v2(bounds.max.x + PRESET_GAP + size.x * 0.5, bounds.min.y + size.y * 0.5),
        None => V2::ZERO,
    }
}

/// After a move in a design space: items dropped inside a frame that is drawn over them come to the front, so
/// they show over the frame and belong to it (`kinds/frame.rs`). Elsewhere, moved items keep their layer.
pub fn lift_into_frames(app: &mut FrankApp, moved: &[Id]) {
    if !is_design_board(app) {
        return;
    }
    // A moved group brings its members, so they stay over it.
    let with_members: Vec<Id> = moved
        .iter()
        .flat_map(|id| std::iter::once(*id).chain(fc_core::kinds::group::descendants(&app.doc, *id)))
        .collect();
    let moved = with_members.as_slice();
    let parents_before = fc_core::kinds::frame::parents(&app.doc);
    let index_of = |id: Id| app.doc.items.iter().position(|item| item.id == id);
    let mut lifted = Vec::new();
    for id in moved {
        let Some(item) = app.doc.item(*id) else { continue };
        let bounds = item.transform.aabb();
        let center = (bounds.min + bounds.max) * 0.5;
        let item_index = index_of(*id);
        let covering_frame = app.doc.items.iter().enumerate().any(|(index, frame)| {
            fc_core::kinds::frame::is_frame(&frame.kind)
                && frame.id != *id
                && item_index.is_some_and(|item_index| index > item_index)
                && frame.transform.aabb().contains(center)
                && !fc_core::kinds::frame::is_inside(&parents_before, frame.id, *id)
        });
        if covering_frame {
            lifted.push(*id);
        }
    }
    if lifted.is_empty() {
        return;
    }
    let reorder = command::ItemsReorder { board: app.current, items: lifted, to: command::Order::Front };
    canvas::emit(app, Command::ItemsReorder(reorder));
}
