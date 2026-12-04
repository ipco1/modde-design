//! Links (arrows and lines between items or free points, DR5.16): where they run this frame
//! (`fc_core::link::route`), how they look (line style, width, colour, arrowheads, label), which one is under the
//! pointer, and the link inspector. Editing a link on the canvas (its handles) is `connectors.rs`.


use super::paint;
use super::rich_card::RichContext;
use crate::app::FrankApp;
use crate::color_picker;
use crate::richtext::cache;
use crate::richtext::layout::LayoutParams;
use crate::richtext::look::RichLook;
use crate::theme::{self, to_v2};
use eframe::egui::{self, Color32, Painter, Pos2, Rect, RichText, Shape, Stroke, StrokeKind, Vec2, vec2};
use fc_core::color::ColorRef;
use fc_core::color::palette::PaletteColor;
use fc_core::link::route::{self, Place};
use fc_core::link::{Arrowhead, Endpoint, LineStyle, Link, Routing};
use fc_core::{Aabb, Command, Document, Id, Item, Transform, V2, command};
use std::collections::HashMap;
use crate::i18n::tr;

/// Arrow head length for drag previews (screen points).
pub const ARROW_SIZE: f32 = 10.0;
/// Label font size at 100 % zoom; it grows with the zoom up to `LABEL_MAX_ZOOM`.
const LABEL_FONT: f32 = 12.0;
const LABEL_MAX_ZOOM: f32 = 1.5;
/// Labels smaller than this on screen are not drawn.
const LABEL_MIN_FONT: f32 = 6.0;
/// A label wraps at this width (world units, so it reads the same at every zoom).
const LABEL_MAX_WIDTH: f32 = 240.0;
/// A link never gets thinner than this on screen (screen points), so it stays visible zoomed out.
const MIN_SCREEN_WIDTH: f32 = 1.0;
/// Arrowhead length per screen point of line width, and its smallest length (screen points).
const HEAD_PER_WIDTH: f32 = 4.0;
const MIN_HEAD: f32 = 9.0;
/// Half the chevron's opening, as a share of its length.
const CHEVRON_SPREAD: f32 = 0.55;
/// Line width of a drag preview's arrowhead (screen points).
const PREVIEW_HEAD_WIDTH: f32 = 1.5;
/// Extra width of a selected link (screen points).
const SELECTED_EXTRA_WIDTH: f32 = 0.5;
/// A click this close to a link's line (screen points, past half its width) selects it.
const LINK_HIT_DISTANCE: f32 = 6.0;
/// Links whose screen box is this close to the canvas are still drawn, so arrowheads don't pop in.
const CULL_MARGIN: f32 = 24.0;
/// Dash and gap of a dashed line, and the spacing of a dotted one, per screen point of width (plus a floor).
const DASH_PER_WIDTH: f32 = 4.0;
const GAP_PER_WIDTH: f32 = 3.0;
const DOT_SPACING_PER_WIDTH: f32 = 2.5;
/// Width range of the inspector's slider (world units); the command accepts 0.5–64.
const INSPECTOR_MIN_WIDTH: f32 = 0.5;
const INSPECTOR_MAX_WIDTH: f32 = 16.0;

/// The board's items by id, built once per frame so the link loop doesn't scan the items for every link.
pub fn items_by_id(doc: &Document) -> HashMap<Id, &Item> {
    doc.items.iter().map(|item| (item.id, item)).collect()
}

/// Where an end of a link is at `time`, or `None` when its item isn't on the board.
pub fn place(doc: &Document, end: Endpoint, items_by_id: &HashMap<Id, &Item>, time: f32) -> Option<Place> {
    match end {
        Endpoint::Item { item, anchor } => {
            let transform = doc.transform_at(items_by_id.get(&item)?, time);
            Some(Place::Item { transform, anchor })
        }
        Endpoint::Point { point } => Some(Place::Point(point)),
    }
}

/// The link's path in world units at `time` (curves flattened).
pub fn path(doc: &Document, link: &Link, items_by_id: &HashMap<Id, &Item>, time: f32) -> Option<Vec<V2>> {
    let from = place(doc, link.from, items_by_id, time)?;
    let to = place(doc, link.to, items_by_id, time)?;
    Some(route::route(link, from, to))
}

/// Point where the segment from the item's center towards `toward` leaves its box.
pub fn box_exit(transform: &Transform, toward: V2) -> V2 {
    route::box_exit(transform, toward)
}

/// An arrowhead (open chevron, 1.5 pt) with its tip at `tip`, pointing along `direction`, for drag previews.
pub fn arrow_head(painter: &Painter, tip: Pos2, direction: Vec2, size: f32, color: Color32) {
    head(painter, Arrowhead::Arrow, tip, direction, size, Stroke::new(PREVIEW_HEAD_WIDTH, color));
}

fn head(painter: &Painter, kind: Arrowhead, tip: Pos2, direction: Vec2, size: f32, stroke: Stroke) {
    let (width, color) = (stroke.width, stroke.color);
    if direction == Vec2::ZERO {
        return;
    }
    let along = direction.normalized();
    let across = vec2(-along.y, along.x);
    match kind {
        Arrowhead::None => {}
        // An open chevron (`Connector` in `04 · Componentes Draft`), drawn with the line's own width.
        Arrowhead::Arrow => {
            let base = tip - along * size;
            let wing = size * CHEVRON_SPREAD;
            let stroke = Stroke::new(width, color);
            painter.add(Shape::line(vec![base + across * wing, tip, base - across * wing], stroke));
        }
        Arrowhead::Dot => {
            painter.circle_filled(tip - along * size * 0.3, size * 0.3, color);
        }
        Arrowhead::Diamond => {
            let middle = tip - along * size * 0.5;
            let points = vec![tip, middle + across * size * 0.35, tip - along * size, middle - across * size * 0.35];
            painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
        }
    }
}

/// The colour a link is drawn in when it isn't selected.
pub fn base_color(app: &FrankApp, link: &Link) -> Color32 {
    match link.color {
        Some(color) => theme::color(color.fill(paint::content_theme(), &app.ws.project_info(app.current).colors), 1.0),
        None => theme::icon_secondary(),
    }
}

pub fn draw(app: &FrankApp, painter: &Painter, rect: Rect) {
    if app.doc.links.is_empty() {
        return;
    }
    let cam = app.canvas.cam;
    let story_current = app.story.as_ref().map(|story| story.current);
    let items_by_id = items_by_id(&app.doc);
    // Links whose indexed bounds are off screen are skipped before routing them (curves cost a flattening each).
    let visible = cam.to_world(rect, rect.min);
    let visible = fc_core::Aabb { min: visible, max: cam.to_world(rect, rect.max) };
    let visible = super::index::expand(visible, CULL_MARGIN / cam.zoom.max(1e-4));
    let index = &app.canvas.view.index;
    let is_fresh = super::hit::is_index_fresh(app);
    // The project's colours and hashtag setting for labels, read when the first label on screen needs them.
    let mut label_context: Option<RichContext> = None;
    for (link_index, link) in app.doc.links.iter().enumerate() {
        let is_off_screen =
            is_fresh && index.link_bounds(link_index).is_some_and(|bounds| !bounds.intersects(&visible));
        if is_off_screen {
            continue;
        }
        let Some(path) = path(&app.doc, link, &items_by_id, app.time) else { continue };
        let screen: Vec<Pos2> = path.iter().map(|point| cam.to_screen(rect, *point)).collect();
        if !is_on_screen(&screen, rect) {
            continue;
        }
        let is_selected = app.sel.link == Some(link.id);
        let is_story_step = story_current.is_some() && story_current == link.from.item_id();
        let color = if is_selected {
            theme::accent()
        } else if is_story_step {
            theme::warning()
        } else {
            base_color(app, link)
        };
        let selected_extra = if is_selected { SELECTED_EXTRA_WIDTH } else { 0.0 };
        let width = (link.width * cam.zoom).max(MIN_SCREEN_WIDTH) + selected_extra;
        paint_line(painter, &screen, link.style, Stroke::new(width, color));
        let head_size = (width * HEAD_PER_WIDTH).max(MIN_HEAD);
        let head_stroke = Stroke::new(width, color);
        if let [first, second, ..] = screen.as_slice() {
            head(painter, link.start_head, *first, *first - *second, head_size, head_stroke);
        }
        if let [.., before_last, last] = screen.as_slice() {
            head(painter, link.end_head, *last, *last - *before_last, head_size, head_stroke);
        }
        if !link.label.is_empty() {
            let context = label_context.get_or_insert_with(|| RichContext::for_board(painter.ctx(), &app.ws, app.current));
            let at = LabelAt { path: &path, zoom: cam.zoom, is_selected };
            paint_label(painter, context, link, &at, |point| cam.to_screen(rect, point));
        }
    }
}

fn is_on_screen(screen: &[Pos2], rect: Rect) -> bool {
    let bounds = Rect::from_points(screen);
    bounds.expand(CULL_MARGIN).intersects(rect)
}

fn paint_line(painter: &Painter, screen: &[Pos2], style: LineStyle, stroke: Stroke) {
    let width = stroke.width;
    match style {
        LineStyle::Solid => {
            painter.add(Shape::line(screen.to_vec(), stroke));
        }
        LineStyle::Dashed => {
            let dash = width * DASH_PER_WIDTH + 4.0;
            let gap = width * GAP_PER_WIDTH + 3.0;
            painter.extend(Shape::dashed_line(screen, stroke, dash, gap));
        }
        LineStyle::Dotted => {
            let spacing = width * DOT_SPACING_PER_WIDTH + 2.0;
            painter.extend(Shape::dotted_line(screen, stroke.color, spacing, width * 0.5));
        }
    }
}

/// Where a label goes: halfway along its link's path.
struct LabelAt<'a> {
    path: &'a [V2],
    zoom: f32,
    is_selected: bool,
}

/// A link's label in a pill halfway along it. It is rich text like every other text on the board (DR6): bold, colours
/// from the project, mentions, hashtags and links all read as they do on a card.
fn paint_label(
    painter: &Painter,
    context: &RichContext,
    link: &Link,
    at: &LabelAt<'_>,
    to_screen: impl Fn(V2) -> Pos2,
) {
    let scale = at.zoom.min(LABEL_MAX_ZOOM);
    let font = LABEL_FONT * scale;
    if font < LABEL_MIN_FONT {
        return;
    }
    let look = RichLook {
        font_size: LABEL_FONT,
        text_color: theme::text_secondary(),
        background: theme::bg_panel(),
        theme: paint::content_theme(),
        shows_hashtags: context.shows_hashtags,
        tag_labels: context.tag_labels.clone(),
        project_colors: context.project_colors.clone(),
        ..RichLook::default()
    };
    let params = LayoutParams { width: LABEL_MAX_WIDTH, scale, look };
    let shown = cache::shared_display_now(painter.ctx(), &link.label, &params);
    let (middle, _) = route::halfway(at.path);
    // Sizes from the reference rows, so the pill keeps its size against the text while zooming.
    let text_size = vec2(shown.layout.natural_width, shown.layout.height()) * scale;
    let pill = Rect::from_center_size(to_screen(middle), text_size + vec2(font, font * 0.5));
    painter.rect_filled(pill, pill.height() * 0.5, theme::bg_panel());
    let border = if at.is_selected { theme::accent() } else { theme::border() };
    painter.rect_stroke(pill, pill.height() * 0.5, Stroke::new(1.0, border), StrokeKind::Inside);
    let placed = shown.place(painter.ctx(), pill.center() - text_size * 0.5, 0.0);
    shown.paint(painter, &placed, 1.0);
}
/// The topmost link under the screen point `screen`, if any.
pub fn link_at(app: &FrankApp, screen: Pos2, rect: Rect) -> Option<Id> {
    let cam = app.canvas.cam;
    let items_by_id = items_by_id(&app.doc);
    let pointer = to_v2(screen);
    let index = &app.canvas.view.index;
    let is_fresh = super::hit::is_index_fresh(app);
    let point = cam.to_world(rect, screen);
    let near = super::index::expand(Aabb { min: point, max: point }, LINK_HIT_DISTANCE / cam.zoom);
    app.doc.links.iter().enumerate().rev().find_map(|(link_index, link)| {
        let is_far = is_fresh && index.link_bounds(link_index).is_some_and(|bounds| !bounds.intersects(&near));
        if is_far {
            return None;
        }
        let path = path(&app.doc, link, &items_by_id, app.time)?;
        let screen_path: Vec<V2> = path.iter().map(|point| to_v2(cam.to_screen(rect, *point))).collect();
        let reach = LINK_HIT_DISTANCE + (link.width * cam.zoom).max(MIN_SCREEN_WIDTH) * 0.5;
        if route::distance(&screen_path, pointer) < reach { Some(link.id) } else { None }
    })
}

/// The inspector for the selected link: its ends, label, line style, routing, width, colour and arrowheads.
pub fn inspector(app: &mut FrankApp, ui: &mut egui::Ui, id: Id) {
    let board = app.current;
    let Some(link) = app.doc.links.iter().find(|link| link.id == id).cloned() else { return };
    let end_name = |end: Endpoint| match end {
        Endpoint::Item { item, .. } => app.doc.item(item).map_or_else(String::new, |found| found.name.clone()),
        Endpoint::Point { .. } => "Free point".to_owned(),
    };
    let mut edits: Vec<Command> = Vec::new();
    ui.heading(tr("Line"));
    let ends = format!("{}  →  {}", end_name(link.from), end_name(link.to));
    ui.label(RichText::new(ends).color(theme::text_secondary()));
    ui.add_space(8.0);
    ui.label(tr("Label"));
    let mut label = link.label.clone();
    if ui.text_edit_singleline(&mut label).changed() {
        edits.push(Command::LinkUpdate(command::LinkUpdate { board, link: id, label }));
    }
    let style = |change: command::LinkStyle| Command::LinkStyle(command::LinkStyle { board, link: id, ..change });
    ui.add_space(8.0);
    if let Some(line_style) = choice_row(ui, "Line", link.style, &LINE_STYLES) {
        edits.push(style(command::LinkStyle { style: Some(line_style), ..Default::default() }));
    }
    if let Some(routing) = choice_row(ui, "Route", link.routing, &ROUTINGS) {
        edits.push(style(command::LinkStyle { routing: Some(routing), ..Default::default() }));
    }
    if let Some(start_head) = choice_row(ui, "Start", link.start_head, &ARROWHEADS) {
        edits.push(style(command::LinkStyle { start_head: Some(start_head), ..Default::default() }));
    }
    if let Some(end_head) = choice_row(ui, "End", link.end_head, &ARROWHEADS) {
        edits.push(style(command::LinkStyle { end_head: Some(end_head), ..Default::default() }));
    }
    let mut width = link.width;
    let slider = egui::Slider::new(&mut width, INSPECTOR_MIN_WIDTH..=INSPECTOR_MAX_WIDTH).text("Width");
    if ui.add(slider).changed() {
        edits.push(style(command::LinkStyle { width: Some(width), ..Default::default() }));
    }
    ui.add_space(8.0);
    ui.label(tr("Colour"));
    let mut color = link.color.unwrap_or(ColorRef::Palette { name: PaletteColor::Grey });
    if color_picker::pick(ui, &mut color, app.ws.project_info(board)) {
        edits.push(style(command::LinkStyle { color: Some(Some(color)), ..Default::default() }));
    }
    if link.color.is_some() && ui.button(tr("Default colour")).clicked() {
        edits.push(style(command::LinkStyle { color: Some(None), ..Default::default() }));
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if !link.waypoints.is_empty() && ui.button(tr("Remove bends")).clicked() {
            edits.push(style(command::LinkStyle { waypoints: Some(Vec::new()), ..Default::default() }));
        }
        if ui.button(tr("Delete line")).clicked() {
            edits.push(Command::LinkDelete(command::LinkDelete { board, link: id }));
        }
    });
    let tip = "Drag the ends to reconnect, the dots to bend, double-click a bend to remove it.";
    ui.label(RichText::new(tip).color(theme::text_secondary()));
    for edit in edits {
        super::emit(app, edit);
    }
}

const LINE_STYLES: [(LineStyle, &str); 3] =
    [(LineStyle::Solid, "Solid"), (LineStyle::Dashed, "Dashed"), (LineStyle::Dotted, "Dotted")];
const ROUTINGS: [(Routing, &str); 3] =
    [(Routing::Straight, "Straight"), (Routing::Curved, "Curved"), (Routing::Orthogonal, "Elbow")];
const ARROWHEADS: [(Arrowhead, &str); 4] =
    [(Arrowhead::None, "None"), (Arrowhead::Arrow, "Arrow"), (Arrowhead::Dot, "Dot"), (Arrowhead::Diamond, "Diamond")];

/// A labelled row of choices. Returns the one picked this frame, if it differs from `current`.
fn choice_row<T: Copy + PartialEq>(ui: &mut egui::Ui, label: &str, current: T, choices: &[(T, &str)]) -> Option<T> {
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(theme::text_secondary()));
        for (value, name) in choices {
            if ui.selectable_label(current == *value, *name).clicked() && current != *value {
                picked = Some(*value);
            }
        }
    });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::project_info::ProjectInfo;
    use fc_core::{V2, v2};

    /// The pill a label is painted in: the widest filled rectangle of the frame, in screen points.
    fn pill_width(label: &str) -> f32 {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        // The app's fonts load one frame after `theme::apply`.
        ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
        let mut link = Link::between(1, 2, 3);
        link.label = label.to_owned();
        let path = [v2(0.0, 0.0), v2(200.0, 0.0)];
        let mut width = 0.0;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let context = RichContext::new(ui.ctx(), &ProjectInfo::default());
            let at = LabelAt { path: &path, zoom: 1.0, is_selected: false };
            paint_label(ui.painter(), &context, &link, &at, |point: V2| Pos2::new(point.x, point.y));
        });
        output.textures_delta.clear();
        for clipped in &output.shapes {
            if let Shape::Rect(rect) = &clipped.shape {
                width = f32::max(width, rect.rect.width());
            }
        }
        width
    }

    #[test]
    fn a_label_is_rich_text_so_its_markup_takes_no_room() {
        let plain = pill_width("approach");
        let marked = pill_width("**approach**");
        assert!(plain > 20.0, "{plain}");
        assert!((marked - plain).abs() < plain * 0.15, "bold is a little wider, never by its asterisks: {marked} vs {plain}");
    }

    #[test]
    fn a_long_label_wraps_inside_the_label_width() {
        let long = pill_width(&"word ".repeat(80));
        assert!(long <= LABEL_MAX_WIDTH + 24.0, "{long}");
    }
}