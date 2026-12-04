//! The canvas context menu (right-click), drawn with the kit's dark menu rows (`ContextMenu`, `MenuItem`; pen frame
//! `eGS4e`, rules in `docs/design/menus-and-bars.md`). What it holds depends on what was clicked:
//!
//! - **Empty canvas** (X-01): Paste, Paste special ›, Add ›, Select all, View ›, Board background ›, Present ›,
//!   the board's own entries, Import and export ›.
//! - **An item or a selection in Draft** (X-02): the item's primary action, the clipboard, Copy/paste as ›, order,
//!   Arrange ›, Connect ›, Convert to ›, Move to board ›, Select ›, the kind's own submenu (Image ›, Video ›, Board ›,
//!   ...), Search ›, Export ›, Present selection, Lock and Delete, then who made the item.
//! - **A layer in a design space** (X-06): Figma's layer menu, with Send to Draft and Add motion ›.
//!
//! At most about twelve rows sit at the top level; the rest live in submenus named after what they hold. Rows that
//! don't apply are hidden; rows that apply but can't run now are greyed with a tooltip. Every row emits the same
//! Command as the key, panel or toolbar button that does the same; nothing here changes the model directly.
//!
//! To add something the menu creates: add an [`AddEntry`] to [`NEW_ENTRIES`] or to a kind's `ADD` in its card file
//! (`cards/<kind>.rs`); kinds not named in [`ADD_GROUPS`] land in Add › More cards ›.
//!
//! The row helpers ([`entry`], [`submenu`], [`divider`], ...) are shared by every file that adds a section, so a
//! section looks like the rest of the menu.

use super::cards;
use super::create::{TextItem, add_board, add_wall, create_text_item};
use crate::app::FrankApp;
use crate::clipboard;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, MenuRowKind, TooltipExt};
use eframe::egui::{self, containers::menu::SubMenu};
use fc_core::board::{BoardCommand, BoardMoveItems};
use fc_core::command::Order;
use fc_core::{BoardId, BoardKind, Command, Id, ItemKind, MediaKind, V2};
use std::ops::ControlFlow;
use crate::i18n::trf;

/// Width of the context menu and its submenus (`ContextMenu` in the kit), outer edge to outer edge.
pub const MENU_WIDTH: f32 = 240.0;
/// Inner padding of `widgets::menu_frame`, left plus right.
const MENU_FRAME_PADDING: f32 = 8.0;
/// Inner padding of a dark menu (`widgets::overlay::menu_frame`), left plus right.
const DARK_MENU_FRAME_PADDING: f32 = 16.0;
/// Space above and below a divider line, so groups read apart (4 px grid).
const DIVIDER_MARGIN: f32 = 4.0;
/// Height of the "Move to board" list before it scrolls (points).
const BOARD_LIST_MAX_HEIGHT: f32 = 320.0;
/// Indent per level in the "Move to board" list (points, on the 4 px grid).
const BOARD_LIST_INDENT: f32 = 12.0;
/// Left inset of small text in a menu, so it lines up with the rows' labels.
const NOTE_INSET: f32 = 8.0;

/// An entry that adds something at a point (world units): the clicked point in the context menu, the middle of
/// the view in the toolbar's More menu (kinds' entries only, `cards::ADD_ENTRIES`).
pub struct AddEntry {
    pub label: &'static str,
    /// Shown in the toolbar's More menu. The context menu shows labels only.
    pub icon: Icon,
    pub add: fn(&mut FrankApp, V2),
}

/// The first group of Add ›: the canvas tools' own items, each with its tool key.
const NEW_ENTRIES: &[(AddEntry, &str)] = &[
    (AddEntry { label: "New note", icon: Icon::Note, add: |app, point| create_text_item(app, TextItem::Note, point) }, "N"),
    (AddEntry { label: "New text", icon: Icon::TextT, add: |app, point| create_text_item(app, TextItem::Label, point) }, "T"),
    (AddEntry { label: "New wall", icon: Icon::Columns, add: add_wall }, "W"),
    (AddEntry { label: "New board", icon: Icon::SquaresFour, add: |app, point| add_board(app, point, BoardKind::Board) }, "B"),
];

/// The scene, a tool item that the kit files under More cards ›.
const SCENE_ENTRY: AddEntry =
    AddEntry { label: "Add scene", icon: Icon::FilmSlate, add: |app, point| create_text_item(app, TextItem::Scene, point) };

/// The kinds' entries (`cards::ADD_ENTRIES`, by label) that get their own group in Add ›, in the kit's order (X-01):
/// pages, links and files, then lists and tables. The upload placeholder follows "Upload…". Every other kind entry
/// goes to More cards ›.
const ADD_GROUPS: [&[&str]; 2] = [
    &["New page", "Add link…", "Upload…", "Image bank…"],
    &["New to-do list", "New table", "New kanban", "New ticket"],
];

pub fn show(app: &mut FrankApp, response: &egui::Response) {
    let menu = egui::Popup::context_menu(response).frame(widgets::overlay::menu_frame());
    let menu = if !app.canvas.is_press_elsewhere
        && !app.canvas.view.is_space_panning
        && !crate::present::is_locked(app)
        && app.design_ui.vector_edit.is_none()
        && super::pointer::opens_context_menu_on_ctrl_click(app, response)
    {
        menu.open_memory(Some(egui::SetOpenCommand::Bool(true)))
    } else {
        menu
    };
    menu.style(widgets::overlay::menu_style()).width(MENU_WIDTH).show(|ui| {
        setup(ui);
        // A board locked for editing has a menu that changes nothing (DR13.4).
        if crate::present::is_locked(app) {
            crate::present::locked_menu(app, ui);
            return;
        }
        let point = app.canvas.menu_world;
        // The menu depends on what was clicked: a right-click on empty canvas shows the canvas menu even while
        // something stays selected (Figma). A right-click on an item selected it (`pointer::target_context_menu`).
        let is_on_item = !app.sel.items.is_empty() && super::hit::hit_at(app, point).is_some();
        if is_on_item {
            let _ = if crate::design::is_design_board(app) { design_layer_menu(app, ui) } else { item_menu(app, ui) };
            return;
        }
        if crate::design::is_design_board(app) {
            clipboard::design_menu(app, ui, point);
            divider(ui);
        }
        add_entries(app, ui, point);
        super::view_menu::show(app, ui);
    });
}

/// The context menu of a row of the Design Layers panel: the one a right-click on that layer on the canvas opens
/// (`design_layer_menu`), for the selection the row is in. The caller selects the row's layer first. Pasting goes to
/// the layer's centre, since the pointer is not on the canvas.
pub fn layer_row_menu(app: &mut FrankApp, response: &egui::Response, layer: Id) {
    if response.secondary_clicked() {
        app.canvas.menu_world = app.doc.item(layer).map_or(V2::ZERO, |item| item.transform.pos);
    }
    let menu = egui::Popup::context_menu(response).frame(widgets::overlay::menu_frame());
    menu.style(widgets::overlay::menu_style()).width(MENU_WIDTH).show(|ui| {
        setup(ui);
        if crate::present::is_locked(app) {
            crate::present::locked_menu(app, ui);
            return;
        }
        let _ = design_layer_menu(app, ui);
    });
}

/// Paste, Paste special › and Add › with every entry that creates something at `point` (X-01).
fn add_entries(app: &mut FrankApp, ui: &mut egui::Ui, point: V2) {
    if !crate::design::is_design_board(app) && entry(ui, "Paste", "Ctrl+V") {
        ui.close();
        clipboard::paste_at(app, point);
    }
    if clipboard::has_copy(app) {
        submenu(ui, "Paste special", true, |ui| {
            if entry(ui, "Paste synced copy", "") {
                ui.close();
                clipboard::paste_synced_copy(app, point);
            }
        });
    }
    divider(ui);
    submenu(ui, "Add", true, |ui| add_menu(app, ui, point));
}

/// Add ›: the tools' items, pages and files, lists and tables, then every other kind in More cards ›.
fn add_menu(app: &mut FrankApp, ui: &mut egui::Ui, point: V2) {
    for (add_entry, shortcut) in NEW_ENTRIES {
        if entry(ui, add_entry.label, shortcut) {
            ui.close();
            (add_entry.add)(app, point);
        }
    }
    let kind_entries = || cards::ADD_ENTRIES.iter().flat_map(|entries| entries.iter());
    for (index, labels) in ADD_GROUPS.iter().enumerate() {
        divider(ui);
        for label in labels.iter() {
            add_buttons(app, ui, kind_entries().filter(|add_entry| add_entry.label == *label), point);
            if index == 0 && *label == "Upload…" && entry(ui, "Upload placeholder", "") {
                ui.close();
                super::view_menu::add_upload_placeholder(app, point);
            }
        }
    }
    divider(ui);
    submenu(ui, "More cards", true, |ui| {
        if entry(ui, SCENE_ENTRY.label, "S") {
            ui.close();
            (SCENE_ENTRY.add)(app, point);
        }
        add_buttons(app, ui, kind_entries().filter(|add_entry| is_more_card(add_entry.label)), point);
    });
}

/// Whether a kind's Add entry waits in More cards › (it has no group of its own in [`ADD_GROUPS`]).
fn is_more_card(label: &str) -> bool {
    !ADD_GROUPS.iter().any(|labels| labels.contains(&label))
}

// ---------------------------------------------------------------------------------------------------------------
// Draft: one item or a selection (X-02)
// ---------------------------------------------------------------------------------------------------------------

/// The item menu of a Draft board, in Figma's order: primary action · clipboard · order and structure · the kind's
/// own submenu · search, export, present · lock, delete.
fn item_menu(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let top = ui.cursor().top();
    primary_actions(app, ui)?;
    if ui.cursor().top() > top {
        divider(ui);
    }
    clipboard_entries(app, ui);
    copy_paste_as(app, ui);
    divider(ui);
    order(app, ui);
    super::arrange_menu::section(app, ui)?;
    move_to_board(app, ui);
    super::selection_menu::select(app, ui)?;
    crate::organise::labels::menu(app, ui);
    crate::organise::badges::react_menu(app, ui);
    crate::organise::favourites::menu_entry(app, ui);
    kind_submenu(app, ui)?;
    divider(ui);
    search_submenu(app, ui)?;
    export_submenu(app, ui);
    crate::present::selection_section(app, ui)?;
    lock_and_delete(app, ui);
    authorship(app, ui)
}

/// What a double-click would do, first: Open (a board card), Open page, Open link or source, Comment, Stick to the
/// card under it.
fn primary_actions(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    open_board(app, ui)?;
    crate::page_editor::selection_section(app, ui)?;
    if !matches!(single_kind(app), Some(ItemKind::Bookmark(_) | ItemKind::Map(_))) {
        // A web card's links live in its Link › submenu; other items taken from the web open their source here.
        crate::web::menu_section(app, ui)?;
    }
    cards::comment_selection_section(app, ui)?;
    super::draw_mode::stick_section(app, ui)
}

fn single_kind(app: &FrankApp) -> Option<&ItemKind> {
    app.sel.single().and_then(|id| app.doc.item(id)).map(|item| &item.kind)
}

/// Synced copy, Break sync, Paste style, Paste synced copy and Copy as SVG.
fn copy_paste_as(app: &mut FrankApp, ui: &mut egui::Ui) {
    // Design web track 6: pasted HTML or SVG comes in as layers on a design board.
    let is_design = crate::design::is_design_board(app);
    let point = app.canvas.menu_world;
    submenu(ui, "Copy/paste as", true, |ui| {
        sync_clipboard_entries(app, ui);
        if clipboard::has_copy(app) {
            if entry(ui, "Paste style", "Ctrl+Alt+V") {
                ui.close();
                clipboard::paste_style(app);
            }
            if entry(ui, "Paste synced copy", "") {
                ui.close();
                clipboard::paste_synced_copy(app, point);
            }
        }
        if entry(ui, "Copy as SVG", "") {
            ui.close();
            let ctx = ui.ctx().clone();
            crate::design::export::copy_selection(app, &ctx);
        }
        if is_design {
            crate::design::import_layers::menu_entries(app, ui, point);
        }
    });
}

/// The kind's own submenu, named after it: Board ›, Image ›, Video ›, Sound ›, File ›, Link ›. Several items show it
/// only when they are all images that can stack.
fn kind_submenu(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let label = match single_kind(app) {
        Some(kind) => kind_menu_label(kind),
        None if super::image_menu::can_stack(app) => Some("Image"),
        None => None,
    };
    let Some(label) = label else { return ControlFlow::Continue(()) };
    let flow = submenu(ui, label, true, |ui| {
        crate::boards::menu_section(app, ui)?;
        if matches!(single_kind(app), Some(ItemKind::Bookmark(_) | ItemKind::Map(_))) {
            crate::web::menu_section(app, ui)?;
        }
        super::image_menu::section(app, ui)?;
        crate::swatch_font::palette::menu_section(app, ui)?;
        super::media_controls::menu_section(app, ui)
    });
    flow.unwrap_or(ControlFlow::Continue(()))
}

/// The name of a kind's own submenu, for the kinds that have entries of their own.
fn kind_menu_label(kind: &ItemKind) -> Option<&'static str> {
    match kind {
        ItemKind::BoardRef { .. } | ItemKind::BoardShortcut { .. } => Some("Board"),
        ItemKind::Media { media: MediaKind::Video, .. } => Some("Video"),
        ItemKind::Media { .. } | ItemKind::ImageStack(_) => Some("Image"),
        ItemKind::Audio(_) => Some("Sound"),
        ItemKind::File(_) => Some("File"),
        ItemKind::Bookmark(_) | ItemKind::Map(_) => Some("Link"),
        _ => None,
    }
}

/// Search › with Describe for search…, for one image, GIF, video or stack.
fn search_submenu(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    if !matches!(single_kind(app), Some(ItemKind::Media { .. } | ItemKind::ImageStack(_))) {
        return ControlFlow::Continue(());
    }
    submenu(ui, "Search", true, |ui| crate::search::menu_section(app, ui)).unwrap_or(ControlFlow::Continue(()))
}

/// Export ›: Export selection › (pictures, documents) and Export as SVG….
fn export_submenu(app: &mut FrankApp, ui: &mut egui::Ui) {
    submenu(ui, "Export", true, |ui| {
        let _ = crate::board_export::selection_section(app, ui);
        if entry(ui, "Export as SVG…", "") {
            ui.close();
            crate::design::export::export_selection_to_file(app);
        }
    });
}

// ---------------------------------------------------------------------------------------------------------------
// Design: a layer (X-06, Figma's layer menu)
// ---------------------------------------------------------------------------------------------------------------

/// The layer menu of a design space: clipboard · Send to Draft, Add motion › · order · group, frame, mask ·
/// auto layout, component · show, lock · flip · the shared submenus · delete.
fn design_layer_menu(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    clipboard::design_menu(app, ui, app.canvas.menu_world);
    sync_clipboard_entries(app, ui);
    crate::design::export::menu_section(app, ui)?;
    add_motion_submenu(app, ui);
    divider(ui);
    order(app, ui);
    divider(ui);
    design_structure_entries(app, ui)?;
    divider(ui);
    design_visibility_entries(app, ui);
    divider(ui);
    super::selection_menu::select(app, ui)?;
    super::arrange_menu::section(app, ui)?;
    move_to_board(app, ui);
    crate::organise::labels::menu(app, ui);
    crate::organise::badges::react_menu(app, ui);
    crate::organise::favourites::menu_entry(app, ui);
    cards::comment_selection_section(app, ui)?;
    kind_submenu(app, ui)?;
    crate::present::selection_section(app, ui)?;
    let _ = crate::board_export::selection_section(app, ui);
    divider(ui);
    delete_entry(app, ui);
    authorship(app, ui)
}

/// The layer menu of Motion's viewer (QA 0.1.5b H4): the rows of Design's layer menu that make sense while
/// animating, in the same order: clipboard, Send to Draft, Add motion ›, order, Group selection and Ungroup,
/// Hide and Lock, Delete. Each row runs what the same row runs in Design, so the viewer, the canvas and the MCP tools
/// change the model the same way. `at` is where Paste here puts the copy (world units, the point right-clicked).
// ponytail: Flatten, Outline stroke, masks, auto layout and components are left out of Motion's menu (they rebuild
// layers under a running composition); say if they should be there.
pub fn motion_layer_menu(app: &mut FrankApp, ui: &mut egui::Ui, at: V2) {
    use crate::design::groups;
    use crate::shortcuts::hint;
    clipboard::design_menu(app, ui, at);
    divider(ui);
    if let Some(frame) = crate::motion::active_frame(app)
        && entry(ui, "Send to Draft", "")
    {
        ui.close();
        let ctx = ui.ctx().clone();
        crate::motion::edit::send_to_draft(app, &ctx, frame);
    }
    add_motion_submenu(app, ui);
    divider(ui);
    order(app, ui);
    divider(ui);
    let has_group = app.sel.items.iter().filter_map(|id| app.doc.item(*id)).any(|item| fc_core::kinds::group::is_group(&item.kind));
    if entry(ui, "Group selection", &hint("design.group")) {
        ui.close();
        groups::group_selection(app, false);
    }
    if has_group && entry(ui, "Ungroup", &hint("design.ungroup")) {
        ui.close();
        groups::ungroup_selection(app);
    }
    divider(ui);
    design_visibility_entries(app, ui);
    divider(ui);
    delete_entry(app, ui);
}

/// Group selection, Frame selection (and Resize to fit, Ungroup frame), Ungroup, Flatten, Outline stroke, Use as mask,
/// then Add auto layout and Create component. Each runs what its key runs (`design::groups`, `design::components`).
fn design_structure_entries(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    use crate::design::groups;
    use crate::shortcuts::hint;
    let selected: Vec<&fc_core::Item> = app.sel.items.iter().filter_map(|id| app.doc.item(*id)).collect();
    let has_group = selected.iter().any(|item| fc_core::kinds::group::is_group(&item.kind));
    let are_all_frames = selected.iter().all(|item| fc_core::kinds::frame::is_frame(&item.kind));
    let count = selected.len();
    if entry(ui, "Group selection", &hint("design.group")) {
        ui.close();
        groups::group_selection(app, false);
    }
    groups::frame_menu_section(app, ui)?;
    let mut run: Option<fn(&mut FrankApp)> = None;
    if has_group && entry(ui, "Ungroup", &hint("design.ungroup")) {
        run = Some(groups::ungroup_selection);
    }
    if !are_all_frames && entry(ui, "Flatten", &hint("design.flatten")) {
        run = Some(groups::flatten_selection);
    }
    if !are_all_frames && entry(ui, "Outline stroke", &hint("design.outline_stroke")) {
        run = Some(groups::outline_selection);
    }
    // The lowest layer clips the others, so a mask needs two layers.
    if count >= 2 && entry(ui, "Use as mask", &hint("design.mask")) {
        run = Some(|app| groups::group_selection(app, true));
    }
    if let Some(run) = run.take() {
        ui.close();
        run(app);
    }
    divider(ui);
    super::component_menu::section(app, ui);
    divider(ui);
    if entry(ui, "Add auto layout", &hint("design.auto_layout")) {
        ui.close();
        crate::design::add_auto_layout(app);
    }
    ControlFlow::Continue(())
}

/// Show/hide (MCP `layer_hide`), Lock/unlock, Flip horizontal and Flip vertical.
fn design_visibility_entries(app: &mut FrankApp, ui: &mut egui::Ui) {
    use crate::shortcuts::hint;
    use fc_core::design_tree::flip::FlipAxis;
    let is_all_hidden = app.sel.items.iter().all(|id| app.doc.item(*id).is_some_and(|item| item.is_hidden));
    let label = if is_all_hidden { "Show" } else { "Hide" };
    // ponytail: no key toggles visibility yet (Figma's Ctrl+Shift+H); the row shows none until one exists.
    if entry(ui, label, "") {
        ui.close();
        let items = app.sel.items.clone();
        let hide = fc_core::layers::LayerHide { board: app.current, items, is_hidden: !is_all_hidden };
        super::emit(app, Command::Layer(fc_core::layers::LayerCommand::Hide(hide)));
    }
    lock_entry(app, ui);
    divider(ui);
    for (label, id, axis) in [
        ("Flip horizontal", "design.flip_horizontal", FlipAxis::Horizontal),
        ("Flip vertical", "design.flip_vertical", FlipAxis::Vertical),
    ] {
        if entry(ui, label, &hint(id)) {
            ui.close();
            crate::design::keys::flip_selection(app, axis);
        }
    }
}

/// Add motion › (pen X-06): a key on the selected layers' position, scale, rotation or opacity at the playhead, More ›
/// for anchor and size, and Apply animation style…. Each opens Motion on the layers' frame first, so the key lands in
/// that frame's composition (the same `Command::Motion` as Alt+Shift+P / S / R / T in Motion).
fn add_motion_submenu(app: &mut FrankApp, ui: &mut egui::Ui) {
    use fc_core::motion::composition::Property;
    let is_in_frames = app.sel.items.iter().all(|id| crate::motion::top_frame_of(app, *id).is_some());
    if !is_in_frames {
        return;
    }
    let rows: [(&str, &[Property]); 4] = [
        ("Position", &[Property::X, Property::Y]),
        ("Scale", &[Property::ScaleX, Property::ScaleY]),
        ("Rotation", &[Property::Rotation]),
        ("Opacity", &[Property::Opacity]),
    ];
    let more: [(&str, &[Property]); 2] = [
        ("Anchor point", &[Property::AnchorX, Property::AnchorY]),
        ("Width and height", &[Property::Width, Property::Height]),
    ];
    let mut picked: Option<&[Property]> = None;
    let mut wants_style = false;
    submenu(ui, "Add motion", true, |ui| {
        for (label, properties) in rows {
            if entry(ui, label, "") {
                picked = Some(properties);
            }
        }
        submenu(ui, "More", true, |ui| {
            for (label, properties) in more {
                if entry(ui, label, "") {
                    picked = Some(properties);
                }
            }
        });
        divider(ui);
        wants_style = entry(ui, "Apply animation style…", "");
    });
    if picked.is_none() && !wants_style {
        return;
    }
    ui.close();
    crate::motion::enter(app);
    if let Some(properties) = picked {
        crate::motion::edit::toggle_selected_keys(app, properties);
    }
    if wants_style {
        app.motion_ui.style_ui.options = Some(app.motion_ui.style_ui.quick);
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Row helpers, shared by every context-menu section and by the inspector's "…" menus
// ---------------------------------------------------------------------------------------------------------------

/// Sizes a menu's `Ui` like the kit: rows fill `MENU_WIDTH` and touch each other.
pub fn setup(ui: &mut egui::Ui) {
    let padding = if widgets::overlay::is_dark_menu(ui) { DARK_MENU_FRAME_PADDING } else { MENU_FRAME_PADDING };
    ui.set_width(MENU_WIDTH - padding);
    ui.spacing_mut().item_spacing.y = 0.0;
}

/// A plain entry with an optional shortcut hint on the right. Returns true when it was clicked; the caller runs the
/// action and closes the menu.
pub fn entry(ui: &mut egui::Ui, label: &str, shortcut: &str) -> bool {
    widgets::menu_row(ui, MenuRowKind::Default, None, label, shortcut).clicked()
}

/// An entry that is greyed out unless `is_enabled`. `why_disabled` is its tooltip while greyed out.
pub fn entry_if(ui: &mut egui::Ui, is_enabled: bool, label: &str, shortcut: &str, why_disabled: &str) -> bool {
    ui.add_enabled_ui(is_enabled, |ui| {
        let response = widgets::menu_row(ui, MenuRowKind::Default, None, label, shortcut);
        let response = if why_disabled.is_empty() { response } else { response.tooltip_when_disabled(why_disabled) };
        response.clicked()
    })
    .inner
}

/// What a greyed-out Delete says: every item it would act on is locked.
pub const DELETE_LOCKED_HINT: &str = "Locked items can't be deleted. Unlock them first (Ctrl+Shift+L).";

/// A red entry for destructive actions (Delete). `why_disabled` is its tooltip while greyed out; empty for none.
pub fn danger_entry(ui: &mut egui::Ui, is_enabled: bool, label: &str, shortcut: &str, why_disabled: &str) -> bool {
    ui.add_enabled_ui(is_enabled, |ui| {
        let response = widgets::menu_row(ui, MenuRowKind::Danger, None, label, shortcut);
        let response = if why_disabled.is_empty() { response } else { response.tooltip_when_disabled(why_disabled) };
        response.clicked()
    })
    .inner
}

/// An on/off entry: a check mark in the icon slot while `is_on`. Returns true when clicked.
pub fn toggle_entry(ui: &mut egui::Ui, is_on: bool, label: &str) -> bool {
    let kind = if is_on { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
    widgets::menu_row(ui, kind, None, label, "").clicked()
}

/// A row with a caret that opens `content` as a submenu on hover (or click). Greyed out and closed unless
/// `is_enabled`. Returns what `content` returned while the submenu is open.
pub fn submenu<R>(
    ui: &mut egui::Ui,
    label: &str,
    is_enabled: bool,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let row = ui.add_enabled_ui(is_enabled, |ui| widgets::menu_row(ui, MenuRowKind::Submenu, None, label, "")).inner;
    let shown = SubMenu::new().show(ui, &row, |ui| {
        setup(ui);
        content(ui)
    });
    shown.map(|inner| inner.inner)
}

/// The line between two groups of entries.
pub fn divider(ui: &mut egui::Ui) {
    if widgets::overlay::is_dark_menu(ui) {
        widgets::menu_separator(ui);
        return;
    }
    ui.add_space(DIVIDER_MARGIN);
    widgets::separator(ui);
    ui.add_space(DIVIDER_MARGIN);
}

/// Small secondary text inside a menu (who made an item, a hint).
pub fn note(ui: &mut egui::Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(NOTE_INSET);
        let color = widgets::overlay::secondary_text(ui);
        let text = egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(color);
        ui.label(text);
    });
}

// ---------------------------------------------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------------------------------------------

/// One row per entry; a click closes the menu and adds at `point` (world units).
fn add_buttons<'a>(app: &mut FrankApp, ui: &mut egui::Ui, entries: impl Iterator<Item = &'a AddEntry>, point: V2) {
    for add_entry in entries {
        if entry(ui, add_entry.label, "") {
            ui.close();
            (add_entry.add)(app, point);
        }
    }
}

/// "Open", for a single selected board card or shortcut.
fn open_board(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let board = match single_kind(app) {
        Some(ItemKind::BoardRef { board } | ItemKind::BoardShortcut { board }) => *board,
        _ => return ControlFlow::Continue(()),
    };
    if app.ws.board(board).is_none() || !entry(ui, "Open", "") {
        return ControlFlow::Continue(());
    }
    app.open_board(board);
    ui.close();
    ControlFlow::Break(())
}

/// Cut, Copy, Paste and Duplicate (Draft).
fn clipboard_entries(app: &mut FrankApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    if entry(ui, "Cut", "Ctrl+X") {
        ui.close();
        clipboard::cut_selection(app, &ctx);
    }
    if entry(ui, "Copy", "Ctrl+C") {
        ui.close();
        clipboard::copy_selection(app, &ctx);
    }
    if entry(ui, "Paste", "Ctrl+V") {
        ui.close();
        clipboard::paste_at(app, app.canvas.menu_world);
    }
    if entry(ui, "Duplicate", "Ctrl+D") {
        ui.close();
        clipboard::duplicate_selection(app);
    }
}

fn sync_clipboard_entries(app: &mut FrankApp, ui: &mut egui::Ui) {
    if entry(ui, "Synced copy", "") {
        ui.close();
        clipboard::synced_copy_selection(app);
    }
    let has_synced = app.sel.items.iter().any(|id| clipboard::is_synced(app, *id));
    if has_synced && entry(ui, "Break sync", "") {
        ui.close();
        clipboard::unsync_selection(app);
    }
}

/// The layer order (DR4.9): Bring to front and Send to back at the top level, one step at a time in Order ›.
fn order(app: &mut FrankApp, ui: &mut egui::Ui) {
    let is_design = crate::design::is_design_board(app);
    // The front and back keys exist in design spaces only (Ctrl+Shift+] and [).
    let key = |id: &str| if is_design { crate::shortcuts::hint(id) } else { String::new() };
    let mut picked = None;
    if entry(ui, "Bring to front", &key("design.bring_to_front")) {
        picked = Some(Order::Front);
    }
    if entry(ui, "Send to back", &key("design.send_to_back")) {
        picked = Some(Order::Back);
    }
    submenu(ui, "Order", true, |ui| {
        if entry(ui, "Bring forward", &crate::shortcuts::hint("edit.bring_forward")) {
            picked = Some(Order::Forward);
        }
        if entry(ui, "Send backward", &crate::shortcuts::hint("edit.send_backward")) {
            picked = Some(Order::Backward);
        }
    });
    if let Some(to) = picked {
        ui.close();
        clipboard::reorder(app, to);
    }
}

/// "Lock" or "Unlock" (Ctrl+Shift+L).
fn lock_entry(app: &mut FrankApp, ui: &mut egui::Ui) {
    let is_all_locked = app.sel.items.iter().all(|id| clipboard::is_locked(app, *id));
    let label = if is_all_locked { "Unlock" } else { "Lock" };
    if entry(ui, label, "Ctrl+Shift+L") {
        ui.close();
        clipboard::toggle_lock(app);
    }
}

/// Lock and Delete, the last group.
fn lock_and_delete(app: &mut FrankApp, ui: &mut egui::Ui) {
    divider(ui);
    lock_entry(app, ui);
    delete_entry(app, ui);
}

fn delete_entry(app: &mut FrankApp, ui: &mut egui::Ui) {
    use crate::design::component_actions::{SelectionKind, selection_kind};
    let has_unlocked = app.sel.items.iter().any(|id| !clipboard::is_locked(app, *id));
    // A layer inside an instance can't be removed: Delete hides it (the core does it), so the row says so.
    let label = match selection_kind(app) {
        Some(SelectionKind::Part { .. }) => "Hide layer",
        Some(SelectionKind::Main { .. }) => "Delete main component",
        _ => "Delete",
    };
    if danger_entry(ui, has_unlocked, label, "Del", DELETE_LOCKED_HINT) {
        clipboard::delete_selection(app);
        ui.close();
    }
}

/// "Move to board ▸" with the boards of this project (DR4.3.5), and Send to Unsorted tray. Locked items stay.
// ponytail: a submenu of the project's boards; a searchable picker across projects can replace it.
fn move_to_board(app: &mut FrankApp, ui: &mut egui::Ui) {
    let has_movable = app.sel.items.iter().any(|id| !clipboard::is_locked(app, *id));
    let target = submenu(ui, "Move to board", has_movable, |ui| {
        let target = board_picker(app, ui);
        divider(ui);
        crate::organise::tray::send_entry(app, ui);
        target
    })
    .flatten();
    let Some(to) = target else { return };
    ui.close();
    move_selection_to(app, to);
}

/// The project's boards as a tree of rows, the board on screen greyed out. Returns the board clicked this frame.
/// Shared by the context menu and the inspector's Organise row.
pub fn board_picker(app: &FrankApp, ui: &mut egui::Ui) -> Option<BoardId> {
    let mut target = None;
    egui::ScrollArea::vertical().max_height(BOARD_LIST_MAX_HEIGHT).show(ui, |ui| {
        let project = app.ws.project_of(app.current);
        board_list(app, ui, project, 0, &mut target);
    });
    target
}

/// Moves the unlocked selected items to `to`'s Unsorted tray (MCP `board_move_items`) and says so.
pub fn move_selection_to(app: &mut FrankApp, to: BoardId) {
    let movable: Vec<Id> = app.sel.items.iter().copied().filter(|id| !clipboard::is_locked(app, *id)).collect();
    if movable.is_empty() {
        return;
    }
    let from = app.current;
    let name = app.ws.board(to).map(|board| board.name.clone()).unwrap_or_default();
    let move_items = BoardMoveItems { from, items: movable, to, at: None };
    if app.dispatch(Command::Board(BoardCommand::MoveItems(move_items))).is_ok() {
        app.sel.clear();
        app.status = trf("Moved to {}'s Unsorted tray", &[&name]);
    }
}

/// One row per board under `board` (itself included), indented by depth. The board on screen can't be picked.
fn board_list(app: &FrankApp, ui: &mut egui::Ui, board: BoardId, depth: usize, target: &mut Option<BoardId>) {
    let Some(found) = app.ws.board(board) else { return };
    let icon = match found.kind {
        BoardKind::Board => Icon::SquaresFour,
        BoardKind::Folder => Icon::FolderSimple,
        BoardKind::Design => Icon::PenNib,
        BoardKind::Pages => Icon::FileText,
    };
    let is_current = board == app.current;
    ui.horizontal(|ui| {
        ui.add_space(BOARD_LIST_INDENT * depth as f32);
        let row = ui.add_enabled_ui(!is_current, |ui| {
            widgets::menu_row(ui, MenuRowKind::Default, Some(icon), &found.name, "")
        });
        if row.inner.tooltip_when_disabled("This board is open").clicked() {
            *target = Some(board);
        }
    });
    for child in children(app, board) {
        board_list(app, ui, child, depth + 1, target);
    }
}

/// The boards whose cards are on `board`, in its order. The board on screen reads `app.doc` (its copy in `ws` is
/// stale while it is open).
fn children(app: &FrankApp, board: BoardId) -> Vec<BoardId> {
    if board != app.current {
        return app.ws.children(board);
    }
    let card_board = |item: &fc_core::Item| match item.kind {
        ItemKind::BoardRef { board } if app.ws.board(board).is_some() => Some(board),
        _ => None,
    };
    app.doc.items.iter().filter_map(card_board).collect()
}

/// Who created a single selected item and who changed it last, in small text at the bottom (DR4.16).
fn authorship(app: &mut FrankApp, ui: &mut egui::Ui) -> ControlFlow<()> {
    let Some(item) = app.sel.single().and_then(|id| app.doc.item(id)) else { return ControlFlow::Continue(()) };
    let lines = crate::inspector::authorship_lines(app, item);
    if lines.is_empty() {
        return ControlFlow::Continue(());
    }
    divider(ui);
    for line in lines {
        note(ui, &line);
    }
    ControlFlow::Continue(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_grouped_add_label_names_a_real_kind_entry_and_the_rest_wait_in_more_cards() {
        let labels: Vec<&str> =
            cards::ADD_ENTRIES.iter().flat_map(|entries| entries.iter()).map(|add_entry| add_entry.label).collect();
        for grouped in ADD_GROUPS.iter().flat_map(|group| group.iter()) {
            assert!(labels.contains(grouped), "{grouped} is not a kind's Add entry: {labels:?}");
        }
        let more: Vec<&str> = labels.iter().copied().filter(|label| is_more_card(label)).collect();
        assert!(more.contains(&"New sketch") && more.contains(&"Free wall"), "{more:?}");
        assert!(!more.contains(&"New page"), "pages have their own group");
    }

    #[test]
    fn add_offers_no_folder() {
        let labels = NEW_ENTRIES
            .iter()
            .map(|(add_entry, _)| add_entry.label)
            .chain(cards::ADD_ENTRIES.iter().flat_map(|entries| entries.iter()).map(|add_entry| add_entry.label));
        for label in labels {
            assert!(!label.to_lowercase().contains("folder"), "{label}: folders are not created any more");
        }
    }

    #[test]
    fn the_kind_submenu_is_named_after_the_kind_and_skipped_for_kinds_without_rows() {
        let video = ItemKind::Media { asset: Default::default(), media: MediaKind::Video };
        let image = ItemKind::Media { asset: Default::default(), media: MediaKind::Image };
        assert_eq!(kind_menu_label(&video), Some("Video"));
        assert_eq!(kind_menu_label(&image), Some("Image"));
        assert_eq!(kind_menu_label(&ItemKind::Note { text: String::new() }), None);
    }
}
