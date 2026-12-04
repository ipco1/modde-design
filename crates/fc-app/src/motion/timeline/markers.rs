//! Markers and the work area on the timeline (MO13.1, MO13.2; pen `Motion · MOA13`, sections A–D): the work area
//! bar with its two handles in the ruler's top row, the time outside it shaded over the ruler and the rows,
//! composition markers as flags on the ruler (a span draws its length under the ticks), layer markers on their
//! layer's bar, the marker popover (name, time, duration, colour, note), the marker and ruler menus, and `*`.
//!
//! Every gesture is one command on release (`edit/markers.rs`): dragging a marker is `marker_update`, dragging a
//! handle or the bar is `work_area_set`. What is selected, dragged or open is view state here.

use super::super::edit::markers::{self as marker_edit, AreaEnd};
use super::TimelineState;
use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, MenuRowKind};
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};
use fc_core::Id;
use fc_core::motion::composition::Composition;
use fc_core::motion::markers::{Marker, MarkerColor, TimeSpan};

/// The work area row at the top of the ruler (pen: 8 tall, the bar 4 tall inside it).
const AREA_ROW_HEIGHT: f32 = 8.0;
const AREA_BAR_HEIGHT: f32 = 4.0;
/// A work area handle (4 × 8), and how wide its hit area is.
const HANDLE_WIDTH: f32 = 4.0;
const HANDLE_HIT_WIDTH: f32 = 10.0;
/// A composition marker's flag (8 × 12) and a layer marker's (8 × 6).
const FLAG_SIZE: Vec2 = vec2(8.0, 12.0);
const LAYER_FLAG_SIZE: Vec2 = vec2(8.0, 6.0);
/// Gap between a flag and its name.
const LABEL_GAP: f32 = 4.0;
/// How tall a span marker's line is, at the ruler's bottom.
const SPAN_HEIGHT: f32 = 2.0;
/// Width of the marker popover (pen: 256).
const POPOVER_WIDTH: f32 = 256.0;
/// How much the shade over the time outside the work area lets through.
const SHADE_OPACITY: f32 = 0.6;

/// The timeline's marker and work area state (view state).
#[derive(Default)]
pub struct MarkerUiState {
    pub selected: Option<u64>,
    drag: Option<Drag>,
    popover: Option<Popover>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    Marker { id: u64, delta_ms: f32 },
    Area { part: AreaPart, delta_ms: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AreaPart {
    Start,
    End,
    Both,
}

/// The open marker popover and what its fields hold.
#[derive(Clone, Debug, PartialEq)]
struct Popover {
    id: u64,
    at: Pos2,
    name: String,
    time: String,
    duration: String,
    note: String,
    color: MarkerColor,
    /// Opened this frame, so the click that opened it doesn't close it.
    is_new: bool,
}

/// What a marker's widgets asked for this frame (applied after drawing).
#[derive(Clone, Debug, PartialEq)]
pub enum MarkerEvent {
    Select(u64),
    DragBy { id: u64, delta_ms: f32 },
    DragEnd(u64),
    OpenPopover { id: u64, at: Pos2 },
    Delete(u64),
    WorkAreaToMarker(u64),
    WorkAreaFrom(u64),
    WorkAreaTo(u64),
    /// A layer marker at the playhead on this node's bar (its row's menu).
    AddOnLayer(Id),
}

/// The colour of a marker's flag (the timeline's label colours; gray is the kit's secondary icon colour).
pub fn flag_color(color: MarkerColor) -> Color32 {
    match color {
        MarkerColor::Gray => theme::icon_secondary(),
        MarkerColor::Blue => super::rows::label_strong(1),
        MarkerColor::Purple => super::rows::label_strong(2),
        MarkerColor::Green => super::rows::label_strong(3),
        MarkerColor::Yellow => super::rows::label_strong(4),
        MarkerColor::Pink => super::rows::label_strong(5),
    }
}

// ponytail: markers, the work area, the poster frame and a nested composition's start follow the composition's time
// grid (`composition.time_grid`, set from the footer's grid menu), as keys and bars do, so a grid of 5 frames
// reaches them too. Before they always rounded to whole frames.
/// The work area as drawn: the stored one with a drag in progress applied, snapped to the time grid.
fn shown_area(timeline: &TimelineState, composition: &Composition) -> TimeSpan {
    let span = composition.play_span();
    let Some(Drag::Area { part, delta_ms }) = timeline.markers.drag else { return span };
    let delta = composition.grid_snap_delta(delta_ms);
    let frame_ms = composition.frame_ms();
    let moved = match part {
        AreaPart::Start => TimeSpan { start_ms: (span.start_ms + delta).min(span.end_ms - frame_ms), ..span },
        AreaPart::End => TimeSpan { end_ms: (span.end_ms + delta).max(span.start_ms + frame_ms), ..span },
        AreaPart::Both => {
            let delta = delta.clamp(-span.start_ms, composition.duration_ms - span.end_ms);
            TimeSpan { start_ms: span.start_ms + delta, end_ms: span.end_ms + delta }
        }
    };
    TimeSpan { start_ms: moved.start_ms.max(0.0), end_ms: moved.end_ms.min(composition.duration_ms) }
}

/// The work area bar and the composition markers on the ruler, with their gestures. Called after the ruler's own
/// scrub area, so these take the pointer where they are.
pub fn ruler(app: &mut FrankApp, ui: &mut Ui, ruler: Rect, composition: &Composition) {
    work_area_bar(app, ui, ruler, composition);
    let mut events = Vec::new();
    for marker in composition.markers.iter().filter(|marker| marker.layer.is_none()) {
        let flag_top = ruler.top() + AREA_ROW_HEIGHT + 2.0;
        marker_widget(app, ui, ruler, composition, marker, flag_top, FLAG_SIZE, &mut events);
    }
    super::super::comments::ruler_pins(app, ui, ruler);
    for event in events {
        apply(app, composition, event);
    }
}

/// The layer markers of `node` on its bar's row (`time` is the row's time area).
pub fn layer(
    app: &FrankApp,
    ui: &mut Ui,
    time: Rect,
    composition: &Composition,
    node: Id,
    events: &mut Vec<MarkerEvent>,
) {
    for marker in composition.markers.iter().filter(|marker| marker.layer == Some(node)) {
        let clip = app.motion_ui.timeline.composition_clip(time, composition.duration_ms, LAYER_FLAG_SIZE.x * 0.5 + 1.0);
        marker_widget(app, ui, clip, composition, marker, time.top() + 4.0, LAYER_FLAG_SIZE, events);
    }
}

#[expect(clippy::too_many_arguments, reason = "one marker's place and size; a struct would only rename them")]
fn marker_widget(
    app: &FrankApp,
    ui: &mut Ui,
    clip: Rect,
    composition: &Composition,
    marker: &Marker,
    flag_top: f32,
    flag_size: Vec2,
    events: &mut Vec<MarkerEvent>,
) {
    let timeline = &app.motion_ui.timeline;
    let mut time_ms = composition.marker_time_ms(marker);
    if let Some(Drag::Marker { id, delta_ms }) = timeline.markers.drag
        && id == marker.id
    {
        time_ms = composition.grid_snap(time_ms + delta_ms);
    }
    let x = timeline.x_of(time_ms);
    let is_selected = timeline.markers.selected == Some(marker.id);
    let color = if is_selected { theme::accent() } else { flag_color(marker.color) };
    let painter = ui.painter().with_clip_rect(clip);
    let flag = Rect::from_min_size(pos2(x - flag_size.x * 0.5, flag_top), flag_size);
    paint_flag(&painter, flag, color);
    let label_color = if is_selected { theme::accent_text() } else { theme::text_secondary() };
    let label = painter.text(
        pos2(flag.right() + LABEL_GAP, flag.center().y),
        Align2::LEFT_CENTER,
        &marker.name,
        theme::regular(theme::UI_XS),
        label_color,
    );
    if marker.duration_ms > 0.0 && marker.layer.is_none() {
        let end_x = timeline.x_of(time_ms + marker.duration_ms);
        let span = Rect::from_min_max(pos2(x, clip.bottom() - SPAN_HEIGHT - 1.0), pos2(end_x, clip.bottom() - 1.0));
        painter.rect_filled(span, 0.0, color);
    }
    let hit = flag.union(label).expand(2.0).intersect(clip);
    let response = ui.interact(hit, ui.scope_id().with(("motion-marker", marker.id)), Sense::click_and_drag());
    let tooltip = marker_tooltip(marker, time_ms, composition.fps);
    let response = response.on_hover_text(tooltip);
    if response.clicked() || response.drag_started() {
        events.push(MarkerEvent::Select(marker.id));
    }
    if response.double_clicked() {
        events.push(MarkerEvent::OpenPopover { id: marker.id, at: pos2(flag.left(), clip.bottom() + 4.0) });
    }
    if response.dragged() {
        let delta_ms = response.drag_delta().x / timeline.px_per_ms.max(f32::EPSILON);
        events.push(MarkerEvent::DragBy { id: marker.id, delta_ms });
    }
    if response.drag_stopped() {
        events.push(MarkerEvent::DragEnd(marker.id));
    }
    response.context_menu(|ui| marker_menu(ui, marker, events));
}

fn marker_tooltip(marker: &Marker, time_ms: f32, fps: f32) -> String {
    let name = if marker.name.is_empty() { "Marker" } else { marker.name.as_str() };
    let time = super::super::bars::time_label(time_ms, fps);
    let mut text = format!("{name} · {time}");
    if marker.duration_ms > 0.0 {
        text.push_str(&format!(" · {:.0} ms", marker.duration_ms));
    }
    if !marker.note.is_empty() {
        text.push('\n');
        text.push_str(&marker.note);
    }
    text
}

/// A marker's flag: a pennant pointing down at its instant (the pen's `Flag`).
fn paint_flag(painter: &egui::Painter, flag: Rect, color: Color32) {
    let tip = flag.height().min(flag.width()) * 0.5;
    let points = vec![
        flag.left_top(),
        flag.right_top(),
        pos2(flag.right(), flag.bottom() - tip),
        pos2(flag.center().x, flag.bottom()),
        pos2(flag.left(), flag.bottom() - tip),
    ];
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

/// The marker menu (pen `ContextMenu/Motion/Marker`).
fn marker_menu(ui: &mut Ui, marker: &Marker, events: &mut Vec<MarkerEvent>) {
    ui.spacing_mut().item_spacing = Vec2::ZERO;
    let title = if marker.name.is_empty() { "Marker".to_owned() } else { format!("Marker · {}", marker.name) };
    widgets::menu_header(ui, &title);
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Edit marker…", "Double-click").clicked() {
        let at = ui.ctx().pointer_latest_pos().unwrap_or_default();
        events.push(MarkerEvent::OpenPopover { id: marker.id, at });
        ui.close();
    }
    let has_span = marker.duration_ms > 0.0;
    let span_row = ui.add_enabled_ui(has_span, |ui| {
        widgets::menu_row(ui, MenuRowKind::Default, None, "Work area to this span", "")
    });
    if span_row.inner.clicked() {
        events.push(MarkerEvent::WorkAreaToMarker(marker.id));
        ui.close();
    }
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Work area from here", &crate::shortcuts::hint("motion.work_area_start_here")).clicked() {
        events.push(MarkerEvent::WorkAreaFrom(marker.id));
        ui.close();
    }
    if widgets::menu_row(ui, MenuRowKind::Default, None, "Work area to here", &crate::shortcuts::hint("motion.work_area_end_here")).clicked() {
        events.push(MarkerEvent::WorkAreaTo(marker.id));
        ui.close();
    }
    widgets::menu_separator(ui);
    if widgets::menu_row(ui, MenuRowKind::Danger, None, "Delete marker", &crate::shortcuts::hint("motion.delete_keys")).clicked() {
        events.push(MarkerEvent::Delete(marker.id));
        ui.close();
    }
}

/// The ruler's menu (pen `ContextMenu/Motion/Ruler`), on a right-click of the ruler.
pub fn ruler_menu(app: &mut FrankApp, response: &egui::Response) {
    let has_work_area = super::super::composition(app).is_some_and(|composition| composition.work_area.is_some());
    let mut choice = None;
    response.context_menu(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        widgets::menu_header(ui, "Time ruler");
        if widgets::menu_row(ui, MenuRowKind::Default, None, "Add marker", &crate::shortcuts::hint("motion.add_marker")).clicked() {
            choice = Some(RulerChoice::AddMarker);
            ui.close();
        }
        if widgets::menu_row(ui, MenuRowKind::Default, Some(Icon::ChatCenteredText), "Comment at playhead", "").clicked() {
            choice = Some(RulerChoice::Comment);
            ui.close();
        }
        widgets::menu_separator(ui);
        if widgets::menu_row(ui, MenuRowKind::Default, None, "Work area start here", &crate::shortcuts::hint("motion.work_area_start_here")).clicked() {
            choice = Some(RulerChoice::Start);
            ui.close();
        }
        if widgets::menu_row(ui, MenuRowKind::Default, None, "Work area end here", &crate::shortcuts::hint("motion.work_area_end_here")).clicked() {
            choice = Some(RulerChoice::End);
            ui.close();
        }
        let clear = ui.add_enabled_ui(has_work_area, |ui| {
            widgets::menu_row(ui, MenuRowKind::Default, None, "Clear work area", "")
        });
        if clear.inner.clicked() {
            choice = Some(RulerChoice::Clear);
            ui.close();
        }
    });
    match choice {
        Some(RulerChoice::AddMarker) => {
            marker_edit::add_at_playhead(app, None);
        }
        Some(RulerChoice::Comment) => {
            let at = response.ctx.pointer_latest_pos().unwrap_or(response.rect.center());
            super::super::comments::start_from_ruler(app, at);
        }
        Some(RulerChoice::Start) => marker_edit::work_area_at_playhead(app, AreaEnd::Start),
        Some(RulerChoice::End) => marker_edit::work_area_at_playhead(app, AreaEnd::End),
        Some(RulerChoice::Clear) => marker_edit::clear_work_area(app),
        None => {}
    }
}

#[derive(Clone, Copy)]
enum RulerChoice {
    AddMarker,
    Comment,
    Start,
    End,
    Clear,
}

/// Applies what a marker widget asked for.
pub fn apply(app: &mut FrankApp, composition: &Composition, event: MarkerEvent) {
    let state = &mut app.motion_ui.timeline.markers;
    match event {
        MarkerEvent::Select(id) => state.selected = Some(id),
        MarkerEvent::DragBy { id, delta_ms } => {
            let total = match state.drag {
                Some(Drag::Marker { id: dragged, delta_ms: total }) if dragged == id => total,
                _ => 0.0,
            };
            state.drag = Some(Drag::Marker { id, delta_ms: total + delta_ms });
        }
        MarkerEvent::DragEnd(id) => {
            let Some(Drag::Marker { delta_ms, .. }) = state.drag.take() else { return };
            let Ok(marker) = composition.marker(&fc_core::motion::markers::MarkerRef::Id(id)) else { return };
            let time_ms = composition.grid_snap(composition.marker_time_ms(marker) + delta_ms);
            if (time_ms - composition.marker_time_ms(marker)).abs() > 0.0 {
                let mut update = marker_edit::blank_update(id);
                update.time_ms = Some(time_ms);
                marker_edit::update(app, id, update);
            }
        }
        MarkerEvent::OpenPopover { id, at } => open_popover(app, composition, id, at),
        MarkerEvent::Delete(id) => marker_edit::delete(app, id),
        MarkerEvent::AddOnLayer(node) => {
            marker_edit::add_at_playhead(app, Some(node));
        }
        MarkerEvent::WorkAreaToMarker(id) => marker_edit::work_area_to_marker(app, id),
        MarkerEvent::WorkAreaFrom(id) | MarkerEvent::WorkAreaTo(id) => {
            let Ok(marker) = composition.marker(&fc_core::motion::markers::MarkerRef::Id(id)) else { return };
            let time_ms = composition.marker_time_ms(marker);
            let area = composition.play_span();
            // As B and N: an end that would come before the new start goes to the composition's end, and the
            // other way round.
            let span = if matches!(event, MarkerEvent::WorkAreaFrom(_)) {
                let end_ms = if area.end_ms > time_ms { area.end_ms } else { composition.duration_ms };
                TimeSpan { start_ms: time_ms, end_ms }
            } else {
                let start_ms = if area.start_ms < time_ms { area.start_ms } else { 0.0 };
                TimeSpan { start_ms, end_ms: time_ms }
            };
            marker_edit::work_area_to(app, span);
        }
    }
}

/// The work area bar: the stretch, its two handles, and their drags.
fn work_area_bar(app: &mut FrankApp, ui: &mut Ui, ruler: Rect, composition: &Composition) {
    let timeline = &app.motion_ui.timeline;
    let area = shown_area(timeline, composition);
    let has_area = composition.work_area.is_some() || timeline.markers.drag.is_some();
    let row = Rect::from_min_size(ruler.min, vec2(ruler.width(), AREA_ROW_HEIGHT));
    let start_x = timeline.x_of(area.start_ms);
    let end_x = timeline.x_of(area.end_ms);
    let painter = ui.painter().with_clip_rect(ruler);
    let half_bar = AREA_BAR_HEIGHT * 0.5;
    let bar = Rect::from_min_max(pos2(start_x, row.center().y - half_bar), pos2(end_x, row.center().y + half_bar));
    painter.rect_filled(bar, 1.0, theme::border_strong());
    let half_hit = HANDLE_HIT_WIDTH * 0.5;
    let bar_hit = Rect::from_min_max(pos2(start_x + half_hit, row.top()), pos2(end_x - half_hit, row.bottom()));
    let mut gestures = Vec::new();
    if has_area && bar_hit.width() > 0.0 {
        let response = ui.interact(bar_hit, ui.scope_id().with("motion-work-area"), Sense::drag());
        gestures.push((AreaPart::Both, response.on_hover_text("Drag to move the work area")));
    }
    for (part, x, tooltip) in [
        (AreaPart::Start, start_x, "Work area start (B)"),
        (AreaPart::End, end_x, "Work area end (N)"),
    ] {
        let hit = Rect::from_center_size(pos2(x, row.center().y), vec2(HANDLE_HIT_WIDTH, AREA_ROW_HEIGHT));
        let response = ui.interact(hit, ui.scope_id().with(("motion-work-area-handle", tooltip)), Sense::drag());
        let is_dragged = matches!(timeline.markers.drag, Some(Drag::Area { part: dragged, .. }) if dragged == part);
        let color = if response.hovered() || is_dragged { theme::accent() } else { theme::text_secondary() };
        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        let handle = Rect::from_center_size(pos2(x, row.center().y), vec2(HANDLE_WIDTH, AREA_ROW_HEIGHT));
        painter.rect_filled(handle, 1.0, color);
        gestures.push((part, response.on_hover_text(tooltip)));
    }
    let px_per_ms = app.motion_ui.timeline.px_per_ms.max(f32::EPSILON);
    for (part, response) in gestures {
        if response.drag_started() {
            app.motion_ui.timeline.markers.drag = Some(Drag::Area { part, delta_ms: 0.0 });
        }
        if response.dragged()
            && let Some(Drag::Area { part: dragged, delta_ms }) = &mut app.motion_ui.timeline.markers.drag
            && *dragged == part
        {
            *delta_ms += response.drag_delta().x / px_per_ms;
        }
        if response.drag_stopped() {
            let span = shown_area(&app.motion_ui.timeline, composition);
            app.motion_ui.timeline.markers.drag = None;
            marker_edit::work_area_to(app, span);
        }
    }
}

/// Shades the time outside the work area over the ruler and the rows (`area`), so what plays is the bright part.
pub fn shade_outside_work_area(app: &FrankApp, ui: &Ui, area: Rect, composition: &Composition) {
    if composition.work_area.is_none() && app.motion_ui.timeline.markers.drag.is_none() {
        return;
    }
    let span = shown_area(&app.motion_ui.timeline, composition);
    let timeline = &app.motion_ui.timeline;
    let painter = ui.painter().with_clip_rect(area);
    let shade = theme::bg_canvas().gamma_multiply(SHADE_OPACITY);
    let top = area.top() + AREA_ROW_HEIGHT;
    let before = Rect::from_min_max(pos2(area.left(), top), pos2(timeline.x_of(span.start_ms), area.bottom()));
    let after = Rect::from_min_max(pos2(timeline.x_of(span.end_ms), top), area.max);
    for rect in [before, after] {
        if rect.width() > 0.0 {
            painter.rect_filled(rect, 0.0, shade);
        }
    }
}

/// Closes the marker popover without a change; `false` when none was open.
pub fn close_popover(app: &mut FrankApp) -> bool {
    app.motion_ui.timeline.markers.popover.take().is_some()
}

fn open_popover(app: &mut FrankApp, composition: &Composition, id: u64, at: Pos2) {
    let Ok(marker) = composition.marker(&fc_core::motion::markers::MarkerRef::Id(id)) else { return };
    app.motion_ui.timeline.markers.selected = Some(id);
    app.motion_ui.timeline.markers.popover = Some(Popover {
        id,
        at,
        name: marker.name.clone(),
        time: format!("{:.0}", composition.marker_time_ms(marker)),
        duration: format!("{:.0}", marker.duration_ms),
        note: marker.note.clone(),
        color: marker.color,
        is_new: true,
    });
}

/// What the popover's buttons asked for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PopoverChoice {
    Keep,
    Done,
    Delete,
    Cancel,
}

/// The marker popover (pen `Popover/Marker`), once per frame while it is open: Done (or a click elsewhere, or
/// Enter in a field) sends what changed as one `marker_update`; Escape closes without a change.
pub fn popover(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut open) = app.motion_ui.timeline.markers.popover.clone() else { return };
    let Some(composition) = super::super::composition(app).cloned() else {
        app.motion_ui.timeline.markers.popover = None;
        return;
    };
    let marker = composition.marker(&fc_core::motion::markers::MarkerRef::Id(open.id));
    let title = if marker.is_ok_and(|marker| marker.layer.is_some()) { "Layer marker" } else { "Composition marker" };
    // Read before the fields draw: a focused text field takes Escape for itself.
    let has_escaped = ctx.input(|input| input.key_pressed(egui::Key::Escape));
    let mut choice = PopoverChoice::Keep;
    let area = egui::Area::new(egui::Id::unique(("motion-marker-popover", open.id)))
        .order(egui::Order::Foreground)
        .fixed_pos(open.at)
        .show(ctx, |ui| {
            widgets::popover_frame().show(ui, |ui| {
                ui.set_width(POPOVER_WIDTH);
                choice = popover_body(ui, title, &mut open);
            });
        });
    let is_dismissed = !open.is_new && area.response.clicked_elsewhere();
    open.is_new = false;
    if has_escaped {
        choice = PopoverChoice::Cancel;
    }
    if is_dismissed && choice == PopoverChoice::Keep {
        choice = PopoverChoice::Done;
    }
    match choice {
        PopoverChoice::Keep => app.motion_ui.timeline.markers.popover = Some(open),
        PopoverChoice::Cancel => app.motion_ui.timeline.markers.popover = None,
        PopoverChoice::Delete => {
            app.motion_ui.timeline.markers.popover = None;
            marker_edit::delete(app, open.id);
        }
        PopoverChoice::Done => {
            app.motion_ui.timeline.markers.popover = None;
            commit_popover(app, &composition, &open);
        }
    }
}

fn popover_body(ui: &mut Ui, title: &str, open: &mut Popover) -> PopoverChoice {
    let mut choice = PopoverChoice::Keep;
    ui.label(egui::RichText::new(title).font(theme::medium(theme::UI_XS)).color(theme::text_secondary()));
    ui.add_space(4.0);
    let field_label = |ui: &mut Ui, text: &str| {
        ui.label(egui::RichText::new(text).font(theme::regular(theme::UI_XS)).color(theme::text_secondary()));
    };
    field_label(ui, "Name");
    let name = ui.add(egui::TextEdit::singleline(&mut open.name).desired_width(f32::INFINITY).hint_text("Add a name"));
    if open.is_new {
        name.request_focus();
    }
    let mut has_entered = name.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    ui.add_space(8.0);
    ui.columns(2, |columns| {
        field_label(&mut columns[0], "Time (ms)");
        let time = columns[0].add(egui::TextEdit::singleline(&mut open.time).desired_width(f32::INFINITY));
        field_label(&mut columns[1], "Duration (ms)");
        let duration = columns[1].add(egui::TextEdit::singleline(&mut open.duration).desired_width(f32::INFINITY));
        let pressed_enter = columns[0].input(|input| input.key_pressed(egui::Key::Enter));
        has_entered |= (time.lost_focus() || duration.lost_focus()) && pressed_enter;
    });
    ui.add_space(8.0);
    field_label(ui, "Note");
    let note = egui::TextEdit::multiline(&mut open.note).desired_width(f32::INFINITY).desired_rows(2);
    ui.add(note.hint_text("Add a note"));
    ui.add_space(8.0);
    field_label(ui, "Colour");
    ui.horizontal(|ui| {
        for color in MarkerColor::ALL {
            let (rect, response) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
            ui.painter().circle_filled(rect.center(), 7.0, flag_color(color));
            if open.color == color {
                ui.painter().circle_stroke(rect.center(), 9.0, Stroke::new(2.0, theme::accent()));
            }
            if response.on_hover_text(color.label()).clicked() {
                open.color = color;
            }
        }
    });
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let delete = egui::Button::new(egui::RichText::new("Delete marker").color(theme::danger())).frame(false);
        if ui.add(delete).clicked() {
            choice = PopoverChoice::Delete;
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::button(ui, widgets::ButtonKind::Primary, widgets::ButtonSize::Small, None, "Done").clicked() {
                choice = PopoverChoice::Done;
            }
        });
    });
    if has_entered && choice == PopoverChoice::Keep {
        choice = PopoverChoice::Done;
    }
    choice
}

/// Sends what the popover changed as one `marker_update` (nothing when nothing changed). A time or duration that
/// doesn't read as a number is left as it was.
fn commit_popover(app: &mut FrankApp, composition: &Composition, open: &Popover) {
    let Ok(marker) = composition.marker(&fc_core::motion::markers::MarkerRef::Id(open.id)) else { return };
    let mut update = marker_edit::blank_update(open.id);
    if open.name.trim() != marker.name {
        update.name = Some(open.name.trim().to_owned());
    }
    if open.note != marker.note {
        update.note = Some(open.note.clone());
    }
    if open.color != marker.color {
        update.color = Some(open.color);
    }
    if let Some(time_ms) = parse_ms(&open.time)
        && (time_ms - composition.marker_time_ms(marker)).abs() >= 0.5
    {
        update.time_ms = Some(time_ms);
    }
    if let Some(duration_ms) = parse_ms(&open.duration)
        && (duration_ms - marker.duration_ms).abs() >= 0.5
    {
        update.duration_ms = Some(duration_ms.max(0.0));
    }
    let has_change = update.name.is_some()
        || update.note.is_some()
        || update.color.is_some()
        || update.time_ms.is_some()
        || update.duration_ms.is_some();
    if has_change {
        marker_edit::update(app, open.id, update);
    }
}

/// A millisecond field's value: a number, with `ms` or `s` after it (`600`, `600 ms`, `0.6s`).
pub fn parse_ms(text: &str) -> Option<f32> {
    let text = text.trim();
    let (number, factor) = if let Some(number) = text.strip_suffix("ms") {
        (number, 1.0)
    } else if let Some(number) = text.strip_suffix('s') {
        (number, 1_000.0)
    } else {
        (text, 1.0)
    };
    let value: f32 = number.trim().parse().ok()?;
    let value = value * factor;
    if !value.is_finite() {
        return None;
    }
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::{MarkerColor, commit_popover, open_popover, parse_ms};
    use crate::motion::edit::markers as marker_edit;
    use crate::motion::tests::Harness;
    use eframe::egui::{Key, Modifiers, pos2};

    #[test]
    fn the_popover_sends_what_changed_as_one_marker_update_and_escape_sends_nothing() {
        let mut harness = Harness::new("marker-popover");
        crate::motion::seek(&mut harness.app, 300.0);
        let id = marker_edit::add_at_playhead(&mut harness.app, None).expect("a marker");
        let composition = harness.composition().clone();
        open_popover(&mut harness.app, &composition, id, pos2(600.0, 500.0));
        harness.frame(vec![]);
        let mut open = harness.app.motion_ui.timeline.markers.popover.clone().expect("open");
        open.name = " Intro end ".into();
        open.duration = "0.2s".into();
        open.color = MarkerColor::Blue;
        commit_popover(&mut harness.app, &composition, &open);
        let marker = harness.composition().markers[0].clone();
        assert_eq!((marker.name.as_str(), marker.duration_ms, marker.color), ("Intro end", 200.0, MarkerColor::Blue));
        assert_eq!(marker.time_ms, 300.0, "the time stayed");

        let composition = harness.composition().clone();
        open_popover(&mut harness.app, &composition, id, pos2(600.0, 500.0));
        harness.frame(vec![]);
        if let Some(open) = harness.app.motion_ui.timeline.markers.popover.as_mut() {
            open.name = "Changed".into();
        }
        harness.press(Key::Escape, Modifiers::NONE);
        assert!(harness.app.motion_ui.timeline.markers.popover.is_none());
        assert_eq!(harness.composition().markers[0].name, "Intro end", "Escape changes nothing");
    }

    #[test]
    fn a_millisecond_field_reads_plain_numbers_ms_and_seconds_and_refuses_the_rest() {
        assert_eq!(parse_ms("600"), Some(600.0));
        assert_eq!(parse_ms(" 600 ms "), Some(600.0));
        assert_eq!(parse_ms("0.6s"), Some(600.0));
        assert_eq!(parse_ms(""), None);
        assert_eq!(parse_ms("ñ"), None);
        assert_eq!(parse_ms("inf"), None);
    }
}
