//! Left island: the user's projects and the tree of boards/folders inside them.
//! Replaces the old Layers sidebar. Milanote + Storyflow style (see docs/research):
//! header, search, a "Projects" section with a count, and one expandable tree per project
//! with tree guide lines and a card count per board (storyflow-so.md §2 "Sections").
//!
//! Every workspace change is a `fc_core::Command` sent with `app.dispatch(..)` (MCP parity);
//! navigate with `app.open_board(id)`.
//!
//! The current board's canvas lives in `app.doc` (its copy in `app.ws` is stale), so every
//! read that needs a board's items goes through [`View`], which picks the right one.

use fc_core::{Command, command};
use crate::app::FrankApp;
use crate::icons::{self, Icon};
use eframe::egui::{
    self, Color32, FontFamily, FontId, Id, Key, Popup, PopupCloseBehavior, Rect, RichText, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};
use fc_core::workspace::BOARD_CARD_SIZE;
use fc_core::{Aabb, BoardId, BoardKind, Document, ItemKind, V2, Workspace, v2};
use std::collections::HashSet;

/// Chrome colours from the v3 frame (`T0uGix`), sampled from `docs/design/frankencanvas-v3.png`.
// ponytail: local copies until theme.rs exposes light-chrome tokens (the theme agent is restyling it).
// Swap these for `crate::theme::*` once they exist.
pub(crate) mod tone {
    use eframe::egui::Color32;
    /// #18181B, primary text.
    pub const TEXT: Color32 = Color32::from_rgb(0x18, 0x18, 0x1B);
    /// #52525B, secondary text and icons (7.7:1 on white).
    pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x52, 0x52, 0x5B);
    /// #71717A, counts and hints (4.8:1 on white).
    pub const TEXT_FAINT: Color32 = Color32::from_rgb(0x71, 0x71, 0x7A);
    /// #A1A1AA, disabled icons only (never text).
    pub const DISABLED: Color32 = Color32::from_rgb(0xA1, 0xA1, 0xAA);
    /// #E4E4E7, hairlines and tree guide lines.
    pub const LINE: Color32 = Color32::from_rgb(0xE4, 0xE4, 0xE7);
    /// #F4F4F5, hover and field background.
    pub const HOVER: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF5);
    /// #2563EB, the one accent.
    pub const ACCENT: Color32 = Color32::from_rgb(0x25, 0x63, 0xEB);
    /// #EFF4FF, selected row (sampled from v3 "Screen · The Hall").
    pub const ACCENT_SOFT: Color32 = Color32::from_rgb(0xEF, 0xF4, 0xFF);
    /// #DC2626, destructive confirm only.
    pub const DANGER: Color32 = Color32::from_rgb(0xDC, 0x26, 0x26);
}

const ROW_H: f32 = 28.0;
const INDENT: f32 = 16.0;
const CARET_W: f32 = 16.0;
const ICON: f32 = 16.0;
const GAP: f32 = 8.0;
const TEXT_SIZE: f32 = 13.0;
const SMALL_SIZE: f32 = 12.0;
/// Horizontal gap between existing items and a new child card on the parent canvas.
const CARD_GAP: f32 = 48.0;

#[derive(Default)]
pub struct ProjectsState {
    pub renaming: Option<BoardId>,
    pub rename_buf: String,
    pub filter: String,
    /// Boards whose children are shown (no filter active).
    pub expanded: HashSet<BoardId>,
    rename_focus: bool,
    confirm_delete: Option<BoardId>,
    /// Last board we auto-expanded the ancestors of.
    last_current: Option<BoardId>,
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
            .filter_map(|it| match it.kind {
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
        while let Some(b) = stack.pop() {
            for c in self.children(b) {
                if seen.insert(c) {
                    stack.push(c);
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
    for &p in &view.ws.projects {
        out.extend(walk(view, p, 0, &needle, expanded, &mut seen));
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
    let filtering = !needle.is_empty();
    let descend = filtering || expanded.contains(&id);
    let below: Vec<Row> = if descend {
        children.iter().flat_map(|&c| walk(view, c, depth + 1, needle, expanded, seen)).collect()
    } else {
        Vec::new()
    };
    let matches = !filtering || board.name.to_lowercase().contains(needle);
    if filtering && !matches && below.is_empty() {
        return Vec::new();
    }
    let row = Row {
        id,
        depth,
        name: board.name.clone(),
        kind: board.kind,
        count: view.count(id),
        has_children: !children.is_empty(),
        expanded: !below.is_empty() || (!filtering && descend && !children.is_empty()),
        current: id == view.current,
    };
    let mut out = vec![row];
    out.extend(below);
    out
}

/// Where a new child card goes on `doc`: to the right of everything already there, top-aligned.
pub fn free_spot(doc: &Document) -> V2 {
    let bb = doc.items.iter().filter(|i| i.parent.is_none()).map(|i| i.transform.aabb()).reduce(|a, b| Aabb {
        min: a.min.min(b.min),
        max: a.max.max(b.max),
    });
    match bb {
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

fn board_icon(kind: BoardKind) -> Icon {
    match kind {
        BoardKind::Board => Icon::SquaresFour,
        BoardKind::Folder => Icon::FolderSimple,
    }
}


// ---------------------------------------------------------------------------------------------
// Workspace actions (shared with the breadcrumb)

/// Moves `id` inside `into`, dropping its card at a free spot. Does nothing on a cycle.
pub(crate) fn nest_board(app: &mut FrankApp, id: BoardId, into: BoardId) {
    if !can_nest(&app.ws, id, into) {
        return;
    }
    let at = View::of(app).doc_of(into).map(free_spot).unwrap_or(V2::ZERO);
    if app.dispatch(Command::BoardMove(command::BoardMove { board: id, parent: Some(into), at: Some(at) })).is_ok() {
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
    let cmd = Command::BoardCreate(command::BoardCreate { parent, name: name.into(), kind, at: Some(at), wall: None, index: None });
    if let Some(id) = app.dispatch(cmd).ok().and_then(|o| o.boards.first().copied()) {
        app.projects_ui.expanded.insert(parent);
        app.projects_ui.filter.clear();
        start_rename(app, id);
    }
}

fn start_rename(app: &mut FrankApp, id: BoardId) {
    let Some(b) = app.ws.board(id) else { return };
    let st = &mut app.projects_ui;
    st.rename_buf = b.name.clone();
    st.renaming = Some(id);
    st.rename_focus = true;
    for a in app.ws.path(id).iter().filter(|a| **a != id) {
        st.expanded.insert(*a);
    }
}

fn commit_rename(app: &mut FrankApp, id: BoardId) {
    let name = app.projects_ui.rename_buf.trim().to_owned();
    app.projects_ui.renaming = None;
    let unchanged = app.ws.board(id).is_none_or(|b| b.name == name);
    if !name.is_empty() && !unchanged {
        let _ = app.dispatch(Command::BoardRename(command::BoardRename { board: id, name }));
    }
}

fn delete_board(app: &mut FrankApp, id: BoardId) {
    if app.ws.board(id).is_none() {
        return;
    }
    // `dispatch` leaves a deleted current board for its nearest surviving ancestor.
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
            let ex = &mut app.projects_ui.expanded;
            if !ex.remove(&id) {
                ex.insert(id);
            }
        }
        Action::StartRename(id) => start_rename(app, id),
        Action::CommitRename(id) => commit_rename(app, id),
        Action::CancelRename => app.projects_ui.renaming = None,
        Action::NewChild(parent, kind) => add_child(app, parent, kind),
        // The new project dialog (name, description, status, cover), shared with the dashboard.
        Action::NewProject => crate::dashboard::apply(app, crate::dashboard::Action::NewProject),
        Action::ToTop(id) => {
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
        for a in app.ws.path(app.current).into_iter().filter(|a| *a != app.current) {
            app.projects_ui.expanded.insert(a);
        }
    }

    let mut actions = Vec::new();
    header(app, ui);
    ui.add_space(8.0);
    search_field(&mut app.projects_ui.filter, ui);
    ui.add_space(4.0);
    crate::my_tasks::sidebar_row(app, ui);
    ui.add_space(8.0);
    ui.add_space(12.0);
    crate::organise::favourites::sidebar(app, ui);
    section_header(app, ui, &mut actions);
    ui.add_space(4.0);

    // Disjoint field borrows: `view` reads ws/doc while `st` edits the sidebar state.
    let view = View { ws: &app.ws, current: app.current, doc: &app.doc };
    let st = &mut app.projects_ui;
    let rows = visible_tree(view, &st.filter, &st.expanded);
    if st.renaming.is_some_and(|r| !rows.iter().any(|row| row.id == r)) {
        st.renaming = None; // row got hidden (collapsed, filtered or deleted)
    }
    egui::ScrollArea::vertical().id_salt("fc-projects-tree").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for row in &rows {
            row_ui(ui, st, view, row, &mut actions);
        }
        if rows.is_empty() && !st.filter.trim().is_empty() {
            ui.add_space(8.0);
            ui.label(RichText::new("No boards match").size(TEXT_SIZE).color(tone::TEXT_FAINT));
        }
    });

    // F2 renames the current board.
    let ctx = ui.ctx().clone();
    if app.projects_ui.renaming.is_none() && !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::F2)) {
        actions.push(Action::StartRename(app.current));
    }
    paint_drag_ghost(app, &ctx);

    for a in actions {
        apply(app, a);
    }
}

/// Small square icon button: grey hover background, 16 px icon, tooltip.
pub(crate) fn icon_button(ui: &mut Ui, icon: Icon, tip: &str, enabled: bool) -> egui::Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), sense);
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, tone::HOVER);
    }
    let color = if enabled { tone::TEXT_MUTED } else { tone::DISABLED };
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(ICON, ICON)), icon, color);
    resp.on_hover_text(tip)
}

/// The semibold Inter face if the theme registered one, else the default proportional font.
pub(crate) fn semibold(ctx: &egui::Context, size: f32) -> FontId {
    let family = ctx.fonts(|f| {
        f.definitions()
            .families
            .keys()
            .find(|k| match k {
                FontFamily::Name(n) => {
                    let n = n.to_lowercase();
                    n.contains("semi") || n.contains("bold")
                }
                _ => false,
            })
            .cloned()
    });
    FontId::new(size, family.unwrap_or(FontFamily::Proportional))
}

/// Single-line text truncated with "…" to `max_width`.
pub(crate) fn truncated(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(0.0));
    ui.painter().layout_job(job)
}

fn header(app: &mut FrankApp, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.set_height(32.0);
        let (mark, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
        ui.painter().rect_filled(mark, 8.0, tone::TEXT);
        icons::paint(ui.painter(), Rect::from_center_size(mark.center(), vec2(ICON, ICON)), Icon::Ghost, Color32::WHITE);
        ui.add_space(4.0);
        ui.label(RichText::new("Frankencanvas").font(semibold(ui.ctx(), 14.0)).color(tone::TEXT));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, Icon::SidebarSimple, "Hide projects", true).clicked() {
                app.show_projects = false;
            }
            if icon_button(ui, Icon::House, "All projects (Ctrl+Shift+H)", true).clicked() {
                crate::dashboard::toggle(app);
            }
            if icon_button(ui, Icon::Trash, "Trash", true).clicked() {
                crate::trash::toggle(app);
            }
            if icon_button(ui, Icon::ClockCounterClockwise, "History: undo an agent's turn, versions", true).clicked() {
                crate::versions::toggle(app);
            }
        });
    });
}

fn search_field(filter: &mut String, ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    ui.painter().rect_filled(rect, 8.0, tone::HOVER);
    let icon_rect = Rect::from_center_size(pos2(rect.left() + 8.0 + ICON * 0.5, rect.center().y), vec2(ICON, ICON));
    icons::paint(ui.painter(), icon_rect, Icon::MagnifyingGlass, tone::TEXT_MUTED);
    let field = Rect::from_min_max(pos2(icon_rect.right() + 4.0, rect.top()), pos2(rect.right() - 8.0, rect.bottom()));
    let resp = ui.put(
        field,
        egui::TextEdit::singleline(filter)
            .id(Id::unique("fc-projects-search"))
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(4, 0)))
            .hint_text(RichText::new("Search boards").color(tone::TEXT_FAINT))
            .font(FontId::proportional(TEXT_SIZE))
            .text_color(tone::TEXT)
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(field.width()),
    );
    if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
        filter.clear();
    }
}

fn section_header(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
    // Dropping a nested board here moves it to the top level.
    let dragged = resp.dnd_hover_payload::<BoardDrag>().map(|d| d.0);
    let can_drop = dragged.is_some_and(|d| app.ws.board(d).is_some_and(|b| b.parent.is_some()));
    if can_drop {
        ui.painter().rect_filled(rect, 6.0, tone::ACCENT_SOFT);
        ui.painter().rect_stroke(rect, 6.0, Stroke::new(1.0, tone::ACCENT), StrokeKind::Inside);
    }
    if let Some(d) = resp.dnd_release_payload::<BoardDrag>()
        && can_drop
    {
        actions.push(Action::ToTop(d.0));
    }
    let painter = ui.painter();
    let label = painter.layout_no_wrap("Projects".into(), FontId::proportional(SMALL_SIZE), tone::TEXT_MUTED);
    let label_pos = pos2(rect.left() + 4.0, rect.center().y - label.size().y * 0.5);
    let label_w = label.size().x;
    painter.galley(label_pos, label, tone::TEXT_MUTED);
    // Count badge (storyflow-so.md §2: "count badge in a small rounded square").
    let count = painter.layout_no_wrap(app.ws.projects.len().to_string(), FontId::proportional(SMALL_SIZE), tone::TEXT_FAINT);
    let badge = Rect::from_min_size(
        pos2(label_pos.x + label_w + 8.0, rect.center().y - 10.0),
        vec2((count.size().x + 12.0).max(20.0), 20.0),
    );
    painter.rect_stroke(badge, 6.0, Stroke::new(1.0, tone::LINE), StrokeKind::Inside);
    painter.galley(badge.center() - count.size() * 0.5, count, tone::TEXT_FAINT);

    let plus = Rect::from_min_size(pos2(rect.right() - 28.0, rect.top()), vec2(28.0, 28.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(plus));
    if icon_button(&mut child, Icon::Plus, "New project", true).clicked() {
        actions.push(Action::NewProject);
    }
}

fn row_ui(ui: &mut Ui, st: &mut ProjectsState, view: View<'_>, row: &Row, actions: &mut Vec<Action>) {
    let (_, rect) = ui.allocate_space(vec2(ui.available_width(), ROW_H));
    let resp = ui.interact(rect, Id::unique(("fc-board-row", row.id)), Sense::click_and_drag());
    let indent = rect.left() + row.depth as f32 * INDENT;
    let caret_rect = Rect::from_min_size(pos2(indent, rect.top()), vec2(CARET_W, ROW_H));
    let caret = row.has_children.then(|| ui.interact(caret_rect, Id::unique(("fc-board-caret", row.id)), Sense::click()));
    let renaming = st.renaming == Some(row.id);

    // Drag source + drop target.
    if !renaming {
        resp.dnd_set_drag_payload(BoardDrag(row.id));
    }
    let hover_drop = resp.dnd_hover_payload::<BoardDrag>().map(|d| d.0);
    let can_drop = hover_drop.is_some_and(|d| can_nest(view.ws, d, row.id));
    if let Some(d) = resp.dnd_release_payload::<BoardDrag>()
        && can_nest(view.ws, d.0, row.id)
    {
        actions.push(Action::Nest(d.0, row.id));
    }

    // Background.
    let painter = ui.painter();
    if row.current || can_drop {
        painter.rect_filled(rect, 6.0, tone::ACCENT_SOFT);
    } else if resp.hovered() || caret.as_ref().is_some_and(|c| c.hovered()) {
        painter.rect_filled(rect, 6.0, tone::HOVER);
    }
    if can_drop {
        painter.rect_stroke(rect, 6.0, Stroke::new(1.0, tone::ACCENT), StrokeKind::Inside);
    }
    // Tree guide lines: one per ancestor level, under that ancestor's caret.
    for k in 0..row.depth {
        let x = rect.left() + k as f32 * INDENT + CARET_W * 0.5;
        painter.vline(x.round() + 0.5, rect.y_range(), Stroke::new(1.0, tone::LINE));
    }
    if row.has_children {
        let c = if row.expanded { Icon::CaretDown } else { Icon::CaretRight };
        icons::paint(painter, Rect::from_center_size(caret_rect.center(), vec2(12.0, 12.0)), c, tone::TEXT_FAINT);
    }
    let fg = if row.current { tone::ACCENT } else { tone::TEXT };
    let icon_color = if row.current { tone::ACCENT } else { tone::TEXT_MUTED };
    let icon_rect = Rect::from_min_size(pos2(caret_rect.right(), rect.center().y - ICON * 0.5), vec2(ICON, ICON));
    icons::paint(painter, icon_rect, board_icon(row.kind), icon_color);

    // Count, right-aligned.
    let count_color = if row.current { tone::ACCENT } else { tone::TEXT_FAINT };
    let count = painter.layout_no_wrap(row.count.to_string(), FontId::proportional(SMALL_SIZE), count_color);
    let count_x = rect.right() - 8.0 - count.size().x;
    let name_rect = Rect::from_min_max(pos2(icon_rect.right() + GAP, rect.top() + 2.0), pos2(count_x - GAP, rect.bottom() - 2.0));
    if !renaming {
        painter.galley(pos2(count_x, rect.center().y - count.size().y * 0.5), count, count_color);
        let name = truncated(ui, &row.name, FontId::proportional(TEXT_SIZE), fg, name_rect.width());
        ui.painter().galley(pos2(name_rect.left(), rect.center().y - name.size().y * 0.5), name, fg);
    }

    if renaming {
        let edit_rect = Rect::from_min_max(name_rect.min - vec2(4.0, 0.0), pos2(rect.right() - 4.0, name_rect.bottom()));
        ui.painter().rect_filled(edit_rect, 4.0, Color32::WHITE);
        ui.painter().rect_stroke(edit_rect, 4.0, Stroke::new(1.0, tone::ACCENT), StrokeKind::Inside);
        let id = Id::unique(("fc-board-rename", row.id));
        let edit = ui.put(
            edit_rect,
            egui::TextEdit::singleline(&mut st.rename_buf)
                .id(id)
                .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(4, 0)))
                .font(FontId::proportional(TEXT_SIZE))
                .text_color(tone::TEXT)
                .align(egui::Align2::LEFT_CENTER)
                .desired_width(edit_rect.width()),
        );
        if st.rename_focus {
            st.rename_focus = false;
            edit.request_focus();
            let mut s = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
            s.cursor.set_char_range(Some(egui::text::CCursorRange::select_all_str(&st.rename_buf)));
            s.store(ui.ctx(), id);
        } else if edit.lost_focus() {
            let esc = ui.input(|i| i.key_pressed(Key::Escape));
            actions.push(if esc { Action::CancelRename } else { Action::CommitRename(row.id) });
        }
        return;
    }

    // Clicks.
    if let Some(c) = &caret
        && c.clicked()
    {
        actions.push(Action::Toggle(row.id));
    } else if resp.double_clicked() {
        actions.push(Action::StartRename(row.id));
    } else if resp.clicked() {
        actions.push(Action::Open(row.id));
    }

    // Context menu (keeps itself open for the delete confirmation step).
    let menu = Popup::context_menu(&resp).close_behavior(PopupCloseBehavior::CloseOnClickOutside);
    menu.show(|ui| {
        ui.set_min_width(200.0);
        if st.confirm_delete == Some(row.id) {
            let n = view.descendants(row.id);
            let q = match n {
                0 => format!("Delete \"{}\"?", row.name),
                1 => format!("Delete \"{}\" and its 1 board?", row.name),
                n => format!("Delete \"{}\" and its {n} boards?", row.name),
            };
            ui.label(RichText::new(q).size(TEXT_SIZE).color(tone::TEXT));
            ui.horizontal(|ui| {
                if ui.button(RichText::new("Delete").color(tone::DANGER)).clicked() {
                    actions.push(Action::Delete(row.id));
                    ui.close();
                }
                if ui.button("Cancel").clicked() {
                    st.confirm_delete = None;
                    ui.close();
                }
            });
            return;
        }
        if ui.button("New board inside").clicked() {
            actions.push(Action::NewChild(row.id, BoardKind::Board));
            ui.close();
        }
        if ui.button("New folder inside").clicked() {
            actions.push(Action::NewChild(row.id, BoardKind::Folder));
            ui.close();
        }
        if row.depth == 0 {
            ui.separator();
            let status = view.ws.project_info(row.id).status;
            let mut picked = Vec::new();
            crate::dashboard::project_entries(ui, row.id, status, &mut picked);
            if !picked.is_empty() {
                actions.extend(picked.into_iter().map(Action::Project));
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Rename").clicked() {
            actions.push(Action::StartRename(row.id));
            ui.close();
        }
        if row.depth > 0 && ui.button("Move to top level").clicked() {
            actions.push(Action::ToTop(row.id));
            ui.close();
        }
        crate::boards::tree_menu(ui, row.id, row.depth == 0);
        crate::organise::favourites::tree_menu(ui, view.ws, row.id);
        ui.separator();
        if ui.button("Delete…").clicked() {
            st.confirm_delete = Some(row.id);
        }
    });
    if st.confirm_delete == Some(row.id) && !resp.context_menu_opened() {
        st.confirm_delete = None;
    }
}

/// A small pill that follows the pointer while a board row is dragged.
fn paint_drag_ghost(app: &FrankApp, ctx: &egui::Context) {
    let Some(drag) = egui::DragAndDrop::payload::<BoardDrag>(ctx) else { return };
    let Some(pos) = ctx.pointer_interact_pos() else { return };
    let Some(board) = app.ws.board(drag.0) else { return };
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("fc-board-drag")));
    let text = painter.layout_no_wrap(board.name.clone(), FontId::proportional(TEXT_SIZE), tone::TEXT);
    let rect = Rect::from_min_size(pos + vec2(12.0, 8.0), vec2(8.0 + ICON + 8.0 + text.size().x + 12.0, ROW_H));
    painter.rect_filled(rect, 8.0, Color32::WHITE);
    painter.rect_stroke(rect, 8.0, Stroke::new(1.0, tone::LINE), StrokeKind::Inside);
    let icon_rect = Rect::from_min_size(pos2(rect.left() + 8.0, rect.center().y - ICON * 0.5), vec2(ICON, ICON));
    icons::paint(&painter, icon_rect, board_icon(board.kind), tone::TEXT_MUTED);
    painter.galley(pos2(icon_rect.right() + 8.0, rect.center().y - text.size().y * 0.5), text, tone::TEXT);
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
        let caret = h.row(manor).left_center() + vec2(CARET_W * 0.5, 0.0);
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
        assert!(Popup::is_any_open(&h.ctx), "right-click opens the context menu");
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
    fn descendants_counts_whole_subtree() {
        let (mut ws, [p, a, ..]) = sample();
        let doc = take(&mut ws, p);
        let view = View { ws: &ws, current: p, doc: &doc };
        assert_eq!(view.descendants(p), 3);
        assert_eq!(view.descendants(a), 1);
    }
}
