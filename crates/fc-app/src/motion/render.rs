//! The render queue (MO23, pen M-06, M-09): Add to queue puts the composition in the board's queue
//! (`render_queue_add`, shared data); Render renders the queued items one after another on a worker thread with
//! `fc_render::video` (the same code as the `composition_export` tool) into the project's `renders/` folder; Export
//! adds the composition and renders it at once (MO6.1.2). The progress and each item's state (queued, rendering,
//! done, failed, stopped) are this window's own state, not the board's.
//!
//! Budget: one render at a time, on one thread; it works on a copy of the board taken when it starts, so editing
//! goes on meanwhile (MO23.5). While it runs the app repaints every [`POLL`] to move the progress bar.

use crate::app::FrankApp;
use crate::icons::{self, Icon};
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize, MenuRowKind};
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, pos2, vec2};
use fc_core::motion::MotionOp;
use fc_core::motion::apply::RenderQueueRemove;
use fc_core::motion::composition::Composition;
use fc_core::motion::markers::{self, RangeInput, RangeName, RenderRange};
use fc_core::motion::output::{self, CompatibilityNote, RenderItem};
use fc_render::video::{self, Flow, Job, Written};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How often the progress bar moves while a render runs.
const POLL: Duration = Duration::from_millis(100);
const ROW_HEIGHT: f32 = 92.0;
/// Width of a queue row's range menu.
const RANGE_MENU_WIDTH: f32 = 240.0;
const HEADER_HEIGHT: f32 = 40.0;
/// Where the toast's "Show file" action is read back.
pub const SHOW_FILE: &str = "motion-show-render";

/// The state of one queue item in this window.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemStatus {
    Queued,
    Rendering { done: u32, total: u32 },
    /// `notes`: what the file's format couldn't carry (MO22.4.1), shown on the row.
    Done { path: String, render_ms: u128, notes: Vec<CompatibilityNote> },
    Failed(String),
    Stopped,
}

#[derive(Default)]
pub struct QueueState {
    pub statuses: HashMap<u64, ItemStatus>,
    /// Items waiting for the worker, in order.
    pending: VecDeque<u64>,
    running: Option<Running>,
    /// The folder the last finished render wrote to ("Show file").
    pub last_written: Option<std::path::PathBuf>,
}

struct Running {
    item: u64,
    handle: JoinHandle<Result<Vec<Written>, String>>,
    done: Arc<AtomicU32>,
    total: Arc<AtomicU32>,
    should_stop: Arc<AtomicBool>,
    started: Instant,
}

impl QueueState {
    /// Whether a render is running.
    pub fn is_rendering(&self) -> bool {
        self.running.is_some()
    }
}

/// Add to queue (Ctrl+M): the active composition with its output settings. Shows the queue tab.
pub fn add_to_queue(app: &mut FrankApp) -> Option<u64> {
    let id = super::edit::queue_add(app)?;
    app.motion_ui.queue.statuses.insert(id, ItemStatus::Queued);
    app.motion_ui.bottom_tab = super::BottomTab::RenderQueue;
    app.status = "Added to the render queue".into();
    Some(id)
}

/// Export: adds the composition to the queue and renders that item now.
pub fn export_now(app: &mut FrankApp) {
    if let Some(id) = add_to_queue(app) {
        app.motion_ui.queue.pending.push_back(id);
        start_next(app);
    }
}

/// Render: every queued item that isn't done, in order.
pub fn render_all(app: &mut FrankApp) {
    let queue: Vec<u64> = app.doc.timeline.render_queue.iter().map(|item| item.id).collect();
    let state = &mut app.motion_ui.queue;
    for id in queue {
        let is_waiting = !matches!(state.statuses.get(&id), Some(ItemStatus::Done { .. } | ItemStatus::Rendering { .. }));
        if is_waiting && !state.pending.contains(&id) {
            state.pending.push_back(id);
            state.statuses.insert(id, ItemStatus::Queued);
        }
    }
    start_next(app);
}

/// Stop: ends the running render (its partial file is deleted) and empties what waits.
pub fn stop(app: &mut FrankApp) {
    let state = &mut app.motion_ui.queue;
    if let Some(running) = &state.running {
        running.should_stop.store(true, Ordering::Relaxed);
    }
    for id in state.pending.drain(..) {
        state.statuses.insert(id, ItemStatus::Stopped);
    }
}

/// Starts the next pending item when nothing runs.
fn start_next(app: &mut FrankApp) {
    if app.motion_ui.queue.running.is_some() {
        return;
    }
    while let Some(id) = app.motion_ui.queue.pending.pop_front() {
        let Some(item) = app.doc.timeline.render_queue.iter().find(|item| item.id == id).copied() else { continue };
        if app.doc.timeline.composition_by_id(item.composition).is_none() {
            app.motion_ui.queue.statuses.insert(id, ItemStatus::Failed("The composition is missing".into()));
            continue;
        }
        if start(app, item) {
            return;
        }
    }
}

/// Starts rendering `item` on the worker; `false` when it can't start (its range doesn't resolve, no thread),
/// with the reason as its status.
fn start(app: &mut FrankApp, item: RenderItem) -> bool {
    let span = match app.doc.timeline.composition_by_id(item.composition) {
        Some(composition) => item.range.span(composition),
        None => Err("the composition is missing".to_owned()),
    };
    let span = match span {
        Ok(span) => span,
        Err(error) => {
            app.motion_ui.queue.statuses.insert(item.id, ItemStatus::Failed(error));
            return false;
        }
    };
    register_project_fonts(app);
    // The item's own motion blur choice goes onto the render's copy of the board only.
    let mut render_doc = app.doc.clone();
    item.apply_motion_blur_choice(&mut render_doc);
    let job = Job {
        doc: render_doc,
        composition: item.composition,
        formats: vec![item.format],
        scale: item.scale,
        folder: app.root.join(output::RENDERS_DIR),
        assets: fc_core::project::assets_dir(&app.root),
        span: Some(span),
    };
    let done = Arc::new(AtomicU32::new(0));
    let total = Arc::new(AtomicU32::new(0));
    let should_stop = Arc::new(AtomicBool::new(false));
    let (thread_done, thread_total, thread_stop) = (Arc::clone(&done), Arc::clone(&total), Arc::clone(&should_stop));
    let spawned = std::thread::Builder::new().name("fc-motion-render".to_owned()).spawn(move || {
        video::render(&job, |frames_done, frames_total| {
            thread_done.store(frames_done, Ordering::Relaxed);
            thread_total.store(frames_total, Ordering::Relaxed);
            if thread_stop.load(Ordering::Relaxed) { Flow::Stop } else { Flow::Continue }
        })
    });
    match spawned {
        Ok(handle) => {
            app.motion_ui.queue.statuses.insert(item.id, ItemStatus::Rendering { done: 0, total: 0 });
            app.motion_ui.queue.running = Some(Running { item: item.id, handle, done, total, should_stop, started: Instant::now() });
            true
        }
        Err(error) => {
            app.motion_ui.queue.statuses.insert(item.id, ItemStatus::Failed(format!("Could not start the render: {error}")));
            false
        }
    }
}

/// Every font the project carries, made known to the renderer once per process.
fn register_project_fonts(app: &FrankApp) {
    static REGISTERED: std::sync::OnceLock<std::sync::Mutex<HashSet<String>>> = std::sync::OnceLock::new();
    let registered = REGISTERED.get_or_init(Default::default);
    let Some(project) = app.ws.path(app.current).first().and_then(|id| app.ws.board(*id)) else { return };
    let Some(info) = &project.project else { return };
    let assets = fc_core::project::assets_dir(&app.root);
    for face in info.fonts.iter().flat_map(|font| &font.faces) {
        let is_new = registered.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).insert(face.asset.clone());
        if is_new && let Ok(bytes) = std::fs::read(fc_core::assets::asset_path(&assets, &face.asset)) {
            fc_render::add_face(bytes);
        }
    }
}

/// Once per frame in Motion: moves the progress, and when the render ends records it, raises its toast and starts
/// the next item.
pub fn poll(app: &mut FrankApp, ctx: &egui::Context) {
    if toast_clicked(ctx) {
        show_folder(app);
    }
    let Some(running) = &app.motion_ui.queue.running else { return };
    let item = running.item;
    if !running.handle.is_finished() {
        let done = running.done.load(Ordering::Relaxed);
        let total = running.total.load(Ordering::Relaxed);
        app.motion_ui.queue.statuses.insert(item, ItemStatus::Rendering { done, total });
        ctx.request_repaint_after(POLL);
        return;
    }
    let Some(running) = app.motion_ui.queue.running.take() else { return };
    let render_ms = running.started.elapsed().as_millis();
    let result = running.handle.join().unwrap_or_else(|_| Err("the render stopped unexpectedly".into()));
    let status = match result {
        Ok(written) => {
            let path = written.first().map(|file| file.path.clone()).unwrap_or_default();
            let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
            app.motion_ui.queue.last_written = Some(path.clone());
            crate::toast::push(ctx, crate::toast::Toast::success(format!("Rendered {name}")).with_action("Show file", SHOW_FILE));
            let notes = written.iter().flat_map(|file| file.notes.iter().cloned()).collect();
            ItemStatus::Done { path: path.display().to_string(), render_ms, notes }
        }
        Err(error) if error == "stopped" => ItemStatus::Stopped,
        Err(error) => {
            crate::toast::push(ctx, crate::toast::Toast::error(format!("The render failed: {error}")));
            ItemStatus::Failed(error)
        }
    };
    app.motion_ui.queue.statuses.insert(item, status);
    start_next(app);
    ctx.request_repaint();
}

fn toast_clicked(ctx: &egui::Context) -> bool {
    crate::toast::take_clicked(ctx, SHOW_FILE)
}

/// Opens the folder of the last render in the system's file manager.
fn show_folder(app: &FrankApp) {
    let folder = app.root.join(output::RENDERS_DIR);
    let program = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    // A file manager that doesn't start only means the folder doesn't open; the toast already said where it is.
    let _ = std::process::Command::new(program).arg(folder).spawn();
}

/// The Render queue tab of the bottom panel (pen M-06).
pub fn queue_tab(app: &mut FrankApp, ui: &mut Ui) {
    let rect = ui.max_rect();
    let header = Rect::from_min_size(rect.min, vec2(rect.width(), HEADER_HEIGHT));
    let queue = app.doc.timeline.render_queue.clone();
    let rendering = queue.iter().position(|item| matches!(app.motion_ui.queue.statuses.get(&item.id), Some(ItemStatus::Rendering { .. })));
    let summary = match rendering {
        Some(index) => format!("Rendering {} of {}", index + 1, queue.len()),
        None if queue.is_empty() => "The queue is empty: Add to queue (Ctrl+M) in the Output section".to_owned(),
        None => format!("{} in the queue", queue.len()),
    };
    ui.painter().text(pos2(header.left() + 16.0, header.center().y), Align2::LEFT_CENTER, summary, theme::regular(theme::UI_SM), theme::text_primary());
    let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(header.shrink2(vec2(12.0, 4.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    let is_rendering = app.motion_ui.queue.is_rendering();
    let render = buttons.add_enabled_ui(!is_rendering && !queue.is_empty(), |ui| {
        widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, Some(Icon::Play), "Render")
    });
    if render.inner.clicked() {
        render_all(app);
    }
    let stop_button = buttons.add_enabled_ui(is_rendering, |ui| widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::StopCircle), "Stop"));
    if stop_button.inner.clicked() {
        stop(app);
    }
    ui.painter().hline(rect.x_range(), header.bottom(), egui::Stroke::new(1.0, theme::border()));
    let body = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max);
    let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
    let mut actions = Vec::new();
    egui::ScrollArea::vertical().id_salt("motion-queue").auto_shrink([false, false]).show(&mut body_ui, |ui| {
        for (index, item) in queue.iter().enumerate() {
            match queue_row(app, ui, index, item) {
                RowAction::None => {}
                action => actions.push((item.id, action)),
            }
        }
    });
    for (id, action) in actions {
        match action {
            RowAction::None => {}
            RowAction::Remove => {
                app.motion_ui.queue.statuses.remove(&id);
                super::edit::run(app, vec![MotionOp::RenderQueueRemove(RenderQueueRemove { ids: vec![id] })]);
            }
            RowAction::SetRange(range) => {
                // A new range makes a done item render again.
                app.motion_ui.queue.statuses.insert(id, ItemStatus::Queued);
                super::edit::markers::set_queue_range(app, id, range);
            }
        }
    }
}

/// What a queue row asked for this frame.
enum RowAction {
    None,
    Remove,
    /// The range menu's pick (MO23.2).
    SetRange(RangeInput),
}

/// One queue item: number, composition, state, progress, render settings (the range, which opens the range
/// menu), output module and file (pen `RenderQueue/Item`).
fn queue_row(app: &FrankApp, ui: &mut Ui, index: usize, item: &RenderItem) -> RowAction {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let painter = ui.painter();
    painter.hline(rect.x_range(), rect.bottom(), egui::Stroke::new(1.0, theme::border_subtle()));
    let composition = app.doc.timeline.composition_by_id(item.composition);
    let name = composition.map_or("Composition missing".to_owned(), |composition| composition.name.clone());
    let top = rect.top() + 16.0;
    painter.text(pos2(rect.left() + 16.0, top), Align2::LEFT_CENTER, (index + 1).to_string(), theme::regular(theme::UI_SM), theme::text_secondary());
    let icon = Rect::from_center_size(pos2(rect.left() + 48.0, top), Vec2::splat(theme::ICON_SIZE));
    icons::paint(painter, icon, Icon::FilmSlate, theme::icon_default());
    painter.text(pos2(rect.left() + 62.0, top), Align2::LEFT_CENTER, &name, theme::medium(theme::UI_SM), theme::text_primary());
    let status = app.motion_ui.queue.statuses.get(&item.id).cloned().unwrap_or(ItemStatus::Queued);
    let (status_text, status_color) = status_label(&status);
    let status_x = rect.right() - 280.0;
    painter.text(pos2(status_x, top), Align2::LEFT_CENTER, status_text, theme::regular(theme::UI_SM), status_color);
    let frame = composition.and_then(|composition| app.doc.item(composition.frame));
    let frame_size = frame.map(|frame| frame.transform.size).unwrap_or_default();
    let (width, height) = output::pixel_size(frame_size.x, frame_size.y, item.scale, item.format);
    let module = format!("Output module  {} · {width} × {height}", item.format.label());
    painter.text(pos2(rect.left() + 62.0, top + 38.0), Align2::LEFT_CENTER, module, theme::regular(theme::UI_XS), theme::text_secondary());
    let file = composition.map(|composition| output::file_name(composition, item.format)).unwrap_or_default();
    let target = format!("Output to  {}/{file}", output::RENDERS_DIR);
    painter.text(pos2(rect.left() + 62.0, top + 56.0), Align2::LEFT_CENTER, target, theme::regular(theme::UI_XS), theme::accent_text());

    if let ItemStatus::Rendering { done, total } = status
        && total > 0
    {
        let bar = Rect::from_min_size(pos2(rect.left() + 16.0, rect.bottom() - 6.0), vec2((rect.width() - 32.0) * 0.6, 3.0));
        painter.rect_filled(bar, 1.0, theme::border());
        let filled = Rect::from_min_size(bar.min, vec2(bar.width() * done as f32 / total as f32, bar.height()));
        painter.rect_filled(filled, 1.0, theme::accent());
    }
    let response = match &status {
        ItemStatus::Done { notes, .. } if !notes.is_empty() => {
            let text: Vec<&str> = notes.iter().map(|note| note.note.as_str()).collect();
            response.on_hover_text(text.join("\n"))
        }
        _ => response,
    };
    let mut action = RowAction::None;
    if let Some(range) = range_setting(ui, pos2(rect.left() + 62.0, top + 20.0), composition, item) {
        action = RowAction::SetRange(range);
    }
    response.context_menu(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        if widgets::menu_row(ui, MenuRowKind::Danger, None, "Remove from the queue", "Delete").clicked() {
            action = RowAction::Remove;
            ui.close();
        }
    });
    action
}

/// The row's "Render settings" line: the range it renders, in seconds and frames, in red when it can't render (a
/// deleted marker, no work area). A click opens the range menu; returns the range picked there.
fn range_setting(
    ui: &mut Ui,
    at: egui::Pos2,
    composition: Option<&Composition>,
    item: &RenderItem,
) -> Option<RangeInput> {
    let label = item.range.label(composition);
    let (text, color) = match composition.map(|composition| (composition, item.range.span(composition))) {
        Some((composition, Ok(span))) => {
            let frames = markers::frame_times(composition, span, composition.fps).len();
            let seconds = |time_ms: f32| time_ms / 1_000.0;
            let text = format!(
                "Render settings  Best quality · {label} ({:.1} to {:.1} s, {frames} frames) · {} fps",
                seconds(span.start_ms),
                seconds(span.end_ms),
                composition.fps
            );
            (text, theme::accent_text())
        }
        Some((_, Err(error))) => (format!("Render settings  {label}: {error}"), theme::danger()),
        None => (format!("Render settings  {label}"), theme::text_secondary()),
    };
    let text_rect = ui.painter().text(at, Align2::LEFT_CENTER, text, theme::regular(theme::UI_XS), color);
    let composition = composition?;
    let response = ui.interact(text_rect, ui.scope_id().with(("motion-queue-range", item.id)), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let response = response.on_hover_text("Change what this item renders");
    let mut picked = None;
    egui::Popup::menu(&response)
        .frame(widgets::menu_frame())
        .width(RANGE_MENU_WIDTH)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            ui.set_min_width(RANGE_MENU_WIDTH - 8.0);
            picked = range_menu(ui, composition, item.range);
        });
    picked
}

/// The range menu (pen `Menu/Render range`): whole composition, work area, and the markers to render between
/// (the pen's From / To submenu, shown inline).
// ponytail: From and To are two lists in the same menu instead of the pen's submenu; make it a submenu when the
// shared menu widget gets one.
fn range_menu(ui: &mut Ui, composition: &Composition, current: RenderRange) -> Option<RangeInput> {
    let mut picked = None;
    widgets::menu_header(ui, "Render range");
    let whole_hint = format!("0–{:.1} s", composition.duration_ms / 1_000.0);
    let kind = |is_current: bool| if is_current { MenuRowKind::Checked } else { MenuRowKind::Default };
    if widgets::menu_row(ui, kind(current == RenderRange::Whole), None, "Whole composition", &whole_hint).clicked() {
        picked = Some(RangeInput::Named(RangeName::Whole));
        ui.close();
    }
    let area = composition.work_area.map(|_| composition.play_span());
    let seconds = |time_ms: f32| time_ms / 1_000.0;
    let area_hint = match area {
        Some(span) => format!("{:.1}–{:.1} s", seconds(span.start_ms), seconds(span.end_ms)),
        None => "None set".to_owned(),
    };
    let area_row = ui.add_enabled_ui(area.is_some(), |ui| {
        widgets::menu_row(ui, kind(current == RenderRange::WorkArea), None, "Work area", &area_hint)
    });
    if area_row.inner.clicked() {
        picked = Some(RangeInput::Named(RangeName::WorkArea));
        ui.close();
    }
    let mut ruler_markers: Vec<&fc_core::motion::markers::Marker> = composition.markers.iter().collect();
    ruler_markers.sort_by(|a, b| composition.marker_time_ms(a).total_cmp(&composition.marker_time_ms(b)));
    if ruler_markers.len() < 2 {
        ui.add_enabled_ui(false, |ui| {
            widgets::menu_row(ui, MenuRowKind::Default, None, "Between markers", "Needs two")
        });
        return picked;
    }
    let (from, to) = match current {
        RenderRange::Markers { from, to } => (Some(from), Some(to)),
        RenderRange::Whole | RenderRange::WorkArea | RenderRange::Custom { .. } => (None, None),
    };
    for (title, is_from) in [("Between markers · from", true), ("Between markers · to", false)] {
        widgets::menu_separator(ui);
        widgets::menu_header(ui, title);
        for marker in &ruler_markers {
            let is_current = if is_from { from == Some(marker.id) } else { to == Some(marker.id) };
            let name = if marker.name.is_empty() { format!("Marker {}", marker.id) } else { marker.name.clone() };
            let hint = format!("{:.2} s", composition.marker_time_ms(marker) / 1_000.0);
            if widgets::menu_row(ui, kind(is_current), None, &name, &hint).clicked() {
                // The other end stays; without one, a first pick takes the marker next to this one.
                let neighbour = neighbour_of(&ruler_markers, marker.id);
                let range = if is_from {
                    super::edit::markers::between(marker.id, to.unwrap_or(neighbour))
                } else {
                    super::edit::markers::between(from.unwrap_or(neighbour), marker.id)
                };
                picked = Some(range);
                ui.close();
            }
        }
    }
    picked
}

/// The marker after `id` in time, else the one before it, so a first pick is already a range (the range sorts its
/// two ends by time).
fn neighbour_of(markers: &[&fc_core::motion::markers::Marker], id: u64) -> u64 {
    let Some(index) = markers.iter().position(|marker| marker.id == id) else { return id };
    let after = markers.get(index + 1);
    let before = index.checked_sub(1).and_then(|previous| markers.get(previous));
    after.or(before).map_or(id, |marker| marker.id)
}

/// A state's words and colour: the colour is only on the state (pen M-09).
fn status_label(status: &ItemStatus) -> (String, egui::Color32) {
    match status {
        ItemStatus::Queued => ("Queued".into(), theme::text_secondary()),
        ItemStatus::Rendering { done, total } if *total > 0 => {
            (format!("Rendering · {} %", done * 100 / total), theme::accent_text())
        }
        ItemStatus::Rendering { .. } => ("Rendering".into(), theme::accent_text()),
        ItemStatus::Done { render_ms, notes, .. } => (done_label(*render_ms, notes.len()), theme::text_color_green()),
        ItemStatus::Failed(reason) => (format!("Failed: {reason}"), theme::danger()),
        ItemStatus::Stopped => ("Stopped".into(), theme::text_secondary()),
    }
}

/// "Done · 1.2 s", with the count of compatibility notes when there are some (hover the row to read them).
fn done_label(render_ms: u128, note_count: usize) -> String {
    let seconds = render_ms as f32 / 1_000.0;
    match note_count {
        0 => format!("Done · {seconds:.1} s"),
        1 => format!("Done · {seconds:.1} s · 1 note"),
        count => format!("Done · {seconds:.1} s · {count} notes"),
    }
}

/// Waits for the running render to finish (tests and closing the window).
#[cfg(test)]
pub fn wait(app: &mut FrankApp, ctx: &egui::Context) {
    while app.motion_ui.queue.is_rendering() {
        std::thread::sleep(Duration::from_millis(20));
        poll(app, ctx);
    }
}
