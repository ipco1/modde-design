//! The Slides panel (DR13.3): the board's zone frames in slide order, a list to reorder by dragging.
//!
//! Dragging a row to another place sends `zone_move` (`Command::Zone`), which writes a fractional order key between
//! the new neighbours, so two people reordering different slides don't undo each other. Clicking a row moves the view
//! to that slide. Opening and closing the panel is view state of this window (UI-only: nothing on the board changes).
//! The panel shows over the canvas, top left, and goes away when another board opens.
//
// ponytail: the Pencil kit has no slides panel; it is built from the popover frame, the menu row's colours and the
// grip icon. Draw it in the kit (X-xx) when the owner wants it to look designed.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, IconButtonSize, reorder};
use eframe::egui::{self, Align2, Rect, Sense, vec2};
use fc_core::kinds::ZoneCommand;
use fc_core::kinds::zone::{self, ZoneMove};
use fc_core::{BoardId, Command, Id, ItemKind};
use crate::i18n::tr;

/// Width of the panel and height of one row (screen points, on the 4 px grid).
const PANEL_WIDTH: f32 = 248.0;
const ROW_HEIGHT: f32 = 32.0;
/// Most rows the panel shows before it scrolls.
const MAX_VISIBLE_ROWS: f32 = 10.0;
/// Distance from the canvas's top-left corner (screen points).
const PANEL_MARGIN: f32 = 16.0;
const PANEL_TOP: f32 = 64.0;
/// Padding inside a row, and the grip icon's size (screen points).
const ROW_PADDING: f32 = 8.0;
const GRIP_SIZE: f32 = 16.0;

/// The panel while it is open.
#[derive(Clone, Debug)]
pub struct SlidesPanel {
    board: BoardId,
    /// The slide being dragged.
    dragging: Option<Id>,
}

/// One row of the list.
struct Row {
    id: Id,
    title: String,
}

/// What the user did in the panel this frame.
enum Request {
    None,
    Close,
    /// Move the view to this slide.
    Show(Id),
    /// Put `item` before `before`, or last.
    Move { item: Id, before: Option<Id> },
}

/// Opens the panel on the board on screen, or closes it when it is open.
pub fn toggle(app: &mut FrankApp) {
    let is_open = app.present_ui.slides_panel.as_ref().is_some_and(|panel| panel.board == app.current);
    app.present_ui.slides_panel = if is_open { None } else { Some(SlidesPanel { board: app.current, dragging: None }) };
}

/// Whether the panel is open on the board on screen.
pub fn is_open(app: &FrankApp) -> bool {
    app.present_ui.slides_panel.as_ref().is_some_and(|panel| panel.board == app.current)
}

/// Draws the panel over the canvas `canvas_rect` and does what the user asked.
pub fn show(app: &mut FrankApp, ui: &egui::Ui, canvas_rect: Rect) {
    if !is_open(app) {
        app.present_ui.slides_panel = None;
        return;
    }
    let rows = rows_of(app);
    // A board locked for editing still shows its slides, but they can't be reordered.
    let can_reorder = !super::is_locked(app);
    let mut dragging = app.present_ui.slides_panel.as_ref().and_then(|panel| panel.dragging);
    let mut request = Request::None;
    let anchor = canvas_rect.left_top() + vec2(PANEL_MARGIN, PANEL_TOP);
    let area = egui::Area::new(egui::Id::unique("fc-slides-panel")).order(egui::Order::Foreground).fixed_pos(anchor);
    area.show(ui.ctx(), |ui| {
        widgets::popover_frame().show(ui, |ui| {
            ui.set_width(PANEL_WIDTH);
            request = show_header(ui, rows.len());
            if rows.is_empty() {
                let hint = "No slides yet. Draw a zone frame around each slide.";
                ui.label(egui::RichText::new(hint).font(theme::regular(theme::UI_SM)).color(theme::text_secondary()));
                return;
            }
            let list = egui::ScrollArea::vertical().max_height(ROW_HEIGHT * MAX_VISIBLE_ROWS).show(ui, |ui| {
                show_rows(ui, &rows, &mut dragging, can_reorder)
            });
            if let Some(chosen) = list.inner {
                request = chosen;
            }
            let hint = if can_reorder { "Drag a slide to reorder." } else { "Editing is locked." };
            ui.label(egui::RichText::new(hint).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
        });
    });
    if let Some(panel) = &mut app.present_ui.slides_panel {
        panel.dragging = dragging;
    }
    carry_out(app, request);
}

/// "Slides", how many there are, and the close button. Returns `Close` when it was pressed.
fn show_header(ui: &mut egui::Ui, count: usize) -> Request {
    let mut request = Request::None;
    ui.horizontal(|ui| {
        let title = egui::RichText::new(tr("Slides")).font(theme::semibold(theme::UI_SM)).color(theme::text_primary());
        ui.label(title);
        let count_text = egui::RichText::new(count.to_string()).font(theme::regular(theme::UI_SM));
        ui.label(count_text.color(theme::text_secondary()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::icon_button(ui, Icon::X, IconButtonSize::Small, false, "Close").clicked() {
                request = Request::Close;
            }
        });
    });
    request
}

/// The rows, with the drag. Returns what a click or a finished drag asks for.
fn show_rows(ui: &mut egui::Ui, rows: &[Row], dragging: &mut Option<Id>, can_reorder: bool) -> Option<Request> {
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut list_top = None;
    let mut chosen = None;
    for (index, row) in rows.iter().enumerate() {
        let size = vec2(ui.available_width(), ROW_HEIGHT);
        let sense = if can_reorder { Sense::click_and_drag() } else { Sense::click() };
        let (_, rect) = ui.allocate_space(size);
        let response = ui.interact(rect, row_id(row.id), sense);
        list_top.get_or_insert(rect.top());
        if response.drag_started() {
            *dragging = Some(row.id);
        }
        if response.clicked() {
            chosen = Some(Request::Show(row.id));
        }
        paint_row(ui, rect, index, row, response.hovered(), *dragging == Some(row.id));
    }
    let order: Vec<Id> = rows.iter().map(|row| row.id).collect();
    if let Some(movement) = reorder::drive(ui, dragging, list_top, ROW_HEIGHT, &order) {
        chosen = Some(Request::Move { item: movement.row, before: movement.before });
    }
    chosen
}

/// The id of a slide's row (tests find its place on screen with it).
fn row_id(slide: Id) -> egui::Id {
    egui::Id::unique(("fc-slide-row", slide))
}

fn paint_row(ui: &egui::Ui, rect: Rect, index: usize, row: &Row, is_hovered: bool, is_dragged: bool) {
    let painter = ui.painter();
    if is_hovered || is_dragged {
        painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_hover());
    }
    let color = if is_dragged { theme::text_secondary() } else { theme::text_primary() };
    let grip = Rect::from_center_size(
        rect.left_center() + vec2(ROW_PADDING + GRIP_SIZE * 0.5, 0.0),
        vec2(GRIP_SIZE, GRIP_SIZE),
    );
    icons::paint(painter, grip, Icon::DotsSixVertical, theme::icon_secondary());
    let text_left = grip.right() + ROW_PADDING;
    let number = format!("{}", index + 1);
    let number_galley = painter.layout_no_wrap(number, theme::regular(theme::UI_SM), theme::text_secondary());
    let number_pos = egui::pos2(text_left, rect.center().y - number_galley.size().y * 0.5);
    let number_width = number_galley.size().x;
    painter.galley(number_pos, number_galley, theme::text_secondary());
    let title_left = text_left + number_width + ROW_PADDING;
    let title_pos = egui::pos2(title_left, rect.center().y);
    painter.text(title_pos, Align2::LEFT_CENTER, &row.title, theme::regular(theme::UI_MD), color);
}

fn carry_out(app: &mut FrankApp, request: Request) {
    match request {
        Request::None => {}
        Request::Close => app.present_ui.slides_panel = None,
        Request::Show(item) => show_slide(app, item),
        Request::Move { item, before } => {
            let movement = ZoneMove { board: app.current, item, before };
            // A refusal (the slide was deleted meanwhile) is on the status line.
            let _ = app.dispatch(Command::Zone(ZoneCommand::Move(movement)));
        }
    }
}

/// Moves the view to a slide's frame.
fn show_slide(app: &mut FrankApp, item: Id) {
    let Some(bounds) = app.doc.item(item).map(|found| found.transform.aabb()) else { return };
    let rect = app.canvas.rect;
    crate::canvas::fit_world(app, rect, bounds);
}

fn rows_of(app: &FrankApp) -> Vec<Row> {
    let title_of = |id: Id| match app.doc.item(id).map(|item| &item.kind) {
        Some(ItemKind::Zone(found)) if !found.title.trim().is_empty() => found.title.clone(),
        _ => "Untitled slide".to_owned(),
    };
    zone::slides(&app.doc).into_iter().map(|id| Row { id, title: title_of(id) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Modifiers, PointerButton, Pos2};
    use fc_core::kinds::Zone;
    use fc_core::{V2, command, v2};

    fn app_with_slides(name: &str, titles: &[&str]) -> (FrankApp, Vec<Id>) {
        let dir = std::env::temp_dir().join(format!("fc-slides-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir));
        let project = command::ProjectCreate { name: "Manor".into() };
        let outcome = app.dispatch(Command::ProjectCreate(project)).unwrap();
        app.open_board(outcome.boards[0]);
        let mut slides = Vec::new();
        for (index, title) in titles.iter().enumerate() {
            let zone = Zone { title: (*title).to_owned(), order: index as f64 + 1.0 };
            let at: V2 = v2(index as f32 * 1_200.0, 0.0);
            let create = command::ItemCreate {
                board: app.current,
                kind: ItemKind::Zone(zone),
                pos: Some(at),
                size: Some(v2(960.0, 540.0)),
                name: None,
                wall: None,
                index: None,
            };
            slides.push(app.dispatch(Command::ItemCreate(create)).unwrap().items[0]);
        }
        (app, slides)
    }

    fn frame(ctx: &egui::Context, app: &mut FrankApp, events: Vec<egui::Event>) {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        app.canvas.rect = screen;
        let input = egui::RawInput { screen_rect: Some(screen), events, ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| show(app, ui, screen));
        output.textures_delta.clear();
    }

    fn order_of(app: &FrankApp) -> Vec<Id> {
        zone::slides(&app.doc)
    }

    #[test]
    fn dragging_a_slide_row_above_another_reorders_the_slides_through_zone_move() {
        let (mut app, slides) = app_with_slides("drag", &["Cover", "Idea", "Plan"]);
        assert_eq!(order_of(&app), slides, "created in slide order");
        toggle(&mut app);
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![]);
        }
        let row_of = |ctx: &egui::Context, slide: Id| ctx.read_response(row_id(slide)).expect("listed").rect;
        let from = row_of(&ctx, slides[2]).center();
        let to = row_of(&ctx, slides[0]).left_top() + vec2(60.0, 3.0);
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        frame(&ctx, &mut app, vec![egui::Event::PointerMoved(from)]);
        frame(&ctx, &mut app, vec![egui::Event::PointerButton { pos: from, button, pressed: true, modifiers }]);
        for step in 1..=6 {
            let pos = from + (to - from) * (step as f32 / 6.0);
            frame(&ctx, &mut app, vec![egui::Event::PointerMoved(pos)]);
        }
        frame(&ctx, &mut app, vec![egui::Event::PointerButton { pos: to, button, pressed: false, modifiers }]);
        frame(&ctx, &mut app, vec![]);

        assert_eq!(order_of(&app), [slides[2], slides[0], slides[1]], "the last slide is now the first");
    }

    #[test]
    fn a_click_on_a_slide_row_shows_that_slide_and_keeps_the_order() {
        let (mut app, slides) = app_with_slides("click", &["Cover", "Idea", "Plan"]);
        toggle(&mut app);
        let ctx = egui::Context::default();
        for _ in 0..3 {
            frame(&ctx, &mut app, vec![]);
        }
        let at = ctx.read_response(row_id(slides[1])).expect("listed").rect.center();
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        frame(&ctx, &mut app, vec![egui::Event::PointerMoved(at)]);
        frame(&ctx, &mut app, vec![egui::Event::PointerButton { pos: at, button, pressed: true, modifiers }]);
        frame(&ctx, &mut app, vec![egui::Event::PointerButton { pos: at, button, pressed: false, modifiers }]);
        frame(&ctx, &mut app, vec![]);
        assert_eq!(order_of(&app), slides);
        let slide = app.doc.item(slides[1]).unwrap().transform.pos;
        let center = app.canvas.cam.to_world(app.canvas.rect, app.canvas.rect.center());
        assert!((center - slide).length() < 2.0, "the view moved to the slide: {center:?} vs {slide:?}");
    }
}
