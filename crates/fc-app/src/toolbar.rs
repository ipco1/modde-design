//! The floating chrome over the canvas (kit `Toolbar/Draft`, `CanvasZoom`; screens D-02, D-05, D-13):
//!
//! - **Toolbar**, bottom centre: `[Select Hand] | [Note Heading To-do Link Upload Wall Board Line Comment] |
//!   [Design space] | [More ▾] [Draw]`, one line per button in [`BAR`] ([`BAR_COMPACT`] in a compact window or on
//!   a canvas too narrow for the whole bar, kit E-05). More opens a flyout of tiles (`toolbar/flyout.rs`): the
//!   tools, then the item kinds' add entries (`cards::ADD_ENTRIES`), that have no button on the bar shown.
//!   The active tool is the accent button. A card tool's button can also be dragged onto the board.
//! - **Click to place** (D-05): a bar button or a flyout tile for an add entry arms it. The ghost follows the
//!   pointer (`canvas/create.rs`, with the hint pill) and the next click on the board runs the entry there. Esc,
//!   another tool or another board cancels it.
//! - **Zoom pill**, bottom right: `[− 100% +] | [fit] [minimap]`, or `[100%] | [minimap]` in a compact window
//!   (E-05; zoom in, out and fit are then in the top bar's "⋮" menu). The minimap card sits above it, right-aligned;
//!   both ask [`layout`] where they go, so they never overlap the toolbar. On a canvas too narrow for both side by
//!   side, the toolbar first moves left, then the pill and the map stack above it on the right.
//!
//! What each tool does is in its tooltip. The import progress shows at the foot of the toasts (`toast.rs`), and
//! an armed card's hint in the pill beside its ghost (`canvas/create.rs`).
//!
//! While the Draw tool is on, the draw bar (`canvas/draw_mode.rs`) takes the toolbar's place and the zoom pill and
//! minimap step aside (kit D-08). Nothing here changes the model: buttons pick tools, run the actions and add
//! entries that dispatch their own commands, or change the camera and the minimap view preference (`view_set`).

mod flyout;

use crate::app::FrankApp;
use crate::canvas::{self, cards::AddEntry};
use crate::icons::Icon;
use crate::theme;
use crate::tool::{self, DraggedTool, Tool, ToolInfo};
use crate::widgets::{self, IconButtonSize, TooltipExt};
use eframe::egui::{
    self, Align2, Color32, CursorIcon, Id, Margin, Order, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2,
};
use fc_core::{BoardId, V2};

/// Gap between the floating islands and the canvas edges, and between two stacked islands (kit D-02).
const EDGE: f32 = 16.0;
const ISLAND_GAP: f32 = 8.0;
/// The toolbar: padding around the buttons, gap between two slots, a divider slot (4 px air, 1 px line, 4 px air)
/// and its line's height, and the wider More button (an icon and a caret).
const BAR_PADDING: f32 = 8.0;
const SLOT_GAP: f32 = 4.0;
const DIVIDER_SLOT: f32 = 9.0;
const DIVIDER_HEIGHT: f32 = 20.0;
const MORE_WIDTH: f32 = 48.0;
/// The zoom pill: padding, the percentage button's width, the space around its divider. The pill is 200 wide
/// (4 + 32 + 48 + 32 + 2 + 9 + 1 + 32 + 4 + 32 + 4), as the kit's `CanvasZoom`; the compact one (E-05) is 100 wide
/// (4 + 48 + 2 + 9 + 1 + 32 + 4).
const ZOOM_PADDING: f32 = 4.0;
const ZOOM_LABEL_WIDTH: f32 = 48.0;
const ZOOM_SIZE: Vec2 = vec2(200.0, 40.0);
const ZOOM_SIZE_COMPACT: Vec2 = vec2(100.0, 40.0);
/// The minimap card above the zoom pill, as wide as the whole pill (kit `CanvasZoom`), right-aligned with it.
const MINIMAP_SIZE: Vec2 = vec2(200.0, 132.0);
/// Zoom step factor for − and +.
const ZOOM_STEP: f32 = 1.25;
/// What an armed button's tooltip says while an add entry waits for its click.
const PLACING_HINT: &str = "Click on the board to place it. Esc cancels.";

/// A toolbar button that runs an action instead of picking a tool.
pub struct ActionInfo {
    pub icon: Icon,
    pub name: &'static str,
    pub hint: &'static str,
    pub run: fn(&mut FrankApp),
}

const UPLOAD: ActionInfo = ActionInfo {
    icon: Icon::Image,
    name: "Upload",
    hint: "Add images, GIFs, videos, sounds or any file from your computer.",
    run: crate::import::open_file_dialog,
};

/// The Design Shapes group's "Image or video" row (kit G-13): the same upload.
pub const UPLOAD_IMAGE: ActionInfo = ActionInfo { name: "Image or video", ..UPLOAD };

/// Design's icon picker (Shapes group): a Phosphor icon into the frame being worked on.
pub const PICK_ICON: ActionInfo = ActionInfo {
    icon: Icon::Smiley,
    name: "Icon",
    hint: "Search the Phosphor icons and put one in the frame.",
    run: crate::design::icon_picker::open,
};

/// One place on the toolbar.
#[derive(Clone, Copy)]
pub enum BarSlot {
    Tool(Tool),
    Action(&'static ActionInfo),
    /// An item kind's add entry, found in `cards::ADD_ENTRIES` by its label. A click arms it (click to place).
    Add(&'static str),
    /// The balloon: turns comment mode on or off (`canvas::comment_mode`). Draft's comment card stays in the More
    /// flyout and the context menu.
    Comment,
    More,
    Divider,
    /// A Design tool group (kit G-13): a wide button with a caret and a menu (`design/flyouts.rs`).
    Group(&'static crate::design::flyouts::ToolGroup),
}

/// The toolbar, left to right, in the kit's groups. Add a line to add a button.
// ponytail: the kit's second wall button ("wall" with a theme, beside "column") and its "zone frame" and "video"
// tiles are left out: the app has one wall kind, no zone frame, and videos come in through Upload.
pub const BAR: &[BarSlot] = &[
    BarSlot::Tool(Tool::Select),
    BarSlot::Tool(Tool::Hand),
    BarSlot::Divider,
    BarSlot::Tool(Tool::Note),
    BarSlot::Tool(Tool::Text),
    BarSlot::Add("New to-do list"),
    BarSlot::Add("Add link…"),
    BarSlot::Action(&UPLOAD),
    BarSlot::Tool(Tool::Wall),
    BarSlot::Tool(Tool::Board),
    BarSlot::Tool(Tool::Connect),
    BarSlot::Comment,
    BarSlot::Divider,
    BarSlot::Add(DESIGN_SPACE_ENTRY),
    BarSlot::Divider,
    BarSlot::More,
    BarSlot::Tool(Tool::Draw),
];

/// The toolbar on a narrow canvas (kit E-05), where the whole [`BAR`] doesn't fit beside the zoom pill: the
/// navigation tools, the four cards used most, the design space, More and Draw. Every other tool and card moves into
/// the More flyout.
pub const BAR_COMPACT: &[BarSlot] = &[
    BarSlot::Tool(Tool::Select),
    BarSlot::Tool(Tool::Hand),
    BarSlot::Divider,
    BarSlot::Tool(Tool::Note),
    BarSlot::Action(&UPLOAD),
    BarSlot::Add("New to-do list"),
    BarSlot::Add("Add link…"),
    BarSlot::Comment,
    BarSlot::Add(DESIGN_SPACE_ENTRY),
    BarSlot::Divider,
    BarSlot::More,
    BarSlot::Tool(Tool::Draw),
];

/// The design space's add entry (`cards/board.rs`): click to place a design space card (DR5.21).
const DESIGN_SPACE_ENTRY: &str = "New design space";

/// The toolbar of a design space (kit G-13): the Move, Frame, Shapes, Pen and Text groups, each a button with a
/// menu (`design/flyouts.rs`), plus the comment placement button.
pub const DESIGN_BAR: &[BarSlot] = &[
    BarSlot::Group(&crate::design::flyouts::MOVE),
    BarSlot::Divider,
    BarSlot::Group(&crate::design::flyouts::FRAME),
    BarSlot::Group(&crate::design::flyouts::SHAPES),
    BarSlot::Group(&crate::design::flyouts::PEN),
    BarSlot::Group(&crate::design::flyouts::TEXT),
    BarSlot::Divider,
    BarSlot::Comment,
];

/// Where the floating islands go on a canvas (screen points). The minimap (`canvas/minimap.rs`) reads it too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromeLayout {
    /// The toolbar shows [`BAR_COMPACT`] instead of [`BAR`].
    pub is_compact: bool,
    /// The zoom pill is the compact one (E-05): the percentage and the minimap toggle.
    pub is_zoom_compact: bool,
    pub toolbar: Rect,
    pub zoom: Rect,
    pub minimap: Rect,
}

/// An add entry armed for click to place, on the board it was armed on.
#[derive(Clone, Copy)]
struct Placing {
    entry: &'static AddEntry,
    board: BoardId,
}

pub fn show(app: &mut FrankApp, ui: &mut Ui, canvas: Rect) {
    if canvas.width() <= 0.0 || canvas.height() <= 0.0 {
        return;
    }
    let ctx = ui.ctx().clone();
    place_on_click(app, &ctx);
    if app.tool == Tool::Draw {
        // The draw bar takes the toolbar's place (kit D-08); `canvas::draw_mode::bar` draws it.
        return;
    }
    let is_design = crate::design::is_design_board(app);
    let chrome = layout(canvas, theme::is_compact(&ctx), is_design);
    crate::onboarding::note_target(&ctx, crate::onboarding::Target::Toolbar, chrome.toolbar);
    let more_id = Id::unique("fc-toolbar-more");
    let slots = bar_slots(chrome.is_compact, is_design);
    island(&ctx, "fc-toolbar", chrome.toolbar.min, BAR_PADDING, |ui| toolbar_buttons(app, ui, more_id, slots));
    let is_zoom_compact = chrome.is_zoom_compact;
    island(&ctx, "fc-zoom", chrome.zoom.min, ZOOM_PADDING, |ui| zoom_buttons(app, ui, is_zoom_compact));
}

/// Where the toolbar, the zoom pill and the minimap go on `canvas`. In a compact window (E-05) the compact bar and
/// pill; otherwise the whole bar when it fits beside the pill, else the compact bar.
pub fn layout(canvas: Rect, is_compact_window: bool, is_design: bool) -> ChromeLayout {
    let bottom = canvas.bottom() - EDGE;
    let zoom_size = if is_compact_window { ZOOM_SIZE_COMPACT } else { ZOOM_SIZE };
    let mut zoom = Rect::from_min_size(pos2(canvas.right() - EDGE - zoom_size.x, bottom - zoom_size.y), zoom_size);
    let lowest_left = canvas.left() + EDGE;
    let room_right = zoom.left() - EDGE;
    let is_compact = is_compact_window || lowest_left + bar_width(BAR) > room_right;
    let bar_size = vec2(bar_width(bar_slots(is_compact, is_design)), theme::TOOL_BUTTON_SIZE + 2.0 * BAR_PADDING);
    let centred_left = canvas.center().x - bar_size.x / 2.0;
    // Centred when it fits beside the pill, else moved left as far as it must, else centred with the pill above.
    let fits_beside = lowest_left + bar_size.x <= room_right;
    let left = if fits_beside { centred_left.min(room_right - bar_size.x) } else { centred_left };
    let toolbar = Rect::from_min_size(pos2(left.max(lowest_left), bottom - bar_size.y), bar_size);
    if !fits_beside {
        zoom = zoom.translate(vec2(0.0, toolbar.top() - ISLAND_GAP - zoom.bottom()));
    }
    // The map is wider than the compact pill, so it can reach over the toolbar's end: then it sits above both.
    let minimap_left = zoom.right() - MINIMAP_SIZE.x;
    let mut minimap_bottom = zoom.top() - ISLAND_GAP;
    if minimap_left < toolbar.right() {
        minimap_bottom = minimap_bottom.min(toolbar.top() - ISLAND_GAP);
    }
    let minimap = Rect::from_min_size(pos2(minimap_left, minimap_bottom - MINIMAP_SIZE.y), MINIMAP_SIZE);
    ChromeLayout {
        is_compact,
        is_zoom_compact: is_compact_window,
        toolbar: toolbar.round(),
        zoom: zoom.round(),
        minimap: minimap.round(),
    }
}

fn slot_width(slot: BarSlot) -> f32 {
    match slot {
        BarSlot::Divider => DIVIDER_SLOT,
        BarSlot::More | BarSlot::Group(_) => MORE_WIDTH,
        BarSlot::Tool(_) | BarSlot::Action(_) | BarSlot::Add(_) | BarSlot::Comment => theme::TOOL_BUTTON_SIZE,
    }
}

/// The buttons of the Design bar, or of Draft's whole or compact bar.
fn bar_slots(is_compact: bool, is_design: bool) -> &'static [BarSlot] {
    match (is_design, is_compact) {
        (true, _) => DESIGN_BAR,
        (false, true) => BAR_COMPACT,
        (false, false) => BAR,
    }
}

/// A bar's outer width: its slots, a gap between each two, and the padding.
fn bar_width(bar: &[BarSlot]) -> f32 {
    let slots: f32 = bar.iter().map(|slot| slot_width(*slot)).sum();
    let gaps = SLOT_GAP * bar.len().saturating_sub(1) as f32;
    slots + gaps + 2.0 * BAR_PADDING
}

/// A floating island at `pos` (its outer top-left corner): panel fill, `radius/xl`, hairline, `shadow/md`.
fn island(ctx: &egui::Context, id: &str, pos: Pos2, padding: f32, add: impl FnOnce(&mut Ui)) {
    let frame = theme::island_frame().inner_margin(Margin::same(padding as i8)).outer_margin(Margin::ZERO);
    egui::Area::new(Id::unique(id)).order(Order::Foreground).fixed_pos(pos).constrain(false).show(ctx, |ui| {
        frame.show(ui, add);
    });
}

// ---------------------------------------------------------------------------------------------------------------
// Toolbar
// ---------------------------------------------------------------------------------------------------------------

fn toolbar_buttons(app: &mut FrankApp, ui: &mut Ui, more_id: Id, bar: &'static [BarSlot]) {
    let row_size = vec2(bar_width(bar) - 2.0 * BAR_PADDING, theme::TOOL_BUTTON_SIZE);
    let (row, _) = ui.allocate_exact_size(row_size, Sense::hover());
    let armed = placing(ui.ctx()).map(|placing| placing.entry);
    if std::mem::take(&mut app.canvas.focus_toolbar) && crate::design::is_design_board(app) {
        let at = bar.iter().position(|slot| matches!(slot, BarSlot::Group(group) if group.holds(app.tool)));
        let first = bar.iter().position(|slot| !matches!(slot, BarSlot::Divider));
        if let Some(index) = at.or(first) {
            let id = ui.scope_id().with(("slot", index));
            ui.memory_mut(|memory| memory.request_focus(id));
        }
    }
    let mut x = row.left();
    for (index, slot) in bar.iter().enumerate() {
        let rect = Rect::from_min_size(pos2(x, row.top()), vec2(slot_width(*slot), row.height()));
        x = rect.right() + SLOT_GAP;
        let id = ui.scope_id().with(("slot", index));
        match *slot {
            BarSlot::Tool(tool) => tool_slot(app, ui, rect, id, tool.info(), armed.is_none(), more_id),
            BarSlot::Action(action) => {
                let response = ui.interact(rect, id, Sense::click());
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, action.name));
                widgets::paint_tool_button(ui, rect, &response, action.icon, false, false);
                tooltip(&response, more_id, action.name, None, Some(action.hint));
                if response.clicked() {
                    (action.run)(app);
                }
            }
            BarSlot::Add(label) => {
                let Some(entry) = add_entry(label) else { continue };
                let is_armed = armed.is_some_and(|armed| std::ptr::eq(armed, entry));
                let name = short_label(entry.label);
                let response = ui.interact(rect, id, Sense::click());
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_armed, &name));
                widgets::paint_tool_button(ui, rect, &response, entry.icon, is_armed, false);
                tooltip(&response, more_id, &name, None, Some(PLACING_HINT));
                if response.clicked() {
                    toggle_armed(app, ui.ctx(), entry);
                }
            }
            BarSlot::Comment => comment_slot(app, ui, rect, id, more_id),
            BarSlot::More => {
                let button = flyout::MoreButton { rect, id, popup_id: more_id, bar };
                flyout::more_button(app, ui, button, armed);
            }
            BarSlot::Divider => divider(ui, rect),
            BarSlot::Group(group) => crate::design::flyouts::group_button(app, ui, rect, id, group),
        }
    }
}

/// The balloon button: comment mode on or off. The button is the accent while the mode is on.
fn comment_slot(app: &mut FrankApp, ui: &Ui, rect: Rect, id: Id, more_id: Id) {
    let is_active = canvas::comment_mode::is_active(app);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_active, COMMENT_NAME));
    widgets::paint_tool_button(ui, rect, &response, Icon::ChatCircle, is_active, false);
    let key = crate::design::is_design_board(app).then_some(COMMENT_KEY);
    tooltip(&response, more_id, COMMENT_NAME, key, Some(COMMENT_HINT));
    if response.clicked() {
        disarm(ui.ctx());
        canvas::comment_mode::toggle(app);
    }
}

/// The balloon's tooltip. C turns the mode on in Design; Draft keeps C for Line, so its tooltip names no key there
/// (the key can be set in Settings).
const COMMENT_NAME: &str = "Comment";
const COMMENT_KEY: &str = "C";
const COMMENT_HINT: &str = "Click to pin a comment, drag to comment on an area. Esc leaves. Shift+C hides every pin.";

/// A tool's button. `can_be_active` is false while an add entry is armed, which borrows the Hand tool.
fn tool_slot(app: &mut FrankApp, ui: &Ui, rect: Rect, id: Id, info: &ToolInfo, can_be_active: bool, more_id: Id) {
    // A card tool's button can also be dragged onto the board to put the card there (DR4.1.1).
    let is_draggable = canvas::placed_size(info.tool).is_some();
    let sense = if is_draggable { Sense::click_and_drag() } else { Sense::click() };
    let is_active = can_be_active && app.tool == info.tool;
    let response = ui.interact(rect, id, sense);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_active, info.name));
    widgets::paint_tool_button(ui, rect, &response, info.icon, is_active, false);
    tooltip(&response, more_id, info.name, Some(info.key.name()), Some(info.hint));
    if response.drag_started() {
        egui::DragAndDrop::set_payload(ui.ctx(), DraggedTool(info.tool));
    }
    if response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    if response.clicked() {
        disarm(ui.ctx());
        app.set_tool(info.tool);
    }
}

fn divider(ui: &Ui, slot: Rect) {
    let x = (slot.center().x).floor() + 0.5;
    let half = DIVIDER_HEIGHT / 2.0;
    let y_range = (slot.center().y - half)..=(slot.center().y + half);
    ui.painter().vline(x, y_range, Stroke::new(1.0, theme::border()));
}

// ---------------------------------------------------------------------------------------------------------------
// Add entries and click to place
// ---------------------------------------------------------------------------------------------------------------

/// Every item kind's add entry, in `cards::ADD_ENTRIES` order.
fn all_entries() -> impl Iterator<Item = &'static AddEntry> {
    canvas::cards::ADD_ENTRIES.iter().flat_map(|entries| entries.iter())
}

/// The add entry with this label.
fn add_entry(label: &str) -> Option<&'static AddEntry> {
    all_entries().find(|entry| entry.label == label)
}

/// The label of the file card's add entry. The bar's Upload button opens the same picker (`import::open_upload_dialog`),
/// at the middle of the canvas instead of a clicked point.
const UPLOAD_ENTRY: &str = "Upload…";

/// Whether the entry has its own button on the bar, or a button that does the same.
fn is_on_bar(bar: &[BarSlot], entry: &AddEntry) -> bool {
    bar.iter().any(|slot| match slot {
        BarSlot::Add(label) => *label == entry.label,
        // The More flyout doesn't offer the picker a second time beside the bar's Upload button.
        BarSlot::Action(action) => action.name == UPLOAD.name && entry.label == UPLOAD_ENTRY,
        BarSlot::Tool(_) | BarSlot::More | BarSlot::Divider | BarSlot::Group(_) | BarSlot::Comment => false,
    })
}

/// Whether the tool has its own button on `bar`.
pub fn is_tool_on_bar(bar: &[BarSlot], tool: Tool) -> bool {
    bar.iter().any(|slot| match slot {
        BarSlot::Tool(on_bar) => *on_bar == tool,
        BarSlot::Group(group) => group.holds(tool),
        BarSlot::Action(_) | BarSlot::Add(_) | BarSlot::Comment | BarSlot::More | BarSlot::Divider => false,
    })
}

/// The flyout's tools: every Draft tool without a button on `bar`, in `tool::TOOLS` order.
fn flyout_tools(bar: &'static [BarSlot]) -> impl Iterator<Item = &'static ToolInfo> {
    tool::TOOLS.iter().filter(move |info| !info.tool.is_design_only() && !is_tool_on_bar(bar, info.tool))
}

/// The flyout's entries: every add entry without a button on the bar.
fn flyout_entries(bar: &'static [BarSlot]) -> impl Iterator<Item = &'static AddEntry> {
    all_entries().filter(move |entry| !is_on_bar(bar, entry))
}

/// Short names for the add entries whose context-menu label is too long for a tile.
const SHORT_NAMES: &[(&str, &str)] = &[("Image from the project…", "From project"), ("Upload a font…", "Upload font")];

/// A tile or tooltip name from a context-menu label: "New table" → "Table", "Add sound…" → "Sound".
// ponytail: derived from the context menu's wording; give `AddEntry` its own short name if a label reads badly.
fn short_label(label: &str) -> String {
    if let Some((_, short)) = SHORT_NAMES.iter().find(|(long, _)| *long == label) {
        return (*short).to_owned();
    }
    let bare = label.strip_prefix("New ").or_else(|| label.strip_prefix("Add ")).unwrap_or(label);
    let bare = bare.trim_end_matches('…');
    let mut chars = bare.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn placing_id() -> Id {
    Id::unique("fc-toolbar-placing")
}

fn placing(ctx: &egui::Context) -> Option<Placing> {
    ctx.data(|data| data.get_temp::<Placing>(placing_id()))
}

/// The add entry waiting for a click on the board, for the ghost preview (`canvas/create.rs`).
pub fn armed_entry(ctx: &egui::Context) -> Option<&'static AddEntry> {
    placing(ctx).map(|placing| placing.entry)
}

/// Arms `entry`: the next click on the board adds it there. Meanwhile the canvas has the Hand tool, so the click
/// selects nothing and a drag still pans.
// ponytail: borrowing the Hand tool keeps pointer.rs untouched; a `Tool::Place` handled there would be cleaner.
fn arm(app: &mut FrankApp, ctx: &egui::Context, entry: &'static AddEntry) {
    app.set_tool(Tool::Hand);
    let placing = Placing { entry, board: app.current };
    ctx.data_mut(|data| data.insert_temp(placing_id(), placing));
}

/// A second click on an armed entry's button cancels it.
fn toggle_armed(app: &mut FrankApp, ctx: &egui::Context, entry: &'static AddEntry) {
    match placing(ctx) {
        Some(placing) if std::ptr::eq(placing.entry, entry) => {
            disarm(ctx);
            app.set_tool(Tool::Select);
        }
        Some(_) | None => arm(app, ctx, entry),
    }
}

fn disarm(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<Placing>(placing_id()));
}

/// Cancels the card armed for click to place, if any. A tool key calls it (`tool::press_key`): the armed card
/// borrows the Hand tool, so pressing H would otherwise leave it armed.
pub fn cancel_placing(ctx: &egui::Context) {
    disarm(ctx);
}

/// Runs the armed entry at the clicked board point, or cancels it once the user picked another tool (Esc picks
/// Select) or opened another board. Runs after the canvas, which ignored the click (Hand tool).
fn place_on_click(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(armed) = placing(ctx) else { return };
    if app.tool != Tool::Hand || app.current != armed.board {
        disarm(ctx);
        return;
    }
    let Some(point) = canvas::pointer_world(app, ctx) else { return };
    ctx.set_cursor_icon(CursorIcon::Crosshair);
    // Only a click on the board itself: a click on a card's controls, the minimap or a scrollbar is theirs.
    if app.canvas.was_board_clicked {
        place_armed(app, ctx, point);
    }
}

/// Adds the armed entry at `point` (world units) and goes back to Select, unless the entry picked a tool itself
/// (a sketch opens draw mode).
fn place_armed(app: &mut FrankApp, ctx: &egui::Context, point: V2) {
    let Some(armed) = placing(ctx) else { return };
    disarm(ctx);
    (armed.entry.add)(app, point);
    if app.tool == Tool::Hand {
        app.set_tool(Tool::Select);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Zoom pill
// ---------------------------------------------------------------------------------------------------------------

/// The zoom pill's buttons; the compact pill (E-05) keeps the percentage and the minimap toggle.
fn zoom_buttons(app: &mut FrankApp, ui: &mut Ui, is_compact: bool) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let zoom = app.canvas.cam.zoom;
        let large = IconButtonSize::Large;
        if !is_compact && widgets::icon_button(ui, Icon::MagnifyingGlassMinus, large, false, "Zoom out").clicked() {
            app.canvas.set_zoom_centered(zoom / ZOOM_STEP);
        }
        if zoom_label(ui, zoom).tooltip_with_shortcut("Zoom to 100%", "Shift+0").clicked() {
            app.canvas.set_zoom_centered(1.0);
        }
        if !is_compact && widgets::icon_button(ui, Icon::MagnifyingGlassPlus, large, false, "Zoom in").clicked() {
            app.canvas.set_zoom_centered(zoom * ZOOM_STEP);
        }
        ui.add_space(2.0);
        widgets::vertical_separator(ui, DIVIDER_HEIGHT);
        ui.add_space(1.0);
        if !is_compact {
            let fit_tip = "Fit the board (Shift+1)";
            if widgets::icon_button(ui, Icon::CornersOut, IconButtonSize::Large, false, fit_tip).clicked() {
                app.canvas.fit_requested = true;
            }
            ui.add_space(SLOT_GAP);
        }
        let is_minimap_shown = app.canvas.view.prefs.is_minimap_shown;
        let map_tip = if is_minimap_shown { "Hide the minimap" } else { "Show the minimap" };
        if widgets::icon_button(ui, Icon::MapTrifold, IconButtonSize::Large, false, map_tip).clicked() {
            crate::canvas::set_minimap_shown(app, !is_minimap_shown);
        }
    });
}

/// The zoom percentage as a fixed-width button, so the pill doesn't change width as the zoom changes.
fn zoom_label(ui: &mut Ui, zoom: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ZOOM_LABEL_WIDTH, theme::TOOL_BUTTON_SIZE), Sense::click());
    let text = format!("{:.0}%", zoom * 100.0);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &text));
    let fill = if response.is_pointer_button_down_on() {
        theme::bg_pressed()
    } else if response.hovered() {
        theme::bg_hover()
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, theme::RADIUS_MD, fill);
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let font = theme::medium(theme::UI_MD);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, font, theme::text_primary());
    response
}

// ---------------------------------------------------------------------------------------------------------------
// Tooltips
// ---------------------------------------------------------------------------------------------------------------

/// The kit tooltip above a toolbar button: title, optional shortcut, optional hint. Hidden while the popup
/// `more_id` (the More flyout) is open, so it doesn't cover the flyout.
fn tooltip(response: &Response, more_id: Id, title: &str, key: Option<&str>, hint: Option<&str>) {
    if egui::Popup::is_id_open(&response.ctx, more_id) {
        return;
    }
    response.clone().tooltip_with_hint(title, key.unwrap_or(""), hint.unwrap_or(""));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::Camera;
    use fc_core::{Command, ItemKind, command, v2};

    /// An add entry like a kind's: it creates a note at the point it is given.
    const NOTE_ENTRY: AddEntry = AddEntry {
        label: "Test note",
        icon: Icon::Note,
        add: |app, point| {
            let create = command::ItemCreate {
                board: app.current,
                kind: ItemKind::Note { text: String::new() },
                pos: Some(point),
                size: None,
                name: None,
                wall: None,
                index: None,
            };
            app.dispatch(Command::ItemCreate(create)).unwrap();
        },
    };

    fn test_app(name: &str) -> FrankApp {
        let dir = std::env::temp_dir().join(format!("fc-toolbar-{name}-{}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        app.canvas.rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        app.canvas.cam = Camera { offset: Vec2::ZERO, zoom: 2.0 };
        app
    }

    #[test]
    fn an_armed_entry_is_added_where_the_board_is_clicked() {
        let mut app = test_app("place");
        let ctx = egui::Context::default();
        arm(&mut app, &ctx, &NOTE_ENTRY);
        assert!(armed_entry(&ctx).is_some());
        place_armed(&mut app, &ctx, v2(120.0, 80.0));
        let added = app.doc.items.last().unwrap();
        assert_eq!(added.transform.pos, v2(120.0, 80.0));
        assert!(armed_entry(&ctx).is_none(), "one click places one card");
        assert_eq!(app.tool, Tool::Select);
    }

    #[test]
    fn picking_another_tool_cancels_an_armed_entry() {
        let mut app = test_app("cancel");
        let ctx = egui::Context::default();
        // A new project starts with a welcome board, so count what is there instead of expecting nothing.
        let items_before = app.doc.items.len();
        arm(&mut app, &ctx, &NOTE_ENTRY);
        app.set_tool(Tool::Note);
        place_on_click(&mut app, &ctx);
        assert!(armed_entry(&ctx).is_none());
        assert_eq!(app.doc.items.len(), items_before, "cancelling adds nothing");
        assert_eq!(app.tool, Tool::Note, "the picked tool stays");
    }

    #[test]
    fn no_tool_has_two_buttons_on_a_bar() {
        for bar in [BAR, BAR_COMPACT] {
            for info in tool::TOOLS {
                let count = bar.iter().filter(|slot| matches!(slot, BarSlot::Tool(tool) if *tool == info.tool)).count();
                assert!(count <= 1, "{} is on a bar {count} times", info.name);
            }
        }
    }

    #[test]
    fn a_tool_key_cancels_an_armed_entry_even_the_hand_key() {
        let mut app = test_app("hand-key");
        let ctx = egui::Context::default();
        arm(&mut app, &ctx, &NOTE_ENTRY);
        tool::press_key(&mut app, &ctx, Tool::Hand);
        assert!(armed_entry(&ctx).is_none());
        assert_eq!(app.tool, Tool::Hand);
    }

    #[test]
    fn every_add_button_on_the_bar_finds_its_entry() {
        for slot in BAR {
            if let BarSlot::Add(label) = slot {
                assert!(add_entry(label).is_some(), "no add entry is labelled {label:?}");
            }
        }
        assert!(flyout_entries(BAR).all(|entry| !is_on_bar(BAR, entry)));
    }

    #[test]
    fn the_flyout_does_not_repeat_the_bars_upload_button() {
        let upload = add_entry(UPLOAD_ENTRY).expect("the file card adds through an entry");
        for bar in [BAR, BAR_COMPACT] {
            assert!(is_on_bar(bar, upload), "the bar's Upload button stands for the entry");
            assert!(flyout_entries(bar).all(|entry| entry.label != UPLOAD_ENTRY));
        }
        assert!(!is_on_bar(DESIGN_BAR, upload), "a bar without the button still offers the entry");
    }

    #[test]
    fn the_compact_bar_keeps_every_action_and_the_flyout_takes_every_other_tool() {
        for slot in BAR {
            if let BarSlot::Action(action) = slot {
                let is_kept =
                    BAR_COMPACT.iter().any(|kept| matches!(kept, BarSlot::Action(kept) if kept.name == action.name));
                assert!(is_kept, "{} has no button on the compact bar", action.name);
            }
        }
        for info in tool::TOOLS.iter().filter(|info| !info.tool.is_design_only()) {
            let is_in_flyout = flyout_tools(BAR_COMPACT).any(|flyout| flyout.tool == info.tool);
            let is_reachable = is_tool_on_bar(BAR_COMPACT, info.tool) || is_in_flyout;
            assert!(is_reachable, "{} can't be picked on a narrow canvas", info.name);
        }
        assert!(flyout_tools(BAR_COMPACT).any(|info| info.tool == Tool::Wall));
        let in_whole_flyout: Vec<Tool> = flyout_tools(BAR).map(|info| info.tool).collect();
        assert_eq!(in_whole_flyout, vec![Tool::Scene, Tool::Rect, Tool::Ellipse, Tool::Pen]);
    }

    #[test]
    fn the_design_bar_has_every_design_tool_and_draft_bars_have_none() {
        for info in tool::TOOLS.iter().filter(|info| info.tool.is_design_only()) {
            assert!(is_tool_on_bar(DESIGN_BAR, info.tool), "{} is missing from the Design bar", info.name);
            assert!(!is_tool_on_bar(BAR, info.tool) && !is_tool_on_bar(BAR_COMPACT, info.tool));
        }
        assert!(add_entry(DESIGN_SPACE_ENTRY).is_some(), "the design space button needs its add entry");
    }

    #[test]
    fn both_bars_have_the_comment_balloon_and_the_comment_card_stays_an_add_entry() {
        for bar in [BAR, BAR_COMPACT, DESIGN_BAR] {
            assert!(bar.iter().any(|slot| matches!(slot, BarSlot::Comment)), "a bar has no balloon");
        }
        let card = add_entry("New comment").expect("Draft's comment card keeps its add entry");
        assert!(!is_on_bar(BAR, card), "the card is no longer a button, so the More flyout offers it");
        assert!(flyout_entries(BAR).any(|entry| entry.label == "New comment"));
    }

    #[test]
    fn c_in_a_design_space_turns_comment_mode_on_and_off_and_in_draft_it_stays_the_line_tool() {
        let mut app = test_app("design-comment-mode");
        let project = app.dispatch(Command::ProjectCreate(fc_core::command::ProjectCreate {
            name: "Test".into(),
        })).unwrap().boards[0];
        let space = app.dispatch(Command::BoardCreate(fc_core::command::BoardCreate {
            parent: project,
            name: "Design".into(),
            kind: fc_core::BoardKind::Design,
            at: None,
            wall: None,
            index: None,
        })).unwrap().boards[0];
        let ctx = egui::Context::default();
        app.open_board(project);
        crate::tool::press_key(&mut app, &ctx, Tool::Connect);
        assert_eq!(app.tool, Tool::Connect, "in Draft C is the Line tool");
        assert!(!canvas::comment_mode::is_active(&app));
        app.open_board(space);
        crate::tool::press_key(&mut app, &ctx, Tool::Connect);
        assert!(canvas::comment_mode::is_active(&app), "C turns comment mode on in Design");
        crate::tool::press_key(&mut app, &ctx, Tool::Connect);
        assert!(!canvas::comment_mode::is_active(&app), "and off again");
        canvas::comment_mode::enter(&mut app);
        app.set_tool(Tool::Rect);
        assert!(!canvas::comment_mode::is_active(&app), "picking a tool ends the mode");
    }

    #[test]
    fn a_narrow_canvas_gets_the_compact_bar_and_a_wide_one_the_whole_bar() {
        let wide = layout(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0)), false, false);
        let narrow = layout(Rect::from_min_size(Pos2::ZERO, vec2(784.0, 676.0)), false, false);
        assert!(!wide.is_compact);
        assert!(narrow.is_compact);
        assert!(!narrow.is_zoom_compact, "only a compact window gets the compact pill");
        assert!(!narrow.toolbar.intersects(narrow.zoom), "{narrow:?}");
    }

    #[test]
    fn a_compact_window_gets_the_compact_bar_and_pill_with_the_map_right_aligned_above() {
        let canvas = Rect::from_min_size(pos2(0.0, 44.0), vec2(1024.0, 676.0));
        let chrome = layout(canvas, true, false);
        assert!(chrome.is_compact && chrome.is_zoom_compact);
        assert_eq!(chrome.zoom.size(), ZOOM_SIZE_COMPACT);
        assert_eq!(chrome.minimap.right(), chrome.zoom.right());
        assert!(chrome.minimap.bottom() < chrome.zoom.top());
        assert!(!chrome.toolbar.intersects(chrome.zoom), "{chrome:?}");
    }

    #[test]
    fn short_labels_drop_the_menu_wording() {
        assert_eq!(short_label("New table"), "Table");
        assert_eq!(short_label("Add sound…"), "Sound");
        assert_eq!(short_label("New to-do list"), "To-do list");
        assert_eq!(short_label("Swatch"), "Swatch");
        assert_eq!(short_label("Upload a font…"), "Upload font");
    }

    #[test]
    fn the_toolbar_never_overlaps_the_zoom_pill_or_the_minimap() {
        for (width, is_compact_window) in (400..=2400).step_by(40).flat_map(|width| [(width, false), (width, true)]) {
            let canvas = Rect::from_min_size(pos2(240.0, 44.0), vec2(width as f32, 800.0));
            let chrome = layout(canvas, is_compact_window, false);
            assert!(!chrome.toolbar.intersects(chrome.zoom), "width {width}: {chrome:?}");
            assert!(!chrome.toolbar.intersects(chrome.minimap), "width {width}: {chrome:?}");
            assert!(chrome.minimap.bottom() < chrome.zoom.top(), "the map sits above the pill");
            assert!(chrome.zoom.right() <= canvas.right() - EDGE);
        }
    }

    #[test]
    fn on_a_wide_canvas_the_toolbar_is_centred_beside_the_pill() {
        let canvas = Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0));
        let chrome = layout(canvas, false, false);
        assert!((chrome.toolbar.center().x - canvas.center().x).abs() <= 1.0);
        assert_eq!(chrome.toolbar.bottom(), chrome.zoom.bottom());
    }
}
