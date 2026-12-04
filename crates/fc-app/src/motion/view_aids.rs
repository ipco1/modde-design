//! The viewer's view aids (MO4.3.1 preview resolution, MO4.4 view aids, MO2.5 quick view options): safe areas, a grid,
//! rulers, the board's guides, snapping to them, the transparency checkerboard, drawing outside the frame, the
//! outside colour, and hiding the motion paths. The values are `fc_core::motion::viewer_view::ViewerAids`, view
//! state of this window (spec 0.4.6), changed by the toolbar's View menu, the transport's resolution select, the
//! shortcuts and `view_set`'s `motion_viewer`, all through [`set`] (one code path, MCP parity).
//!
//! The onion skin (MO4.5) is `onion.rs`; the motion pen is `motion_pen.rs`.
//!
//! Cost per frame: nothing here runs when its aid is off; the grid and the checkerboard draw only inside the frame
//! and skip themselves when their cells would be a few pixels wide.

use super::{active_frame, composition, edit};
use crate::app::FrankApp;
use crate::canvas::camera::Camera;
use crate::icons::{self, Icon};
use crate::shortcuts::{Binding, Group, Keys, Scope, hint};
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{
    self, Align2, Color32, Key, KeyboardShortcut, Mesh, Modifiers, Painter, Popup, PopupCloseBehavior, Rect, Sense,
    Stroke, Vec2, pos2, vec2,
};
use fc_core::motion::snap::TimeGrid;
use fc_core::motion::viewer_view::{
    ACTION_SAFE, MAX_GRID_SIZE, MAX_ONION_FRAMES, MAX_ONION_STEP, MIN_GRID_SIZE, MotionViewerSet, PreviewResolution,
    TITLE_SAFE, ViewerAids, parse_color,
};
use fc_core::ruler_guides::{GuideAxis, RulerGuide};
use fc_core::{V2, v2};

/// A grid or checkerboard cell narrower than this on screen isn't drawn (points).
const MIN_CELL_PX: f32 = 4.0;
/// Every this many grid cells the line is stronger.
const MAJOR_EVERY: i64 = 4;
/// A checkerboard square (points).
const CHECKER_PX: f32 = 12.0;
/// Thickness of a ruler (points) and the spacing of its labelled ticks, as Design's.
const RULER_SIZE: f32 = 20.0;
const MIN_LABEL_SPACING: f32 = 64.0;
const MAJOR_TICK: f32 = 8.0;
const MINOR_TICK: f32 = 4.0;
/// A dragged layer sticks to a guide this close (points on screen).
const SNAP_REACH_PX: f32 = 8.0;
/// The resolution select under the viewer: its width (points), as the zoom field's.
const RESOLUTION_FIELD_WIDTH: f32 = 96.0;
const MENU_WIDTH: f32 = 240.0;

/// Changes the aids; `false` (and the reason in the status line) if a value was refused.
pub fn set(app: &mut FrankApp, change: MotionViewerSet) -> bool {
    match app.motion_ui.viewer.aids.apply(&change) {
        Ok(()) => true,
        Err(reason) => {
            app.status = reason;
            false
        }
    }
}

/// Flips one switch: `change` builds the set that does it from what the aids are now.
fn flip(app: &mut FrankApp, change: fn(&ViewerAids) -> MotionViewerSet) {
    let set_to = change(&app.motion_ui.viewer.aids);
    set(app, set_to);
}

pub fn aids(app: &FrankApp) -> &ViewerAids {
    &app.motion_ui.viewer.aids
}

/// The frame's rect on screen.
pub(super) fn frame_screen(app: &FrankApp, rect: Rect) -> Option<Rect> {
    let frame = active_frame(app)?;
    let bounds = app.doc.item(frame)?.transform.aabb();
    let cam = app.motion_ui.viewer.cam;
    Some(Rect::from_two_pos(cam.to_screen(rect, bounds.min), cam.to_screen(rect, bounds.max)))
}

/// The viewer's background: the outside colour when one is set, else the theme's canvas.
pub fn background(app: &FrankApp) -> Color32 {
    aids(app)
        .outside_color
        .as_deref()
        .and_then(parse_color)
        .map_or_else(theme::bg_canvas, |color| Color32::from_rgb(color.0[0], color.0[1], color.0[2]))
}

/// How much of full resolution the viewer draws at now (MO4.3.1), for a frame `frame_side_px` physical pixels long.
pub fn preview_scale(app: &FrankApp, frame_side_px: f32) -> f32 {
    let aids = aids(app);
    let is_playing = app.motion_ui.playback.is_some();
    aids.preview_resolution.scale(is_playing, aids.full_when_paused, frame_side_px)
}

// ---------------------------------------------------------------------------------------------------- painting

/// Behind the frame: the transparency checkerboard (MO4.4), seen where the frame's fill is see-through.
pub fn paint_under(app: &FrankApp, painter: &Painter, rect: Rect) {
    if !aids(app).transparency_grid {
        return;
    }
    let Some(frame) = frame_screen(app, rect).map(|frame| frame.intersect(rect)).filter(|frame| frame.is_positive())
    else {
        return;
    };
    painter.rect_filled(frame, 0.0, Color32::from_gray(250));
    let mut mesh = Mesh::default();
    let dark = Color32::from_gray(222);
    let columns = (frame.width() / CHECKER_PX).ceil() as i32;
    let rows = (frame.height() / CHECKER_PX).ceil() as i32;
    for row in 0..rows {
        for column in 0..columns {
            if (row + column) % 2 == 0 {
                continue;
            }
            let min = frame.min + vec2(column as f32, row as f32) * CHECKER_PX;
            mesh.add_colored_rect(Rect::from_min_size(min, Vec2::splat(CHECKER_PX)).intersect(frame), dark);
        }
    }
    painter.add(mesh);
}

/// Over the frame: grid, safe areas, guides and rulers (MO4.4).
pub fn paint_over(app: &FrankApp, painter: &Painter, rect: Rect) {
    let aids = aids(app);
    let cam = app.motion_ui.viewer.cam;
    if let Some(frame) = frame_screen(app, rect) {
        if aids.grid {
            paint_grid(&painter.with_clip_rect(frame.intersect(rect)), frame, aids.grid_size, cam.zoom);
        }
        if aids.safe_areas {
            paint_safe_areas(painter, frame);
        }
    }
    if aids.guides {
        paint_guides(app, painter, rect, cam);
    }
    if aids.rulers {
        paint_rulers(painter, rect, cam);
    }
}

fn paint_grid(painter: &Painter, frame: Rect, size: f32, zoom: f32) {
    let cell_px = size * zoom;
    if cell_px < MIN_CELL_PX {
        return;
    }
    let weak = Stroke::new(1.0, theme::text_secondary().gamma_multiply(0.25));
    let strong = Stroke::new(1.0, theme::text_secondary().gamma_multiply(0.5));
    let columns = (frame.width() / cell_px).ceil() as i64;
    let rows = (frame.height() / cell_px).ceil() as i64;
    for column in 0..=columns {
        let x = frame.left() + column as f32 * cell_px;
        let stroke = if column % MAJOR_EVERY == 0 { strong } else { weak };
        painter.vline(x, frame.y_range(), stroke);
    }
    for row in 0..=rows {
        let y = frame.top() + row as f32 * cell_px;
        let stroke = if row % MAJOR_EVERY == 0 { strong } else { weak };
        painter.hline(frame.x_range(), y, stroke);
    }
}

/// Title safe (80 %, dashed) and action safe (90 %) rectangles, labelled in a corner.
fn paint_safe_areas(painter: &Painter, frame: Rect) {
    let color = theme::accent();
    let rect_at = |share: f32| Rect::from_center_size(frame.center(), frame.size() * share);
    let action = rect_at(ACTION_SAFE);
    let title = rect_at(TITLE_SAFE);
    painter.rect_stroke(action, 0.0, Stroke::new(1.0, color), egui::StrokeKind::Middle);
    let corners = [title.left_top(), title.right_top(), title.right_bottom(), title.left_bottom(), title.left_top()];
    painter.extend(egui::Shape::dashed_line(&corners, Stroke::new(1.0, color), 5.0, 4.0));
    let font = theme::regular(theme::UI_XS);
    painter.text(action.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, "Action safe 90%", font.clone(), color);
    painter.text(title.left_top() + vec2(4.0, 2.0), Align2::LEFT_TOP, "Title safe 80%", font, color);
}

/// The board's ruler guides as lines across the viewer (Design makes and moves them).
fn paint_guides(app: &FrankApp, painter: &Painter, rect: Rect, cam: Camera) {
    let stroke = Stroke::new(1.0, theme::accent());
    for guide in board_guides(app) {
        match guide.axis {
            GuideAxis::Vertical => {
                painter.vline(cam.to_screen(rect, v2(guide.at, 0.0)).x, rect.y_range(), stroke);
            }
            GuideAxis::Horizontal => {
                painter.hline(rect.x_range(), cam.to_screen(rect, v2(0.0, guide.at)).y, stroke);
            }
        }
    }
}

fn board_guides(app: &FrankApp) -> Vec<RulerGuide> {
    app.ws.board(app.current).map(|board| board.settings.guides.clone()).unwrap_or_default()
}

/// The world step between labelled ticks at `zoom`: 1, 2, 5 and their powers of ten.
fn label_step(zoom: f32) -> f32 {
    let mut power = 1.0;
    while power < 1.0e7 {
        for step in [1.0, 2.0, 5.0] {
            if step * power * zoom >= MIN_LABEL_SPACING {
                return step * power;
            }
        }
        power *= 10.0;
    }
    power
}

// ponytail: Design's rulers (`design/rulers.rs`) read the Design camera and make guides; these are the same look
// in world units for the viewer's camera, without the guide drags (guides are made in Design).
fn paint_rulers(painter: &Painter, rect: Rect, cam: Camera) {
    let top = Rect::from_min_size(rect.min, vec2(rect.width(), RULER_SIZE));
    let left = Rect::from_min_size(rect.min, vec2(RULER_SIZE, rect.height()));
    paint_ruler(painter, rect, cam, top, true);
    paint_ruler(painter, rect, cam, left, false);
    painter.rect_filled(Rect::from_min_size(rect.min, Vec2::splat(RULER_SIZE)), 0.0, theme::bg_panel());
}

fn paint_ruler(painter: &Painter, rect: Rect, cam: Camera, band: Rect, measures_x: bool) {
    painter.rect_filled(band, 0.0, theme::bg_panel());
    let edge = Stroke::new(1.0, theme::border());
    if measures_x {
        painter.hline(band.x_range(), band.bottom() - 0.5, edge);
    } else {
        painter.vline(band.right() - 0.5, band.y_range(), edge);
    }
    let step = label_step(cam.zoom);
    let (from, to) = (cam.to_world(rect, band.min), cam.to_world(rect, band.max));
    let (start, end) = if measures_x { (from.x, to.x) } else { (from.y, to.y) };
    let minor = step / 5.0;
    let has_minor = minor * cam.zoom >= 6.0;
    let tick_step = if has_minor { minor } else { step };
    let tick = Stroke::new(1.0, theme::text_secondary());
    let font = theme::regular(theme::UI_XS);
    let mut value = (start / tick_step).floor() * tick_step;
    while value <= end {
        let is_major = !has_minor || ((value / step).round() * step - value).abs() < tick_step * 0.01;
        let length = if is_major { MAJOR_TICK } else { MINOR_TICK };
        let label = format!("{}", value.round());
        if measures_x {
            let x = cam.to_screen(rect, v2(value, 0.0)).x;
            painter.vline(x, (band.bottom() - length)..=band.bottom(), tick);
            if is_major {
                painter.text(pos2(x + 2.0, band.top() + 1.0), Align2::LEFT_TOP, label, font.clone(), theme::text_secondary());
            }
        } else {
            let y = cam.to_screen(rect, v2(0.0, value)).y;
            painter.hline((band.right() - length)..=band.right(), y, tick);
            if is_major {
                painter.text(pos2(band.left() + 2.0, y + 2.0), Align2::LEFT_TOP, label, font.clone(), theme::text_secondary());
            }
        }
        value += tick_step;
    }
}

// ---------------------------------------------------------------------------------------------------- snapping

/// `target` (a layer's centre being dragged, world) moved onto the grid whose lines are `cell` apart from `origin`
/// and onto the guides within `reach`; a guide that is nearer than the grid line wins on its axis.
pub fn snap_point(target: V2, origin: V2, cell: Option<f32>, guides: &[RulerGuide], reach: f32) -> V2 {
    let mut snapped = target;
    if let Some(cell) = cell.filter(|cell| *cell > 0.0) {
        snapped = v2(
            origin.x + ((target.x - origin.x) / cell).round() * cell,
            origin.y + ((target.y - origin.y) / cell).round() * cell,
        );
    }
    for guide in guides {
        let (wanted, current) = match guide.axis {
            GuideAxis::Vertical => (target.x, snapped.x),
            GuideAxis::Horizontal => (target.y, snapped.y),
        };
        let is_nearer = (guide.at - wanted).abs() <= reach && (guide.at - wanted).abs() < (current - wanted).abs() + f32::EPSILON;
        if !is_nearer {
            continue;
        }
        match guide.axis {
            GuideAxis::Vertical => snapped.x = guide.at,
            GuideAxis::Horizontal => snapped.y = guide.at,
        }
    }
    snapped
}

/// A drag of `nodes` by `delta` (world), moved so the first layer's centre lands on the grid or a guide when
/// snapping is on (MO4.4: Ctrl+Shift+`'` and Ctrl+Shift+`;`).
pub fn snapped_delta(app: &FrankApp, nodes: &[fc_core::Id], delta: V2) -> V2 {
    let aids = aids(app);
    if !aids.snap_to_grid && !aids.snap_to_guides {
        return delta;
    }
    let Some(center) = nodes.first().and_then(|node| app.motion_ui.posed.doc.item(*node)).map(|item| item.transform.pos)
    else {
        return delta;
    };
    let origin = active_frame(app).and_then(|frame| app.doc.item(frame)).map_or(V2::ZERO, |frame| frame.transform.aabb().min);
    let guides = if aids.snap_to_guides { board_guides(app) } else { Vec::new() };
    let cell = aids.snap_to_grid.then_some(aids.grid_size);
    let reach = SNAP_REACH_PX / app.motion_ui.viewer.cam.zoom.max(f32::EPSILON);
    snap_point(center + delta, origin, cell, &guides, reach) - center
}

// ---------------------------------------------------------------------------------------------------- menus

/// The toolbar's View menu (MO2.5): the quick switches, then the aids of MO4.4 and the onion skin's settings.
pub fn view_menu(app: &mut FrankApp, ui: &mut egui::Ui) {
    ui.set_min_width(MENU_WIDTH);
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let aids = aids(app).clone();
    let has_time_grid = composition(app).is_some_and(|composition| composition.time_grid != TimeGrid::Off);
    let row = |ui: &mut egui::Ui, is_on: bool, icon: Icon, label: &str, id: &str| {
        let kind = if is_on { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
        widgets::menu_row(ui, kind, Some(icon), label, &if id.is_empty() { String::new() } else { hint(id) }).clicked()
    };
    if row(ui, aids.onion.is_on, Icon::Ghost, "Onion skin", "motion.onion_skin") {
        flip(app, |aids| MotionViewerSet { onion_skin: Some(!aids.onion.is_on), ..Default::default() });
    }
    if row(ui, aids.show_paths, Icon::Path, "Motion paths and handles", "motion.layer_controls") {
        flip(app, |aids| MotionViewerSet { show_paths: Some(!aids.show_paths), ..Default::default() });
    }
    if row(ui, has_time_grid, Icon::GridFour, "Snap to the time grid", "") {
        edit::set_time_grid(app, if has_time_grid { TimeGrid::Off } else { TimeGrid::default() });
    }
    widgets::menu_separator(ui);
    widgets::menu_header(ui, "View aids");
    if row(ui, aids.safe_areas, Icon::FrameCorners, "Safe areas", "motion.safe_areas") {
        flip(app, |aids| MotionViewerSet { safe_areas: Some(!aids.safe_areas), ..Default::default() });
    }
    if row(ui, aids.grid, Icon::GridFour, "Grid", "motion.grid") {
        flip(app, |aids| MotionViewerSet { grid: Some(!aids.grid), ..Default::default() });
    }
    if row(ui, aids.rulers, Icon::Ruler, "Rulers", "motion.rulers") {
        flip(app, |aids| MotionViewerSet { rulers: Some(!aids.rulers), ..Default::default() });
    }
    if row(ui, aids.guides, Icon::Ruler, "Guides", "motion.guides") {
        flip(app, |aids| MotionViewerSet { guides: Some(!aids.guides), ..Default::default() });
    }
    if row(ui, aids.snap_to_grid, Icon::GridFour, "Snap to the grid", "motion.snap_grid") {
        flip(app, |aids| MotionViewerSet { snap_to_grid: Some(!aids.snap_to_grid), ..Default::default() });
    }
    if row(ui, aids.snap_to_guides, Icon::Ruler, "Snap to the guides", "motion.snap_guides") {
        flip(app, |aids| MotionViewerSet { snap_to_guides: Some(!aids.snap_to_guides), ..Default::default() });
    }
    if row(ui, aids.transparency_grid, Icon::SquaresFour, "Transparency grid", "") {
        flip(app, |aids| MotionViewerSet { transparency_grid: Some(!aids.transparency_grid), ..Default::default() });
    }
    if row(ui, aids.show_outside_frame, Icon::CornersOut, "Show outside the frame", "") {
        flip(app, |aids| MotionViewerSet { show_outside_frame: Some(!aids.show_outside_frame), ..Default::default() });
    }
    settings_rows(app, ui, &aids);
}

/// Grid cell, outside colour and the onion skin's count, spacing and colours.
// ponytail: plain drag values and colour buttons in the menu; the kit's Motion bars have no settings for these.
fn settings_rows(app: &mut FrankApp, ui: &mut egui::Ui, aids: &ViewerAids) {
    widgets::menu_separator(ui);
    widgets::menu_header(ui, "Settings");
    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
    let mut change = MotionViewerSet::default();
    ui.horizontal(|ui| {
        ui.label("Grid cell");
        let mut size = aids.grid_size;
        if ui.add(egui::DragValue::new(&mut size).range(MIN_GRID_SIZE..=MAX_GRID_SIZE).suffix(" px")).changed() {
            change.grid_size = Some(size);
        }
    });
    ui.horizontal(|ui| {
        ui.label("Outside colour");
        let theme_color = theme::bg_canvas();
        let mut color: [u8; 3] = [theme_color.r(), theme_color.g(), theme_color.b()];
        if let Some(own) = aids.outside_color.as_deref().and_then(parse_color) {
            color = [own.0[0], own.0[1], own.0[2]];
        }
        if ui.color_edit_button_srgb(&mut color).changed() {
            change.outside_color = Some(Some(hex_of(color)));
        }
        if aids.outside_color.is_some() && ui.small_button("Theme").clicked() {
            change.outside_color = Some(None);
        }
    });
    ui.horizontal(|ui| {
        ui.label("Onion skin before");
        let mut count = aids.onion.before;
        if ui.add(egui::DragValue::new(&mut count).range(0..=MAX_ONION_FRAMES)).changed() {
            change.onion_before = Some(count);
        }
        let mut color = rgb_of(&aids.onion.before_color);
        if ui.color_edit_button_srgb(&mut color).changed() {
            change.onion_before_color = Some(hex_of(color));
        }
    });
    ui.horizontal(|ui| {
        ui.label("Onion skin after");
        let mut count = aids.onion.after;
        if ui.add(egui::DragValue::new(&mut count).range(0..=MAX_ONION_FRAMES)).changed() {
            change.onion_after = Some(count);
        }
        let mut color = rgb_of(&aids.onion.after_color);
        if ui.color_edit_button_srgb(&mut color).changed() {
            change.onion_after_color = Some(hex_of(color));
        }
    });
    ui.horizontal(|ui| {
        ui.label("Frames between copies");
        let mut step = aids.onion.step_frames;
        if ui.add(egui::DragValue::new(&mut step).range(1..=MAX_ONION_STEP)).changed() {
            change.onion_step_frames = Some(step);
        }
    });
    if !change.is_empty() {
        set(app, change);
    }
}

fn rgb_of(hex: &str) -> [u8; 3] {
    parse_color(hex).map_or([0; 3], |color| [color.0[0], color.0[1], color.0[2]])
}

fn hex_of([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// The select under the viewer that picks the preview resolution (MO4.3.1).
// ponytail: the kit's `Viewport/Transport` has Fit and Full only; this select is built after its `Fit` select.
pub fn resolution_field(app: &mut FrankApp, ui: &mut egui::Ui) {
    let aids = aids(app).clone();
    let (rect, response) = ui.allocate_exact_size(vec2(RESOLUTION_FIELD_WIDTH, theme::FIELD_HEIGHT), Sense::click());
    let tooltip = format!(
        "Preview resolution ({} full, {} half). Lowers what images and video decode to while the viewer draws; \
         renders ignore it",
        hint("motion.preview_full"),
        hint("motion.preview_half"),
    );
    let response = response.on_hover_text(tooltip);
    let painter = ui.painter();
    painter.rect_filled(rect, theme::RADIUS_SM, theme::bg_input());
    let scale = app.motion_ui.viewer.preview_scale;
    let label = if scale < 0.999 && aids.preview_resolution == PreviewResolution::Auto {
        format!("Auto · 1/{}", (1.0 / scale).round())
    } else {
        aids.preview_resolution.label().to_owned()
    };
    painter.text(
        pos2(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::regular(theme::UI_SM),
        theme::text_primary(),
    );
    let caret = Rect::from_center_size(pos2(rect.right() - 12.0, rect.center().y), Vec2::splat(16.0));
    icons::paint(painter, caret, Icon::CaretDown, theme::icon_secondary());
    Popup::menu(&response).frame(widgets::menu_frame()).width(MENU_WIDTH).show(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        for resolution in PreviewResolution::ALL {
            let kind = if aids.preview_resolution == resolution { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
            let shortcut = match resolution {
                PreviewResolution::Full => hint("motion.preview_full"),
                PreviewResolution::Half => hint("motion.preview_half"),
                _ => String::new(),
            };
            if widgets::menu_row(ui, kind, None, resolution.label(), &shortcut).clicked() {
                set(app, MotionViewerSet { preview_resolution: Some(resolution), ..Default::default() });
                ui.close();
            }
        }
        widgets::menu_separator(ui);
        let kind = if aids.full_when_paused { MenuRowKind::Checked } else { MenuRowKind::Unchecked };
        if widgets::menu_row(ui, kind, None, "Full resolution when paused", "").clicked() {
            flip(app, |aids| MotionViewerSet { full_when_paused: Some(!aids.full_when_paused), ..Default::default() });
        }
    });
}

/// The popup of the toolbar's View button: it stays open while switches are flipped.
pub fn view_popup(app: &mut FrankApp, response: &egui::Response) {
    Popup::menu(response)
        .frame(widgets::menu_frame())
        .width(MENU_WIDTH)
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| view_menu(app, ui));
}

// ---------------------------------------------------------------------------------------------------- shortcuts

const NONE: Modifiers = Modifiers::NONE;
const COMMAND: Modifiers = Modifiers::COMMAND;
const COMMAND_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

const fn key(modifiers: Modifiers, key: Key) -> KeyboardShortcut {
    KeyboardShortcut::new(modifiers, key)
}

/// A viewer binding: After Effects' keys for the view aids (spec Appendix A / MO4.4), and the onion skin and the
/// Motion pen, which have none.
macro_rules! bind {
    ($id:literal, $name:literal, $run:expr, $($shortcut:expr),*) => {
        Binding {
            id: $id,
            name: $name,
            group: Group::MotionViewer,
            keys: Keys::Consume(&[$($shortcut),*]),
            scope: Scope::App,
            run: $run,
        }
    };
}

pub const BINDINGS: &[Binding] = &[
    bind!("motion.preview_full", "Preview at full resolution",
        |app| { set(app, MotionViewerSet { preview_resolution: Some(PreviewResolution::Full), ..Default::default() }); },
        key(COMMAND, Key::J)),
    bind!("motion.preview_half", "Preview at half resolution",
        |app| { set(app, MotionViewerSet { preview_resolution: Some(PreviewResolution::Half), ..Default::default() }); },
        key(COMMAND_SHIFT, Key::J)),
    bind!("motion.safe_areas", "Safe areas",
        |app| flip(app, |aids| MotionViewerSet { safe_areas: Some(!aids.safe_areas), ..Default::default() }),
        key(NONE, Key::Quote)),
    bind!("motion.grid", "Grid",
        |app| flip(app, |aids| MotionViewerSet { grid: Some(!aids.grid), ..Default::default() }),
        key(COMMAND, Key::Quote)),
    bind!("motion.rulers", "Rulers",
        |app| flip(app, |aids| MotionViewerSet { rulers: Some(!aids.rulers), ..Default::default() }),
        key(COMMAND, Key::R)),
    bind!("motion.guides", "Guides",
        |app| flip(app, |aids| MotionViewerSet { guides: Some(!aids.guides), ..Default::default() }),
        key(COMMAND, Key::Semicolon)),
    bind!("motion.snap_grid", "Snap to the grid",
        |app| flip(app, |aids| MotionViewerSet { snap_to_grid: Some(!aids.snap_to_grid), ..Default::default() }),
        key(COMMAND_SHIFT, Key::Quote)),
    bind!("motion.snap_guides", "Snap to the guides",
        |app| flip(app, |aids| MotionViewerSet { snap_to_guides: Some(!aids.snap_to_guides), ..Default::default() }),
        key(COMMAND_SHIFT, Key::Semicolon)),
    bind!("motion.layer_controls", "Show or hide motion paths and handles",
        |app| flip(app, |aids| MotionViewerSet { show_paths: Some(!aids.show_paths), ..Default::default() }),
        key(COMMAND_SHIFT, Key::H)),
    bind!("motion.onion_skin", "Onion skin",
        |app| flip(app, |aids| MotionViewerSet { onion_skin: Some(!aids.onion.is_on), ..Default::default() }),),
    bind!("motion.tool_motion_pen", "Motion pen",
        |app| super::motion_pen::start(app),),
];
