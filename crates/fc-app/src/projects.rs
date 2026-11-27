//! The Draft screen's left panel (pen `LeftPanel/Draft/boards` and `/unsorted`; D-02, D-07). Two tabs:
//!
//! - **Boards**: a search field, the Favourites section, every project's tree of boards and folders, and the places
//!   at the bottom (My tasks, Templates, History, Trash). Drag a row onto another row to nest it there, or onto the
//!   "Projects" header to move it to the top level. Click opens a board, the caret expands it, a double-click or F2
//!   renames it inline, right-click or the row's "…" opens its menu.
//! - **Unsorted**: the open board's Unsorted tray (`organise::tray::panel_tab`), with its count on the tab.
//!
//! Every workspace change is a `fc_core::Command` sent with `app.dispatch(..)` (MCP parity); navigation goes through
//! `app.open_board(id)`. The tab, the expanded rows, the search and the rename field are view state.
//!
//! The current board's canvas lives in `app.doc` (its copy in `app.ws` is stale), so every read that needs a
//! board's items goes through [`View`], which picks the right one.

mod row;

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::organise::tray::TrayPanelState;
use crate::theme;
use crate::widgets::{self, BadgeKind, IconButtonSize};
use eframe::egui::{self, Color32, FontId, Id, Key, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use fc_core::workspace::BOARD_CARD_SIZE;
use fc_core::{Aabb, BoardId, BoardKind, Document, ItemKind, V2, Workspace, v2};
use fc_core::{Command, command};
use std::collections::HashSet;

/// Chrome colours the breadcrumb still reads (`breadcrumb.rs`). This panel paints with `theme` tokens only.
// ponytail: fixed light colours, wrong in dark mode; delete once the breadcrumb switches to `theme` tokens.
pub(crate) mod tone {
    use eframe::egui::Color32;
    /// #18181B, primary text.
    pub const TEXT: Color32 = Color32::from_rgb(0x18, 0x18, 0x1B);
    /// #52525B, secondary text and icons (7.7:1 on white).
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x52, 0x52, 0x5B);
    /// #A1A1AA, disabled icons only (never text).
    pub const DISABLED: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xAA);
    /// #E4E4E7, hairlines.
    pub const LINE: Color32 = Color32::from_rgb(0xE4, 0xE4, 0xE7);
    /// #F4F4F5, hover and field background.
    pub const HOVER: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF5);
    /// #2563EB, the one accent.
    pub const ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
    /// #EFF4FF, selected row.
    pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0xEF, 0xF4, 0xFF);
}

/// Height of a tree row (`TreeRow`, 28).
const ROW_HEIGHT: f32 = theme::LAYER_ROW_HEIGHT;
/// Indent per tree level (`TreeRow`: 16 per level).
const INDENT: f32 = 16.0;
/// The caret's column at the start of a row.
const CARET_WIDTH: f32 = 16.0;
/// Space between a row's left edge and its level-0 caret (`TreeRow`).
const ROW_INSET: f32 = 8.0;
/// Space between the panel's edges and its content.
const PANEL_PADDING: f32 = 8.0;
/// The tab row's height, the top bar's, so the hairline under the tabs lines up with nothing above it.
const TAB_BAR_HEIGHT: f32 = theme::TOPBAR_HEIGHT;
/// Height of one tab (`Tabs`).
const TAB_HEIGHT: f32 = 24.0;
/// Space left and right of a tab's label.
const TAB_PADDING_X: f32 = 8.0;
/// Space between a tab's label and its count badge.
const TAB_BADGE_GAP: f32 = 8.0;
/// Width of a count badge's text padding (`Badge/count`: 6 each side).
const BADGE_PADDING_X: f32 = 12.0;
/// The places at the bottom of the Boards tab: My tasks, Templates, History, Trash.
const PLACE_COUNT: f32 = 4.0;
/// Horizontal gap between existing items and a new child card on the parent canvas.
const CARD_GAP: f32 = 48.0;

/// Which tab of the left panel is showing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelTab {
    #[default]
    Boards,
    Unsorted,
}

#[derive(Default)]
pub struct ProjectsState {
    pub tab: PanelTab,
    pub renaming: Option<BoardId>,
    pub rename_buf: String,
    pub filter: String,
    /// Boards whose children are shown (no filter active).
    pub expanded: HashSet<BoardId>,
    /// The Unsorted tab's search and entries.
    pub tray: TrayPanelState,
    rename_focus: bool,
    confirm_delete: Option<BoardId>,
    /// Last board we auto-expanded the ancestors of.
    last_current: Option<BoardId>,
    tree: TreeCache,
}

/// The visible rows, worked out again when the workspace, the open board, the search or the expanded rows change.
#[derive(Default)]
struct TreeCache {
    key: Option<TreeKey>,
    rows: Vec<Row>,
}

struct TreeKey {
    revision: u64,
    current: BoardId,
    filter: String,
    expanded: HashSet<BoardId>,
}

/// Drag-and-drop payload for a sidebar row (newtype so it never collides with canvas item ids).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BoardDrag(pub BoardId);

/// Read-only view of the workspace that knows the current board's doc lives outside `ws`.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub ws: &'a Workspace,
    pub current: BoardId,
    pub doc: &'a Document,
}

impl<'a> View<'a> {
    pub fn of(app: &'a FrankApp) -> Self {
        View { ws: &app.ws, current: app.current, doc: &app.doc }
    }

    pub fn doc_of(&self, id: BoardId) -> Option<&'a Document> {
        if id == self.current { Some(self.doc) } else { self.ws.board(id).map(|b| &b.doc) }
    }

    /// Direct child boards in canvas order (same rule as `Workspace::children`).
    pub fn children(&self, id: BoardId) -> Vec<BoardId> {
        let Some(doc) = self.doc_of(id) else { return Vec::new() };
        doc.items
            .iter()
            .filter_map(|item| match item.kind {
                ItemKind::BoardRef { board } if self.ws.boards.contains_key(&board) => Some(board),
                _ => None,
            })
            .collect()
    }

    /// Number of cards on a board's canvas.
    pub fn count(&self, id: BoardId) -> usize {
        self.doc_of(id).map_or(0, |d| d.items.len())
    }

    /// Number of boards below `id` (whole subtree, `id` excluded).
    pub fn descendants(&self, id: BoardId) -> usize {
        let mut seen = HashSet::from([id]);
        let mut stack = vec![id];
        while let Some(board) = stack.pop() {
            for child in self.children(board) {
                if seen.insert(child) {
                    stack.push(child);
                }
            }
        }
        seen.len() - 1
    }
}

/// One visible line of the sidebar tree.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: BoardId,
    pub depth: usize,
    pub name: String,
    pub kind: BoardKind,
    pub count: usize,
    pub has_children: bool,
    pub expanded: bool,
    pub current: bool,
}

/// Flattens the project trees into rows, depth-first in canvas order.
/// With a filter, shows the matching boards and their ancestors (expanded), ignoring `expanded`.
pub fn visible_tree(view: View<'_>, filter: &str, expanded: &HashSet<BoardId>) -> Vec<Row> {
    let needle = filter.trim().to_lowercase();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &project in &view.ws.projects {
        out.extend(walk(view, project, 0, &needle, expanded, &mut seen));
    }
    out
}

fn walk(
    view: View<'_>,
    id: BoardId,
    depth: usize,
    needle: &str,
    expanded: &HashSet<BoardId>,
    seen: &mut HashSet<BoardId>,
) -> Vec<Row> {
    let Some(board) = view.ws.board(id) else { return Vec::new() };
    if !seen.insert(id) {
        return Vec::new(); // corrupt file guard (cycles / shared cards)
    }
    let children = view.children(id);
    let is_filtering = !needle.is_empty();
    let descends = is_filtering || expanded.contains(&id);
    let below: Vec<Row> = if descends {
        children.iter().flat_map(|&child| walk(view, child, depth + 1, needle, expanded, seen)).collect()
    } else {
        Vec::new()
    };
    let matches = !is_filtering || board.name.to_lowercase().contains(needle);
    if is_filtering && !matches && below.is_empty() {
        return Vec::new();
    }
    let row = Row {
        id,
        depth,
        name: board.name.clone(),
        kind: board.kind,
        count: view.count(id),
        has_children: !children.is_empty(),
        expanded: !below.is_empty() || (!is_filtering && descends && !children.is_empty()),
        current: id == view.current,
    };
    let mut out = vec![row];
    out.extend(below);
    out
}

/// Where a new child card goes on `doc`: to the right of everything already there, top-aligned.
pub fn free_spot(doc: &Document) -> V2 {
    let bounds = doc.items.iter().filter(|item| item.parent.is_none()).map(|item| item.transform.aabb()).reduce(
        |a, b| Aabb { min: a.min.min(b.min), max: a.max.max(b.max) },
    );
    match bounds {
        None => V2::ZERO,
        Some(b) => v2(b.max.x + CARD_GAP + BOARD_CARD_SIZE.x * 0.5, b.min.y + BOARD_CARD_SIZE.y * 0.5),
    }
}

/// True if dropping `id` onto `into` would change something and not create a cycle.
pub fn can_nest(ws: &Workspace, id: BoardId, into: BoardId) -> bool {
    id != into
        && ws.board(into).is_some()
        && !ws.is_descendant(into, id)
        && ws.board(id).is_some_and(|b| b.parent != Some(into))
}

/// A row's icon: a house for a project, else the board's or folder's.
fn row_icon(depth: usize, kind: BoardKind) -> Icon {
    if depth == 0 { Icon::House } else { crate::boards::icon::kind_icon(kind) }
}

// ---------------------------------------------------------------------------------------------
// Workspace actions (shared with the breadcrumb)

/// Moves `id` inside `into`, dropping its card at a free spot. Does nothing on a cycle.
pub(crate) fn nest_board(app: &mut FrankApp, id: BoardId, into: BoardId) {
    if !can_nest(&app.ws, id, into) {
        return;
    }
    let at = View::of(app).doc_of(into).map(free_spot).unwrap_or(V2::ZERO);
    let board_move = command::BoardMove { board: id, parent: Some(into), at: Some(at) };
    if app.dispatch(Command::BoardMove(board_move)).is_ok() {
        app.projects_ui.expanded.insert(into);
    }
}

fn add_child(app: &mut FrankApp, parent: BoardId, kind: BoardKind) {
    let at = View::of(app).doc_of(parent).map(free_spot).unwrap_or(V2::ZERO);
    // ponytail: default names are mine.
    let name = match kind {
        BoardKind::Board => "Untitled board",
        BoardKind::Folder => "Untitled folder",
    };
    let create = command::BoardCreate { parent, name: name.into(), kind, at: Some(at), wall: None, index: None };
    if let Some(id) = app.dispatch(Command::BoardCreate(create)).ok().and_then(|o| o.boards.first().copied()) {
        app.projects_ui.expanded.insert(parent);
        app.projects_ui.filter.clear();
        start_rename(app, id);
    }
}

fn start_rename(app: &mut FrankApp, id: BoardId) {
    let Some(board) = app.ws.board(id) else { return };
    let st = &mut app.projects_ui;
    st.tab = PanelTab::Boards;
    st.rename_buf = board.name.clone();
    st.renaming = Some(id);
    st.rename_focus = true;
    for ancestor in app.ws.path(id).iter().filter(|ancestor| **ancestor != id) {
        st.expanded.insert(*ancestor);
    }
}

fn commit_rename(app: &mut FrankApp, id: BoardId) {
    let name = app.projects_ui.rename_buf.trim().to_owned();
    app.projects_ui.renaming = None;
    let is_unchanged = app.ws.board(id).is_none_or(|b| b.name == name);
    if !name.is_empty() && !is_unchanged {
        // A refusal shows in the status line (`FrankApp::dispatch`).
        let _ = app.dispatch(Command::BoardRename(command::BoardRename { board: id, name }));
    }
}

fn delete_board(app: &mut FrankApp, id: BoardId) {
    if app.ws.board(id).is_none() {
        return;
    }
    // `dispatch` leaves a deleted current board for its nearest surviving ancestor; a refusal shows in the status
    // line.
    let _ = app.dispatch(Command::BoardDelete(command::BoardDelete { board: id }));
    let st = &mut app.projects_ui;
    st.expanded.retain(|b| app.ws.boards.contains_key(b));
    if st.renaming.is_some_and(|r| app.ws.board(r).is_none()) {
        st.renaming = None;
    }
    st.confirm_delete = None;
}

enum Action {
    Open(BoardId),
    Toggle(BoardId),
    StartRename(BoardId),
    CommitRename(BoardId),
    CancelRename,
    NewChild(BoardId, BoardKind),
    NewProject,
    ToTop(BoardId),
    Delete(BoardId),
    Nest(BoardId, BoardId),
    /// A project action shared with the dashboard (details, status, duplicate).
    Project(crate::dashboard::Action),
}

fn apply(app: &mut FrankApp, action: Action) {
    match action {
        Action::Open(id) => app.open_board(id),
        Action::Toggle(id) => {
            let expanded = &mut app.projects_ui.expanded;
            if !expanded.remove(&id) {
                expanded.insert(id);
            }
        }
        Action::StartRename(id) => start_rename(app, id),
        Action::CommitRename(id) => commit_rename(app, id),
        Action::CancelRename => app.projects_ui.renaming = None,
        Action::NewChild(parent, kind) => add_child(app, parent, kind),
        // The new project dialog (name, description, status, cover), shared with the dashboard.
        Action::NewProject => crate::dashboard::apply(app, crate::dashboard::Action::NewProject),
        Action::ToTop(id) => {
            // A refusal shows in the status line.
            let _ = app.dispatch(Command::BoardMove(command::BoardMove { board: id, parent: None, at: None }));
        }
        Action::Delete(id) => delete_board(app, id),
        Action::Nest(id, into) => nest_board(app, id, into),
        Action::Project(action) => crate::dashboard::apply(app, action),
    }
}

// ---------------------------------------------------------------------------------------------
// UI

pub fn show(app: &mut FrankApp, ui: &mut Ui) {
    // Auto-expand the ancestors of the board that was just opened.
    if app.projects_ui.last_current != Some(app.current) {
        app.projects_ui.last_current = Some(app.current);
        for ancestor in app.ws.path(app.current).into_iter().filter(|ancestor| *ancestor != app.current) {
            app.projects_ui.expanded.insert(ancestor);
        }
    }
    tab_bar(app, ui);
    let mut actions = Vec::new();
    match app.projects_ui.tab {
        PanelTab::Boards => boards_tab(app, ui, &mut actions),
        PanelTab::Unsorted => crate::organise::tray::panel_tab(app, ui),
    }

    // F2 renames the current board.
    let ctx = ui.ctx().clone();
    let wants_rename = ctx.input(|i| i.key_pressed(Key::F2));
    if app.projects_ui.renaming.is_none() && !ctx.egui_wants_keyboard_input() && wants_rename {
        actions.push(Action::StartRename(app.current));
    }
    row::paint_drag_ghost(app, &ctx);

    for action in actions {
        apply(app, action);
    }
}

/// The tabs (Boards, Unsorted with its count) and the button that hides the panel, over a hairline.
fn tab_bar(app: &mut FrankApp, ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), TAB_BAR_HEIGHT), Sense::hover());
    let hairline_y = rect.bottom() - 0.5;
    ui.painter().hline(rect.x_range(), hairline_y, Stroke::new(1.0, theme::border_subtle()));
    let inner = rect.shrink2(vec2(PANEL_PADDING, 0.0));
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(layout));
    bar.spacing_mut().item_spacing.x = 4.0;
    let tray_count = crate::organise::tray::count(app);
    let current_tab = app.projects_ui.tab;
    if tab(&mut bar, "Boards", None, current_tab == PanelTab::Boards).clicked() {
        app.projects_ui.tab = PanelTab::Boards;
    }
    let count_text = tray_count.to_string();
    let badge = if tray_count > 0 { Some(count_text.as_str()) } else { None };
    let unsorted = tab(&mut bar, "Unsorted", badge, current_tab == PanelTab::Unsorted);
    if unsorted.on_hover_text("What waits on this board without a place on its canvas").clicked() {
        app.projects_ui.tab = PanelTab::Unsorted;
    }
    bar.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if widgets::icon_button(ui, Icon::SidebarSimple, IconButtonSize::Small, false, "Hide the left panel").clicked()
        {
            app.show_projects = false;
        }
    });
}

/// One panel tab (`Tabs`): the active one sits on a grey fill. `badge` is a count drawn after the label.
// ponytail: move to widgets.rs as the kit's `Tabs` once it lands there.
fn tab(ui: &mut Ui, label: &str, badge: Option<&str>, is_active: bool) -> egui::Response {
    let font = if is_active { theme::medium(theme::UI_MD) } else { theme::regular(theme::UI_MD) };
    let text_color = if is_active { theme::text_primary() } else { theme::text_secondary() };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, text_color);
    let badge_galley =
        badge.map(|text| ui.painter().layout_no_wrap(text.to_owned(), theme::medium(theme::UI_XS), Color32::PLACEHOLDER));
    let badge_width = badge_galley.as_ref().map_or(0.0, |g| TAB_BADGE_GAP + g.size().x + BADGE_PADDING_X);
    let width = TAB_PADDING_X * 2.0 + galley.size().x + badge_width;
    let (rect, response) = ui.allocate_exact_size(vec2(width, TAB_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, ui.is_enabled(), is_active, label));
    let painter = ui.painter();
    if is_active {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let hover_color = if response.hovered() { theme::text_primary() } else { text_color };
    let label_pos = pos2(rect.left() + TAB_PADDING_X, rect.center().y - galley.size().y * 0.5);
    painter.galley(label_pos, galley.clone(), hover_color);
    if let Some(text) = badge {
        let badge_min = pos2(label_pos.x + galley.size().x + TAB_BADGE_GAP, rect.top());
        let badge_rect = Rect::from_min_max(badge_min, pos2(rect.right() - TAB_PADDING_X, rect.bottom()));
        let mut badge_ui = ui.new_child(
            egui::UiBuilder::new().max_rect(badge_rect).layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        widgets::badge(&mut badge_ui, BadgeKind::Count, text);
    }
    response
}

/// The Boards tab: search, favourites, the tree, and the places pinned at the bottom.
fn boards_tab(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    egui::Panel::bottom("fc-projects-places")
        .resizable(false)
        .frame(egui::Frame::new().inner_margin(Margin::same(PANEL_PADDING as i8)))
        .exact_size(PLACE_COUNT * ROW_HEIGHT + PANEL_PADDING * 2.0)
        .show(ui, |ui| places(app, ui));

    let margin = Margin { left: PANEL_PADDING as i8, right: PANEL_PADDING as i8, top: PANEL_PADDING as i8, bottom: 0 };
    egui::Frame::new().inner_margin(margin).show(ui, |ui| {
        search_field(ui, &mut app.projects_ui.filter, "Search boards", "fc-projects-search");
        ui.add_space(8.0);
        crate::organise::favourites::sidebar(app, ui);
        projects_header(app, ui, actions);
        tree(app, ui, actions);
    });
}

/// A 24 px search field (`Input/search`): magnifier, hint, Escape clears it.
pub(crate) fn search_field(ui: &mut Ui, text: &mut String, hint: &str, id_salt: &str) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), theme::FIELD_HEIGHT), Sense::hover());
    ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_input());
    let icon_center = pos2(rect.left() + 8.0 + theme::ICON_SIZE * 0.5, rect.center().y);
    let icon_rect = Rect::from_center_size(icon_center, vec2(theme::ICON_SIZE, theme::ICON_SIZE));
    icons::paint(ui.painter(), icon_rect, Icon::MagnifyingGlass, theme::icon_secondary());
    let field = Rect::from_min_max(pos2(icon_rect.right() + 4.0, rect.top()), pos2(rect.right() - 8.0, rect.bottom()));
    let response = ui.put(
        field,
        egui::TextEdit::singleline(text)
            .id(Id::unique(id_salt))
            .frame(egui::Frame::NONE.inner_margin(Margin::symmetric(4, 0)))
            .hint_text(RichText::new(hint).color(theme::text_secondary()))
            .font(theme::regular(theme::UI_MD))
            .text_color(theme::text_primary())
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(field.width()),
    );
    if response.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
        text.clear();
    }
    response
}

/// "Projects" and its "+" (new project). Dropping a nested board's row here moves it to the top level.
fn projects_header(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let header = ui.horizontal(|ui| {
        ui.add_space(PANEL_PADDING);
        widgets::section_header(ui, "Projects", Some((Icon::Plus, "New project")))
    });
    if header.inner.is_some_and(|plus| plus.clicked()) {
        actions.push(Action::NewProject);
    }
    let rect = header.response.rect;
    let drop_zone = ui.interact(rect, Id::unique("fc-projects-header-drop"), Sense::hover());
    let dragged = drop_zone.dnd_hover_payload::<BoardDrag>().map(|drag| drag.0);
    let can_drop = dragged.is_some_and(|board| app.ws.board(board).is_some_and(|b| b.parent.is_some()));
    if can_drop {
        let stroke = Stroke::new(1.0, theme::accent());
        ui.painter().rect(rect, theme::RADIUS_MD, theme::accent_subtle(), stroke, StrokeKind::Inside);
    }
    if let Some(drag) = drop_zone.dnd_release_payload::<BoardDrag>()
        && can_drop
    {
        actions.push(Action::ToTop(drag.0));
    }
}

/// The project trees, laying out only the rows on screen.
fn tree(app: &mut FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    refresh_tree(app);
    // Disjoint field borrows: `view` reads ws/doc while `st` edits the sidebar state.
    let view = View { ws: &app.ws, current: app.current, doc: &app.doc };
    let st = &mut app.projects_ui;
    let rows = std::mem::take(&mut st.tree.rows);
    if st.renaming.is_some_and(|renaming| !rows.iter().any(|row| row.id == renaming)) {
        st.renaming = None; // row got hidden (collapsed, filtered or deleted)
    }
    if rows.is_empty() && !st.filter.trim().is_empty() {
        ui.add_space(8.0);
        let empty = RichText::new("No boards match").font(theme::regular(theme::UI_MD)).color(theme::text_secondary());
        ui.label(empty);
    }
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical().id_salt("fc-projects-tree").auto_shrink([false, false]).show_rows(
        ui,
        ROW_HEIGHT,
        rows.len(),
        |ui, range| {
            for row in &rows[range] {
                row::row_ui(ui, st, view, row, actions);
            }
        },
    );
    st.tree.rows = rows;
}

/// Works the visible rows out again when something they show changed.
fn refresh_tree(app: &mut FrankApp) {
    let st = &mut app.projects_ui;
    let is_fresh = st.tree.key.as_ref().is_some_and(|key| {
        key.revision == app.doc_revision
            && key.current == app.current
            && key.filter == st.filter
            && key.expanded == st.expanded
    });
    if is_fresh {
        return;
    }
    let view = View { ws: &app.ws, current: app.current, doc: &app.doc };
    st.tree.rows = visible_tree(view, &st.filter, &st.expanded);
    st.tree.key = Some(TreeKey {
        revision: app.doc_revision,
        current: app.current,
        filter: st.filter.clone(),
        expanded: st.expanded.clone(),
    });
}

/// The places pinned at the bottom of the Boards tab.
fn places(app: &mut FrankApp, ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 0.0;
    crate::my_tasks::sidebar_row(app, ui);
    // ponytail: the pen's bottom list is Templates and Trash; History (versions, undo an agent's turn) lives here too
    // because the top bar has no entry for it yet.
    if place_row(ui, Icon::Layout, "Templates", "Start a board from a template").clicked() {
        crate::templates::open_library(app);
    }
    let history_tip = "Undo an agent's turn, saved versions (Ctrl+Alt+Z undoes the last agent turn)";
    if place_row(ui, Icon::ClockCounterClockwise, "History", history_tip).clicked() {
        crate::versions::toggle(app);
    }
    if place_row(ui, Icon::Trash, "Trash", "Deleted boards and cards").clicked() {
        crate::trash::toggle(app);
    }
}

/// One place row: icon and label, grey on hover (the tree row's look without a caret).
fn place_row(ui: &mut Ui, icon: Icon, label: &str, tooltip: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let painter = ui.painter();
    if response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    widgets::focus_ring(ui, &response, rect, theme::RADIUS_MD);
    let icon_center = pos2(rect.left() + PANEL_PADDING + theme::ICON_SIZE * 0.5, rect.center().y);
    let icon_rect = Rect::from_center_size(icon_center, vec2(theme::ICON_SIZE, theme::ICON_SIZE));
    icons::paint(painter, icon_rect, icon, theme::icon_default());
    let label_pos = pos2(icon_rect.right() + PANEL_PADDING, rect.center().y);
    let font = theme::regular(theme::UI_MD);
    painter.text(label_pos, egui::Align2::LEFT_CENTER, label, font, theme::text_primary());
    response.on_hover_text(tooltip)
}

/// Small square icon button for the search panels (`search/find.rs`, `search/panel.rs`) and the breadcrumb.
pub(crate) fn icon_button(ui: &mut Ui, icon: Icon, tip: &str, is_enabled: bool) -> egui::Response {
    let sense = if is_enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(ROW_HEIGHT, ROW_HEIGHT), sense);
    if is_enabled && response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_MD, theme::bg_hover());
    }
    let color = if is_enabled { theme::icon_default() } else { theme::icon_disabled() };
    let icon_rect = Rect::from_center_size(rect.center(), vec2(theme::ICON_SIZE, theme::ICON_SIZE));
    icons::paint(ui.painter(), icon_rect, icon, color);
    response.on_hover_text(tip)
}

/// Inter SemiBold at `size` (for the breadcrumb). The context is not needed any more: `theme::apply` registers the
/// face at startup.
pub(crate) fn semibold(_ctx: &egui::Context, size: f32) -> FontId {
    theme::semibold(size)
}

/// Single-line text truncated with "…" to `max_width`.
pub(crate) fn truncated(
    ui: &Ui,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(0.0));
    ui.painter().layout_job(job)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Manor ▸ Act II ▸ Refs (folder), Manor ▸ Cast, plus a second project "Lighthouse".
    fn sample() -> (Workspace, [BoardId; 5]) {
        let mut ws = Workspace::default();
        let p = ws.add_project("Manor");
        let a = ws.add_child(p, "Act II", BoardKind::Board, V2::ZERO).unwrap();
        let r = ws.add_child(a, "Refs", BoardKind::Folder, V2::ZERO).unwrap();
        let c = ws.add_child(p, "Cast", BoardKind::Board, v2(300.0, 0.0)).unwrap();
        let l = ws.add_project("Lighthouse");
        (ws, [p, a, r, c, l])
    }

    /// Mimics `FrankApp::take_doc`: the current board's doc moves out of the workspace.
    fn take(ws: &mut Workspace, id: BoardId) -> Document {
        std::mem::take(&mut ws.board_mut(id).unwrap().doc)
    }

    fn ids(rows: &[Row]) -> Vec<BoardId> {
        rows.iter().map(|r| r.id).collect()
    }

    #[test]
    fn collapsed_tree_lists_projects_with_counts_from_current_doc() {
        let (mut ws, [p, _, _, _, l]) = sample();
        let doc = take(&mut ws, p);
        let view = View { ws: &ws, current: p, doc: &doc };
        let rows = visible_tree(view, "", &HashSet::new());
        assert_eq!(ids(&rows), vec![p, l]);
        assert_eq!(rows[0].count, 2, "count comes from app.doc, not the stale ws copy");
        assert!(rows[0].has_children && !rows[0].expanded && rows[0].current);
        assert!(!rows[1].has_children);
    }

    #[test]
    fn expanded_tree_uses_current_doc_for_children() {
        let (mut ws, [p, a, r, c, l]) = sample();
        let doc = take(&mut ws, p);
        let view = View { ws: &ws, current: p, doc: &doc };
        let rows = visible_tree(view, "", &HashSet::from([p, a]));
        assert_eq!(ids(&rows), vec![p, a, r, c, l]);
        assert_eq!(rows.iter().map(|r| r.depth).collect::<Vec<_>>(), vec![0, 1, 2, 1, 0]);
        assert_eq!(rows[2].kind, BoardKind::Folder);
    }

    #[test]
    fn filter_shows_matches_and_ancestors_only() {
        let (mut ws, [p, a, r, _, _]) = sample();
        let doc = take(&mut ws, a);
        let view = View { ws: &ws, current: a, doc: &doc };
        let rows = visible_tree(view, "  rEfS ", &HashSet::new());
        assert_eq!(ids(&rows), vec![p, a, r]);
        assert!(rows[0].expanded && rows[1].expanded && !rows[2].expanded);
        assert!(visible_tree(view, "nothing", &HashSet::new()).is_empty());
    }

    #[test]
    fn free_spot_goes_right_of_existing_items() {
        let (ws, [p, ..]) = sample();
        let doc = &ws.board(p).unwrap().doc;
        let at = free_spot(doc);
        // Cards at x 0 and 300, 220 wide: right edge 410.
        assert_eq!(at.x, 410.0 + CARD_GAP + BOARD_CARD_SIZE.x * 0.5);
        assert_eq!(at.y, 0.0);
        assert_eq!(free_spot(&Document::default()), V2::ZERO);
    }

    #[test]
    fn nesting_rules_refuse_cycles_and_no_ops() {
        let (ws, [p, a, r, c, l]) = sample();
        assert!(!can_nest(&ws, a, r), "into own subtree");
        assert!(!can_nest(&ws, a, a), "onto itself");
        assert!(!can_nest(&ws, a, p), "already there");
        assert!(can_nest(&ws, r, c));
        assert!(can_nest(&ws, l, r), "a project can be nested");
    }

    /// Headless egui driver: runs `projects::show` on a real `FrankApp` (demo workspace) and feeds input events.
    struct Harness {
        ctx: egui::Context,
        app: FrankApp,
        t: f64,
    }

    impl Harness {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("fc-projects-nav-test-{}-{:?}", std::process::id(), std::thread::current().id()));
            let mut h = Harness { ctx: egui::Context::default(), app: FrankApp::new(Some(dir)), t: 0.0 };
            h.step(vec![]);
            h.step(vec![]);
            h
        }
        fn step(&mut self, events: Vec<egui::Event>) {
            self.t += 0.05;
            let raw = egui::RawInput {
                time: Some(self.t),
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(260.0, 800.0))),
                focused: true,
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(raw, |ui| show(app, ui));
            out.textures_delta.clear();
        }
        fn row(&self, id: BoardId) -> Rect {
            self.ctx.read_response(Id::unique(("fc-board-row", id))).expect("row is visible").rect
        }
        fn button(&mut self, p: egui::Pos2, button: egui::PointerButton, pressed: bool) {
            self.step(vec![egui::Event::PointerButton { pos: p, button, pressed, modifiers: Default::default() }]);
        }
        fn click_with(&mut self, p: egui::Pos2, button: egui::PointerButton) {
            self.step(vec![egui::Event::PointerMoved(p)]);
            self.button(p, button, true);
            self.button(p, button, false);
        }
        fn click(&mut self, p: egui::Pos2) {
            self.click_with(p, egui::PointerButton::Primary);
        }
        fn key(&mut self, key: Key) {
            let k = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
            self.step(vec![k(true), k(false)]);
        }
        fn board_named(&self, name: &str) -> BoardId {
            self.app.ws.boards.values().find(|b| b.name == name).expect("board exists").id
        }
    }

    #[test]
    fn ui_expand_open_rename_and_drag_to_nest() {
        let mut h = Harness::new();
        let manor = h.board_named("The Manor");
        let act = h.board_named("Act II · The cellar");
        let refs = h.board_named("References");
        assert_eq!(h.app.current, manor);

        // Caret expands the project.
        let caret = h.row(manor).left_center() + vec2(ROW_INSET + CARET_WIDTH * 0.5, 0.0);
        h.click(caret);
        h.step(vec![]);
        assert!(h.app.projects_ui.expanded.contains(&manor));

        // Click opens a child board.
        let p = h.row(act).center();
        h.click(p);
        assert_eq!(h.app.current, act);

        // Double-click → inline rename; typing replaces the selected name; Enter commits.
        h.step(vec![]);
        let p = h.row(refs).center();
        h.t += 1.0; // egui would count a third quick click (even elsewhere) as a triple-click
        h.click(p);
        h.click(p);
        h.step(vec![]);
        assert_eq!(h.app.projects_ui.renaming, Some(refs));
        h.step(vec![egui::Event::Text("Crypt".into())]);
        h.key(Key::Enter);
        h.step(vec![]);
        assert_eq!(h.app.projects_ui.renaming, None);
        assert_eq!(h.app.ws.board(refs).unwrap().name, "Crypt");
        // The card on the parent canvas follows (parent is not the current board here).
        assert!(h.app.ws.board(manor).unwrap().doc.items.iter().any(|i| i.name == "Crypt"));

        // Open "Act II", then drag "Crypt" onto it: Act II is current, so the card must land in app.doc.
        let p = h.row(act).center();
        h.click(p);
        assert_eq!(h.app.current, act);
        h.t += 1.0;
        let from = h.row(refs).center();
        let to = h.row(act).center();
        h.step(vec![egui::Event::PointerMoved(from)]);
        h.button(from, egui::PointerButton::Primary, true);
        for k in 1..=6 {
            let p = from + (to - from) * (k as f32 / 6.0);
            h.step(vec![egui::Event::PointerMoved(p)]);
        }
        h.button(to, egui::PointerButton::Primary, false);
        h.step(vec![]);
        assert_eq!(h.app.ws.board(refs).unwrap().parent, Some(act));
        assert!(h.app.doc.items.iter().any(|i| i.kind == (ItemKind::BoardRef { board: refs })));

        // Dragging a parent onto its own child is refused.
        h.step(vec![]);
        let from = h.row(act).center();
        let to = h.row(refs).center();
        h.button(from, egui::PointerButton::Primary, true);
        for k in 1..=6 {
            h.step(vec![egui::Event::PointerMoved(from + (to - from) * (k as f32 / 6.0))]);
        }
        h.button(to, egui::PointerButton::Primary, false);
        h.step(vec![]);
        assert_eq!(h.app.ws.board(act).unwrap().parent, Some(manor));
    }

    #[test]
    fn ui_context_menu_delete_needs_confirmation() {
        let mut h = Harness::new();
        let manor = h.board_named("The Manor");
        let haunted = h.board_named("Haunted demo (v0.1)");
        let p = h.row(manor).center();
        h.click_with(p, egui::PointerButton::Secondary);
        h.step(vec![]);
        assert!(egui::Popup::is_any_open(&h.ctx), "right-click opens the context menu");
        // Clicking "Delete…" sets this; setting it directly avoids locating the menu entry by pixel.
        h.app.projects_ui.confirm_delete = Some(manor);
        h.step(vec![]);
        assert_eq!(h.app.projects_ui.confirm_delete, Some(manor), "confirmation survives while the menu is open");
        // Deleting the current project moves to another project first.
        apply(&mut h.app, Action::Delete(manor));
        assert!(h.app.ws.board(manor).is_none());
        assert_eq!(h.app.current, haunted);
        assert_eq!(h.app.ws.projects, vec![haunted]);
    }

    #[test]
    fn a_click_on_an_unsorted_tab_entry_places_it_on_the_canvas_and_selects_it() {
        let mut h = Harness::new();
        let board = h.app.current;
        let create = command::ItemCreate {
            board,
            kind: ItemKind::Note { text: "fog".into() },
            pos: Some(V2::ZERO),
            size: Some(v2(240.0, 120.0)),
            name: None,
            wall: None,
            index: None,
        };
        let note = h.app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        let send = fc_core::tray::TraySend { board, items: vec![note] };
        h.app.dispatch(Command::Tray(fc_core::tray::TrayCommand::Send(send))).unwrap();
        let waiting = crate::organise::tray::count(&h.app);
        assert!(waiting >= 1);

        h.app.projects_ui.tab = PanelTab::Unsorted;
        h.step(vec![]);
        h.step(vec![]);
        let entry = h.ctx.read_response(crate::organise::tray::panel_entry_id(note)).expect("entry is listed").rect;
        h.click(entry.center());
        h.step(vec![]);

        assert_eq!(crate::organise::tray::count(&h.app), waiting - 1);
        assert!(h.app.doc.item(note).is_some(), "the note is back on the canvas");
        assert_eq!(h.app.sel.items, vec![note]);
    }

    #[test]
    fn renaming_a_board_from_the_unsorted_tab_shows_the_boards_tab() {
        let mut h = Harness::new();
        h.app.projects_ui.tab = PanelTab::Unsorted;
        h.step(vec![]);
        h.key(Key::F2);
        assert_eq!(h.app.projects_ui.tab, PanelTab::Boards);
        assert_eq!(h.app.projects_ui.renaming, Some(h.app.current));
    }

    #[test]
    fn descendants_counts_whole_subtree() {
        let (mut ws, [p, a, ..]) = sample();
        let doc = take(&mut ws, p);
        let view = View { ws: &ws, current: p, doc: &doc };
        assert_eq!(view.descendants(p), 3);
        assert_eq!(view.descendants(a), 1);
    }
}
