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

pub mod actions;
pub mod assets;
pub mod component_actions;
pub mod component_picker;
pub mod component_set;
pub mod component_property_popover;
pub mod components;
pub mod check_panel;
pub mod code_export;
pub mod export_assets;
pub mod export_presets;
pub mod color;
pub mod empty;
pub mod export;
pub mod file_notes;
pub mod figma_keys;
pub mod flow;
pub mod flyouts;
pub mod font_picker;
pub mod frames;
pub mod groups;
pub mod guides;
pub mod handles;
pub mod hover;
pub mod icon_picker;
pub mod import_layers;
pub mod keys;
pub mod layers;
pub mod layout_guides;
pub mod missing_fonts;
pub mod overlay;
pub mod pick;
pub(crate) mod pixel_preview;
pub mod rotate_cursor;
pub mod rulers;
pub(crate) mod scale;
pub mod space_list;
pub mod styles;
pub mod text_tool;
pub mod tree;
pub mod variables;
pub mod typefaces;
pub mod draw_bar;
pub mod vector_bar;
pub mod vector_edit;
#[cfg(test)]
mod canvas_handles_tests;
#[cfg(test)]
mod component_ui_tests;
#[cfg(test)]
mod canvas_tests;
#[cfg(test)]
mod text_tests;
#[cfg(test)]
mod glass_bench;
#[cfg(test)]
mod layer_fx_tests;
#[cfg(test)]
mod paint_panel_tests;
#[cfg(test)]
mod styles_tests;
#[cfg(test)]
mod figma_keys_tests;
#[cfg(test)]
mod flow_tests;
#[cfg(test)]
mod ux_tests;
#[cfg(test)]
mod corner_tests;
#[cfg(test)]
mod enter_tests;
#[cfg(test)]
mod bench;

use crate::app::FrankApp;
use crate::canvas;
use crate::shortcuts::{Binding, Group, Keys, Scope};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};
use fc_core::auto_layout::{LayoutCommand, LayoutSet, LayoutWrap};
use crate::tool::Tool;
use fc_core::command::{ItemStyle, PathCreate};
use fc_core::kinds::frame::FramePreset;
use fc_core::typography::{TextResize, TextTypography};
use fc_core::{BoardId, BoardKind, Command, Id, ItemKind, PathPoint, Rgba, V2, Workspace};

/// A line shorter than this is a slip of the mouse, not a line (world units).
const MIN_LINE_LENGTH: f32 = 2.0;
/// How a new line looks: the kit's `text/primary` grey, 2 units wide.
// ponytail: the kit has no default line style for Design; dark grey 2 px is the lead's choice.
const LINE_COLOR: Rgba = Rgba::rgb(24, 24, 27);
const LINE_WIDTH: f32 = 2.0;

/// Design's keys, Figma's and Pencil's: Shift+A adds auto layout, Ctrl+Shift+K places an image or video,
/// I picks a colour from the window for the selection, Ctrl+Shift+4 shows or hides layout guides.
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "design.pencil",
        name: "Pencil",
        group: Group::Design,
        keys: Keys::Exact(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::P)]),
        scope: Scope::Canvas,
        run: flyouts::pencil,
    },
    Binding {
        id: "design.auto_layout",
        name: "Add auto layout",
        group: Group::Design,
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::A)]),
        scope: Scope::Canvas,
        run: add_auto_layout,
    },
    Binding {
        id: "design.place_image",
        name: "Place an image",
        group: Group::Design,
        keys: Keys::Consume(&[crate::shortcuts::command_shift(Key::K)]),
        scope: Scope::Canvas,
        run: place_image,
    },
    Binding {
        id: "design.eyedropper",
        name: "Eyedropper",
        group: Group::Design,
        keys: Keys::Exact(&[KeyboardShortcut::new(Modifiers::NONE, Key::I)]),
        scope: Scope::Canvas,
        run: color::sample::request,
    },
    Binding {
        id: "design.layout_guides",
        name: "Show or hide layout guides",
        group: Group::Design,
        keys: Keys::Consume(&[crate::shortcuts::command_shift(Key::Num4)]),
        scope: Scope::Canvas,
        run: layout_guides::toggle,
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
        if frame.role.is_artboard() && frame.layout.is_none() {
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
    /// The layer tree of the open board (`tree.rs`), for the selection rules, snapping and the layers panel.
    pub tree: tree::DesignTree,
    /// The icon picker.
    pub icon_picker: icon_picker::IconPickerState,
    /// The swap, slot and property popovers of components (`component_picker.rs`).
    pub picker: component_picker::PickerState,
    /// What the canvas draws around component sets, and the "+" under a selected variant (`component_set.rs`).
    pub component_sets: component_set::SetOverlayState,
    /// The open board's variables, per revision (`variables::palette`).
    pub palette: variables::PaletteCache,
    /// The Variables window (kit G-11).
    pub variables: variables::VariablesState,
    /// The label the Text tool made, until typing in it ends (`text_tool.rs` deletes it if it stays empty).
    pub new_text: Option<Id>,
    pub masks: groups::MaskCache,
    /// The path whose points are being edited (`vector_edit.rs`).
    pub vector_edit: Option<vector_edit::VectorEditState>,
    /// Layout guides over frames: shown or hidden, and which frames have them.
    pub layout_guides: layout_guides::LayoutGuidesState,
    /// The Export → Code… preview.
    pub code_export: code_export::CodeExportState,
    /// The rename window (Ctrl+R).
    pub rename: keys::RenameState,
    /// The actions menu (Ctrl+/).
    pub actions: actions::ActionsState,
    pub scale: scale::ScaleState,
    /// The `I` key's eyedropper pick (`color/sample.rs`).
    pub sample: color::sample::SampleState,
    /// The Check tab's list (`check_panel.rs`).
    pub check: check_panel::CheckState,
    /// The mode switcher's list of design spaces (DR5.21.15).
    pub space_list: space_list::SpaceListState,
    /// The board the canvas showed last frame, so entering a design space is noticed once (the cover frame).
    pub entered: Option<BoardId>,
}

/// The tabs of a design space's left panel (kit G-02).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LeftTab {
    #[default]
    Layers,
    Assets,
    /// What `design_check` finds (`check_panel.rs`).
    Check,
}

/// What Design draws and takes over a design space's canvas each frame, after the cards: the auto layout,
/// measurement and pixel grid overlays, the rulers and guides, and assets dropped from the Assets tab.
pub fn canvas_layer(app: &mut FrankApp, ui: &mut egui::Ui, painter: &egui::Painter, rect: egui::Rect) {
    space_list::show(app, ui.ctx());
    if !is_design_board(app) {
        return;
    }
    layout_guides::paint(app, &painter.with_clip_rect(rect), rect);
    overlay::paint(app, ui, painter, rect);
    component_set::show(app, ui, painter, rect);
    guides::paint(app, painter, rect);
    rulers::show(app, ui, rect);
    assets::accept_drop(app, ui, rect);
    components::accept_drop(app, ui, rect);
    color::sample::poll(app, ui.ctx());
    variables::show(app, ui.ctx());
    icon_picker::show(app, ui.ctx());
    component_picker::show(app, ui.ctx());
    code_export::show(app, ui.ctx());
    keys::show_rename(app, ui.ctx());
    actions::show(app, ui.ctx());
}

/// Brings the design caches up to date at the start of the canvas's frame, before anything paints or picks.
pub fn begin_frame(app: &mut FrankApp) {
    go_to_cover_on_first_visit(app);
    if is_design_board(app) {
        pick::tree(app);
    }
    text_tool::drop_if_left_empty(app);
}

/// Whether resizing a text label sets its box (auto height, fixed) instead of scaling its font (auto width).
pub fn text_resizes_its_box(item: &fc_core::Item) -> bool {
    let resize = item.typeface.as_ref().map(|typeface| typeface.typography.resize).unwrap_or_default();
    matches!(item.kind, ItemKind::Text { .. }) && resize != fc_core::typography::TextResize::AutoWidth
}

/// Before a handle resizes an auto-width text label, as in Figma: the left or right edge fixes its width (the
/// height follows the text), any other handle fixes both sides. Its font then stays as it is.
pub fn text_box_for_resize(app: &mut FrankApp, id: Id, corner: V2) {
    let Some(item) = app.doc.item(id) else { return };
    if !matches!(item.kind, ItemKind::Text { .. }) || text_resizes_its_box(item) {
        return;
    }
    let resize = if corner.y == 0.0 { TextResize::AutoHeight } else { TextResize::Fixed };
    let update = TextTypography { board: app.current, item: id, resize: Some(resize), ..Default::default() };
    canvas::emit(app, Command::TextTypography(update));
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
        | Tool::Scale
            | Tool::Frame
            | Tool::Section
            | Tool::Slice
            | Tool::Rect
            | Tool::Ellipse
            | Tool::Polygon
            | Tool::Star
            | Tool::Line
            | Tool::Arrow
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

/// The design spaces the open Draft board has cards of (its own cards and shortcuts), each once, in draw order.
fn design_spaces_here(app: &FrankApp) -> Vec<BoardId> {
    let mut spaces: Vec<BoardId> = Vec::new();
    for item in &app.doc.items {
        let (ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board }) = item.kind else { continue };
        if fc_core::space_card::is_space(&app.ws, board) && !spaces.contains(&board) {
            spaces.push(board);
        }
    }
    spaces
}

/// The mode switcher's Design from a Draft board (DR5.21.15): opens the board's one design space; with cards of
/// several spaces, or none while the project has spaces, it lists the project's spaces to pick from
/// (`space_list.rs`); on a project without spaces it makes one (its card at the centre of the view) with a Desktop
/// frame inside and opens it. Board and frame are created with `board_create` and `frame_create`, so an agent can
/// do the same.
pub fn open_or_create_design_space(app: &mut FrankApp) {
    if is_design_board(app) {
        return;
    }
    let here = design_spaces_here(app);
    if let [space] = here.as_slice() {
        open_design_space(app, *space);
        return;
    }
    let project = app.ws.project_of(app.current);
    let has_spaces = app.ws.boards.values().any(|board| {
        fc_core::space_card::is_space(&app.ws, board.id) && app.ws.project_of(board.id) == project
    });
    if has_spaces {
        space_list::open(app);
        return;
    }
    create_design_space(app);
}

/// Makes a design space on the open Draft board (its card at the centre of the view) with a Desktop frame inside,
/// and opens it on that frame.
pub fn create_design_space(app: &mut FrankApp) {
    let rect = app.canvas.rect;
    let at = app.canvas.cam.to_world(rect, rect.center());
    let create = fc_core::command::BoardCreate {
        parent: app.current,
        name: "Design".into(),
        kind: BoardKind::Design,
        at: Some(fc_core::v2(at.x, at.y)),
        wall: None,
        index: None,
    };
    let Ok(outcome) = app.dispatch(Command::BoardCreate(create)) else { return };
    let Some(&space) = outcome.boards.first() else { return };
    let frame = fc_core::kinds::frame::FrameCreate { board: space, preset: Some("Desktop".into()), ..Default::default() };
    // Without the frame the space still opens on its empty state, which offers the presets.
    let frame = app.dispatch(Command::FrameCreate(frame)).ok().and_then(|outcome| outcome.items.first().copied());
    open_design_space(app, space);
    if let Some(frame) = frame {
        app.sel.set(frame);
        app.canvas.view.fit_selection_requested = true;
    }
}

/// Opens a design space, starting on the Move tool.
pub fn open_design_space(app: &mut FrankApp, board: BoardId) {
    app.set_tool(Tool::Select);
    app.open_board(board);
}

/// The first time a design space is opened this session (no camera left there yet), with a cover frame set: the
/// view goes straight to the cover (DR5.21.5) instead of framing everything, and the cover is selected. Later
/// visits keep the camera the user left. Runs at the start of the canvas's frame, so every way in (the card's
/// double-click, the switcher, back and forward, `board_open`) gets it.
// ponytail: the cover wins only on the first visit (lead's judgment); always landing on it would undo the user's
// place on every return.
fn go_to_cover_on_first_visit(app: &mut FrankApp) {
    if app.design_ui.entered == Some(app.current) {
        return;
    }
    app.design_ui.entered = Some(app.current);
    if !is_design_board(app) || app.canvas.cameras.contains_key(&app.current) {
        return;
    }
    let Some(cover) = fc_core::kinds::frame::cover(&app.doc) else { return };
    app.sel.set(cover);
    // The cover replaces the first visit's "frame everything", including the app's first frames' fit.
    app.canvas.fit_requested = false;
    app.canvas.startup_frames = 0;
    app.canvas.view.fit_selection_requested = true;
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

pub fn create_arrow(app: &mut FrankApp, start: V2, end: V2) {
    use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, arrow};

    app.set_tool(Tool::Select);
    if (end - start).length() < MIN_LINE_LENGTH {
        return;
    }
    let op = DesignOp::Arrow(arrow::ArrowOp { start, end, key: None });
    let command = Command::Design(DesignCommand::Apply(DesignApply { board: app.current, ops: vec![op] }));
    if let Ok(outcome) = app.dispatch(command)
        && let Some(&id) = outcome.items.first()
    {
        app.sel.set(id);
    }
}

pub fn create_region(app: &mut FrankApp, start: V2, end: V2, node_type: fc_core::design_tree::NodeType) {
    use fc_core::design_tree::apply::{InsertOp, MoveOp};
    use fc_core::design_tree::spec::Dimension;
    use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef, NodeSpec, NodeType};

    app.set_tool(Tool::Select);
    let bounds = fc_core::Aabb::from_points(start, end);
    let size = bounds.max - bounds.min;
    if size.x < MIN_LINE_LENGTH || size.y < MIN_LINE_LENGTH {
        return;
    }

    let key = "region";
    let node = NodeSpec {
        node_type,
        key: Some(key.into()),
        props: NodeProps {
            x: Some(bounds.min.x),
            y: Some(bounds.min.y),
            width: Some(Dimension::Fixed(size.x)),
            height: Some(Dimension::Fixed(size.y)),
            ..Default::default()
        },
        children: Vec::new(),
        component: Default::default(),
    };
    let mut ops = vec![DesignOp::Insert(InsertOp { parent: None, index: None, node })];
    // ponytail: wrap only fully enclosed, visible, unlocked top-level layers; overlapping layers stay where they are.
    for item in app.doc.items.iter().filter(|_| node_type == NodeType::Section) {
        if item.parent.is_some() || item.frame.is_some() || item.group.is_some() || item.is_hidden || item.is_locked {
            continue;
        }
        if matches!(&item.kind, ItemKind::Frame(data) if data.role == fc_core::kinds::frame::FrameRole::Slice) {
            continue;
        }
        let item_bounds = item.transform.aabb();
        if bounds.contains(item_bounds.min) && bounds.contains(item_bounds.max) {
            ops.push(DesignOp::Move(MoveOp {
                node: NodeRef::Id(item.id),
                parent: Some(Some(NodeRef::Key(format!("@{key}")))),
                index: None,
                slot: None,
            }));
        }
    }
    let cmd = Command::Design(DesignCommand::Apply(DesignApply { board: app.current, ops }));
    if let Ok(outcome) = app.dispatch(cmd)
        && let Some(&id) = outcome.names.get(key)
    {
        app.sel.set(id);
    }
}

/// Adds a frame of a preset's size right of the board's content (or at the centre of an empty board), selects it
/// and brings it into view.
pub fn add_preset_frame(app: &mut FrankApp, preset: &FramePreset) {
    let create = fc_core::kinds::frame::FrameCreate {
        board: app.current,
        preset: Some(preset.name.to_owned()),
        ..Default::default()
    };
    let Ok(outcome) = app.dispatch(Command::FrameCreate(create)) else { return };
    let Some(&frame) = outcome.items.first() else { return };
    app.set_tool(Tool::Select);
    app.sel.set(frame);
    app.canvas.view.fit_selection_requested = true;
}
