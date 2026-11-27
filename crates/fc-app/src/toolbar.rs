//! The floating chrome over the canvas (kit `Toolbar/Draft`, `CanvasZoom`; screens D-02, D-05, D-13):
//!
//! - **Toolbar**, bottom centre: `[Select Hand] | [Note Heading To-do Link Upload Wall Board Line Comment] |
//!   [Design space] | [More ▾] [Draw]`, one line per button in [`BAR`] ([`BAR_COMPACT`] on a narrow canvas, kit
//!   E-05). More opens a flyout of tiles: the tools, then the item kinds' add entries (`cards::ADD_ENTRIES`), that
//!   have no button on the bar shown.
//!   The active tool is the accent button. A card tool's button can also be dragged onto the board.
//! - **Click to place** (D-05): a bar button or a flyout tile for an add entry arms it. The ghost follows the
//!   pointer (`canvas/create.rs`, with the hint pill) and the next click on the board runs the entry there. Esc,
//!   another tool or another board cancels it.
//! - **Zoom pill**, bottom right: `[− 100% +] | [fit] [minimap]`. The minimap card sits above it; both ask
//!   [`layout`] where they go, so they never overlap the toolbar. On a canvas too narrow for both side by side,
//!   the toolbar first moves left, then the pill and the map stack above it on the right.
//! - **Hint line**, bottom left: "<Tool> · <hint>" (or the import progress), while there is room left of the bar.
//!
//! While the Draw tool is on, the draw bar (`canvas/draw_mode.rs`) takes the toolbar's place and the zoom pill and
//! minimap step aside (kit D-08). Nothing here changes the model: buttons pick tools, run the actions and add
//! entries that dispatch their own commands, or change the camera and the minimap view preference (`view_set`).

use crate::app::FrankApp;
use crate::canvas::{self, cards::AddEntry};
use crate::icons::{self, Icon};
use crate::theme;
use crate::tool::{self, DraggedTool, Tool, ToolInfo};
use crate::widgets::{self, IconButtonSize};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Id, Margin, Order, PopupCloseBehavior, Pos2, Rect, RectAlign, Response,
    RichText, Sense, Stroke, Ui, Vec2, pos2, text::LayoutJob, vec2,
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
/// (4 + 32 + 48 + 32 + 2 + 9 + 1 + 32 + 4 + 32 + 4), as the kit's `CanvasZoom`.
const ZOOM_PADDING: f32 = 4.0;
const ZOOM_LABEL_WIDTH: f32 = 48.0;
const ZOOM_SIZE: Vec2 = vec2(200.0, 40.0);
/// The minimap card above the zoom pill, as wide as the pill (kit `CanvasZoom`).
const MINIMAP_HEIGHT: f32 = 132.0;
/// Zoom step factor for − and +.
const ZOOM_STEP: f32 = 1.25;
/// The hint line shows only with at least this much room left of the toolbar (screen points).
const HINT_MIN_WIDTH: f32 = 200.0;
/// The More flyout: tiles of 4 per row, each an icon over a label of up to two lines.
const TILE_SIZE: Vec2 = vec2(68.0, 64.0);
const TILE_COLUMNS: usize = 4;
const TILE_ICON_TOP: f32 = 10.0;
const TILE_LABEL_TOP: f32 = 36.0;
const FLYOUT_PADDING: i8 = 8;
/// The flyout's content width: one row of tiles.
const FLYOUT_WIDTH: f32 = TILE_SIZE.x * TILE_COLUMNS as f32 + SLOT_GAP * (TILE_COLUMNS - 1) as f32;
/// Hover time before a tooltip appears (egui's global default is 0.5 s).
const TIP_DELAY: f64 = 0.15;
/// After a tooltip closes, the next one within this time shows at once.
const TIP_GRACE: f64 = 0.3;
/// What the hint line and an armed button's tooltip say while an add entry waits for its click.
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

/// One place on the toolbar.
#[derive(Clone, Copy)]
pub enum BarSlot {
    Tool(Tool),
    Action(&'static ActionInfo),
    /// An item kind's add entry, found in `cards::ADD_ENTRIES` by its label. A click arms it (click to place).
    Add(&'static str),
    /// The kit's design space: Design mode isn't built, so the button is disabled with "Soon".
    DesignSpace,
    More,
    Divider,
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
    BarSlot::Add("New comment"),
    BarSlot::Divider,
    BarSlot::DesignSpace,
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
    BarSlot::DesignSpace,
    BarSlot::Divider,
    BarSlot::More,
    BarSlot::Tool(Tool::Draw),
];

/// Where the floating islands go on a canvas (screen points). The minimap (`canvas/minimap.rs`) reads it too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChromeLayout {
    /// The toolbar shows [`BAR_COMPACT`] instead of [`BAR`].
    pub is_compact: bool,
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
    let chrome = layout(canvas);
    let more_id = Id::unique("fc-toolbar-more");
    let slots = bar_slots(chrome.is_compact);
    island(&ctx, "fc-toolbar", chrome.toolbar.min, BAR_PADDING, |ui| toolbar_buttons(app, ui, more_id, slots));
    island(&ctx, "fc-zoom", chrome.zoom.min, ZOOM_PADDING, |ui| zoom_buttons(app, ui));
    hint_line(app, &ctx, canvas, chrome.toolbar);
}

/// Where the toolbar, the zoom pill and the minimap go on `canvas`. The whole bar when it fits beside the pill,
/// else the compact one.
pub fn layout(canvas: Rect) -> ChromeLayout {
    let bottom = canvas.bottom() - EDGE;
    let mut zoom = Rect::from_min_size(pos2(canvas.right() - EDGE - ZOOM_SIZE.x, bottom - ZOOM_SIZE.y), ZOOM_SIZE);
    let lowest_left = canvas.left() + EDGE;
    let room_right = zoom.left() - EDGE;
    let is_compact = lowest_left + bar_width(BAR) > room_right;
    let bar_size = vec2(bar_width(bar_slots(is_compact)), theme::TOOL_BUTTON_SIZE + 2.0 * BAR_PADDING);
    let centred_left = canvas.center().x - bar_size.x / 2.0;
    // Centred when it fits beside the pill, else moved left as far as it must, else centred with the pill above.
    let fits_beside = lowest_left + bar_size.x <= room_right;
    let left = if fits_beside { centred_left.min(room_right - bar_size.x) } else { centred_left };
    let toolbar = Rect::from_min_size(pos2(left.max(lowest_left), bottom - bar_size.y), bar_size);
    if !fits_beside {
        zoom = zoom.translate(vec2(0.0, toolbar.top() - ISLAND_GAP - zoom.bottom()));
    }
    let minimap_size = vec2(ZOOM_SIZE.x, MINIMAP_HEIGHT);
    let minimap = Rect::from_min_size(pos2(zoom.left(), zoom.top() - ISLAND_GAP - minimap_size.y), minimap_size);
    ChromeLayout { is_compact, toolbar: toolbar.round(), zoom: zoom.round(), minimap: minimap.round() }
}

fn slot_width(slot: BarSlot) -> f32 {
    match slot {
        BarSlot::Divider => DIVIDER_SLOT,
        BarSlot::More => MORE_WIDTH,
        BarSlot::Tool(_) | BarSlot::Action(_) | BarSlot::Add(_) | BarSlot::DesignSpace => theme::TOOL_BUTTON_SIZE,
    }
}

/// The buttons of the whole or the compact bar.
fn bar_slots(is_compact: bool) -> &'static [BarSlot] {
    if is_compact { BAR_COMPACT } else { BAR }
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
            BarSlot::DesignSpace => design_space_slot(ui, rect, id, more_id),
            BarSlot::More => more_button(app, ui, MoreButton { rect, id, popup_id: more_id, bar }, armed),
            BarSlot::Divider => divider(ui, rect),
        }
    }
}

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

/// The kit's design space button, disabled until Design mode exists.
// ponytail: Design mode is out of scope this run; the button only says so. Wire it when design spaces exist.
fn design_space_slot(ui: &Ui, rect: Rect, id: Id, more_id: Id) {
    let response = ui.interact(rect, id, Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, "Design space (soon)"));
    let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE_LG));
    icons::paint(ui.painter(), icon_rect, Icon::PenNib, theme::icon_disabled());
    let hint = "A space for screens you design. It comes with Design mode, which isn't built yet.";
    tooltip(&response, more_id, "Design space", Some("Soon"), Some(hint));
}

fn divider(ui: &Ui, slot: Rect) {
    let x = (slot.center().x).floor() + 0.5;
    let half = DIVIDER_HEIGHT / 2.0;
    let y_range = (slot.center().y - half)..=(slot.center().y + half);
    ui.painter().vline(x, y_range, Stroke::new(1.0, theme::border()));
}

/// "More ▾" (kit `ToolButton`, flyout: yes): an icon and a caret. It shows the active tool's or the armed
/// entry's icon, in the accent, when that tool or entry lives in the flyout.
// ponytail: move to widgets.rs as the kit's wide flyout ToolButton (widgets::tool_button draws a corner marker).
fn more_button(app: &mut FrankApp, ui: &Ui, button: MoreButton, armed: Option<&'static AddEntry>) {
    let MoreButton { rect, id, popup_id, bar } = button;
    let active_tool = app.tool.info();
    let armed_in_flyout = armed.filter(|entry| !is_on_bar(bar, entry));
    let is_tool_in_flyout = armed.is_none() && !is_tool_on_bar(bar, app.tool);
    let is_active = is_tool_in_flyout || armed_in_flyout.is_some();
    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let response = ui.interact(rect, id, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_active, "More"));
    let palette = theme::palette();
    let (fill, color) = if is_active {
        (palette.accent, palette.text_on_accent)
    } else if is_open || response.is_pointer_button_down_on() {
        (palette.bg_pressed, palette.icon_default)
    } else if response.hovered() {
        (palette.bg_hover, palette.icon_default)
    } else {
        (Color32::TRANSPARENT, palette.icon_default)
    };
    ui.painter().rect_filled(rect, theme::RADIUS_MD, fill);
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let icon = match (armed_in_flyout, is_tool_in_flyout) {
        (Some(entry), _) => entry.icon,
        (None, true) => active_tool.icon,
        (None, false) => Icon::DotsThree,
    };
    let icon_center = pos2(rect.left() + theme::TOOL_BUTTON_SIZE / 2.0, rect.center().y);
    icons::paint(ui.painter(), Rect::from_center_size(icon_center, Vec2::splat(theme::ICON_SIZE_LG)), icon, color);
    // The kit's caret: a filled 6 × 3 triangle pointing down.
    let caret = pos2(rect.right() - 10.0, rect.center().y);
    let points = vec![caret + vec2(-3.0, -1.5), caret + vec2(3.0, -1.5), caret + vec2(0.0, 1.5)];
    ui.painter().add(egui::Shape::convex_polygon(points, color, Stroke::NONE));

    match (armed_in_flyout, is_tool_in_flyout) {
        (Some(entry), _) => tooltip(&response, popup_id, &short_label(entry.label), None, Some(PLACING_HINT)),
        (None, true) => {
            let title = format!("More · {}", active_tool.name);
            tooltip(&response, popup_id, &title, Some(active_tool.key.name()), Some(active_tool.hint));
        }
        (None, false) => tooltip(&response, popup_id, "More", None, Some("Shapes, the pen, and every other card.")),
    }

    egui::Popup::menu(&response)
        .id(popup_id)
        .align(RectAlign::TOP_END)
        .align_alternatives(&[RectAlign::TOP_START, RectAlign::BOTTOM_END])
        .gap(BAR_PADDING + ISLAND_GAP)
        .close_behavior(PopupCloseBehavior::CloseOnClick)
        .frame(widgets::menu_frame().inner_margin(Margin::same(FLYOUT_PADDING)))
        .width(FLYOUT_WIDTH)
        .show(|ui| flyout(app, ui, armed, bar));
}

/// Where the More button sits and which bar it belongs to.
struct MoreButton {
    rect: Rect,
    id: Id,
    popup_id: Id,
    bar: &'static [BarSlot],
}

/// The More flyout (kit D-05): the tools and the add entries that have no button on `bar`, as tiles.
fn flyout(app: &mut FrankApp, ui: &mut Ui, armed: Option<&'static AddEntry>, bar: &'static [BarSlot]) {
    // The headers take the width they are given, so the flyout is held to one row of tiles.
    ui.set_width(FLYOUT_WIDTH);
    ui.spacing_mut().item_spacing = vec2(SLOT_GAP, SLOT_GAP);
    widgets::menu_header(ui, "More tools");
    let tools: Vec<&'static ToolInfo> = flyout_tools(bar).collect();
    for row in tools.chunks(TILE_COLUMNS) {
        ui.horizontal(|ui| {
            for info in row {
                let is_active = armed.is_none() && app.tool == info.tool;
                let response = tile(ui, info.icon, info.name, is_active);
                tooltip(&response, Id::NULL, info.name, Some(info.key.name()), Some(info.hint));
                if response.clicked() {
                    disarm(ui.ctx());
                    app.set_tool(info.tool);
                    ui.close();
                }
            }
        });
    }
    let entries: Vec<&'static AddEntry> = flyout_entries(bar).collect();
    if entries.is_empty() {
        return;
    }
    widgets::menu_header(ui, "More items");
    for row in entries.chunks(TILE_COLUMNS) {
        ui.horizontal(|ui| {
            for entry in row {
                let is_armed = armed.is_some_and(|armed| std::ptr::eq(armed, *entry));
                let name = short_label(entry.label);
                let response = tile(ui, entry.icon, &name, is_armed);
                tooltip(&response, Id::NULL, entry.label, None, Some(PLACING_HINT));
                if response.clicked() {
                    arm(app, ui.ctx(), entry);
                    ui.close();
                }
            }
        });
    }
}

/// A flyout tile: an icon over a label of up to two lines, centred. The active one is in the accent.
fn tile(ui: &mut Ui, icon: Icon, label: &str, is_active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(TILE_SIZE, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, is_active, label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let palette = theme::palette();
    let fill = if is_active {
        palette.accent_subtle
    } else if response.hovered() {
        palette.bg_hover
    } else {
        Color32::TRANSPARENT
    };
    let (icon_color, text_color) =
        if is_active { (palette.accent, palette.accent_text) } else { (palette.icon_default, palette.text_primary) };
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_MD, fill);
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let icon_center = pos2(rect.center().x, rect.top() + TILE_ICON_TOP + theme::ICON_SIZE_LG / 2.0);
    icons::paint(painter, Rect::from_center_size(icon_center, Vec2::splat(theme::ICON_SIZE_LG)), icon, icon_color);
    let mut job = LayoutJob::simple(label.to_owned(), theme::regular(theme::UI_SM), text_color, rect.width() - 8.0);
    job.halign = Align::Center;
    job.wrap.max_rows = 2;
    let galley = painter.layout_job(job);
    painter.galley(pos2(rect.center().x, rect.top() + TILE_LABEL_TOP), galley, text_color);
    response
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

/// Whether the entry has its own button on the bar.
fn is_on_bar(bar: &[BarSlot], entry: &AddEntry) -> bool {
    bar.iter().any(|slot| matches!(slot, BarSlot::Add(label) if *label == entry.label))
}

/// Whether the tool has its own button on `bar`.
fn is_tool_on_bar(bar: &[BarSlot], tool: Tool) -> bool {
    bar.iter().any(|slot| matches!(slot, BarSlot::Tool(on_bar) if *on_bar == tool))
}

/// The flyout's tools: every tool without a button on `bar`, in `tool::TOOLS` order.
fn flyout_tools(bar: &'static [BarSlot]) -> impl Iterator<Item = &'static ToolInfo> {
    tool::TOOLS.iter().filter(move |info| !is_tool_on_bar(bar, info.tool))
}

/// The flyout's entries: every add entry without a button on the bar.
fn flyout_entries(bar: &'static [BarSlot]) -> impl Iterator<Item = &'static AddEntry> {
    all_entries().filter(move |entry| !is_on_bar(bar, entry))
}

/// Short names for the add entries whose context-menu label doesn't shorten well: the file entry is the kit's
/// "File" tile (the bar's Upload button is another action), and two labels are too long for a tile.
const SHORT_NAMES: &[(&str, &str)] = &[
    ("Upload…", "File"),
    ("Image from the project…", "From project"),
    ("Upload a font…", "Upload font"),
];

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
    if ctx.input(|input| input.pointer.primary_clicked()) {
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
// Zoom pill and hint line
// ---------------------------------------------------------------------------------------------------------------

fn zoom_buttons(app: &mut FrankApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let zoom = app.canvas.cam.zoom;
        if widgets::icon_button(ui, Icon::MagnifyingGlassMinus, IconButtonSize::Large, false, "Zoom out").clicked() {
            app.canvas.set_zoom_centered(zoom / ZOOM_STEP);
        }
        if zoom_label(ui, zoom).on_hover_text("Zoom to 100% (Shift+0)").clicked() {
            app.canvas.set_zoom_centered(1.0);
        }
        if widgets::icon_button(ui, Icon::MagnifyingGlassPlus, IconButtonSize::Large, false, "Zoom in").clicked() {
            app.canvas.set_zoom_centered(zoom * ZOOM_STEP);
        }
        ui.add_space(2.0);
        widgets::vertical_separator(ui, DIVIDER_HEIGHT);
        ui.add_space(1.0);
        let fit_tip = "Fit the board (Shift+1)";
        if widgets::icon_button(ui, Icon::CornersOut, IconButtonSize::Large, false, fit_tip).clicked() {
            app.canvas.fit_requested = true;
        }
        ui.add_space(SLOT_GAP);
        let prefs = &mut app.canvas.view.prefs;
        let map_tip = if prefs.is_minimap_shown { "Hide the minimap" } else { "Show the minimap" };
        if widgets::icon_button(ui, Icon::MapTrifold, IconButtonSize::Large, false, map_tip).clicked() {
            prefs.is_minimap_shown = !prefs.is_minimap_shown;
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

/// "<Tool> · <hint>" left of the toolbar, clipped so it never runs under it. Hidden when there is no room.
fn hint_line(app: &FrankApp, ctx: &egui::Context, canvas: Rect, toolbar: Rect) {
    let left = canvas.left() + EDGE;
    let max_width = toolbar.left() - EDGE - left;
    if max_width < HINT_MIN_WIDTH {
        return;
    }
    // ponytail: while files copy, their progress takes over the hint line ("Importing · 3 of 30 files"). A
    // placeholder card at the drop point would show it in place; build that if the line goes unnoticed.
    let (title, detail) = match (crate::import::progress(app), armed_entry(ctx)) {
        (Some(progress), _) => ("Importing".to_owned(), progress),
        (None, Some(entry)) => (short_label(entry.label), PLACING_HINT.to_owned()),
        (None, None) => {
            let info = app.tool.info();
            (info.name.to_owned(), info.hint.to_owned())
        }
    };
    let color = theme::text_secondary();
    let mut job = LayoutJob::default();
    job.append(&title, 0.0, egui::TextFormat::simple(theme::medium(theme::UI_MD), color));
    job.append(" · ", 0.0, egui::TextFormat::simple(theme::regular(theme::UI_MD), color));
    job.append(&detail, 0.0, egui::TextFormat::simple(theme::regular(theme::UI_MD), color));
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let painter = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::unique("fc-toolbar-hint")));
    let galley = painter.layout_job(job);
    let pos = pos2(left, toolbar.center().y - galley.size().y / 2.0).round();
    painter.with_clip_rect(canvas).galley(pos, galley, color);
}

// ---------------------------------------------------------------------------------------------------------------
// Tooltips
// ---------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct TipState {
    widget: Id,
    since: f64,
    /// Last time this widget was seen hovered (detects leaving and coming back to the same button).
    seen_at: f64,
    shown_at: f64,
}

/// Quick tooltip above `response` (kit `Tooltip`, `bg/tooltip` in both themes): title, optional shortcut, optional
/// hint. Shows after `TIP_DELAY`, or at once when another toolbar tooltip was just open. Hidden while the popup
/// `more_id` is open or a button is held.
fn tooltip(response: &Response, more_id: Id, title: &str, key: Option<&str>, hint: Option<&str>) {
    let ctx = &response.ctx;
    let (now, is_down) = ctx.input(|i| (i.time, i.pointer.any_down()));
    if !response.hovered() || is_down || egui::Popup::is_id_open(ctx, more_id) {
        return;
    }
    let state_id = Id::unique("fc-toolbar-tip");
    let mut state = ctx.data(|d| d.get_temp::<TipState>(state_id)).unwrap_or(TipState {
        widget: Id::NULL,
        since: now,
        seen_at: f64::NEG_INFINITY,
        shown_at: f64::NEG_INFINITY,
    });
    if state.widget != response.id || now - state.seen_at > 0.1 {
        let was_recent = now - state.shown_at < TIP_GRACE;
        state.widget = response.id;
        state.since = if was_recent { now - TIP_DELAY } else { now };
    }
    state.seen_at = now;
    let waited = now - state.since;
    if waited < TIP_DELAY {
        ctx.request_repaint_after_secs((TIP_DELAY - waited) as f32);
    } else {
        state.shown_at = now;
        show_tip(response, title, key, hint);
    }
    ctx.data_mut(|d| d.insert_temp(state_id, state));
}

fn show_tip(response: &Response, title: &str, key: Option<&str>, hint: Option<&str>) {
    // The tooltip fill is dark in both themes, so its text is the white of text on the accent.
    let text = theme::palette().text_on_accent;
    let quiet = text.gamma_multiply(0.7);
    let frame = egui::Frame::new()
        .fill(theme::bg_tooltip())
        .corner_radius(theme::RADIUS_MD)
        .inner_margin(Margin::symmetric(8, 4))
        .shadow(theme::shadow_sm());
    egui::Popup::from_response(response)
        .id(response.id.with("tip"))
        .kind(egui::PopupKind::Tooltip)
        .align(RectAlign::TOP)
        .align_alternatives(&[RectAlign::TOP_START, RectAlign::TOP_END])
        .gap(BAR_PADDING + ISLAND_GAP)
        .sense(Sense::hover())
        .frame(frame)
        .show(|ui| {
            ui.set_max_width(240.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let title = RichText::new(title).font(theme::medium(theme::UI_SM)).color(text);
                ui.add(egui::Label::new(title).selectable(false));
                if let Some(key) = key {
                    let key = RichText::new(key).font(theme::regular(theme::UI_SM)).color(quiet);
                    ui.add(egui::Label::new(key).selectable(false));
                }
            });
            if let Some(hint) = hint {
                let hint = RichText::new(hint).font(theme::regular(theme::UI_SM)).color(quiet);
                ui.add(egui::Label::new(hint).selectable(false).wrap());
            }
        });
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
    fn the_compact_bar_keeps_every_action_and_the_flyout_takes_every_other_tool() {
        for slot in BAR {
            if let BarSlot::Action(action) = slot {
                let is_kept =
                    BAR_COMPACT.iter().any(|kept| matches!(kept, BarSlot::Action(kept) if kept.name == action.name));
                assert!(is_kept, "{} has no button on the compact bar", action.name);
            }
        }
        for info in tool::TOOLS {
            let is_in_flyout = flyout_tools(BAR_COMPACT).any(|flyout| flyout.tool == info.tool);
            let is_reachable = is_tool_on_bar(BAR_COMPACT, info.tool) || is_in_flyout;
            assert!(is_reachable, "{} can't be picked on a narrow canvas", info.name);
        }
        assert!(flyout_tools(BAR_COMPACT).any(|info| info.tool == Tool::Wall));
        let in_whole_flyout: Vec<Tool> = flyout_tools(BAR).map(|info| info.tool).collect();
        assert_eq!(in_whole_flyout, vec![Tool::Scene, Tool::Rect, Tool::Ellipse, Tool::Pen]);
    }

    #[test]
    fn a_narrow_canvas_gets_the_compact_bar_and_a_wide_one_the_whole_bar() {
        let wide = layout(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0)));
        let narrow = layout(Rect::from_min_size(Pos2::ZERO, vec2(784.0, 676.0)));
        assert!(!wide.is_compact);
        assert!(narrow.is_compact);
        assert!(!narrow.toolbar.intersects(narrow.zoom), "{narrow:?}");
    }

    #[test]
    fn short_labels_drop_the_menu_wording() {
        assert_eq!(short_label("New table"), "Table");
        assert_eq!(short_label("Add sound…"), "Sound");
        assert_eq!(short_label("New to-do list"), "To-do list");
        assert_eq!(short_label("Swatch"), "Swatch");
        assert_eq!(short_label("Upload…"), "File", "not a second Upload beside the bar's");
    }

    #[test]
    fn the_toolbar_never_overlaps_the_zoom_pill_or_the_minimap() {
        for width in (400..=2400).step_by(40) {
            let canvas = Rect::from_min_size(pos2(240.0, 44.0), vec2(width as f32, 800.0));
            let chrome = layout(canvas);
            assert!(!chrome.toolbar.intersects(chrome.zoom), "width {width}: {chrome:?}");
            assert!(!chrome.toolbar.intersects(chrome.minimap), "width {width}: {chrome:?}");
            assert!(chrome.minimap.bottom() < chrome.zoom.top(), "the map sits above the pill");
            assert!(chrome.zoom.right() <= canvas.right() - EDGE);
        }
    }

    #[test]
    fn on_a_wide_canvas_the_toolbar_is_centred_beside_the_pill() {
        let canvas = Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0));
        let chrome = layout(canvas);
        assert!((chrome.toolbar.center().x - canvas.center().x).abs() <= 1.0);
        assert_eq!(chrome.toolbar.bottom(), chrome.zoom.bottom());
    }
}
