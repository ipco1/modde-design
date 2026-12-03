//! The breadcrumb in the top bar (pen `TopBar/draft/short` and `/truncated`, D-02, D-07): back and forward, then
//! the path from the project to the open board, each crumb with its board's own icon and colour (DR2.3.1). A long
//! path hides middle crumbs behind "…" (a menu of them), and if that is not enough the last crumb truncates.
//!
//! Back and forward walk this session's history (DR2.3.3, `boards::go_back`); Up (and Alt+↑) opens the parent
//! board.
//! Dropping a board from the projects panel on a crumb moves it there (Milanote), through `BoardMove`.

use crate::app::FrankApp;
use crate::boards::{self, IconStyle};
use crate::icons::Icon;
use crate::media::MediaCache;
use crate::projects::{BoardDrag, can_nest, nest_board};
use crate::shortcuts::{Binding, Group, Keys, Scope};
use crate::theme;
use crate::widgets::{self, IconButtonSize, MenuRowKind, TooltipExt};
use eframe::egui::{self, Align2, Color32, FontId, Key, KeyboardShortcut, Modifiers, Popup, Rect, Sense, Stroke};
use eframe::egui::{StrokeKind, Ui, pos2, vec2};
use fc_core::{BoardId, BoardKind};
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

/// One crumb: the board, its name and the icon it shows.
struct Crumb {
    id: BoardId,
    name: String,
    kind: BoardKind,
    icon: ShownIcon,
    style: IconStyle,
}

enum Action {
    Open(BoardId),
    Back,
    Forward,
    Up,
    Nest(BoardId, BoardId),
}

/// Draws back, forward and the crumbs left to right into `ui`, in at most `max_width`.
pub fn show(app: &mut FrankApp, ui: &mut Ui, max_width: f32) {
    let path = app.ws.path(app.current);
    let crumbs: Vec<Crumb> = path.iter().filter_map(|&id| crumb_of(app, id)).collect();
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
                let is_current = *index == last;
                let width = if is_current { last_width } else { widths[*index] };
                let response = crumb(ui, media, shown, is_current, width);
                if !is_current && response.clicked() {
                    actions.push(Action::Open(shown.id));
                }
                if let Some(drag) = response.dnd_release_payload::<BoardDrag>()
                    && can_nest(ws, drag.0, shown.id)
                {
                    actions.push(Action::Nest(drag.0, shown.id));
                }
            }
            Slot::Ellipsis(range) => ellipsis(ui, &crumbs[range.clone()], &mut actions),
        }
    }

    for action in actions {
        match action {
            Action::Open(id) => app.open_board(id),
            Action::Back => boards::go_back(app),
            Action::Forward => boards::go_forward(app),
            Action::Up => app.go_up(),
            Action::Nest(id, into) => nest_board(app, id, into),
        }
    }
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

/// The open board's crumb is semibold and primary; the ones above it are regular and secondary.
fn crumb_font(is_current: bool) -> FontId {
    if is_current { theme::semibold(theme::UI_MD) } else { theme::regular(theme::UI_MD) }
}

fn crumb_color(is_current: bool) -> Color32 {
    if is_current { theme::text_primary() } else { theme::text_secondary() }
}

fn crumb_of(app: &FrankApp, id: BoardId) -> Option<Crumb> {
    let board = app.ws.board(id)?;
    let icon = board_icon::resolve(&board.settings.icon, &board.name, board.kind);
    let color_theme = match theme::mode() {
        theme::ThemeMode::Light => Theme::Light,
        theme::ThemeMode::Dark => Theme::Dark,
    };
    let project_colors = &app.ws.project_info(id).colors;
    let accent = board.settings.color.map(|color| color.fill(color_theme, project_colors));
    let is_current = id == app.current;
    let style = IconStyle { accent, ink: crumb_color(is_current), opacity: 1.0 };
    let name = match fc_core::design_pages::page_name(&app.ws, id) {
        Some(page) if is_current && page != board.name => format!("{} / {page}", board.name),
        _ => board.name.clone(),
    };
    Some(Crumb { id, name, kind: board.kind, icon, style })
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
fn ellipsis(ui: &mut Ui, hidden: &[Crumb], actions: &mut Vec<Action>) {
    let (rect, response) = ui.allocate_exact_size(vec2(ELLIPSIS_WIDTH, CRUMB_HEIGHT), Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let font = theme::regular(theme::UI_MD);
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, "…", font, theme::text_secondary());
    let response = response.tooltip("Show the boards in between");
    Popup::menu(&response).frame(widgets::menu_frame()).show(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        for crumb in hidden {
            if widgets::menu_row(ui, MenuRowKind::Default, Some(kind_icon(crumb.kind)), &crumb.name, "").clicked()
            {
                actions.push(Action::Open(crumb.id));
                ui.close();
            }
        }
    });
}

fn crumb(ui: &mut Ui, media: &mut MediaCache, shown: &Crumb, is_current: bool, width: f32) -> egui::Response {
    let sense = if is_current { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, CRUMB_HEIGHT), sense);
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    let is_drop_target = response.dnd_hover_payload::<BoardDrag>().is_some();
    if is_drop_target {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::accent_subtle());
        painter.rect_stroke(rect, theme::RADIUS_SM, Stroke::new(1.0, theme::accent()), StrokeKind::Inside);
    } else if !is_current && response.hovered() {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let icon_min = pos2(rect.left() + CRUMB_PADDING_X, rect.center().y - CRUMB_ICON_SIZE / 2.0);
    let icon_rect = Rect::from_min_size(icon_min, vec2(CRUMB_ICON_SIZE, CRUMB_ICON_SIZE));
    boards::paint_icon(painter, media, icon_rect, &shown.icon, &shown.style);
    let text_x = icon_rect.right() + CRUMB_ICON_GAP;
    let color = crumb_color(is_current);
    let galley = truncated(ui, &shown.name, crumb_font(is_current), color, rect.right() - CRUMB_PADDING_X - text_x);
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
}
