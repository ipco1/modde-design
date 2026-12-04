//! What Design draws over a design space's canvas, after the cards and the selection (UI only: nothing here
//! changes the board):
//!
//! - the **auto layout** of the selected frame, or of the frame around the selected item (kit G-04,
//!   `Canvas/AutoLayoutOverlay`): its padding and the gaps between its children as tinted bands, each value in a
//!   small badge inside its band, and how it sizes ("Hug × Fixed") in a selection-coloured label;
//! - **measurements** while Alt is held (kit G-12, `Canvas/Measure`): from the selected item to the item under the
//!   pointer, or to the edges of the frame it is inside, as lines with a bar at each end and the distance under
//!   them;
//! - the **pixel grid** at high zoom (A6.1), one line per world unit.
//!
//! Everything is computed from the selection and the item under the pointer: a few items per frame, never the board.

use super::pick::{self, Depth};
use crate::app::FrankApp;
use crate::shortcuts::{Binding, Group, Keys, Scope, command, command_shift};
use eframe::egui::{KeyboardShortcut, Modifiers};
use crate::theme;
use eframe::egui::{self, Align2, Color32, Key, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, epaint, pos2, vec2};
use fc_core::auto_layout::{AutoLayout, Direction, FrameSizing};
use fc_core::remote::PrefsSet;
use fc_core::{Aabb, Id, Item, ItemKind, V2, v2};

pub const BINDINGS: &[Binding] = &[
    Binding {
        id: "design.pixel_grid",
        name: "Toggle the pixel grid",
        group: Group::Design,
        keys: Keys::Consume(&[command(Key::Quote)]),
        scope: Scope::DesignCanvas,
        run: toggle_pixel_grid,
    },
    Binding {
        id: "design.outlines",
        name: "Toggle outlines",
        group: Group::Design,
        // Figma's key. Ctrl+Y stays Redo on every board.
        keys: Keys::Consume(&[command_shift(Key::O)]),
        scope: Scope::DesignCanvas,
        run: toggle_outlines,
    },
    Binding {
        id: "design.rulers",
        name: "Show or hide rulers",
        group: Group::Design,
        // Figma's key.
        keys: Keys::Consume(&[KeyboardShortcut::new(Modifiers::SHIFT, Key::R)]),
        scope: Scope::DesignCanvas,
        run: toggle_rulers,
    },
];

pub(crate) fn toggle_rulers(app: &mut FrankApp) {
    let shows_rulers = !crate::prefs::get().shows_rulers;
    crate::settings::apply(app, &PrefsSet { shows_rulers: Some(shows_rulers), ..Default::default() });
}

pub(crate) fn toggle_pixel_grid(app: &mut FrankApp) {
    let shows_pixel_grid = !crate::prefs::get().shows_pixel_grid;
    crate::settings::apply(app, &PrefsSet { shows_pixel_grid: Some(shows_pixel_grid), ..Default::default() });
}

pub(crate) fn toggle_outlines(app: &mut FrankApp) {
    let shows_design_outlines = !crate::prefs::get().shows_design_outlines;
    crate::settings::apply(app, &PrefsSet { shows_design_outlines: Some(shows_design_outlines), ..Default::default() });
}

/// The zoom from which the pixel grid shows (world units are pixels in Design).
const PIXEL_GRID_ZOOM: f32 = 6.0;
/// Opacity of the pixel grid's lines.
const PIXEL_GRID_ALPHA: f32 = 0.08;
/// Opacity of the padding bands and of the gap bands (the kit's 12 % and 20 % of `measure/red`).
const PADDING_BAND_ALPHA: f32 = 0.12;
const GAP_BAND_ALPHA: f32 = 0.20;
/// Height of a value label (screen points) and its text inset.
const LABEL_HEIGHT: f32 = 16.0;
const LABEL_PADDING_X: f32 = 4.0;
const LABEL_GAP: f32 = 4.0;
/// Width of a measurement line (screen points), and the length of the bar across each of its ends (the kit's 12).
const MEASURE_WIDTH: f32 = 1.0;
const MEASURE_END_BAR: f32 = 12.0;
/// A band thinner than this on screen gets no value badge: the badge would cover the layers beside it.
const MIN_BADGE_BAND: f32 = 8.0;

/// Paints Design's overlays when the open board is a design space.
pub fn paint(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    if !super::is_design_board(app) {
        return;
    }
    paint_pixel_grid(app, painter, rect);
    let painter = painter.with_clip_rect(rect);
    paint_auto_layout(app, &painter, rect);
    if ui.input(|input| input.modifiers.alt) {
        paint_measurements(app, ui, &painter, rect);
    }
}

fn to_screen(app: &FrankApp, rect: Rect, bounds: Aabb) -> Rect {
    let cam = app.canvas.cam;
    Rect::from_min_max(cam.to_screen(rect, bounds.min), cam.to_screen(rect, bounds.max))
}

fn paint_pixel_grid(app: &FrankApp, painter: &Painter, rect: Rect) {
    let cam = app.canvas.cam;
    if app.canvas.view.hides_pixel_grid || cam.zoom < PIXEL_GRID_ZOOM {
        return;
    }
    let top_left = cam.to_world(rect, rect.min);
    let bottom_right = cam.to_world(rect, rect.max);
    let stroke = Stroke::new(1.0, theme::text_primary().gamma_multiply(PIXEL_GRID_ALPHA));
    let mut x = top_left.x.floor();
    while x <= bottom_right.x {
        let screen_x = cam.to_screen(rect, v2(x, 0.0)).x;
        painter.vline(screen_x, rect.y_range(), stroke);
        x += 1.0;
    }
    let mut y = top_left.y.floor();
    while y <= bottom_right.y {
        let screen_y = cam.to_screen(rect, v2(0.0, y)).y;
        painter.hline(rect.x_range(), screen_y, stroke);
        y += 1.0;
    }
}

pub(crate) fn paint_outline(painter: &Painter, item: &Item, geo: &crate::canvas::paint::Geo) {
    if matches!(item.kind, ItemKind::Group(_)) {
        return;
    }
    let stroke = Stroke::new(1.0, theme::text_secondary());
    if let Some((points, is_closed)) = fc_core::vector::shape_points(item) {
        let screen = Item::path_outline(&points, is_closed)
            .into_iter()
            .map(|point| geo.at(vec2(point.x, point.y) + geo.size * 0.5))
            .collect();
        let outline = if is_closed { Shape::closed_line(screen, stroke) } else { Shape::line(screen, stroke) };
        painter.add(outline);
    } else {
        // ponytail: for text, icons and media draw the layer box, not glyphs or image contents.
        let outline = epaint::RectShape::stroke(geo.full(), 0.0, stroke, StrokeKind::Middle);
        painter.add(outline.with_angle(geo.rotation));
    }
}

/// The frame whose auto layout to show: the selected frame, or the frame the selected item is in.
fn shown_auto_layout(app: &mut FrankApp) -> Option<(Id, AutoLayout)> {
    let selected = app.sel.single()?;
    let layout_of = |id: Id, app: &FrankApp| match &app.doc.item(id)?.kind {
        ItemKind::Frame(frame) => frame.layout.clone().map(|layout| (id, layout)),
        _ => None,
    };
    if let Some(found) = layout_of(selected, app) {
        return Some(found);
    }
    let frames = app.design_ui.frames.refresh(&app.doc, app.current, app.doc_revision);
    let parent = frames.parent(selected)?;
    layout_of(parent, app)
}

fn paint_auto_layout(app: &mut FrankApp, painter: &Painter, rect: Rect) {
    let Some((frame_id, layout)) = shown_auto_layout(app) else { return };
    let Some(frame) = app.doc.item(frame_id) else { return };
    let frame_box = frame.transform.aabb();
    let screen = to_screen(app, rect, frame_box);
    let zoom = app.canvas.cam.zoom;
    let padding_band = theme::measure_red().gamma_multiply(PADDING_BAND_ALPHA);
    for strip in padding_bands(screen, &layout, zoom) {
        painter.rect_filled(strip, 0.0, padding_band);
    }
    let frames = app.design_ui.frames.refresh(&app.doc, app.current, app.doc_revision);
    let children: Vec<Aabb> = app
        .doc
        .items
        .iter()
        .filter(|item| frames.parent(item.id) == Some(frame_id))
        .map(|item| item.transform.aabb())
        .collect();
    let is_horizontal = layout.direction != Direction::Vertical;
    let gap_band_color = theme::measure_red().gamma_multiply(GAP_BAND_ALPHA);
    let mut first_gap = None;
    for pair in children.windows(2) {
        let gap = gap_band(pair[0], pair[1], frame_box, &layout, is_horizontal);
        if let Some(gap) = gap {
            let band = to_screen(app, rect, gap);
            painter.rect_filled(band, 0.0, gap_band_color);
            first_gap.get_or_insert(band);
        }
    }
    // The values go in last, over the bands, as the kit's badges do.
    for (center, value) in padding_badges(screen, &layout, zoom) {
        value_label(painter, center, &number(value), Align2::CENTER_CENTER);
    }
    if let Some(band) = first_gap.filter(|band| gap_thickness(*band, is_horizontal) >= MIN_BADGE_BAND) {
        value_label(painter, band.center(), &number(layout.gap), Align2::CENTER_CENTER);
    }
    let sizing = format!("{} × {}", sizing_name(layout.width), sizing_name(layout.height));
    // A selected frame already has its size label under it (`handles.rs`): the sizing label goes below that one.
    let below_size_label =
        if app.sel.single() == Some(frame_id) { super::handles::SIZE_LABEL_GAP + super::handles::SIZE_LABEL_HEIGHT + LABEL_GAP } else { 0.0 };
    let below = pos2(screen.center().x, screen.max.y + LABEL_GAP + below_size_label);
    sizing_label(painter, below, &sizing);
}

/// The four padding bands in screen space, inside the frame: top and bottom across the whole width, left and right
/// between them, so no corner is tinted twice.
fn padding_bands(screen: Rect, layout: &AutoLayout, zoom: f32) -> [Rect; 4] {
    let padding = layout.padding;
    let top = Rect::from_min_max(screen.min, pos2(screen.max.x, screen.min.y + padding.top * zoom));
    let bottom = Rect::from_min_max(pos2(screen.min.x, screen.max.y - padding.bottom * zoom), screen.max);
    let (between_top, between_bottom) = (top.max.y, bottom.min.y);
    let left = Rect::from_min_max(pos2(screen.min.x, between_top), pos2(screen.min.x + padding.left * zoom, between_bottom));
    let right = Rect::from_min_max(pos2(screen.max.x - padding.right * zoom, between_top), pos2(screen.max.x, between_bottom));
    [top, bottom, left, right]
}

/// The value badge of each padding side that has one: its centre in its band, and the value. A side with no
/// padding, or a band thinner than [`MIN_BADGE_BAND`] on screen, has none.
fn padding_badges(screen: Rect, layout: &AutoLayout, zoom: f32) -> Vec<(Pos2, f32)> {
    let padding = layout.padding;
    let [top, bottom, left, right] = padding_bands(screen, layout, zoom);
    let sides = [(top, padding.top, false), (bottom, padding.bottom, false), (left, padding.left, true), (right, padding.right, true)];
    sides
        .into_iter()
        .filter(|(band, value, is_vertical)| {
            let thickness = if *is_vertical { band.width() } else { band.height() };
            *value > 0.0 && thickness >= MIN_BADGE_BAND
        })
        .map(|(band, value, _)| (band.center(), value))
        .collect()
}

/// How far a gap band reaches along the flow, on screen.
fn gap_thickness(band: Rect, is_horizontal: bool) -> f32 {
    if is_horizontal { band.width() } else { band.height() }
}

/// The band between two neighbours along the flow, across the frame's inner box. `None` when they overlap or
/// sit on different wrapped rows.
fn gap_band(first: Aabb, second: Aabb, frame: Aabb, layout: &AutoLayout, is_horizontal: bool) -> Option<Aabb> {
    let inner_min = v2(frame.min.x + layout.padding.left, frame.min.y + layout.padding.top);
    let inner_max = v2(frame.max.x - layout.padding.right, frame.max.y - layout.padding.bottom);
    if is_horizontal {
        if second.min.x <= first.max.x {
            return None;
        }
        let top = first.min.y.min(second.min.y).max(inner_min.y);
        let bottom = first.max.y.max(second.max.y).min(inner_max.y);
        return Some(Aabb { min: v2(first.max.x, top), max: v2(second.min.x, bottom) });
    }
    if second.min.y <= first.max.y {
        return None;
    }
    Some(Aabb { min: v2(inner_min.x, first.max.y), max: v2(inner_max.x, second.min.y) })
}

fn sizing_name(sizing: FrameSizing) -> &'static str {
    match sizing {
        FrameSizing::Fixed => "Fixed",
        FrameSizing::Hug => "Hug",
    }
}

/// A world length as the panel writes it: whole numbers without decimals.
fn number(value: f32) -> String {
    if value.fract() == 0.0 { format!("{value:.0}") } else { format!("{value:.1}") }
}

/// A small filled label in the measurement red, anchored at `pos` (kit `Canvas/Measure` value).
// ponytail: the fill is darker than the kit's `measure/red` because white on #F24822 is 3.7:1 (dark theme #FF6A4D
// 2.8:1); `theme::label_fill` darkens it only as far as 4.5:1 needs. The lines keep the kit's colour.
fn value_label(painter: &Painter, pos: Pos2, text: &str, anchor: Align2) {
    filled_label(painter, pos, text, anchor, theme::label_fill(theme::measure_red()));
}

/// The "Hug × Fixed" label under a frame, in the selection colour of the size label beside it.
fn sizing_label(painter: &Painter, top_center: Pos2, text: &str) {
    filled_label(painter, top_center, text, Align2::CENTER_TOP, theme::label_fill(theme::selection_box()));
}

/// A label's box: `LABEL_HEIGHT` high and the text plus its inset wide, anchored at `pos`.
fn label_rect(pos: Pos2, anchor: Align2, text_width: f32) -> Rect {
    anchor.anchor_size(pos, vec2(text_width + LABEL_PADDING_X * 2.0, LABEL_HEIGHT))
}

fn filled_label(painter: &Painter, pos: Pos2, text: &str, anchor: Align2, fill: Color32) {
    let font = theme::semibold(theme::UI_XS);
    let galley = painter.layout_no_wrap(text.to_owned(), font, theme::text_on_accent());
    let label = label_rect(pos, anchor, galley.size().x);
    painter.rect_filled(label, theme::RADIUS_XS, fill);
    let text_pos = pos2(label.min.x + LABEL_PADDING_X, label.center().y - galley.size().y * 0.5);
    painter.galley(text_pos, galley, theme::text_on_accent());
}

/// Where a measurement's distance label goes: under a horizontal line, centred (the kit), and to the right of a
/// vertical one.
fn measure_label_anchor(start: Pos2, end: Pos2) -> (Pos2, Align2) {
    let middle = start + (end - start) * 0.5;
    if (end.x - start.x).abs() >= (end.y - start.y).abs() {
        (pos2(middle.x, middle.y + LABEL_GAP), Align2::CENTER_TOP)
    } else {
        (pos2(middle.x + LABEL_GAP, middle.y), Align2::LEFT_CENTER)
    }
}

/// The two short bars across the ends of a measurement line, each `MEASURE_END_BAR` long and square to it.
fn end_bars(start: Pos2, end: Pos2) -> [[Pos2; 2]; 2] {
    let direction = (end - start).normalized();
    let half_bar = direction.rot90() * (MEASURE_END_BAR * 0.5);
    [start, end].map(|point| [point - half_bar, point + half_bar])
}

/// One measurement: the line, a bar across each end, and the distance in a label beside it.
fn paint_measure(painter: &Painter, start: Pos2, end: Pos2, text: &str) {
    let stroke = Stroke::new(MEASURE_WIDTH, theme::measure_red());
    painter.line_segment([start, end], stroke);
    for bar in end_bars(start, end) {
        painter.line_segment(bar, stroke);
    }
    let (pos, anchor) = measure_label_anchor(start, end);
    value_label(painter, pos, text, anchor);
}

/// Alt held: distances from the selected item to the hovered one, or to the edges of the frame that holds it.
fn paint_measurements(app: &mut FrankApp, ui: &egui::Ui, painter: &Painter, rect: Rect) {
    let Some(selected) = app.sel.single() else { return };
    let Some(item) = app.doc.item(selected) else { return };
    let from = item.transform.aabb();
    let Some(pointer) = ui.input(|input| input.pointer.hover_pos()).filter(|pointer| rect.contains(*pointer)) else {
        return;
    };
    let point = app.canvas.cam.to_world(rect, pointer);
    // The layer the hover outline shows (what a click would pick), as Figma measures to it.
    let depth = if ui.input(|input| input.modifiers.command) { Depth::Deepest } else { Depth::Context };
    let hit = crate::canvas::hit::hit_at(app, point);
    let picked = hit.and_then(|hit| pick::target(&app.design_ui.tree, &app.doc, hit, &app.sel.items, depth));
    let hovered = picked.filter(|id| *id != selected);
    let frames = app.design_ui.frames.refresh(&app.doc, app.current, app.doc_revision);
    let target = hovered.or_else(|| frames.parent(selected));
    let Some(target) = target.and_then(|id| app.doc.item(id)) else { return };
    let to = target.transform.aabb();
    let is_inside =
        to.min.x <= from.min.x && to.min.y <= from.min.y && to.max.x >= from.max.x && to.max.y >= from.max.y;
    let segments = if is_inside { inner_distances(from, to) } else { outer_distances(from, to) };
    let stroke = Stroke::new(MEASURE_WIDTH, theme::measure_red());
    painter.rect_stroke(to_screen(app, rect, to), 0.0, stroke, egui::StrokeKind::Middle);
    for (start, end) in segments {
        let length = (end - start).length();
        if length < 0.5 {
            continue;
        }
        let cam = app.canvas.cam;
        let (screen_start, screen_end) = (cam.to_screen(rect, start), cam.to_screen(rect, end));
        paint_measure(painter, screen_start, screen_end, &number(length.round()));
    }
}

/// From each edge of `from` to the same edge of `to` around it.
fn inner_distances(from: Aabb, to: Aabb) -> Vec<(V2, V2)> {
    let middle = (from.min + from.max) * 0.5;
    vec![
        (v2(from.min.x, middle.y), v2(to.min.x, middle.y)),
        (v2(from.max.x, middle.y), v2(to.max.x, middle.y)),
        (v2(middle.x, from.min.y), v2(middle.x, to.min.y)),
        (v2(middle.x, from.max.y), v2(middle.x, to.max.y)),
    ]
}

/// The horizontal and vertical gaps between two boxes side by side.
fn outer_distances(from: Aabb, to: Aabb) -> Vec<(V2, V2)> {
    let mut segments = Vec::new();
    let middle = (from.min + from.max) * 0.5;
    if to.min.x > from.max.x {
        segments.push((v2(from.max.x, middle.y), v2(to.min.x, middle.y)));
    } else if to.max.x < from.min.x {
        segments.push((v2(from.min.x, middle.y), v2(to.max.x, middle.y)));
    }
    if to.min.y > from.max.y {
        segments.push((v2(middle.x, from.max.y), v2(middle.x, to.min.y)));
    } else if to.max.y < from.min.y {
        segments.push((v2(middle.x, from.min.y), v2(middle.x, to.max.y)));
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(min: (f32, f32), max: (f32, f32)) -> Aabb {
        Aabb { min: v2(min.0, min.1), max: v2(max.0, max.1) }
    }

    fn layout_with(padding: f32, gap: f32) -> AutoLayout {
        AutoLayout { padding: fc_core::auto_layout::Padding::uniform(padding), gap, ..AutoLayout::default() }
    }

    #[test]
    fn the_kits_padding_bands_do_not_tint_a_corner_twice() {
        // `Canvas/AutoLayoutOverlay`: 240 × 96 with 16 padding.
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(240.0, 96.0));
        let [top, bottom, left, right] = padding_bands(screen, &layout_with(16.0, 16.0), 1.0);
        assert_eq!(top, Rect::from_min_size(pos2(0.0, 0.0), vec2(240.0, 16.0)));
        assert_eq!(bottom, Rect::from_min_size(pos2(0.0, 80.0), vec2(240.0, 16.0)));
        let overlap = |a: Rect, b: Rect| a.intersect(b).area();
        assert_eq!(overlap(left, top) + overlap(left, bottom) + overlap(right, top) + overlap(right, bottom), 0.0);
        assert_eq!((left.width(), left.height()), (16.0, 64.0));
    }

    #[test]
    fn each_padding_side_has_its_value_in_the_middle_of_its_band_and_thin_bands_have_none() {
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(240.0, 96.0));
        let badges = padding_badges(screen, &layout_with(16.0, 16.0), 1.0);
        assert_eq!(badges.len(), 4);
        assert_eq!(badges[0], (pos2(120.0, 8.0), 16.0), "the kit's top badge");
        assert!(padding_badges(screen, &layout_with(16.0, 16.0), 0.25).is_empty(), "4 pt bands are too thin");
        assert!(padding_badges(screen, &layout_with(0.0, 16.0), 1.0).is_empty(), "no padding, no value");
    }

    #[test]
    fn the_bands_are_the_kits_12_and_20_percent_of_the_measure_red() {
        assert_eq!((PADDING_BAND_ALPHA, GAP_BAND_ALPHA), (0.12, 0.20));
    }

    #[test]
    fn a_measurement_has_a_12_long_bar_square_to_each_end() {
        let bars = end_bars(pos2(0.0, 50.0), pos2(160.0, 50.0));
        for bar in bars {
            assert_eq!((bar[1] - bar[0]).length(), MEASURE_END_BAR);
            assert_eq!(bar[0].x, bar[1].x, "square to a horizontal line");
        }
        assert_eq!(bars[1][0].x, 160.0);
        assert_eq!(bars[0][0].y.min(bars[0][1].y), 44.0);
    }

    #[test]
    fn the_distance_goes_under_a_horizontal_line_and_beside_a_vertical_one() {
        let (pos, anchor) = measure_label_anchor(pos2(0.0, 18.0), pos2(160.0, 18.0));
        assert_eq!((pos, anchor), (pos2(80.0, 22.0), Align2::CENTER_TOP));
        let (pos, anchor) = measure_label_anchor(pos2(10.0, 0.0), pos2(10.0, 100.0));
        assert_eq!((pos, anchor), (pos2(14.0, 50.0), Align2::LEFT_CENTER));
    }

    #[test]
    fn a_label_is_16_high_with_4_either_side_of_its_text() {
        let label = label_rect(pos2(100.0, 100.0), Align2::CENTER_TOP, 12.0);
        assert_eq!((label.width(), label.height()), (20.0, 16.0));
        assert_eq!(label.top(), 100.0);
    }

    #[test]
    fn the_measure_label_keeps_white_text_at_4_5_to_1_in_both_themes() {
        let ctx = egui::Context::default();
        for mode in [theme::ThemeMode::Light, theme::ThemeMode::Dark] {
            theme::set_mode(&ctx, mode);
            let fill = theme::label_fill(theme::measure_red());
            assert!(theme::contrast_ratio(theme::text_on_accent(), fill) >= theme::MIN_TEXT_CONTRAST);
        }
    }

    #[test]
    fn a_box_inside_another_measures_to_each_of_its_edges() {
        let distances = inner_distances(bounds((10.0, 10.0), (20.0, 20.0)), bounds((0.0, 0.0), (100.0, 50.0)));
        let lengths: Vec<f32> = distances.iter().map(|(start, end)| (*end - *start).length()).collect();
        assert_eq!(lengths, vec![10.0, 80.0, 10.0, 30.0]);
    }

    #[test]
    fn boxes_side_by_side_measure_the_gap_between_them() {
        let distances = outer_distances(bounds((0.0, 0.0), (10.0, 10.0)), bounds((30.0, 0.0), (40.0, 10.0)));
        assert_eq!(distances, vec![(v2(10.0, 5.0), v2(30.0, 5.0))]);
    }
}
