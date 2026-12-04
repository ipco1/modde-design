//! The layers panel (kit G-02), the left panel of a design space: the board's items front to back, each frame's
//! content indented under it (a wall's cards under the wall, a group's members under the group). A row selects its
//! item (Shift or Ctrl adds), a double-click renames it, the lock and eye toggle `items_lock` and `layer_hide`, the
//! caret folds a frame, and dragging a row puts the layer in front of or behind another, in that one's parent, or
//! inside a frame or group dropped on the middle of its row (`design_move`: re-parent and reorder, as in Figma).
//!
//! The rows are worked out once per board revision (and fold), and only the rows on screen are laid out, so a
//! board of a thousand layers costs what a screenful does.

use super::tree::DesignTree;
use crate::app::FrankApp;
use crate::canvas;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, IconButtonSize, TooltipExt};
use eframe::egui::{self, Align2, CursorIcon, Key, Rect, Sense, Stroke, Ui, pos2, vec2};
use fc_core::command::ItemUpdate;
use fc_core::design_pages::{self, CreatePage, DesignPage, MovePage, PagesCommand, RenamePage, SetPageSeparator};
use fc_core::items::{ItemsCommand, ItemsLock};
use fc_core::design_tree::{DesignCommand, DesignMove};
use fc_core::layers::{LayerCommand, LayerHide, LayerSlot};
use fc_core::{BoardId, Command, Id};
use std::collections::HashSet;

const ROW_HEIGHT: f32 = theme::LAYER_ROW_HEIGHT;
/// Indent per nesting level, the caret's slot, and the inset of a row's content (4 px grid).
const INDENT: f32 = 16.0;
const CARET_WIDTH: f32 = 16.0;
const ROW_INSET: f32 = 8.0;
const PANEL_PADDING: f32 = 8.0;
/// Gap between a layer row's caret slot, icon, name and toggles (pen `Layers/Row`: 4).
const ROW_GAP: f32 = 4.0;
/// The lock and the eye are 16 px icons; their click area is this much wider on each side (it spans the row's
/// height), so the 4 px gap between two icons is still two targets.
const TOGGLE_HIT_PADDING: f32 = 2.0;
/// Gap between a page row's check slot and its name (pen `Layers/PageRow`: 8).
const PAGE_GAP: f32 = 8.0;
/// Height of the rule above a page that starts a group.
const SEPARATOR_HEIGHT: f32 = 8.0;
const TAB_BAR_HEIGHT: f32 = theme::TOPBAR_HEIGHT;
/// The drop line drawn between rows while a layer is dragged (screen points).
const DROP_LINE_WIDTH: f32 = 2.0;
/// On a frame's or group's row, the top and bottom quarters drop beside it and the middle half inside it.
const CONTAINER_EDGE: f32 = 0.25;

/// The panel's view state (`DesignState::layers`).
#[derive(Default)]
pub struct LayersState {
    /// Folded frames and walls.
    collapsed: HashSet<Id>,
    /// What the rows were built from: board, revision and how many frames are folded.
    rows_key: Option<(BoardId, u64, usize)>,
    rows: Vec<Row>,
    /// The item being renamed and the text typed so far.
    renaming: Option<(Id, String)>,
    /// The layer being dragged.
    dragging: Option<Id>,
    /// The row under the pointer and the egui pass it was seen in, for the canvas's hover outline
    /// (`hover.rs`). A pass number keeps a hidden panel's last row from sticking.
    hovered_row: Option<(Id, u64)>,
    /// The selection the panel last revealed: a new one unfolds its ancestors and scrolls to its row.
    revealed: Vec<Id>,
    /// The row to scroll to once the rows are rebuilt.
    scroll_to: Option<Id>,
    /// Whether the last selection change came from a click on a row (no scrolling then).
    was_picked_here: bool,
    pages_key: Option<(BoardId, u64)>,
    pages: Vec<DesignPage>,
    page_rename: Option<(BoardId, String)>,
}

impl LayersState {
    /// Starts renaming `id` in the panel (a double-click on a frame's title on the canvas), and shows its row.
    pub fn start_rename(&mut self, id: Id, name: &str) {
        self.renaming = Some((id, name.to_owned()));
        self.scroll_to = Some(id);
    }

    /// The layer whose row the pointer is over in this egui pass.
    pub fn hovered_row(&self, pass: u64) -> Option<Id> {
        self.hovered_row.filter(|(_, seen)| *seen == pass).map(|(id, _)| id)
    }
}

/// One row: an item and how deep it is nested.
#[derive(Clone, Copy)]
struct Row {
    id: Id,
    /// Index in `doc.items` at the revision the rows were built from.
    index: usize,
    depth: usize,
    has_children: bool,
}

/// Where a dragged row lands relative to the row under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DropZone {
    InFront,
    Behind,
    /// Inside a frame or a group, in front of its children.
    Inside,
}

/// What a row asks for, applied after the list is drawn.
enum Action {
    Select { id: Id, is_additive: bool },
    StartRename(Id),
    /// Keeps what was typed in the rename field this frame.
    StartRenameWith(Id, String),
    Rename(Id, String),
    StartDrag(Id),
    ToggleFold(Id),
    SetHidden(Id, bool),
    SetLocked(Id, bool),
    /// A dragged row released on `target`'s row.
    Drop { dragged: Id, target: Id, zone: DropZone },
    /// The pointer is over the row in this egui pass.
    Hover(Id, u64),
}

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    let is_locked = crate::present::is_locked(app);
    if is_locked {
        app.design_ui.layers.renaming = None;
        app.design_ui.layers.dragging = None;
    }
    tab_bar(app, ui);
    if app.design_ui.left_tab == super::LeftTab::Assets {
        ui.add_enabled_ui(!is_locked, |ui| super::assets::show(app, ui));
        return;
    }
    if app.design_ui.left_tab == super::LeftTab::Check {
        super::check_panel::show(app, ui);
        return;
    }
    pages_panel(app, ui);
    reveal_selection(app);
    refresh_rows(app);
    let mut actions = Vec::new();
    if app.design_ui.layers.rows.is_empty() {
        ui.add_space(theme::TOPBAR_HEIGHT);
        let text = "Make a frame with F, or pick a size on the canvas.";
        widgets::empty_state(ui, Icon::Hash, "This space is empty", text, "");
        return;
    }
    let caption_rect = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover()).0;
    let caption_pos = pos2(caption_rect.left() + PANEL_PADDING + ROW_INSET, caption_rect.center().y);
    let caption_font = theme::regular(theme::UI_SM);
    ui.painter().text(caption_pos, Align2::LEFT_CENTER, "Layers", caption_font, theme::text_secondary());
    let mut row_rects: Vec<(Id, Rect)> = Vec::new();
    let row_count = app.design_ui.layers.rows.len();
    let mut scroll = egui::ScrollArea::vertical().auto_shrink([false, false]);
    if let Some(target) = app.design_ui.layers.scroll_to.take()
        && let Some(position) = app.design_ui.layers.rows.iter().position(|row| row.id == target)
    {
        let spacing = ui.spacing().item_spacing.y;
        let offset = (position as f32 * (ROW_HEIGHT + spacing) - ROW_HEIGHT * 3.0).max(0.0);
        scroll = scroll.vertical_scroll_offset(offset);
    }
    scroll.show_rows(ui, ROW_HEIGHT, row_count, |ui, range| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for position in range {
            let row = app.design_ui.layers.rows[position];
            if let Some(rect) = row_ui(app, ui, row, &mut actions) {
                row_rects.push((row.id, rect));
            }
        }
    });
    if !is_locked {
        drag_and_drop(app, ui, &row_rects, &mut actions);
    }
    for action in actions {
        apply(app, action);
    }
}

#[derive(Clone, Copy)]
struct PageDrag {
    space: BoardId,
    board: BoardId,
}

enum PageAction {
    Create,
    Open(BoardId),
    Rename(BoardId, String),
    Move(MovePage),
    SetSeparator(SetPageSeparator),
}

fn pages_panel(app: &mut FrankApp, ui: &mut Ui) {
    let Some(space) = design_pages::space_of(&app.ws, app.current) else { return };
    let can_edit = !crate::present::is_locked(app);
    let key = (app.current, app.doc_revision);
    let state = &mut app.design_ui.layers;
    if !can_edit {
        state.page_rename = None;
    }
    if state.pages_key != Some(key) {
        state.pages = design_pages::read(&app.ws, space).expect("validated design space");
        state.pages_key = Some(key);
        if state.page_rename.as_ref().is_some_and(|(id, _)| state.pages.iter().all(|page| page.board != *id)) {
            state.page_rename = None;
        }
    }

    let mut action = None;
    ui.push_id(("design-pages", space), |ui| {
        ui.horizontal(|ui| {
            ui.add_space(PANEL_PADDING + ROW_INSET);
            ui.label(egui::RichText::new("Pages").font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(PANEL_PADDING);
                let add_page = ui.add_enabled_ui(can_edit, |ui| {
                    widgets::icon_button(ui, Icon::Plus, IconButtonSize::Small, false, "Add page")
                }).inner;
                if add_page.clicked() {
                    action = Some(PageAction::Create);
                }
            });
        });
        // ponytail: cap the Pages list at four visible rows so Layers keeps room on short windows.
        egui::ScrollArea::vertical().id_salt("pages").max_height(ROW_HEIGHT * 4.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (index, page) in state.pages.iter().enumerate() {
                if page.separator_before {
                    let (rule, _) = ui.allocate_exact_size(vec2(ui.available_width(), SEPARATOR_HEIGHT), Sense::hover());
                    ui.painter().hline(rule.shrink2(vec2(PANEL_PADDING, 0.0)).x_range(), rule.center().y,
                        Stroke::new(1.0, theme::border_subtle()));
                }
                if can_edit && let Some((id, name)) = state.page_rename.as_mut().filter(|(id, _)| *id == page.board) {
                    // The field takes the row's place, inset like the row.
                    let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
                    let field = egui::TextEdit::singleline(name)
                        .id(ui.scope_id().with(("page-name", page.board)))
                        .desired_width(row.width() - 2.0 * PANEL_PADDING);
                    let response = ui.put(row.shrink2(vec2(PANEL_PADDING, 0.0)), field);
                    if ui.input(|input| input.key_pressed(Key::Escape)) {
                        state.page_rename = None;
                    } else if response.lost_focus() {
                        if *name != page.name {
                            action = Some(PageAction::Rename(*id, name.clone()));
                        }
                        state.page_rename = None;
                    }
                    continue;
                }
                let sense = if can_edit { Sense::click_and_drag() } else { Sense::click() };
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), sense);
                let is_current = app.current == page.board;
                let inner = rect.shrink2(vec2(PANEL_PADDING, 0.0));
                let look = page_row_look(is_current, response.hovered());
                ui.painter().rect_filled(inner, theme::RADIUS_MD, look.fill);
                let columns = page_columns(inner);
                if is_current {
                    icons::paint(ui.painter(), columns.check, Icon::Check, theme::icon_default());
                }
                let label_width = (inner.right() - ROW_INSET - columns.name_left).max(0.0);
                let label = egui::WidgetText::from(page.name.as_str()).into_galley(
                    ui, Some(egui::TextWrapMode::Truncate), label_width, look.font,
                );
                ui.painter().galley(
                    pos2(columns.name_left, rect.center().y - label.size().y / 2.0), label, theme::text_primary(),
                );
                accessible_row(&response, &page.name, is_current);
                widgets::focus_ring(ui, &response, inner, theme::RADIUS_MD);
                let mut wants_rename = false;
                if can_edit {
                    egui::Popup::context_menu(&response).frame(widgets::overlay::menu_frame()).show(|ui| {
                        if widgets::menu_row(ui, widgets::MenuRowKind::Default, None, "Rename page", "").clicked() {
                            wants_rename = true;
                            ui.close();
                        }
                        let label = if page.separator_before { "Remove separator above" } else { "Add separator above" };
                        if widgets::menu_row(ui, widgets::MenuRowKind::Default, None, label, "").clicked() {
                            action = Some(PageAction::SetSeparator(SetPageSeparator {
                                board: page.board, separator_before: !page.separator_before,
                            }));
                            ui.close();
                        }
                    });
                }
                if can_edit && (response.double_clicked() || wants_rename) {
                    state.page_rename = Some((page.board, page.name.clone()));
                    ui.memory_mut(|memory| memory.request_focus(ui.scope_id().with(("page-name", page.board))));
                } else if response.clicked() {
                    action = Some(PageAction::Open(page.board));
                }

                if can_edit {
                    response.dnd_set_drag_payload(PageDrag { space, board: page.board });
                }
                if can_edit && let Some(dragged) = response.dnd_hover_payload::<PageDrag>()
                    && dragged.space == space && dragged.board != page.board
                    && let Some(pointer) = ui.ctx().pointer_hover_pos()
                {
                    let is_before = pointer.y < rect.center().y;
                    let y = if is_before { rect.top() } else { rect.bottom() };
                    ui.painter().hline(rect.shrink(PANEL_PADDING).x_range(), y, Stroke::new(DROP_LINE_WIDTH, theme::selection_box()));
                    if response.dnd_release_payload::<PageDrag>().is_some() {
                        let before = state.pages.iter().skip(index + usize::from(!is_before))
                            .find(|candidate| candidate.board != dragged.board).map(|target| target.board);
                        action = Some(PageAction::Move(MovePage { board: dragged.board, before }));
                    }
                }
            }
        });
    });
    ui.separator();

    match action {
        Some(PageAction::Open(board)) => super::open_design_space(app, board),
        Some(PageAction::Create) => {
            let command = PagesCommand::Create(CreatePage { board: app.current, name: None });
            if let Ok(outcome) = app.dispatch(Command::DesignPages(command))
                && let Some(&board) = outcome.boards.first()
            {
                super::open_design_space(app, board);
            }
        }
        Some(PageAction::Rename(board, name)) => canvas::emit(app, Command::DesignPages(PagesCommand::Rename(RenamePage { board, name }))),
        Some(PageAction::Move(request)) => canvas::emit(app, Command::DesignPages(PagesCommand::Move(request))),
        Some(PageAction::SetSeparator(request)) => canvas::emit(app, Command::DesignPages(PagesCommand::SetSeparator(request))),
        None => {}
    }
}

/// How a page row looks (pen `Layers/PageRow`): the current page is `bg/hover` with a check and semibold text, the
/// others plain. A pointer over another page tints it the same, so the row that will open is clear.
struct PageRowLook {
    fill: egui::Color32,
    font: egui::FontId,
}

fn page_row_look(is_current: bool, is_hovered: bool) -> PageRowLook {
    let fill = if is_current || is_hovered { theme::bg_hover() } else { egui::Color32::TRANSPARENT };
    let font = if is_current { theme::semibold(theme::UI_SM) } else { theme::regular(theme::UI_SM) };
    PageRowLook { fill, font }
}

/// Where a page row's check and name sit (pen: 8 px inset, a 16 px check slot, 8 px gap).
struct PageColumns {
    check: Rect,
    name_left: f32,
}

fn page_columns(inner: Rect) -> PageColumns {
    let left = inner.left() + ROW_INSET;
    let check = Rect::from_center_size(
        pos2(left + theme::ICON_SIZE / 2.0, inner.center().y),
        egui::Vec2::splat(theme::ICON_SIZE),
    );
    PageColumns { check, name_left: check.right() + PAGE_GAP }
}

/// The panel tabs and the button that hides the panel, over a hairline.
fn tab_bar(app: &mut FrankApp, ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), TAB_BAR_HEIGHT), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, theme::border_subtle()));
    let inner = rect.shrink2(vec2(PANEL_PADDING, 0.0));
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(layout));
    // ponytail: the kit's Assets tab also lists components (G-02); they come with components (M11).
    // ponytail: the Check tab is not in the kit; it sits after Assets, with the problem count once it is known.
    let problems = app.design_ui.check.count(app.current, app.doc_revision);
    let tabs = [
        widgets::Tab { value: super::LeftTab::Layers, label: "Layers", count: None, tooltip: "" },
        widgets::Tab { value: super::LeftTab::Assets, label: "Assets", count: None, tooltip: "Colours, fonts, images" },
        widgets::Tab {
            value: super::LeftTab::Check,
            label: "Check",
            count: problems.filter(|count| *count > 0),
            tooltip: "Text that overflows, low contrast, missing fonts and icons",
        },
    ];
    widgets::tabs(&mut bar, &mut app.design_ui.left_tab, &tabs);
    bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if widgets::icon_button(ui, Icon::SidebarSimple, IconButtonSize::Small, false, "Hide the left panel").clicked()
        {
            app.show_projects = false;
        }
    });
}

/// When the selection changed (a click on the canvas, a key), unfolds the frames and groups around the selected
/// layers and asks the list to scroll to the first one, so the panel always shows what is selected.
fn reveal_selection(app: &mut FrankApp) {
    if app.design_ui.layers.revealed == app.sel.items {
        return;
    }
    app.design_ui.layers.revealed = app.sel.items.clone();
    let Some(&first) = app.sel.items.first() else { return };
    super::pick::tree(app);
    let tree = &app.design_ui.tree;
    let layers = &mut app.design_ui.layers;
    let mut unfolded = false;
    for selected in &app.sel.items {
        for ancestor in tree.chain(*selected).into_iter().skip(1) {
            unfolded |= layers.collapsed.remove(&ancestor);
        }
    }
    if unfolded {
        layers.rows_key = None;
    }
    let is_listed = layers.rows.iter().any(|row| row.id == first);
    // A row picked in the panel is on screen already; only a selection made elsewhere scrolls.
    if unfolded || !is_listed || !layers.was_picked_here {
        layers.scroll_to = Some(first);
    }
    layers.was_picked_here = false;
}

/// Rebuilds the rows when the board, its revision or the folds changed.
fn refresh_rows(app: &mut FrankApp) {
    let key = (app.current, app.doc_revision, app.design_ui.layers.collapsed.len());
    if app.design_ui.layers.rows_key == Some(key) {
        return;
    }
    super::pick::tree(app);
    let rows = build_rows(&app.doc, &app.design_ui.tree, &app.design_ui.layers.collapsed);
    let state = &mut app.design_ui.layers;
    state.rows = rows;
    state.rows_key = Some(key);
}

/// The rows front to back: every top-level layer, each followed by what it holds (a frame's children, a group's
/// members, a wall's cards) unless it is folded.
fn build_rows(doc: &fc_core::Document, tree: &DesignTree, collapsed: &HashSet<Id>) -> Vec<Row> {
    let mut rows = Vec::new();
    // Depth-first, front to back: a stack of (id, depth), pushed back to front so the front pops first.
    let mut stack: Vec<(Id, usize)> = tree.roots().iter().map(|id| (*id, 0)).collect();
    while let Some((id, depth)) = stack.pop() {
        let Some(index) = tree.index_of(id) else { continue };
        // A copy of a component of another page is hidden and read-only: its page is where it is edited.
        if doc.items.get(index).is_some_and(|item| fc_core::components::linked(item).is_some()) {
            continue;
        }
        let children = tree.children(id);
        rows.push(Row { id, index, depth, has_children: !children.is_empty() });
        if !collapsed.contains(&id) {
            stack.extend(children.iter().map(|child| (*child, depth + 1)));
        }
    }
    rows
}

/// Where a row's content sits (pen `Layers/Row`: 8 px inset, a 16 px caret slot, a 16 px icon, 4 px gaps, 16 px of
/// indent per level), from the row's inner rect (the panel's padding already taken off).
struct RowColumns {
    caret: Rect,
    icon: Rect,
    name_left: f32,
}

fn row_columns(inner: Rect, depth: usize) -> RowColumns {
    let left = inner.left() + ROW_INSET + INDENT * depth as f32;
    let caret = Rect::from_min_size(pos2(left, inner.top()), vec2(CARET_WIDTH, ROW_HEIGHT));
    let icon_center = pos2(caret.right() + ROW_GAP + theme::ICON_SIZE / 2.0, inner.center().y);
    let icon = Rect::from_center_size(icon_center, egui::Vec2::splat(theme::ICON_SIZE));
    RowColumns { caret, icon, name_left: icon.right() + ROW_GAP }
}

/// The dot of a layer inside an instance that has overrides (kit `Layers/Row` part, overridden): its diameter, and
/// the room it takes at the end of the name (screen points).
const OVERRIDE_DOT_SIDE: f32 = 6.0;
const OVERRIDE_DOT_ROOM: f32 = 12.0;

/// One row. Returns its rect, for dropping a dragged layer.
fn row_ui(app: &mut FrankApp, ui: &mut Ui, row: Row, actions: &mut Vec<Action>) -> Option<Rect> {
    let item = app.doc.items.get(row.index).filter(|item| item.id == row.id)?;
    let is_locked = crate::present::is_locked(app);
    let sense = if is_locked { Sense::click() } else { Sense::click_and_drag() };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::hover());
    let response = ui.interact(rect, ui.scope_id().with(("layer-row", row.id)), sense);
    let inner = rect.shrink2(vec2(PANEL_PADDING, 0.0));
    let is_selected = app.sel.items.contains(&row.id);
    accessible_row(&response, &format!("{}, {}", item.name, item.kind.label()), is_selected);
    // The pointer is over the row even when the lock or the eye (on top of it) is the hovered widget.
    let is_hovered = response.contains_pointer() && app.design_ui.layers.dragging.is_none();
    if is_hovered {
        actions.push(Action::Hover(row.id, ui.ctx().cumulative_pass_nr()));
    }
    let is_component = super::components::is_component_node(item);
    let fill = row_fill(is_selected, is_component, is_hovered);
    ui.painter().rect_filled(inner, theme::RADIUS_MD, fill);
    let text_color = if item.is_hidden { theme::text_tertiary() } else { theme::text_primary() };
    let text_color = super::components::layer_text_color(item, text_color);
    let columns = row_columns(inner, row.depth);
    if row.has_children {
        let is_folded = app.design_ui.layers.collapsed.contains(&row.id);
        let caret = if is_folded { Icon::CaretRight } else { Icon::CaretDown };
        let caret_response = ui.interact(columns.caret, ui.scope_id().with(("layer-caret", row.id)), Sense::click());
        caret_response.widget_info(|| {
            let action = if is_folded { "Expand" } else { "Collapse" };
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{action} {}", item.name))
        });
        icons::paint(ui.painter(), columns.caret, caret, theme::icon_secondary());
        widgets::focus_ring(ui, &caret_response, columns.caret, theme::RADIUS_SM);
        if caret_response.clicked() {
            actions.push(Action::ToggleFold(row.id));
        }
    }
    let icon = layer_kind_icon(item);
    icons::paint(ui.painter(), columns.icon, icon, super::components::layer_icon_color(item));
    let toggles_left = if is_locked { inner.right() - ROW_INSET } else { toggles(ui, inner, item, is_hovered, actions) };
    let has_override_dot = super::component_actions::is_overridden(item);
    let dot_room = if has_override_dot { OVERRIDE_DOT_ROOM } else { 0.0 };
    let name_rect = Rect::from_min_max(
        pos2(columns.name_left, inner.top()),
        pos2((toggles_left - ROW_GAP - dot_room).max(columns.name_left), inner.bottom()),
    );
    if has_override_dot {
        let center = pos2(name_rect.right() + OVERRIDE_DOT_ROOM / 2.0, inner.center().y);
        ui.painter().circle_filled(center, OVERRIDE_DOT_SIDE / 2.0, theme::selection_component());
    }
    let name_style = NameStyle { color: text_color, font: name_font(is_selected) };
    name(&*app, ui, name_rect, row.id, &item.name, name_style, actions);
    widgets::focus_ring(ui, &response, inner, theme::RADIUS_MD);
    if response.clicked() {
        let is_additive = ui.input(|input| input.modifiers.shift || input.modifiers.command);
        actions.push(Action::Select { id: row.id, is_additive });
    }
    if !is_locked && response.double_clicked() {
        actions.push(Action::StartRename(row.id));
    }
    if response.drag_started() {
        if !is_selected {
            actions.push(Action::Select { id: row.id, is_additive: false });
        }
        actions.push(Action::StartDrag(row.id));
    }
    // A right-click picks the row's layer unless it is in the selection already, then opens the canvas's layer menu.
    if response.secondary_clicked() && !is_selected {
        app.design_ui.layers.was_picked_here = true;
        app.sel.set(row.id);
    }
    canvas::menu::layer_row_menu(app, &response, row.id);
    Some(rect)
}

/// The icon of a layer: a component's or instance's diamond, else its kind's. A path is the kit's `bezier-curve`
/// (`icon/layer/vector`), not Draft's pen nib.
fn layer_kind_icon(item: &fc_core::Item) -> Icon {
    if let Some(icon) = super::components::layer_icon(item) {
        return icon;
    }
    match item.kind {
        fc_core::ItemKind::Path { .. } | fc_core::ItemKind::Drawing(_) => Icon::BezierCurve,
        _ => crate::organise::tray::kind_icon(&item.kind),
    }
}

/// A selected layer's name is medium, the others regular (pen `$weight/medium`).
fn name_font(is_selected: bool) -> egui::FontId {
    if is_selected { theme::medium(theme::UI_SM) } else { theme::regular(theme::UI_SM) }
}

fn accessible_row(response: &egui::Response, label: &str, is_selected: bool) {
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ListItem, response.enabled(), label));
    // WidgetInfo::selected announces a toggle, not a row selection, on Windows.
    response.ctx.accesskit_node_builder(response.id, |node| node.set_selected(is_selected));
}

/// A selected layer is `accent/subtle`, a selected component or instance `selection/component-subtle`, and a row
/// under the pointer `bg/hover`.
fn row_fill(is_selected: bool, is_component: bool, is_hovered: bool) -> egui::Color32 {
    if is_selected && is_component {
        return theme::selection_component_subtle();
    }
    if is_selected {
        return theme::accent_subtle();
    }
    if is_hovered { theme::bg_hover() } else { egui::Color32::TRANSPARENT }
}

/// Whether the lock and the eye are drawn: on hover (pen `Layers/Row/*/hover`), and always while they are on, so a
/// locked or hidden layer is never silent.
// ponytail: the kit shows no "on" state for the toggles; keeping them visible while on is the app's own rule.
fn shows_toggle(is_hovered: bool, is_on: bool) -> bool {
    is_hovered || is_on
}

/// The lock and the eye at the row's right end (16 px icons, 4 px apart, inside the row's inset). Returns where they
/// start, or the row's content edge when none is drawn, so the name takes the room.
fn toggles(ui: &mut Ui, inner: Rect, item: &fc_core::Item, is_hovered: bool, actions: &mut Vec<Action>) -> f32 {
    let content_right = inner.right() - ROW_INSET;
    let icon_size = egui::Vec2::splat(theme::ICON_SIZE);
    let eye_rect = Rect::from_center_size(pos2(content_right - theme::ICON_SIZE / 2.0, inner.center().y), icon_size);
    let lock_rect = eye_rect.translate(vec2(-(theme::ICON_SIZE + ROW_GAP), 0.0));
    let mut left = content_right;
    if shows_toggle(is_hovered, item.is_hidden) {
        let (icon, tooltip) = if item.is_hidden { (Icon::EyeSlash, "Show") } else { (Icon::Eye, "Hide") };
        if toggle(ui, eye_rect, icon, item.is_hidden, (item.id, "eye"), tooltip) {
            actions.push(Action::SetHidden(item.id, !item.is_hidden));
        }
        left = eye_rect.left();
    }
    if shows_toggle(is_hovered, item.is_locked) {
        let tooltip = if item.is_locked { "Unlock" } else { "Lock" };
        if toggle(ui, lock_rect, Icon::LockSimple, item.is_locked, (item.id, "lock"), tooltip) {
            actions.push(Action::SetLocked(item.id, !item.is_locked));
        }
        left = lock_rect.left();
    }
    left
}

/// One of the row's icon toggles: `icon/secondary` while off (the kit), `icon/default` while on. Returns whether it
/// was clicked.
fn toggle(ui: &mut Ui, icon_rect: Rect, icon: Icon, is_on: bool, salt: (Id, &str), tooltip: &str) -> bool {
    let hit = icon_rect.expand2(vec2(TOGGLE_HIT_PADDING, (ROW_HEIGHT - icon_rect.height()) / 2.0));
    let response = ui.interact(hit, ui.scope_id().with(salt), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tooltip));
    let color = if is_on || response.hovered() { theme::icon_default() } else { theme::icon_secondary() };
    icons::paint(ui.painter(), icon_rect, icon, color);
    widgets::focus_ring(ui, &response, hit, theme::RADIUS_SM);
    let response = response.tooltip(tooltip);
    response.clicked()
}

/// The colour and font a layer's name is drawn in.
struct NameStyle {
    color: egui::Color32,
    font: egui::FontId,
}

/// The layer's name, or the rename field while it is being renamed (Enter or a click away keeps it, Esc drops it).
fn name(
    app: &FrankApp,
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    current: &str,
    style: NameStyle,
    actions: &mut Vec<Action>,
) {
    if let Some((renaming, text)) = &app.design_ui.layers.renaming
        && *renaming == id
    {
        let mut text = text.clone();
        let edit_id = ui.scope_id().with(("layer-rename", id));
        let field = egui::TextEdit::singleline(&mut text).id(edit_id).desired_width(rect.width());
        let response = ui.put(rect, field);
        if !response.has_focus() && !response.lost_focus() {
            response.request_focus();
        }
        let is_cancelled = ui.input(|input| input.key_pressed(Key::Escape));
        if response.lost_focus() && !is_cancelled {
            actions.push(Action::Rename(id, text));
        } else if is_cancelled {
            actions.push(Action::Rename(id, current.to_owned()));
        } else {
            actions.push(Action::StartRenameWith(id, text));
        }
        return;
    }
    let galley = ui.painter().layout(current.to_owned(), style.font, style.color, f32::INFINITY);
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, style.color);
}

/// While a layer is dragged: where it would go, and on release the move. The upper part of a row puts it in front
/// of that layer and the lower part behind it, in that layer's parent; the middle of a frame's or group's row puts
/// it inside, in front of its children (a highlighted row).
fn drag_and_drop(app: &mut FrankApp, ui: &mut Ui, row_rects: &[(Id, Rect)], actions: &mut Vec<Action>) {
    let Some(dragged) = app.design_ui.layers.dragging else { return };
    let pointer = ui.input(|input| input.pointer.interact_pos());
    let is_down = ui.input(|input| input.pointer.primary_down());
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    let target = pointer.and_then(|pointer| {
        let (id, rect) = row_rects.iter().find(|(_, rect)| rect.y_range().contains(pointer.y))?;
        let is_container = app.doc.item(*id).is_some_and(|item| is_container(&item.kind));
        let zone = drop_zone((pointer.y - rect.top()) / rect.height(), is_container);
        Some((*id, zone, *rect))
    });
    let is_on_itself = target.is_some_and(|(id, _, _)| id == dragged);
    if let Some((id, zone, rect)) = target.filter(|_| !is_on_itself) {
        paint_drop(app, ui, id, zone, rect);
    }
    if is_down {
        return;
    }
    app.design_ui.layers.dragging = None;
    if let Some((id, zone, _)) = target.filter(|_| !is_on_itself) {
        actions.push(Action::Drop { dragged, target: id, zone });
    }
}

/// Where in a row the pointer is, from 0 (top) to 1 (bottom), means.
fn drop_zone(fraction: f32, is_container: bool) -> DropZone {
    let edge = if is_container { CONTAINER_EDGE } else { 0.5 };
    if fraction < edge {
        return DropZone::InFront;
    }
    if fraction > 1.0 - edge {
        return DropZone::Behind;
    }
    DropZone::Inside
}

/// Frames and groups take layers dropped on their row.
fn is_container(kind: &fc_core::ItemKind) -> bool {
    fc_core::kinds::frame::is_frame(kind) || matches!(kind, fc_core::ItemKind::Group(_))
}

/// The drop line between rows (indented to the depth it lands at), or the row outlined for a drop inside.
fn paint_drop(app: &FrankApp, ui: &Ui, target: Id, zone: DropZone, rect: Rect) {
    let stroke = Stroke::new(DROP_LINE_WIDTH, theme::accent());
    let depth = app.design_ui.layers.rows.iter().find(|row| row.id == target).map_or(0, |row| row.depth);
    let left = rect.left() + PANEL_PADDING + ROW_INSET + INDENT * depth as f32;
    let x_range = left..=rect.right() - PANEL_PADDING;
    match zone {
        DropZone::InFront => {
            ui.painter().hline(x_range, rect.top(), stroke);
        }
        DropZone::Behind => {
            ui.painter().hline(x_range, rect.bottom(), stroke);
        }
        DropZone::Inside => {
            let outline = rect.shrink2(vec2(PANEL_PADDING, 0.0));
            ui.painter().rect_stroke(outline, theme::RADIUS_MD, stroke, egui::StrokeKind::Inside);
        }
    }
}

/// The `design_move` for layers dropped on `target`'s row: inside it (in front of its children), or right in front
/// of or behind it in its parent. The layers keep their own stacking order.
fn drop_move(app: &mut FrankApp, dragged: &[Id], target: Id, zone: DropZone) -> Option<DesignMove> {
    super::pick::tree(app);
    let tree = &app.design_ui.tree;
    let mut items: Vec<Id> = dragged.to_vec();
    items.sort_by_key(|id| tree.index_of(*id).unwrap_or(usize::MAX));
    // A layer can't go into itself or a layer inside it.
    if items.iter().any(|id| tree.chain(target).contains(id)) {
        return None;
    }
    let (parent, slot) = match zone {
        DropZone::Inside => (Some(target), None),
        DropZone::InFront => (tree.parent(target), Some(LayerSlot::InFrontOf(target))),
        DropZone::Behind => (tree.parent(target), Some(LayerSlot::Behind(target))),
    };
    Some(DesignMove { board: app.current, items, parent, index: None, slot })
}

fn apply(app: &mut FrankApp, action: Action) {
    let board = app.current;
    match action {
        Action::Select { id, is_additive } => {
            app.design_ui.layers.was_picked_here = true;
            if !is_additive {
                app.sel.set(id);
            } else if let Some(position) = app.sel.items.iter().position(|selected| *selected == id) {
                app.sel.items.remove(position);
            } else {
                app.sel.items.push(id);
            }
        }
        Action::StartRename(id) => {
            let name = app.doc.item(id).map(|item| item.name.clone()).unwrap_or_default();
            app.design_ui.layers.renaming = Some((id, name));
        }
        Action::StartRenameWith(id, text) => app.design_ui.layers.renaming = Some((id, text)),
        Action::StartDrag(id) => app.design_ui.layers.dragging = Some(id),
        Action::Hover(id, pass) => app.design_ui.layers.hovered_row = Some((id, pass)),
        Action::Rename(id, text) => {
            app.design_ui.layers.renaming = None;
            let is_changed = app.doc.item(id).is_some_and(|item| item.name != text);
            if is_changed {
                let update = ItemUpdate { board, item: id, name: Some(text), ..Default::default() };
                canvas::emit(app, Command::ItemUpdate(update));
            }
        }
        Action::ToggleFold(id) => {
            let collapsed = &mut app.design_ui.layers.collapsed;
            if !collapsed.remove(&id) {
                collapsed.insert(id);
            }
            // The fold count may not change (one folded, another unfolded), so the rows rebuild on any fold.
            app.design_ui.layers.rows_key = None;
        }
        Action::SetHidden(id, is_hidden) => {
            let hide = LayerHide { board, items: vec![id], is_hidden };
            canvas::emit(app, Command::Layer(LayerCommand::Hide(hide)));
        }
        Action::SetLocked(id, is_locked) => {
            let lock = ItemsLock { board, items: vec![id], is_locked };
            canvas::emit(app, Command::Items(ItemsCommand::Lock(lock)));
        }
        Action::Drop { dragged, target, zone } => {
            let items = if app.sel.items.contains(&dragged) { app.sel.items.clone() } else { vec![dragged] };
            if let Some(moved) = drop_move(app, &items, target, zone) {
                canvas::emit(app, Command::Design(DesignCommand::Move(moved)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::frames::FrameCache;
    use fc_core::kinds::Frame;
    use fc_core::{Document, ItemKind, v2};

    fn rows_of(doc: &Document, collapsed: &HashSet<Id>) -> Vec<(Id, usize)> {
        let mut frames = FrameCache::default();
        frames.refresh(doc, 1, 1);
        let mut tree = DesignTree::default();
        tree.refresh(doc, &frames, 1, 1);
        build_rows(doc, &tree, collapsed).iter().map(|row| (row.id, row.depth)).collect()
    }

    /// A 224 × 28 row at the origin, as the kit draws it (the panel's own padding already taken off).
    fn kit_row() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(224.0, 28.0))
    }

    #[test]
    fn a_rows_caret_icon_and_name_sit_where_the_kit_puts_them_at_every_depth() {
        assert_eq!(ROW_HEIGHT, 28.0, "Layers/Row is 28 px high");
        for (depth, caret, icon, name) in [(0, 8.0, 28.0, 48.0), (1, 24.0, 44.0, 64.0), (2, 40.0, 60.0, 80.0)] {
            let columns = row_columns(kit_row(), depth);
            assert_eq!(columns.caret.left(), caret, "caret slot at depth {depth}");
            assert_eq!(columns.caret.width(), 16.0);
            assert_eq!(columns.icon.left(), icon, "icon at depth {depth}");
            assert_eq!(columns.icon.size(), egui::Vec2::splat(16.0));
            assert_eq!(columns.name_left, name, "name at depth {depth}");
            assert_eq!(columns.icon.center().y, 14.0, "icon centred in the row");
        }
    }

    #[test]
    fn a_rows_fill_is_orange_for_a_layer_violet_for_a_component_and_grey_under_the_pointer() {
        for mode in [theme::ThemeMode::Light, theme::ThemeMode::Dark] {
            theme::set_mode(&egui::Context::default(), mode);
            assert_eq!(row_fill(true, false, false), theme::accent_subtle());
            assert_eq!(row_fill(true, false, true), theme::accent_subtle(), "selected wins over hover");
            assert_eq!(row_fill(true, true, false), theme::selection_component_subtle());
            assert_eq!(row_fill(false, true, true), theme::bg_hover(), "an unselected component only tints on hover");
            assert_eq!(row_fill(false, false, true), theme::bg_hover());
            assert_eq!(row_fill(false, false, false), egui::Color32::TRANSPARENT);
        }
        let ctx = egui::Context::default();
        theme::set_mode(&ctx, theme::ThemeMode::Light);
        assert_eq!(theme::selection_component_subtle(), egui::Color32::from_rgba_unmultiplied(0x97, 0x47, 0xFF, 0x1F));
        theme::set_mode(&ctx, theme::ThemeMode::Dark);
        assert_eq!(theme::selection_component_subtle(), egui::Color32::from_rgba_unmultiplied(0xA8, 0x66, 0xFF, 0x33));
        theme::set_mode(&ctx, theme::ThemeMode::Light);
    }

    #[test]
    fn a_selected_name_is_medium_and_the_rest_regular() {
        assert_eq!(name_font(true), theme::medium(theme::UI_SM));
        assert_eq!(name_font(false), theme::regular(theme::UI_SM));
    }

    #[test]
    fn the_lock_and_the_eye_show_on_hover_or_while_they_are_on() {
        assert!(!shows_toggle(false, false));
        assert!(shows_toggle(true, false));
        assert!(shows_toggle(false, true));
    }

    #[test]
    fn layer_icons_are_the_kits() {
        let mut doc = Document::default();
        let path = doc.add_item(ItemKind::Path { points: Vec::new(), closed: false }, v2(0.0, 0.0), v2(10.0, 10.0));
        let frame = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(10.0, 10.0));
        let group = doc.add_item(ItemKind::Group(Default::default()), v2(0.0, 0.0), v2(10.0, 10.0));
        let text = doc.add_item(ItemKind::Text { text: String::new(), font_size: 12.0 }, v2(0.0, 0.0), v2(10.0, 10.0));
        let icon_of = |id| layer_kind_icon(doc.item(id).unwrap());
        assert_eq!(icon_of(path).slug(), "bezier-curve", "icon/layer/vector");
        assert_eq!(icon_of(frame).slug(), "hash", "icon/layer/frame");
        assert_eq!(icon_of(group).slug(), "bounding-box", "icon/layer/group");
        assert_eq!(icon_of(text).slug(), "text-t", "icon/layer/text");
        assert_eq!(Icon::LockSimple.slug(), "lock-simple", "icon/view/lock");
        let main = fc_core::components::ComponentRole::Main(Default::default());
        doc.item_mut(frame).unwrap().component = Some(main);
        assert_eq!(layer_kind_icon(doc.item(frame).unwrap()).slug(), "diamonds-four", "icon/comp/component");
    }

    #[test]
    fn a_page_row_is_filled_with_a_check_and_semibold_text_only_when_it_is_current() {
        let ctx = egui::Context::default();
        for mode in [theme::ThemeMode::Light, theme::ThemeMode::Dark] {
            theme::set_mode(&ctx, mode);
            let current = page_row_look(true, false);
            assert_eq!(current.fill, theme::bg_hover());
            assert_eq!(current.font, theme::semibold(theme::UI_SM));
            let other = page_row_look(false, false);
            assert_eq!(other.fill, egui::Color32::TRANSPARENT);
            assert_eq!(other.font, theme::regular(theme::UI_SM));
            assert_eq!(page_row_look(false, true).fill, theme::bg_hover());
        }
        theme::set_mode(&ctx, theme::ThemeMode::Light);
        let columns = page_columns(kit_row());
        assert_eq!(columns.check.left(), 8.0, "Check slot");
        assert_eq!(columns.check.width(), 16.0);
        assert_eq!(columns.name_left, 32.0, "Name");
        assert_eq!(theme::RADIUS_MD, 6, "page rows are 6 px round like layer rows");
    }

    #[test]
    fn a_copy_of_a_component_from_another_page_has_no_row() {
        use fc_core::components::{ComponentRole, Linked, MainComponent};
        let mut doc = Document::default();
        let own = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(40.0, 40.0));
        let copy = doc.add_item(ItemKind::Frame(Frame::default()), v2(100.0, 0.0), v2(40.0, 40.0));
        let inside = doc.add_item(ItemKind::Ellipse, v2(100.0, 0.0), v2(10.0, 10.0));
        doc.item_mut(inside).unwrap().frame = Some(copy);
        let link = Linked { page: 9, source: 1, ids: Default::default() };
        let main = MainComponent { linked: Some(link), ..MainComponent::default() };
        doc.item_mut(copy).unwrap().component = Some(ComponentRole::Main(main));
        assert_eq!(rows_of(&doc, &HashSet::new()), [(own, 0)]);
    }

    #[test]
    fn rows_list_layers_front_to_back_with_frame_content_indented() {
        let mut doc = Document::default();
        let back = doc.add_item(ItemKind::Ellipse, v2(900.0, 0.0), v2(10.0, 10.0));
        let frame = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 400.0));
        let first = doc.add_item(ItemKind::Ellipse, v2(0.0, 0.0), v2(10.0, 10.0));
        let second = doc.add_item(ItemKind::Ellipse, v2(10.0, 0.0), v2(10.0, 10.0));
        for child in [first, second] {
            doc.item_mut(child).unwrap().frame = Some(frame);
        }
        assert_eq!(rows_of(&doc, &HashSet::new()), vec![(frame, 0), (second, 1), (first, 1), (back, 0)]);
        assert_eq!(rows_of(&doc, &HashSet::from([frame])).len(), 2);
    }

    #[test]
    fn a_groups_members_are_listed_under_it_inside_its_frame() {
        let mut doc = Document::default();
        let frame = doc.add_item(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 400.0));
        let group = doc.add_item(ItemKind::Group(Default::default()), v2(0.0, 0.0), v2(20.0, 10.0));
        let member = doc.add_item(ItemKind::Ellipse, v2(0.0, 0.0), v2(10.0, 10.0));
        doc.item_mut(member).unwrap().group = Some(group);
        for child in [group, member] {
            doc.item_mut(child).unwrap().frame = Some(frame);
        }
        assert_eq!(rows_of(&doc, &HashSet::new()), vec![(frame, 0), (group, 1), (member, 2)]);
    }

    #[test]
    fn dropping_a_row_inside_a_frame_or_beside_a_nested_layer_reparents_it() {
        use crate::design::canvas_tests::Harness;
        let mut harness = Harness::new("layers-drop");
        let frame = harness.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(300.0, 300.0));
        let inside = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(20.0, 20.0));
        let dot = harness.create(ItemKind::Ellipse, v2(900.0, 0.0), v2(20.0, 20.0));
        let app = &mut harness.app;
        let into = drop_move(app, &[dot], frame, DropZone::Inside).unwrap();
        app.dispatch(Command::Design(DesignCommand::Move(into))).unwrap();
        assert_eq!(app.doc.item(dot).unwrap().frame, Some(frame));
        assert_eq!(app.doc.item(dot).unwrap().transform.pos, v2(900.0, 0.0), "it stays where it is on the board");
        // Behind the rect: first among the frame's children.
        let behind = drop_move(app, &[dot], inside, DropZone::Behind).unwrap();
        assert_eq!((behind.parent, behind.slot), (Some(frame), Some(LayerSlot::Behind(inside))));
        app.dispatch(Command::Design(DesignCommand::Move(behind))).unwrap();
        let order: Vec<Id> = app.doc.items.iter().map(|item| item.id).collect();
        assert_eq!(order, vec![frame, dot, inside]);
        // In front of the frame: back on the board, above it.
        let out = drop_move(app, &[dot], frame, DropZone::InFront).unwrap();
        assert_eq!((out.parent, out.slot), (None, Some(LayerSlot::InFrontOf(frame))));
        app.dispatch(Command::Design(DesignCommand::Move(out))).unwrap();
        assert_eq!(app.doc.item(dot).unwrap().frame, None);
        assert!(drop_move(app, &[frame], inside, DropZone::Behind).is_none(), "not into itself");
    }
}
