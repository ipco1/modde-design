//! The Unsorted tray in the app (DR7.3): what waits on the open board without a place on its canvas.
//!
//! Two views of the same list (pen `LeftPanel/Draft/unsorted` and the floating `Sin ordenar` card in D-07):
//! - [`panel_tab`]: the left panel's Unsorted tab, with a search field.
//! - [`show`]: the island at the canvas's bottom-left. Closed, it is a row of buttons (the tray and its count, the
//!   label manager, the active label filter); open, the tray's list sits above that row.
//!
//! Drag an entry onto the canvas to place it under the pointer (DR7.3.2), or click it to place it in the middle of
//! the view. "Send to Unsorted tray" in the item menu sends the selection (DR7.3.3). An entry's trash button (shown
//! on hover) and its menu's Delete delete it straight from the tray: it goes to the project's trash, and Restore
//! there puts it back in the tray. All of these are `Command::Tray`.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::media::{MediaCache, MediaFrame};
use crate::theme;
use crate::widgets::{self, BadgeKind, IconButtonSize, MenuRowKind, TooltipExt};
use eframe::egui::{self, Align2, Color32, Margin, Order, Painter, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use fc_core::author::unix_ms_now;
use fc_core::command::Command;
use fc_core::items::clip::item_plain_text;
use fc_core::MediaKind;
use fc_core::model::{Id, Item, ItemKind};
use fc_core::tray::{TrayCommand, TrayDelete, TrayPlace, TraySend};
use fc_core::workspace::BoardId;
use crate::i18n::tr;

/// Gap between the island and the canvas's left edge (screen points).
const ISLAND_INSET: f32 = 12.0;
/// Gap between the island's bottom and the canvas's bottom (screen points): above the toolbar row and its hint line
/// (the toolbar's 48 px island, 12 px from the edge, plus a 12 px gap).
const ISLAND_BOTTOM_OFFSET: f32 = 72.0;
/// Inner padding of the island (points).
const ISLAND_PADDING: i8 = 8;
/// Width of the open island's list (points), the pen's floating card.
const ISLAND_LIST_WIDTH: f32 = 232.0;
/// Most height the island's list takes before it scrolls (points): five entries.
const ISLAND_LIST_MAX_HEIGHT: f32 = 5.0 * ENTRY_STEP;
/// Height of one entry (`UnsortedItem`, points).
const ENTRY_HEIGHT: f32 = 52.0;
/// Gap between two entries (points).
const ENTRY_GAP: f32 = 8.0;
/// One entry plus the gap below it, what `ScrollArea::show_rows` steps by.
const ENTRY_STEP: f32 = ENTRY_HEIGHT + ENTRY_GAP;
/// Side of an entry's thumbnail (points).
const THUMB_SIDE: f32 = 40.0;
/// Space between an entry's edge and its thumbnail (points): centres the 40 px thumbnail in the 52 px entry.
const THUMB_INSET: f32 = 6.0;
/// The drag handle's column, shown on hover (points).
const HANDLE_WIDTH: f32 = 16.0;
/// Space between the thumbnail and the text (points).
const TEXT_GAP: f32 = 8.0;
/// Space around the left panel tab's content (points).
const PANEL_PADDING: f32 = 8.0;
/// Longest title shown for an entry (characters).
const TITLE_CHARS: usize = 60;
/// How often the "5 min ago" times are worked out again (ms).
const AGO_REFRESH_MS: u64 = 60_000;

/// Room the trash button's panel-coloured patch takes around the button (points).
const DELETE_PATCH_MARGIN: f32 = 2.0;

/// Names of the two entry lists, for their scroll areas and row ids.
const PANEL_LIST: &str = "fc-tray-panel-list";
const ISLAND_LIST: &str = "fc-tray-island-list";

/// An Unsorted tray entry being dragged onto the canvas.
#[derive(Clone, Copy, Debug)]
pub struct TrayDrag(pub Id);

/// What the user did to an entry this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryAction {
    /// Place it in the middle of the view (a click, or the menu's "Place on canvas").
    Place(Id),
    /// Delete it from the tray (its trash button, or the menu's "Delete").
    Delete(Id),
}

/// The left panel tab's search and the entries both views draw, worked out once per change.
#[derive(Default)]
pub struct TrayPanelState {
    /// What is typed in the tab's search field.
    pub filter: String,
    cache: EntryCache,
    /// The entry count and the board revision it was counted at, so the tab badge and the island don't count the
    /// tray (a pass that builds a set of its items) several times a frame.
    count: Option<(CountKey, usize)>,
    /// The pass the drag ghost was last painted in: the tab and the island both offer to paint it.
    ghost_pass: Option<u64>,
}

#[derive(Clone, Copy, PartialEq)]
struct CountKey {
    revision: u64,
    board: BoardId,
}

#[derive(Default)]
struct EntryCache {
    key: Option<EntryCacheKey>,
    /// Every entry, newest first.
    entries: Vec<Entry>,
}

#[derive(Clone, PartialEq)]
struct EntryCacheKey {
    revision: u64,
    board: BoardId,
    /// The minute the times were worked out in, so "5 min ago" moves on.
    minute: u64,
}

/// One entry as the list shows it.
#[derive(Clone)]
struct Entry {
    id: Id,
    title: String,
    /// The lowercase title, for the search field.
    title_lowercase: String,
    /// "Image · 2 h ago".
    meta: String,
    thumb: Thumb,
}

/// What goes in an entry's 40 px square.
#[derive(Clone)]
enum Thumb {
    /// A picture of the media, from the media cache.
    Media { asset: String, kind: MediaKind },
    /// The kind's icon on a grey tile.
    Icon(Icon),
}

// ---------------------------------------------------------------------------------------------------------------
// Left panel tab
// ---------------------------------------------------------------------------------------------------------------

/// The left panel's Unsorted tab: search, a hint, and the entries (`LeftPanel/Draft/unsorted`).
pub fn panel_tab(app: &mut FrankApp, ui: &mut egui::Ui) {
    refresh_entries(app);
    let margin = Margin::same(PANEL_PADDING as i8);
    let mut action: Option<EntryAction> = None;
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        let hint = "Search the tray";
        crate::projects::search_field(ui, &mut app.projects_ui.tray.filter, hint, "fc-tray-search");
        ui.add_space(8.0);
        let help = "Cards dropped on this board's card or sent from the item menu wait here. Drag one onto the canvas.";
        let help_text = egui::RichText::new(help).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
        ui.add(egui::Label::new(help_text).wrap());
        ui.add_space(8.0);
        let needle = app.projects_ui.tray.filter.trim().to_lowercase();
        let FrankApp { projects_ui, media, .. } = app;
        let shown: Vec<&Entry> =
            projects_ui.tray.cache.entries.iter().filter(|entry| entry.title_lowercase.contains(&needle)).collect();
        if shown.is_empty() {
            let empty = if needle.is_empty() { "Nothing waits here." } else { "No cards match" };
            let empty_text = egui::RichText::new(empty).font(theme::regular(theme::UI_MD)).color(theme::text_secondary());
            ui.label(empty_text);
            return;
        }
        action = entry_list(ui, media, &shown, PANEL_LIST, f32::INFINITY);
    });
    if let Some(action) = action {
        carry_out(app, action);
    }
    paint_drag_ghost(app, ui.ctx());
}

/// The tray's entry count, for the left panel's tab badge and the island. Counted once per board change.
pub fn count(app: &mut FrankApp) -> usize {
    let key = CountKey { revision: app.doc_revision, board: app.current };
    let cached = &mut app.projects_ui.tray.count;
    if let Some((counted_at, count)) = *cached
        && counted_at == key
    {
        return count;
    }
    let count = app.doc.tray.count();
    *cached = Some((key, count));
    count
}

// ---------------------------------------------------------------------------------------------------------------
// Canvas island
// ---------------------------------------------------------------------------------------------------------------

/// The island at the canvas's bottom-left: the tray (when it has anything), labels, the active filter.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, rect: Rect) {
    let ctx = ui.ctx().clone();
    if app.organise_ui.is_tray_open {
        refresh_entries(app);
    }
    let corner = pos2(rect.left() + ISLAND_INSET, rect.bottom() - ISLAND_BOTTOM_OFFSET);
    let mut action: Option<EntryAction> = None;
    egui::Area::new(egui::Id::unique("fc-organise-island"))
        .order(Order::Foreground)
        .pivot(Align2::LEFT_BOTTOM)
        .fixed_pos(corner)
        .constrain(false)
        .show(&ctx, |ui| {
            island_frame().show(ui, |ui| {
                if app.organise_ui.is_tray_open {
                    action = island_list(app, ui);
                    ui.add_space(4.0);
                    widgets::separator(ui);
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| buttons(app, ui));
            });
        });
    if let Some(action) = action {
        carry_out(app, action);
    }
    paint_drag_ghost(app, &ctx);
}

/// The island's card: panel fill, hairline, `radius/lg`, `shadow/md` (the pen's floating Unsorted card).
fn island_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(theme::bg_panel())
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(theme::RADIUS_LG)
        .shadow(theme::shadow_md())
        .inner_margin(Margin::same(ISLAND_PADDING))
}

/// The open island's header ("Unsorted" and its count) and entries. Returns what was done to an entry this frame.
fn island_list(app: &mut FrankApp, ui: &mut egui::Ui) -> Option<EntryAction> {
    ui.set_width(ISLAND_LIST_WIDTH);
    ui.horizontal(|ui| {
        ui.set_height(theme::ICON_BUTTON_SIZE);
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(theme::ICON_SIZE), Sense::hover());
        icons::paint(ui.painter(), icon_rect, Icon::Tray, theme::icon_default());
        let title =
            egui::RichText::new(tr("Unsorted")).font(theme::semibold(theme::UI_MD)).color(theme::text_primary());
        ui.label(title);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::badge(ui, BadgeKind::Count, &count(app).to_string());
        });
    });
    ui.add_space(4.0);
    let FrankApp { projects_ui, media, .. } = app;
    let entries: Vec<&Entry> = projects_ui.tray.cache.entries.iter().collect();
    if entries.is_empty() {
        let hint = "Nothing waits here. Cards dropped on this board's card, or sent from the item menu, land here.";
        let hint_text = egui::RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary());
        ui.add(egui::Label::new(hint_text).wrap());
        return None;
    }
    entry_list(ui, media, &entries, ISLAND_LIST, ISLAND_LIST_MAX_HEIGHT)
}

/// The island's bottom row: the tray toggle and its count, the label manager, the active label filter.
fn buttons(app: &mut FrankApp, ui: &mut egui::Ui) {
    let count = count(app);
    if count > 0 || app.organise_ui.is_tray_open {
        let is_open = app.organise_ui.is_tray_open;
        let tooltip = if is_open { "Close the Unsorted tray" } else { "Unsorted tray" };
        let tray = widgets::icon_button(ui, Icon::Tray, IconButtonSize::Small, is_open, tooltip);
        let label = egui::RichText::new(tr("Unsorted")).font(theme::regular(theme::UI_MD)).color(theme::text_primary());
        let label_response = ui.add(egui::Label::new(label).sense(Sense::click()));
        let badge = widgets::badge(ui, BadgeKind::Count, &count.to_string()).interact(Sense::click());
        if tray.clicked() || label_response.clicked() || badge.clicked() {
            app.organise_ui.is_tray_open = !is_open;
        }
        widgets::vertical_separator(ui, theme::ICON_SIZE);
    }
    let is_manager_open = app.organise_ui.is_manager_open;
    if widgets::icon_button(ui, Icon::Tag, IconButtonSize::Small, is_manager_open, "Labels").clicked() {
        app.organise_ui.is_manager_open = !is_manager_open;
    }
    let Some(filter) = app.organise_ui.filter else { return };
    let labels = &app.ws.project_info(app.current).labels;
    let name = labels.iter().find(|label| label.id == filter).map(|label| label.name.clone());
    let Some(name) = name else { return };
    let chip_text = egui::RichText::new(format!("Showing {name}")).color(theme::accent_text());
    let chip = ui.add(egui::Button::new(chip_text).fill(theme::accent_subtle()));
    let clear = widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Clear the label filter");
    if clear.clicked() || chip.clicked() {
        app.organise_ui.filter = None;
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Entries (shared by the tab and the island)
// ---------------------------------------------------------------------------------------------------------------

/// Works the entries out again when the board, its content or the minute changed.
fn refresh_entries(app: &mut FrankApp) {
    let now_ms = unix_ms_now();
    let key = EntryCacheKey { revision: app.doc_revision, board: app.current, minute: now_ms / AGO_REFRESH_MS };
    let cache = &mut app.projects_ui.tray.cache;
    if cache.key.as_ref() == Some(&key) {
        return;
    }
    cache.entries = app.doc.tray.entries().map(|item| entry_of(item, now_ms)).collect();
    cache.entries.reverse();
    cache.key = Some(key);
}

fn entry_of(item: &Item, now_ms: u64) -> Entry {
    let title = title(item);
    let kind = item.kind.label();
    let meta = match &item.created {
        Some(stamp) => format!("{kind} · {}", crate::versions::ago(stamp.at_ms, now_ms)),
        None => kind.to_owned(),
    };
    let thumb = match &item.kind {
        ItemKind::Media { asset, media } => Thumb::Media { asset: asset.clone(), kind: *media },
        other => Thumb::Icon(kind_icon(other)),
    };
    Entry { id: item.id, title_lowercase: title.to_lowercase(), title, meta, thumb }
}

/// The first line of an entry's words, or its name, or its kind.
fn title(item: &Item) -> String {
    let words = item_plain_text(item).unwrap_or_default();
    let first_line = words.lines().find(|line| !line.trim().is_empty()).unwrap_or("").trim();
    let text = if first_line.is_empty() { item.name.trim() } else { first_line };
    let text = if text.is_empty() { item.kind.label() } else { text };
    text.chars().take(TITLE_CHARS).collect()
}

/// The icon a kind shows in the tray when it has no picture.
pub(crate) fn kind_icon(kind: &ItemKind) -> Icon {
    match kind {
        ItemKind::Note { .. } | ItemKind::Scene { .. } => Icon::Note,
        ItemKind::Text { .. } => Icon::TextT,
        ItemKind::Rect { .. } => Icon::Square,
        ItemKind::Ellipse => Icon::Circle,
        ItemKind::Path { .. } | ItemKind::Drawing(_) => Icon::PenNib,
        ItemKind::Media { media: MediaKind::Image, .. } | ItemKind::ImageStack(_) => Icon::Image,
        ItemKind::Media { media: MediaKind::Gif, .. } => Icon::Gif,
        ItemKind::Media { media: MediaKind::Video, .. } => Icon::FilmStrip,
        ItemKind::Wall { .. } => Icon::Columns,
        ItemKind::BoardRef { .. } | ItemKind::BoardShortcut { .. } => Icon::SquaresFour,
        ItemKind::FramePreview(_) => Icon::FrameCorners,
        ItemKind::Page(_) => Icon::FileText,
        ItemKind::Bookmark(_) => Icon::Link,
        ItemKind::Map(_) => Icon::MapPin,
        ItemKind::File(_) => Icon::File,
        ItemKind::Swatch(_) => Icon::Palette,
        ItemKind::Font(_) => Icon::TextAa,
        ItemKind::Todo(_) | ItemKind::Ticket(_) => Icon::CheckSquare,
        ItemKind::Table(_) => Icon::Table,
        ItemKind::Kanban(_) => Icon::Columns,
        ItemKind::Comment(_) => Icon::ChatCircle,
        ItemKind::Audio(_) => Icon::MusicNotes,
        ItemKind::GuideStep(_) => Icon::ListChecks,
        ItemKind::Frame(_) => Icon::Hash,
        ItemKind::FreeWall(_) => Icon::SelectionAll,
        ItemKind::Zone(_) => Icon::CornersOut,
        ItemKind::Polygon(polygon) if polygon.is_star() => Icon::Star,
        ItemKind::Polygon(_) => Icon::Polygon,
        ItemKind::Group(_) => Icon::BoundingBox,
        ItemKind::Icon(_) => Icon::Star,
    }
}

/// The entries in a scroll area that lays out only the rows on screen. Returns what was done to an entry this frame.
fn entry_list(
    ui: &mut egui::Ui,
    media: &mut MediaCache,
    entries: &[&Entry],
    salt: &str,
    max_height: f32,
) -> Option<EntryAction> {
    let mut action = None;
    ui.spacing_mut().item_spacing.y = ENTRY_GAP;
    egui::ScrollArea::vertical().id_salt(salt).max_height(max_height).auto_shrink([false, true]).show_rows(
        ui,
        ENTRY_HEIGHT,
        entries.len(),
        |ui, range| {
            for entry in &entries[range] {
                action = entry_row(ui, media, entry, salt).or(action);
            }
        },
    );
    action
}

/// One entry (`UnsortedItem`): thumbnail, title and kind · time, draggable onto the canvas. A click places it, its
/// trash button (while the pointer is on the row) and its menu delete it.
/// `list` names the list the row is in, so the tab and the island give the same entry different ids.
fn entry_row(ui: &mut egui::Ui, media: &mut MediaCache, entry: &Entry, list: &str) -> Option<EntryAction> {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ENTRY_HEIGHT));
    let response = ui.interact(rect, entry_id(list, entry.id), Sense::click_and_drag());
    response.dnd_set_drag_payload(TrayDrag(entry.id));
    let is_dragged = egui::DragAndDrop::payload::<TrayDrag>(ui.ctx()).is_some_and(|drag| drag.0 == entry.id);
    // `contains_pointer` stays true over the trash button, which takes the hover from the row.
    let is_pointed_at = response.hovered() || response.contains_pointer();
    paint_entry(ui.painter(), media, rect, entry, is_pointed_at || is_dragged);
    let mut action = None;
    if is_pointed_at && !is_dragged && delete_button(ui, rect).clicked() {
        action = Some(EntryAction::Delete(entry.id));
    }
    let tooltip = "Drag onto the canvas, or click to place it in the middle of the view";
    let response = response.on_hover_cursor(egui::CursorIcon::Grab).tooltip(tooltip);
    if response.clicked() && action.is_none() {
        action = Some(EntryAction::Place(entry.id));
    }
    let menu = egui::Popup::context_menu(&response).frame(widgets::menu_frame());
    menu.show(|ui| {
        if let Some(chosen) = entry_menu(ui, entry.id) {
            action = Some(chosen);
        }
    });
    action
}

/// The row's trash button, at its right end over a panel-coloured patch so the title doesn't show through.
// ponytail: the Pencil kit's `UnsortedItem` has no delete control; this is a Small icon button on hover.
fn delete_button(ui: &mut egui::Ui, row: Rect) -> egui::Response {
    let rect = delete_button_rect(row);
    ui.painter().rect_filled(rect.expand(DELETE_PATCH_MARGIN), theme::RADIUS_SM, theme::bg_panel());
    let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    widgets::icon_button(&mut buttons, Icon::Trash, IconButtonSize::Small, false, "Delete")
}

/// Where the trash button sits on a row: its right end, centred.
pub(crate) fn delete_button_rect(row: Rect) -> Rect {
    let side = theme::ICON_BUTTON_SIZE;
    let center = pos2(row.right() - THUMB_INSET - side * 0.5, row.center().y);
    Rect::from_center_size(center, Vec2::splat(side))
}

/// The row's context menu: Place on canvas and Delete (what the click and the trash button do, for those who use
/// the menu). Returns the one chosen.
fn entry_menu(ui: &mut egui::Ui, item: Id) -> Option<EntryAction> {
    let mut chosen = None;
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Place on canvas", "").clicked() {
        chosen = Some(EntryAction::Place(item));
    }
    if widgets::menu_row(ui, MenuRowKind::Danger, Some(Icon::Trash), "Delete", "").clicked() {
        chosen = Some(EntryAction::Delete(item));
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

/// The id of an entry's row in `list`.
fn entry_id(list: &str, item: Id) -> egui::Id {
    egui::Id::unique((list, item))
}

/// The id of an entry's row in the left panel's tab (tests click it).
#[cfg(test)]
pub(crate) fn panel_entry_id(item: Id) -> egui::Id {
    entry_id(PANEL_LIST, item)
}

/// The id of an entry's row in the canvas island's list (tests click it).
#[cfg(test)]
pub(crate) fn island_entry_id(item: Id) -> egui::Id {
    entry_id(ISLAND_LIST, item)
}

/// Paints an entry into `rect`. `shows_handle` draws the hover look: a stronger border and the drag handle.
fn paint_entry(painter: &Painter, media: &mut MediaCache, rect: Rect, entry: &Entry, shows_handle: bool) {
    let border = if shows_handle { theme::border_strong() } else { theme::border() };
    painter.rect(rect, theme::RADIUS_LG, theme::bg_panel(), Stroke::new(1.0, border), StrokeKind::Inside);
    let mut left = rect.left() + THUMB_INSET;
    if shows_handle {
        let handle_rect = Rect::from_min_size(pos2(left, rect.top()), vec2(HANDLE_WIDTH, rect.height()));
        let handle_icon = Rect::from_center_size(handle_rect.center(), Vec2::splat(theme::ICON_SIZE));
        icons::paint(painter, handle_icon, Icon::DotsSixVertical, theme::icon_secondary());
        left = handle_rect.right();
    }
    let thumb_rect = Rect::from_min_size(pos2(left, rect.center().y - THUMB_SIDE * 0.5), Vec2::splat(THUMB_SIDE));
    paint_thumb(painter, media, thumb_rect, &entry.thumb);
    let text_left = thumb_rect.right() + TEXT_GAP;
    let text_width = rect.right() - THUMB_INSET - text_left;
    let title = truncated(painter, &entry.title, theme::medium(theme::UI_MD), theme::text_primary(), text_width);
    let meta = truncated(painter, &entry.meta, theme::regular(theme::UI_SM), theme::text_secondary(), text_width);
    let lines_height = title.size().y + meta.size().y;
    let top = rect.center().y - lines_height * 0.5;
    let meta_top = top + title.size().y;
    painter.galley(pos2(text_left, top), title, theme::text_primary());
    painter.galley(pos2(text_left, meta_top), meta, theme::text_secondary());
}

/// The thumbnail: a square crop of the media near the size it covers, or the kind's icon on a grey tile. A grey
/// tile while the picture loads.
fn paint_thumb(painter: &Painter, media: &mut MediaCache, rect: Rect, thumb: &Thumb) {
    let corner = theme::RADIUS_SM;
    match thumb {
        Thumb::Media { asset, kind } => {
            // A still: a GIF shows its first frame, so an open tray never animates (no repaints while idle). Asked
            // with the item's own kind, so a GIF that is also on the canvas keeps one cache entry.
            let display_px = rect.width() * painter.pixels_per_point();
            match media.still_sized(painter.ctx(), asset, *kind, display_px) {
                MediaFrame::Ready { texture, size } => {
                    let shape = egui::epaint::RectShape::filled(rect, corner, Color32::WHITE)
                        .with_texture(texture, square_uv(size));
                    painter.add(shape);
                }
                MediaFrame::Loading | MediaFrame::Failed(_) => {
                    painter.rect_filled(rect, corner, theme::bg_input());
                }
            }
        }
        Thumb::Icon(icon) => {
            painter.rect_filled(rect, corner, theme::bg_input());
            let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(theme::ICON_SIZE));
            icons::paint(painter, icon_rect, *icon, theme::icon_secondary());
        }
    }
}

/// The centred square of an image of `natural` size, as a UV rect.
fn square_uv(natural: Vec2) -> Rect {
    if natural.x <= 0.0 || natural.y <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let side = natural.x.min(natural.y);
    let half = vec2(side / natural.x, side / natural.y) * 0.5;
    Rect::from_min_max(pos2(0.5 - half.x, 0.5 - half.y), pos2(0.5 + half.x, 0.5 + half.y))
}

fn truncated(
    painter: &Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(0.0));
    painter.layout_job(job)
}

/// The dragged entry, drawn as its row under the pointer, once per pass.
fn paint_drag_ghost(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(drag) = egui::DragAndDrop::payload::<TrayDrag>(ctx) else { return };
    let Some(pointer) = ctx.pointer_interact_pos() else { return };
    let pass = ctx.cumulative_pass_nr();
    if app.projects_ui.tray.ghost_pass == Some(pass) {
        return;
    }
    app.projects_ui.tray.ghost_pass = Some(pass);
    let FrankApp { projects_ui, media, .. } = app;
    let Some(entry) = projects_ui.tray.cache.entries.iter().find(|entry| entry.id == drag.0) else { return };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let layer = egui::LayerId::new(Order::Tooltip, egui::Id::unique("fc-tray-drag"));
    let painter = ctx.layer_painter(layer);
    let ghost = Rect::from_min_size(pointer + vec2(12.0, 8.0), vec2(ISLAND_LIST_WIDTH, ENTRY_HEIGHT));
    let shadow = theme::shadow_md().as_shape(ghost, theme::RADIUS_LG);
    painter.add(shadow);
    paint_entry(&painter, media, ghost, entry, true);
}

// ---------------------------------------------------------------------------------------------------------------
// Placing and sending
// ---------------------------------------------------------------------------------------------------------------

/// An entry dragged from the tray and released over the canvas lands under the pointer (DR7.3.2).
pub fn drop_on_canvas(app: &mut FrankApp, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
    // `dnd_release_payload` takes any payload, so look at its type first and leave other drags alone.
    if !egui::DragAndDrop::has_payload_of_type::<TrayDrag>(ui.ctx()) {
        return;
    }
    let Some(dragged) = response.dnd_release_payload::<TrayDrag>() else { return };
    let Some(screen) = ui.input(|input| input.pointer.latest_pos()) else { return };
    let point = app.canvas.cam.to_world(rect, screen);
    place_entry(app, dragged.0, point);
}

fn carry_out(app: &mut FrankApp, action: EntryAction) {
    match action {
        EntryAction::Place(item) => place_in_view(app, item),
        EntryAction::Delete(item) => delete_entry(app, item),
    }
}

/// Deletes a tray entry straight from the tray (DR7.3), with the cards in it and the drawings stuck to it. It goes to
/// the project's trash, whose Restore puts it back in this tray, and Undo brings it back at once.
pub fn delete_entry(app: &mut FrankApp, item: Id) {
    let delete = TrayDelete { board: app.current, items: vec![item] };
    if app.dispatch(Command::Tray(TrayCommand::Delete(delete))).is_ok() {
        app.status = "Deleted from the tray. Restore it from the trash.".into();
    }
}

/// A clicked entry lands in the middle of the canvas's view.
fn place_in_view(app: &mut FrankApp, item: Id) {
    let rect = app.canvas.rect;
    let center = app.canvas.cam.to_world(rect, rect.center());
    place_entry(app, item, center);
}

/// Places a tray entry centred at `point` (world units) and selects it.
pub fn place_entry(app: &mut FrankApp, item: Id, point: fc_core::math::V2) {
    let place = TrayPlace { board: app.current, items: vec![item], at: Some(point) };
    if app.dispatch(Command::Tray(TrayCommand::Place(place))).is_ok() {
        app.sel.set(item);
    }
}

/// "Send to Unsorted tray" for the selection's unlocked items that aren't board cards.
pub fn send_entry(app: &mut FrankApp, ui: &mut egui::Ui) {
    let is_sendable = |item: &Item| !item.is_locked && !matches!(item.kind, ItemKind::BoardRef { .. });
    let selected: std::collections::HashSet<Id> = app.sel.items.iter().copied().collect();
    let is_picked = |item: &&Item| selected.contains(&item.id) && is_sendable(item);
    let items: Vec<Id> = app.doc.items.iter().filter(is_picked).map(|item| item.id).collect();
    if items.is_empty() {
        return;
    }
    if widgets::menu_row(ui, widgets::MenuRowKind::Default, Some(Icon::Tray), "Send to Unsorted tray", "").clicked() {
        ui.close();
        let send = TraySend { board: app.current, items };
        if app.dispatch(Command::Tray(TrayCommand::Send(send))).is_ok() {
            app.sel.clear();
            app.organise_ui.is_tray_open = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::author::{Author, Stamp};

    fn note(text: &str) -> Item {
        let transform = fc_core::model::Transform::new(fc_core::V2::ZERO, fc_core::v2(240.0, 120.0));
        Item::new(1, "Note".into(), ItemKind::Note { text: text.into() }, transform)
    }

    #[test]
    fn an_entry_title_is_its_first_line_of_words_else_its_name_else_its_kind() {
        assert_eq!(title(&note("\n  fog over the moor  \nsecond")), "fog over the moor");
        let mut unnamed = note("");
        assert_eq!(title(&unnamed), "Note");
        unnamed.name = String::new();
        assert_eq!(title(&unnamed), "Note", "falls back to the kind's label");
    }

    #[test]
    fn an_entry_meta_says_its_kind_and_how_long_ago_it_was_made() {
        let mut item = note("fog");
        assert_eq!(entry_of(&item, 0).meta, "Note");
        item.created = Some(Stamp::new(Author::User, 0));
        assert_eq!(entry_of(&item, 2 * 60 * 60 * 1000).meta, "Note · 2 h ago");
    }

    #[test]
    fn a_thumbnail_crops_the_middle_square_of_a_wide_picture() {
        let uv = square_uv(vec2(200.0, 100.0));
        assert_eq!(uv, Rect::from_min_max(pos2(0.25, 0.0), pos2(0.75, 1.0)));
    }
}
