//! The breadcrumb in the top bar (pen `TopBar/draft/short` and `/truncated`, D-02, D-07): back and forward, then
//! the path from the project to the open board, each crumb with its board's own icon and colour (DR2.3.1). A long
//! path hides middle crumbs behind "…" (a menu of them), and if that is not enough the last crumb truncates.
//!
//! In Design and Motion the path is project / file / page / frame instead (owner QA, "Project / File / Page / Selected
//! frame"): the project and the design file are boards, the page lists the file's pages when clicked, and the frame is
//! the innermost frame around the selection (Motion: the open composition's frame). Clicking a frame selects it and
//! zooms to it. Nothing here changes the model, so the page and frame clicks need no Command.
//!
//! Back and forward walk this session's history (DR2.3.3, `boards::go_back`); Up (and Alt+↑) opens the parent
//! board.
//! Dropping a board from the projects panel on a crumb moves it there (Milanote), through `BoardMove`.

use crate::app::FrankApp;
use crate::boards::{self, IconStyle};
use crate::icons::{self, Icon};
use crate::media::MediaCache;
use crate::projects::{BoardDrag, can_nest, nest_board};
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::theme;
use crate::widgets::{self, IconButtonSize, MenuRowKind, TooltipExt};
use eframe::egui::{self, Align2, Color32, FontId, Key, KeyboardShortcut, Modifiers, Popup, Rect, Sense, Stroke};
use eframe::egui::{StrokeKind, Ui, pos2, vec2};
use fc_core::kinds::frame;
use fc_core::{BoardId, BoardKind, Document, Id, Rgba, Workspace};
use fc_core::board_icon::{self, ShownIcon};
use fc_core::color::palette::Theme;
use std::ops::Range;
use std::sync::Arc;

/// Alt+↑ opens the parent board.
pub const BINDINGS: &[Binding] = &[Binding {
    id: "boards.parent",
    name: "Open the parent board",
    group: Group::Boards,
    keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::ALT, Key::ArrowUp)]),
    scope: Scope::Canvas,
    run: FrankApp::go_up,
}];

const CRUMB_HEIGHT: f32 = 28.0;
const CRUMB_ICON_SIZE: f32 = 16.0;
/// Padding left of a crumb's icon and right of its name.
const CRUMB_PADDING_X: f32 = 6.0;
/// Gap between a crumb's icon and its name.
const CRUMB_ICON_GAP: f32 = 6.0;
/// The "/" between crumbs.
const SEPARATOR_WIDTH: f32 = 16.0;
/// The "…" that stands for hidden crumbs.
const ELLIPSIS_WIDTH: f32 = 28.0;
/// Gap after the back, forward and up buttons.
const NAV_GAP: f32 = 4.0;
/// The last crumb never truncates below this width.
const MIN_LAST_CRUMB_WIDTH: f32 = 64.0;

/// What the crumb row shows after fitting.
#[derive(Clone, Debug, PartialEq)]
pub enum Slot {
    Crumb(usize),
    /// Hidden middle crumbs (indices into the path).
    Ellipsis(Range<usize>),
}

/// Keeps the first and last crumbs and hides middle ones (from the left) behind "…" until the row fits in
/// `max_width`. If even `first … last` is too wide, returns that and the caller truncates the last crumb.
pub fn fit_crumbs(widths: &[f32], max_width: f32) -> Vec<Slot> {
    let count = widths.len();
    let all: Vec<Slot> = (0..count).map(Slot::Crumb).collect();
    if count <= 2 || row_width(widths, &all) <= max_width {
        return all;
    }
    let mut slots = Vec::new();
    for first_shown in 2..count {
        slots = std::iter::once(Slot::Crumb(0))
            .chain(std::iter::once(Slot::Ellipsis(1..first_shown)))
            .chain((first_shown..count).map(Slot::Crumb))
            .collect();
        if row_width(widths, &slots) <= max_width {
            break;
        }
    }
    slots
}

/// Width of a row of slots with the separators between them.
fn row_width(widths: &[f32], slots: &[Slot]) -> f32 {
    let content: f32 = slots
        .iter()
        .map(|slot| match slot {
            Slot::Crumb(index) => widths[*index],
            Slot::Ellipsis(_) => ELLIPSIS_WIDTH,
        })
        .sum();
    content + SEPARATOR_WIDTH * slots.len().saturating_sub(1) as f32
}

/// What a crumb opens or focuses when clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    /// A board: Draft's path and the project.
    Board(BoardId),
    /// The design file: its click opens the file's first page.
    File(BoardId),
    /// The open design page: its click lists the file's pages.
    Page(BoardId),
    /// A frame of the open page: its click selects it and zooms to it.
    Frame(Id),
}

/// How a crumb is drawn.
enum Look {
    /// A board's own icon and colour (DR2.3.1).
    Board { kind: BoardKind, icon: ShownIcon, accent: Option<Rgba> },
    /// A fixed glyph, for the page and the frame, which are not boards.
    Glyph(Icon),
}

/// One crumb: what it opens, its name and how it looks.
struct Crumb {
    target: Target,
    name: String,
    look: Look,
}

impl Crumb {
    /// The icon of this crumb in the "…" menu.
    fn menu_icon(&self) -> Icon {
        match &self.look {
            Look::Board { kind, .. } => kind_icon(*kind),
            Look::Glyph(icon) => *icon,
        }
    }

    /// The last crumb of a Draft path is the open board and does nothing; the page and the frame always act.
    fn is_clickable(&self, is_last: bool) -> bool {
        !is_last || matches!(self.target, Target::Page(_) | Target::Frame(_))
    }
}

enum Action {
    Open(BoardId),
    FocusFrame(Id),
    Back,
    Forward,
    Up,
    Nest(BoardId, BoardId),
}

/// The crumbs of a Design or Motion board, in order: the project, the design file, the page, and the frame when
/// there is one. A file that is itself the project has no separate project crumb.
fn design_targets(ws: &Workspace, board: BoardId, frame: Option<Id>) -> Vec<Target> {
    let Some(file) = fc_core::design_pages::space_of(ws, board) else { return Vec::new() };
    let project = ws.project_of(file);
    let mut targets = Vec::new();
    if project != file {
        targets.push(Target::Board(project));
    }
    targets.push(Target::File(file));
    targets.push(Target::Page(board));
    targets.extend(frame.map(Target::Frame));
    targets
}

/// The frame the breadcrumb names: the innermost frame holding the first selected item (the item itself when it is
/// a frame). `None` when the selection is empty or outside every frame.
fn frame_of_selection(doc: &Document, selection: &[Id]) -> Option<Id> {
    selection.iter().find_map(|&id| frame_around(doc, id))
}

/// `id` if it is a frame, else the nearest frame above it in the design tree.
fn frame_around(doc: &Document, id: Id) -> Option<Id> {
    let mut current = doc.item(id)?;
    for _ in 0..=frame::MAX_DEPTH {
        if frame::is_frame(&current.kind) {
            return Some(current.id);
        }
        current = doc.item(fc_core::design_tree::tree_parent(current)?)?;
    }
    None
}

/// Name shown for a frame that has none.
const UNNAMED_FRAME: &str = "Frame";

/// The frame the crumb row shows: Motion's composition frame, else the frame around the selection.
fn shown_frame(app: &FrankApp) -> Option<Id> {
    if crate::motion::is_active(app) {
        return crate::motion::active_frame(app);
    }
    frame_of_selection(&app.doc, &app.sel.items)
}

/// The crumbs of the open board: Draft shows the board path, Design and Motion show project / file / page / frame.
fn crumbs_of(app: &FrankApp) -> Vec<Crumb> {
    if !crate::design::is_design_board(app) {
        let path = app.ws.path(app.current);
        return path.iter().filter_map(|&id| board_crumb(app, Target::Board(id), id)).collect();
    }
    let frame = shown_frame(app);
    design_targets(&app.ws, app.current, frame)
        .into_iter()
        .filter_map(|target| match target {
            Target::Board(id) | Target::File(id) => board_crumb(app, target, id),
            Target::Page(board) => {
                let name = fc_core::design_pages::page_name(&app.ws, board)?;
                Some(Crumb { target, name: name.to_owned(), look: Look::Glyph(Icon::FileText) })
            }
            Target::Frame(id) => {
                let item = app.doc.item(id)?;
                let name = if item.name.is_empty() { UNNAMED_FRAME } else { &item.name };
                Some(Crumb { target, name: name.to_owned(), look: Look::Glyph(Icon::Hash) })
            }
        })
        .collect()
}

/// The page a design file opens on: its first page in the Design sidebar's order.
fn first_page(ws: &Workspace, file: BoardId) -> BoardId {
    let pages = fc_core::design_pages::read(ws, file);
    pages.and_then(|pages| pages.first().map(|page| page.board)).unwrap_or(file)
}

/// Draws back, forward and the crumbs left to right into `ui`, in at most `max_width`.
pub fn show(app: &mut FrankApp, ui: &mut Ui, max_width: f32) {
    let crumbs = crumbs_of(app);
    if crumbs.is_empty() {
        return;
    }
    let mut actions = Vec::new();
    let start_x = ui.cursor().left();
    nav_buttons(app, ui, &mut actions);
    let crumbs_width = max_width - (ui.cursor().left() - start_x);
    let last = crumbs.len() - 1;
    let widths: Vec<f32> = crumbs
        .iter()
        .enumerate()
        .map(|(index, crumb)| {
            let name = ui.painter().layout_no_wrap(crumb.name.clone(), crumb_font(index == last), Color32::PLACEHOLDER);
            CRUMB_PADDING_X + CRUMB_ICON_SIZE + CRUMB_ICON_GAP + name.size().x + CRUMB_PADDING_X
        })
        .collect();
    let slots = fit_crumbs(&widths, crumbs_width);
    // The row may still be too wide after hiding crumbs; then the last crumb truncates.
    let width_before_last: f32 = row_width(&widths, &slots) - widths[last];
    let last_width = widths[last].min((crumbs_width - width_before_last).max(MIN_LAST_CRUMB_WIDTH));
    let ws = &app.ws;
    let media = &mut app.media;
    for (position, slot) in slots.iter().enumerate() {
        if position > 0 {
            separator(ui);
        }
        match slot {
            Slot::Crumb(index) => {
                let shown = &crumbs[*index];
                let is_last = *index == last;
                let width = if is_last { last_width } else { widths[*index] };
                let response = crumb(ui, media, shown, is_last, width);
                if shown.is_clickable(is_last) && response.clicked() {
                    match shown.target {
                        Target::Board(id) => actions.push(Action::Open(id)),
                        Target::File(file) => actions.push(Action::Open(first_page(ws, file))),
                        Target::Frame(id) => actions.push(Action::FocusFrame(id)),
                        // The page's click opens its menu (below), which is the only place that acts on it.
                        Target::Page(_) => {}
                    }
                }
                if let Target::Page(board) = shown.target {
                    page_menu(&response, ws, board, &mut actions);
                }
                if let (Target::Board(board), Some(drag)) = (shown.target, response.dnd_release_payload::<BoardDrag>())
                    && can_nest(ws, drag.0, board)
                {
                    actions.push(Action::Nest(drag.0, board));
                }
            }
            Slot::Ellipsis(range) => ellipsis(ui, &crumbs[range.clone()], ws, &mut actions),
        }
    }

    for action in actions {
        match action {
            Action::Open(id) => app.open_board(id),
            Action::FocusFrame(id) => focus_frame(app, id),
            Action::Back => boards::go_back(app),
            Action::Forward => boards::go_forward(app),
            Action::Up => app.go_up(),
            Action::Nest(id, into) => nest_board(app, id, into),
        }
    }
}

/// Selects `frame` and zooms the camera to it. In Motion the viewer refits to the composition's frame instead.
/// Moving the view and the selection changes no model data, so no Command.
fn focus_frame(app: &mut FrankApp, frame: Id) {
    if crate::motion::is_active(app) {
        app.motion_ui.viewer.fit_requested = true;
        return;
    }
    let Some(item) = app.doc.item(frame) else { return };
    let bounds = app.doc.transform_at(item, app.time).aabb();
    app.sel.set(frame);
    let rect = app.canvas.rect;
    crate::canvas::fit_world(app, rect, bounds);
}

fn nav_buttons(app: &FrankApp, ui: &mut Ui, actions: &mut Vec<Action>) {
    let can_go_back = boards::can_go_back(app);
    let can_go_forward = boards::can_go_forward(app);
    ui.add_enabled_ui(can_go_back, |ui| {
        if widgets::icon_button(ui, Icon::ArrowLeft, IconButtonSize::Small, false, "Back (Alt+←)").clicked() {
            actions.push(Action::Back);
        }
    });
    ui.add_enabled_ui(can_go_forward, |ui| {
        if widgets::icon_button(ui, Icon::ArrowRight, IconButtonSize::Small, false, "Forward (Alt+→)").clicked() {
            actions.push(Action::Forward);
        }
    });
    let has_parent = app.ws.board(app.current).is_some_and(|board| board.parent.is_some());
    ui.add_enabled_ui(has_parent, |ui| {
        if widgets::icon_button(ui, Icon::ArrowUp, IconButtonSize::Small, false, "Up to the parent board (Alt+↑)")
            .clicked()
        {
            actions.push(Action::Up);
        }
    });
    ui.add_space(NAV_GAP);
}

/// The last crumb is semibold and primary; the ones before it are regular and secondary.
fn crumb_font(is_last: bool) -> FontId {
    if is_last { theme::semibold(theme::UI_MD) } else { theme::regular(theme::UI_MD) }
}

fn crumb_color(is_last: bool) -> Color32 {
    if is_last { theme::text_primary() } else { theme::text_secondary() }
}

fn color_theme() -> Theme {
    match theme::mode() {
        theme::ThemeMode::Light => Theme::Light,
        theme::ThemeMode::Dark => Theme::Dark,
    }
}

/// The crumb of `shown`'s board (its name and icon), opening `target`. `None` when the board is gone.
fn board_crumb(app: &FrankApp, target: Target, shown: BoardId) -> Option<Crumb> {
    let board = app.ws.board(shown)?;
    let icon = board_icon::resolve(&board.settings.icon, &board.name, board.kind);
    let project_colors = &app.ws.project_info(shown).colors;
    let accent = board.settings.color.map(|color| color.fill(color_theme(), project_colors));
    Some(Crumb { target, name: board.name.clone(), look: Look::Board { kind: board.kind, icon, accent } })
}

/// The icon of a hidden crumb in the "…" menu.
fn kind_icon(kind: BoardKind) -> Icon {
    match kind {
        BoardKind::Board => Icon::SquaresFour,
        BoardKind::Folder => Icon::FolderSimple,
        BoardKind::Design => Icon::PenNib,
        BoardKind::Pages => Icon::FileText,
    }
}

/// A "/" between crumbs.
fn separator(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(SEPARATOR_WIDTH, CRUMB_HEIGHT), Sense::hover());
    let font = theme::regular(theme::UI_MD);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "/", font, theme::text_secondary());
}

/// "…" for the hidden middle crumbs; a click lists them.
fn ellipsis(ui: &mut Ui, hidden: &[Crumb], ws: &Workspace, actions: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ELLIPSIS_WIDTH, CRUMB_HEIGHT), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let font = theme::regular(theme::UI_MD);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "…", font, theme::text_secondary());
    let response = response.tooltip("Show the crumbs in between");
    Popup::menu(&response).frame(widgets::menu_frame()).show(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        for crumb in hidden {
            if widgets::menu_row_verbatim(ui, MenuRowKind::Default, Some(crumb.menu_icon()), &crumb.name, "").clicked()
            {
                match crumb.target {
                    Target::Board(id) => actions.push(Action::Open(id)),
                    Target::File(file) => actions.push(Action::Open(first_page(ws, file))),
                    Target::Page(page) => actions.push(Action::Open(page)),
                    Target::Frame(id) => actions.push(Action::FocusFrame(id)),
                }
                ui.close();
            }
        }
    });
}

/// The page crumb's menu: the file's pages, the open one checked. A click on a page opens it.
fn page_menu(anchor: &egui::Response, ws: &Workspace, open_page: BoardId, actions: &mut Vec<Action>) {
    Popup::menu(anchor).frame(widgets::menu_frame()).show(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let pages = fc_core::design_pages::read(ws, open_page).unwrap_or_default();
        for page in pages {
            let kind = if page.board == open_page { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
            if widgets::menu_row_verbatim(ui, kind, None, &page.name, "").clicked() {
                actions.push(Action::Open(page.board));
                ui.close();
            }
        }
    });
}

fn crumb(ui: &mut Ui, media: &mut MediaCache, shown: &Crumb, is_last: bool, width: f32) -> egui::Response {
    let sense = if shown.is_clickable(is_last) { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, CRUMB_HEIGHT), sense);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    let is_drop_target = response.dnd_hover_payload::<BoardDrag>().is_some();
    if is_drop_target && matches!(shown.target, Target::Board(_)) {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::accent_subtle());
        painter.rect_stroke(rect, theme::RADIUS_SM, Stroke::new(1.0, theme::accent()), StrokeKind::Inside);
    } else if shown.is_clickable(is_last) && response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let icon_min = pos2(rect.left() + CRUMB_PADDING_X, rect.center().y - CRUMB_ICON_SIZE / 2.0);
    let icon_rect = Rect::from_min_size(icon_min, vec2(CRUMB_ICON_SIZE, CRUMB_ICON_SIZE));
    let color = crumb_color(is_last);
    match &shown.look {
        Look::Board { icon, accent, .. } => {
            let style = IconStyle { accent: *accent, ink: color, opacity: 1.0 };
            boards::paint_icon(painter, media, icon_rect, icon, &style);
        }
        Look::Glyph(icon) => icons::paint(painter, icon_rect, *icon, color),
    }
    let text_x = icon_rect.right() + CRUMB_ICON_GAP;
    let galley = truncated(ui, &shown.name, crumb_font(is_last), color, rect.right() - CRUMB_PADDING_X - text_x);
    let is_truncated = galley.elided;
    ui.painter().galley(pos2(text_x, rect.center().y - galley.size().y / 2.0), galley, color);
    if is_truncated { response.tooltip(&shown.name) } else { response }
}

/// Single-line text cut with "…" at `max_width`.
fn truncated(ui: &Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width.max(0.0));
    ui.painter().layout_job(job)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::design_pages::{CreatePage, MovePage, PagesCommand};
    use fc_core::{Author, Command, ItemKind, Stamp, v2};

    #[test]
    fn fits_everything_when_there_is_room() {
        assert_eq!(fit_crumbs(&[80.0, 80.0, 80.0], 1000.0), vec![Slot::Crumb(0), Slot::Crumb(1), Slot::Crumb(2)]);
        assert_eq!(fit_crumbs(&[800.0, 800.0], 100.0), vec![Slot::Crumb(0), Slot::Crumb(1)]);
    }

    #[test]
    fn hides_middle_crumbs_from_the_left() {
        let widths = [100.0, 100.0, 100.0, 100.0, 100.0];
        // All five: 500 + 4 separators. Hiding crumb 1: 100 + "…" + 300 + 4 separators.
        let hiding_one = 400.0 + ELLIPSIS_WIDTH + 4.0 * SEPARATOR_WIDTH;
        assert_eq!(
            fit_crumbs(&widths, hiding_one),
            vec![Slot::Crumb(0), Slot::Ellipsis(1..2), Slot::Crumb(2), Slot::Crumb(3), Slot::Crumb(4)]
        );
        // Nothing fits: first … last.
        assert_eq!(fit_crumbs(&widths, 10.0), vec![Slot::Crumb(0), Slot::Ellipsis(1..4), Slot::Crumb(4)]);
    }

    #[test]
    fn four_long_crumbs_hide_the_file_and_the_page_before_truncating_the_last() {
        let widths = [200.0, 200.0, 200.0, 200.0];
        assert_eq!(fit_crumbs(&widths, 10.0), vec![Slot::Crumb(0), Slot::Ellipsis(1..3), Slot::Crumb(3)]);
        let hiding_file = 600.0 + ELLIPSIS_WIDTH + 3.0 * SEPARATOR_WIDTH;
        assert_eq!(
            fit_crumbs(&widths, hiding_file),
            vec![Slot::Crumb(0), Slot::Ellipsis(1..2), Slot::Crumb(2), Slot::Crumb(3)]
        );
    }

    /// A project with a design file of two pages, and a frame with a rectangle inside on the file's own page.
    struct Fixture {
        workspace: Workspace,
        project: BoardId,
        file: BoardId,
        second_page: BoardId,
        document: Document,
        frame: Id,
        rectangle: Id,
    }

    fn fixture() -> Fixture {
        let mut workspace = Workspace::default();
        let project = workspace.add_project("Haunted demo");
        let file = workspace.add_child(project, "Design 1", BoardKind::Design, v2(0.0, 0.0)).unwrap();
        let stamp = Stamp::now(Author::User);
        let create = CreatePage { board: file, name: Some("Second".into()) };
        let command = Command::DesignPages(PagesCommand::Create(create));
        let second_page = fc_core::command::apply(&mut workspace, &command, &stamp).unwrap().boards[0];
        let mut document = Document::default();
        let frame = document.add_item(ItemKind::Frame(Default::default()), v2(0.0, 0.0), v2(400.0, 300.0));
        let rectangle = document.add_item(ItemKind::Frame(Default::default()), v2(0.0, 0.0), v2(10.0, 10.0));
        document.item_mut(rectangle).unwrap().frame = Some(frame);
        Fixture { workspace, project, file, second_page, document, frame, rectangle }
    }

    #[test]
    fn a_design_file_shows_project_file_page_in_that_order() {
        let Fixture { workspace, project, file, .. } = fixture();
        assert_eq!(
            design_targets(&workspace, file, None),
            vec![Target::Board(project), Target::File(file), Target::Page(file)]
        );
    }

    #[test]
    fn a_second_page_keeps_the_file_crumb_and_names_itself_in_the_page_crumb() {
        let Fixture { workspace, project, file, second_page, .. } = fixture();
        assert_eq!(
            design_targets(&workspace, second_page, None),
            vec![Target::Board(project), Target::File(file), Target::Page(second_page)]
        );
        assert_eq!(fc_core::design_pages::page_name(&workspace, second_page), Some("Second"));
        assert_eq!(fc_core::design_pages::page_name(&workspace, file), Some("Page 1"));
    }

    #[test]
    fn a_frame_adds_a_fourth_crumb() {
        let Fixture { workspace, project, file, frame, .. } = fixture();
        assert_eq!(
            design_targets(&workspace, file, Some(frame)),
            vec![Target::Board(project), Target::File(file), Target::Page(file), Target::Frame(frame)]
        );
    }

    #[test]
    fn a_draft_board_has_no_design_targets() {
        let Fixture { mut workspace, project, .. } = fixture();
        let draft = workspace.add_child(project, "Moodboard", BoardKind::Board, v2(0.0, 0.0)).unwrap();
        assert!(design_targets(&workspace, draft, None).is_empty());
    }

    #[test]
    fn the_file_crumb_opens_the_first_page_in_sidebar_order() {
        let Fixture { mut workspace, file, second_page, .. } = fixture();
        assert_eq!(first_page(&workspace, file), file);
        let move_page = MovePage { board: second_page, before: Some(file) };
        let command = Command::DesignPages(PagesCommand::Move(move_page));
        fc_core::command::apply(&mut workspace, &command, &Stamp::now(Author::User)).unwrap();
        assert_eq!(first_page(&workspace, file), second_page);
    }

    #[test]
    fn the_frame_crumb_is_the_selected_frame_or_the_frame_around_the_selection() {
        let Fixture { document, frame, rectangle, .. } = fixture();
        assert_eq!(frame_of_selection(&document, &[frame]), Some(frame));
        // The rectangle is a frame too, so it names itself; a non-frame inside would name `frame`.
        assert_eq!(frame_of_selection(&document, &[rectangle]), Some(rectangle));
        assert_eq!(frame_of_selection(&document, &[]), None);
    }

    #[test]
    fn a_selected_shape_inside_a_frame_names_that_frame_and_one_outside_names_none() {
        let Fixture { mut document, frame, .. } = fixture();
        let note = document.add_item(ItemKind::Note { text: String::new() }, v2(0.0, 0.0), v2(10.0, 10.0));
        let inside = document.add_item(ItemKind::Note { text: String::new() }, v2(0.0, 0.0), v2(10.0, 10.0));
        document.item_mut(inside).unwrap().frame = Some(frame);
        assert_eq!(frame_of_selection(&document, &[inside]), Some(frame));
        assert_eq!(frame_of_selection(&document, &[note]), None);
        assert_eq!(frame_of_selection(&document, &[note, inside]), Some(frame));
    }

    #[test]
    fn only_the_open_draft_board_is_inert_while_page_and_frame_always_act() {
        let board = Crumb { target: Target::Board(1), name: "A".into(), look: Look::Glyph(Icon::File) };
        assert!(board.is_clickable(false));
        assert!(!board.is_clickable(true));
        let page = Crumb { target: Target::Page(1), name: "P".into(), look: Look::Glyph(Icon::File) };
        assert!(page.is_clickable(true));
        let frame = Crumb { target: Target::Frame(1), name: "F".into(), look: Look::Glyph(Icon::Hash) };
        assert!(frame.is_clickable(true));
    }
}
