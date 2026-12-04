//! The infinite canvas: camera, pointer tools, drawing and the inline text editor.
//!
//! Look: v3 mood board (`docs/design/frankencanvas-v3.png`): light grey board, white cards with a soft
//! shadow, grey walls that stack cards, board cards with a thumbnail of the board inside.
//!
//! One frame ([`show`]): navigate (scroll, zoom, middle-drag), pointer input (clicks and drags per tool), the
//! context menu, then paint links, items and overlays, then the inline editor on top.
//! Every model change goes through `app.dispatch(Command)` (MCP parity). UI-only state (camera, drag in progress,
//! pen points, the editor's buffer) lives in [`CanvasState`].
//!
//! Where things live, and how to add a kind, a tool, a menu entry or an overlay: `README.md` next to this file.

mod agent_cursor;
pub(crate) mod arrange_menu;
#[cfg(test)]
mod bench;
pub(crate) mod camera;
pub mod cards;
mod connectors;
#[cfg(test)]
mod comment_tests;
#[cfg(test)]
mod create_select_tests;
mod create;
pub(crate) mod drag;
pub(crate) mod draw_mode;
mod editor;
mod format_bar;
mod gradient_text;
mod grid;
pub(crate) mod handles;
pub(crate) mod hit;
pub(crate) mod image_menu;
mod index;
pub(crate) mod ink;
pub(crate) mod keyboard;
pub(crate) mod items;
mod links;
mod comment_marks;
pub mod comment_mode;
pub(crate) mod component_menu;
mod comment_pins;
mod comments_panel;
mod comment_quotes;
mod lock_badge;
mod media_controls;
pub(crate) mod menu;
mod minimap;
mod overlays;
pub(crate) mod paint;
mod pointer;
pub(crate) mod projection;
#[cfg(test)]
mod rich_bench;
mod rich_card;
#[cfg(test)]
mod rich_tests;
mod smart_reflow;
#[cfg(test)]
mod space_card_tests;
#[cfg(test)]
mod zoom_text_tests;
mod scrollbars;
mod select;
mod selection_bar;
mod selection_keys;
mod selection_menu;
pub(crate) mod snap;
#[cfg(test)]
mod tests;
mod template_preview;
pub(crate) mod vector_paint;
mod view;
mod view_menu;
#[cfg(test)]
mod view_tests;
#[cfg(test)]
mod draw_tests;
#[cfg(test)]
mod sample_layout_tests;

pub use camera::Camera;
pub use create::{PathEnd, finish_pen, place_with_tool, placed_size};
pub use links::inspector as link_inspector;
pub use pointer::pointer_world;
pub use rich_card::{center_on_item, link_exists, start_typing_on_selection, strike_broken_links};
pub use selection_keys::BINDINGS as SELECTION_BINDINGS;
pub use view::{apply_view_set, set_minimap_shown};
pub use paint::{cover_uv, overdue_fill, overdue_text};
pub use editor::{ProjectChoices, stop_editing};
pub use format_bar::{BAR_GAP as FORMAT_BAR_GAP, BarFrame, layer as format_bar_layer, show as show_format_bar};

use crate::app::FrankApp;
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::tool::Tool;
use drag::Drag;
use eframe::egui::{self, Key, Pos2, Rect, Sense, vec2};
use fc_core::{BoardId, Command, Id, PathPoint, V2};
use std::collections::{HashMap, HashSet};

/// Startup frames during which the camera keeps fitting the board, while the window settles to its real size.
const STARTUP_FIT_FRAMES: u8 = 10;

/// Canvas keys. Escape comes before Enter, so pressing both ends a pen path without also clearing the selection.
/// Enter is plain only: Shift+Enter and Ctrl+Enter create the next item (`selection_keys`). Shift+1 also matches
/// `!`, because egui reports the typed character's key on layouts where Shift+1 types it.
pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "design.focus_toolbar",
        name: "Focus the Design toolbar",
        group: Group::Design,
        keys: Keys::Consume(&[egui::KeyboardShortcut::new(egui::Modifiers::NONE, Key::F6)]),
        scope: Scope::DesignCanvas,
        run: keyboard::focus_toolbar,
    },
    Binding {
        id: "design.keyboard_marquee",
        name: "Start a keyboard marquee",
        group: Group::Design,
        keys: Keys::Consume(&[egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::F6)]),
        scope: Scope::DesignCanvas,
        run: keyboard::begin_marquee,
    },
    Binding {
        id: "edit.cancel",
        name: "Cancel and go back to Select",
        group: Group::Edit,
        keys: Keys::Pressed(&[Key::Escape]),
        scope: Scope::Canvas,
        run: escape,
    },
    Binding {
        id: "comments.toggle_pins",
        name: "Hide or show every comment pin",
        group: Group::View,
        keys: Keys::Exact(&[egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::C)]),
        scope: Scope::Canvas,
        run: comment_mode::toggle_pins_visible,
    },
    Binding {
        id: "edit.enter",
        name: "Finish the path or enter the selection",
        group: Group::Edit,
        keys: Keys::Exact(&[egui::KeyboardShortcut::new(egui::Modifiers::NONE, Key::Enter)]),
        scope: Scope::Canvas,
        run: enter,
    },
    Binding {
        id: "view.fit_board",
        name: "Fit the board",
        group: Group::View,
        keys: Keys::Shift(&[Key::Num1, Key::Exclamationmark]),
        scope: Scope::Canvas,
        run: request_fit,
    },
    Binding {
        id: "view.fit_selection",
        name: "Fit the selection",
        group: Group::View,
        keys: Keys::Shift(&[Key::Num2]),
        scope: Scope::Canvas,
        run: |app| app.canvas.view.fit_selection_requested = true,
    },
    Binding {
        id: "view.zoom_100",
        name: "Zoom to 100 %",
        group: Group::View,
        keys: Keys::Shift(&[Key::Num0]),
        scope: Scope::Canvas,
        run: |app| app.canvas.set_zoom_centered(1.0),
    },
    Binding {
        id: "view.zoom_in",
        name: "Zoom in",
        group: Group::View,
        keys: Keys::Consume(&[
            crate::shortcuts::command(Key::Equals),
            crate::shortcuts::command(Key::Plus),
            crate::shortcuts::command_shift(Key::Equals),
            crate::shortcuts::command_shift(Key::Plus),
        ]),
        scope: Scope::Canvas,
        run: |app| app.canvas.zoom_by_step(ZOOM_KEY_STEP),
    },
    Binding {
        id: "view.zoom_out",
        name: "Zoom out",
        group: Group::View,
        keys: Keys::Consume(&[crate::shortcuts::command(Key::Minus)]),
        scope: Scope::Canvas,
        run: |app| app.canvas.zoom_by_step(1.0 / ZOOM_KEY_STEP),
    },
];

/// How much Ctrl+= zooms the canvas in (and Ctrl+- out), around the centre of the view: Figma's doubling.
const ZOOM_KEY_STEP: f32 = 2.0;

/// Which text field of an item is being edited inline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Main,
    Title,
    /// A part inside the card that its card file edits itself (`Card::edit_part`): a task, a ticket, a cell.
    Part(Part),
}

/// A part of a card's content. The card decides what the numbers mean: `id` is usually the part's id (a task, a
/// ticket, a row) and `aspect` which of its texts (a cell's column id, a ticket's title or description; 0 when the
/// part has one text).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Part {
    pub id: u64,
    pub aspect: u64,
}

pub struct CanvasState {
    pub cam: Camera,
    drag: Drag,
    pub(crate) focus_toolbar: bool,
    keyboard_marquee: Option<keyboard::Marquee>,
    /// In-progress pen path, world space.
    pub pen: Vec<PathPoint>,
    pub editing: Option<(Id, Field)>,
    focus_edit: bool,
    /// Inline editor text. The model is only changed through `ItemUpdate` commands.
    edit_buf: String,
    /// Which (item, field) `edit_buf` was loaded from; `None` = load it on the next frame.
    edit_loaded: Option<(Id, Field)>,
    /// Escape was pressed while editing: a board rename is dropped instead of committed.
    edit_cancel: bool,
    pub rect: Rect,
    /// The board itself got a primary click this frame: not a control drawn over it (a card's media controls, the
    /// minimap, a scrollbar). Click to place (`toolbar.rs`) places only on such a click.
    pub was_board_clicked: bool,
    pub fit_requested: bool,
    /// Camera per board, so going back to a board restores its view.
    pub cameras: HashMap<BoardId, Camera>,
    /// Keep fitting while the window settles to its real size at startup.
    pub startup_frames: u8,
    /// World point of the last right-click, where the context menu creates things.
    menu_world: V2,
    /// Media cards whose height was already matched to the file's aspect ratio (board, item).
    pub(crate) sized: HashSet<(BoardId, Id)>,
    /// The board index, view preferences and view keys (DR3).
    pub view: view::ViewState,
    projection: projection::Preview,
    /// Draw mode: pens, the open session, the stroke in progress (DR5.17).
    pub draw: draw_mode::DrawState,
    /// The line being drawn from a card's side handle or edited by its handles (DR5.16).
    connector: connectors::ConnectorState,
    /// The press in progress started over something on top of the board (a menu, a window, the dimmed backdrop of
    /// a modal), so its click or drag is not the board's (`pointer::note_press`).
    is_press_elsewhere: bool,
}

impl Default for CanvasState {
    fn default() -> Self {
        CanvasState {
            cam: Camera::default(),
            drag: Drag::None,
            focus_toolbar: false,
            keyboard_marquee: None,
            pen: Vec::new(),
            editing: None,
            focus_edit: false,
            edit_buf: String::new(),
            edit_loaded: None,
            edit_cancel: false,
            rect: Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0)),
            was_board_clicked: false,
            fit_requested: false,
            startup_frames: STARTUP_FIT_FRAMES,
            cameras: Default::default(),
            menu_world: V2::ZERO,
            sized: HashSet::new(),
            view: view::ViewState::default(),
            projection: projection::Preview::default(),
            draw: draw_mode::DrawState::default(),
            connector: connectors::ConnectorState::default(),
            is_press_elsewhere: false,
        }
    }
}

impl CanvasState {
    /// The pointer drag in progress (`drag.rs`), for overlays outside the canvas module.
    pub(crate) fn drag(&self) -> &Drag {
        &self.drag
    }

    pub(crate) fn cancel_edit_gestures(&mut self) {
        self.drag = Drag::None;
        self.editing = None;
        self.pen.clear();
    }

    pub fn remember_camera(&mut self, board: BoardId) {
        self.cameras.insert(board, self.cam);
    }

    /// Restores the board's last camera, or fits the board on first visit.
    pub fn restore_camera(&mut self, board: BoardId) {
        match self.cameras.get(&board) {
            Some(camera) => self.cam = *camera,
            None => self.fit_requested = true,
        }
    }

    pub fn set_zoom_centered(&mut self, zoom: f32) {
        let rect = self.rect;
        self.cam.zoom_at(rect, rect.center(), zoom / self.cam.zoom);
    }

    /// Zooms by `factor` around the view's centre (Ctrl+= and Ctrl+-); the camera keeps its zoom limits.
    pub fn zoom_by_step(&mut self, factor: f32) {
        let rect = self.rect;
        self.cam.zoom_at(rect, rect.center(), factor);
    }

    pub fn start_editing(&mut self, id: Id, field: Field) {
        self.editing = Some((id, field));
        self.focus_edit = true;
        // The text is read from the item on the editor's first frame.
        self.edit_loaded = None;
        self.edit_cancel = false;
    }
}

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    crate::boards::tabs::show(app, ui);
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = response.rect;
    app.canvas.rect = rect;
    // The words a search marks inside the cards, for the card painters below.
    crate::search::publish_words(app, ui.ctx());
    // The words comment threads quote, for the same painters.
    comment_quotes::publish(app, ui.ctx());
    let is_press_elsewhere = pointer::note_press(app, ui.ctx(), rect);
    app.canvas.was_board_clicked = response.clicked() && !is_press_elsewhere;
    let is_tool_dragging = !matches!(app.canvas.drag, Drag::None);
    view::begin_frame(app, ui, is_tool_dragging);
    if app.canvas.fit_requested || app.canvas.startup_frames > 0 {
        camera::fit(app, rect);
        app.canvas.fit_requested = false;
        app.canvas.startup_frames = app.canvas.startup_frames.saturating_sub(1);
    }
    if app.canvas.view.fit_selection_requested {
        camera::fit_selection(app, rect);
        app.canvas.view.fit_selection_requested = false;
    }

    grid::paint(app, &painter, rect);

    camera::navigate(app, ui, &response, rect);
    projection::refresh(app, ui.ctx());
    // Space+drag pans instead of using the tool (`camera::navigate`). A locked board also allows inspection.
    let is_locked = crate::present::is_locked(app);
    if is_press_elsewhere {
        // A click on a menu row or in a window must not also select or create on the board under it; a card or a
        // tool dragged in from the tray or the toolbar still lands.
        if !is_locked {
            pointer::handle_drops(app, ui, &response, rect);
        }
    } else if !app.canvas.view.is_space_panning {
        if is_locked {
            pointer::inspect(app, ui, &response, rect);
        } else if comment_mode::is_active(app) {
            // Comment mode: a click places a pin, a drag draws an area; nothing is selected or moved.
            comment_mode::handle(app, ui, rect);
        } else {
            pointer::handle(app, ui, &response, rect);
        }
    }
    menu::show(app, &response);
    view::refresh_index(app);
    crate::design::begin_frame(app);
    projection::refresh(app, ui.ctx());

    // `response.hovered()` alone is false while the pointer is over a control a card put on the canvas (the space
    // card's "Open in Design"): the card would lose its hover, and with it the control, the moment the pointer
    // reached it. So a pointer over the canvas itself, with nothing dragged, counts too.
    let hovered = ui
        .input(|input| input.pointer.hover_pos())
        .filter(|&pos| {
            response.hovered() || (pointer::is_over_canvas(ui.ctx(), rect, pos) && ui.ctx().dragged_id().is_none())
        })
        .and_then(|pos| hit::hit_at(app, app.canvas.cam.to_world(rect, pos)));

    links::draw(app, &painter, rect);
    let shows_outlines = crate::design::is_design_board(app) && app.canvas.view.shows_design_outlines;
    if shows_outlines {
        items::draw(app, ui, &painter, rect, hovered, items::Chrome::Outline);
    } else if !crate::design::pixel_preview::paint(app, &painter, rect) {
        items::draw(app, ui, &painter, rect, hovered, items::Chrome::Editor);
    }
    template_preview::paint(app, &painter, rect);
    smart_reflow::paint(app, &painter, rect);
    overlays::draw(app, ui, &painter, rect);
    keyboard::paint(app, &painter, rect, &response);
    agent_cursor::paint(app, ui.ctx(), &painter, rect);
    crate::collab::presence::show(app, ui.ctx(), &painter, rect);
    crate::design::canvas_layer(app, ui, &painter, rect);
    crate::design::file_notes::show(app, ui.ctx());
    crate::organise::badges::show(app, ui, &painter, rect);
    comment_pins::show(app, ui, &painter, rect);
    comment_mode::show(app, ui, &painter, rect);
    comments_panel::show(app, ui.ctx(), rect);
    minimap::show(app, ui, rect);
    scrollbars::show(app, ui, rect);
    if !is_locked {
        connectors::paint(app, ui, &painter, rect);
        draw_mode::paint(app, ui, &painter, rect);
        crate::design::vector_edit::paint(app, &painter, rect);
        editor::show(app, ui, rect);
        selection_bar::show(app, ui, rect);
        draw_mode::bar(app, ui);
        crate::design::vector_bar::show(app, ui);
    }
    media_controls::show(app, ui, rect);
    overlays::empty_hint(app, &painter, rect);
}

/// The canvas during a presentation or a board export (DR13, DR14.1): the board's background without the dot grid,
/// its links and cards, and nothing else (no handles, menus, minimap or scrollbars). The wheel zooms and pans; the
/// caller handles clicks and keys.
pub fn show_presentation(app: &mut FrankApp, ui: &mut egui::Ui) -> egui::Response {
    let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
    let rect = response.rect;
    app.canvas.rect = rect;
    view::begin_frame(app, ui, false);
    grid::paint(app, &painter, rect);
    camera::navigate(app, ui, &response, rect);
    view::refresh_index(app);
    links::draw(app, &painter, rect);
    projection::refresh(app, ui.ctx());
    items::draw(app, ui, &painter, rect, None, items::Chrome::Artwork);
    response
}

/// Zooms and centres the camera on a world box (a slide, a card in a presentation).
pub fn fit_world(app: &mut FrankApp, rect: Rect, bounds: fc_core::math::Aabb) {
    camera::fit_to(&mut app.canvas.cam, rect, Some(bounds));
}

/// Indices in `app.doc.items` of the items near the view, from the board index. `None` while the index is stale
/// (a command changed the board since the canvas refreshed it this frame).
pub fn items_near_view(app: &FrankApp) -> Option<Vec<usize>> {
    let index = &app.canvas.view.index;
    if !index.is_fresh(&app.doc, app.current, app.doc_revision, app.time) {
        return None;
    }
    Some(index.items_in(camera::visible_world(&app.canvas.cam, app.canvas.rect)))
}

/// Shift+1: fit the whole board in the view.
pub fn request_fit(app: &mut FrankApp) {
    app.canvas.fit_requested = true;
}

/// Escape: ends the pen path in progress, or else clears the selection and goes back to the Select tool.
fn escape(app: &mut FrankApp) {
    if comment_mode::escape(app) {
        return;
    }
    if is_drawing_a_path(app) {
        finish_pen(app, PathEnd::Open);
    } else {
        app.sel.clear();
        app.set_tool(Tool::Select);
    }
}

/// Enter: ends the pen path in progress; in a design space it otherwise goes into the selection
/// (`design::pick::enter`).
fn enter(app: &mut FrankApp) {
    if is_drawing_a_path(app) {
        finish_pen(app, PathEnd::Open);
    } else {
        crate::design::pick::enter(app);
    }
}

fn is_drawing_a_path(app: &FrankApp) -> bool {
    app.tool == Tool::Pen && !app.canvas.pen.is_empty()
}

/// Dispatches a command whose outcome the canvas doesn't need. A refusal is not lost: `FrankApp::dispatch` puts
/// its message on the status line.
pub fn emit(app: &mut FrankApp, cmd: Command) {
    if let Some(error) = crate::present::local_edit_refusal(app, cmd.board()) {
        app.status = error.to_string();
        return;
    }
    let _ = app.dispatch(cmd);
}

/// Design's Pencil (Shift+P): draw mode with Design's draw bar on the plain pencil.
pub fn begin_design_pencil(app: &mut FrankApp) {
    crate::design::draw_bar::begin(app, crate::design::draw_bar::DesignPick::Pencil);
}

/// Design's Brush: draw mode with Design's draw bar on the brush picked last.
pub fn begin_design_brush(app: &mut FrankApp) {
    crate::design::draw_bar::begin(app, crate::design::draw_bar::DesignPick::Brush);
}
