//! The render queue (MO23, pen M-06, M-09): Add to queue puts compositions in the board's queue (`render_queue_add`,
//! shared data, one item per composition, also by dragging them onto the tab); Render renders the checked items
//! one after another on a worker thread with `fc_render::video` (the same code as the MCP tools) into the folder
//! each item names, inside the project's; Export adds the composition and renders it at once (MO6.1.2). Pause holds
//! the worker between frames, Stop ends it. The progress and each item's state (queued, rendering, done, failed,
//! stopped, waiting for a decision) are this window's own state, not the board's; everything an item *is* (its
//! checkbox, range, fps, size, quality, motion blur, modules, codec and colour, folder, name, overwrite rule,
//! after-render action, order) is a `render_queue_*` operation sent by `row.rs`; the header's Templates menu and the
//! row menu's template rows are `render_template_*` operations. When a render ends it raises the notice of Settings ›
//! Notifications › Render finished (MO23.5.1), does the item's after-render action (MO23.3.2) and the item's log
//! (MO23.6.1, written by `fc_render::video`) opens from the row menu's "View log".
//!
//! Budget: one render at a time, on one thread; it works on a copy of the board taken when the item starts, so
//! editing goes on meanwhile (MO23.5). While it runs the app repaints every [`POLL`] to move the progress bar. The
//! list draws only the rows in view, so a queue of a hundred items costs what ten do.

mod row;
#[cfg(test)]
mod tests;

use crate::app::FrankApp;
use crate::icons::Icon;
use crate::theme;
use crate::widgets::{self, ButtonKind, ButtonSize};
use eframe::egui::{self, Align2, Rect, Ui, pos2, vec2};
use fc_core::Id;
use fc_core::command::Command;
use fc_core::design_tree::NodeRef;
use fc_core::motion::apply::{
    RenderQueueAdd, RenderQueueDuplicate, RenderQueueMove, RenderQueueRemove, RenderQueueUpdate, RenderTemplateDefault,
    RenderTemplateDelete, RenderTemplateSave,
};
use fc_core::motion::output::{self, AfterRender, CompatibilityNote, Overwrite, RenderItem};
use fc_core::motion::{MotionApply, MotionCommand, MotionOp};
use fc_render::video::{self, Flow, Job, Written};
use row::RowAction;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How often the progress bar moves while a render runs.
const POLL: Duration = Duration::from_millis(100);
const HEADER_HEIGHT: f32 = 40.0;
/// How long a paused worker waits between looks at the pause flag.
const PAUSE_POLL: Duration = Duration::from_millis(50);
/// Where the toast's "Show file" action is read back.
pub const SHOW_FILE: &str = "motion-show-render";

/// The state of one queue item in this window.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemStatus {
    Queued,
    Rendering { done: u32, total: u32, elapsed_ms: u128 },
    /// `notes`: what the file's format couldn't carry (MO22.4.1), shown on the row. `files`: every output module's.
    Done { path: String, files: Vec<String>, render_ms: u128, notes: Vec<CompatibilityNote> },
    /// Every file existed and the item's rule was to keep them.
    Skipped { path: String },
    /// The files exist and the item's rule is "ask": the row offers Replace, Keep both and Skip.
    NeedsDecision { files: Vec<String> },
    Failed(String),
    Stopped,
}

impl ItemStatus {
    /// Whether the item is over, so it renders again only when asked.
    fn is_finished(&self) -> bool {
        matches!(self, ItemStatus::Done { .. } | ItemStatus::Skipped { .. })
    }
}

/// A composition dragged from the browser to be queued (the other payload, `NestDrag`, nests it into the open one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueDrag(pub Id);

/// A queue row dragged by its handle, to move it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowDrag(pub u64);

#[derive(Default)]
pub struct QueueState {
    pub statuses: HashMap<u64, ItemStatus>,
    /// Items waiting for the worker, in order.
    pending: VecDeque<u64>,
    running: Option<Running>,
    /// The folder the last finished render wrote to ("Show file").
    pub last_written: Option<std::path::PathBuf>,
    /// Compositions picked in the browser (Ctrl or Shift+click) to queue together (MO23.1.1).
    pub picks: Vec<Id>,
    /// What the user answered to "the file exists", for that render only.
    decisions: HashMap<u64, Overwrite>,
    /// When each item started, as the clock showed it (the Started column).
    started_at: HashMap<u64, String>,
    /// Where the Render queue tab was drawn last frame (the target of a drag).
    pub tab: super::LastRect,
    /// The item whose log is open ("View log") and its text.
    log_view: Option<LogView>,
}

/// The open render log window.
struct LogView {
    item: u64,
    text: String,
}

struct Running {
    item: u64,
    handle: JoinHandle<Result<Vec<Written>, String>>,
    done: Arc<AtomicU32>,
    total: Arc<AtomicU32>,
    should_stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    started: Instant,
    /// Time spent paused before now, and since when it is paused, so the clock and the estimate skip it.
    held: Duration,
    paused_since: Option<Instant>,
}

impl Running {
    /// Render time so far, not counting the time paused.
    fn elapsed(&self) -> Duration {
        let held = self.held + self.paused_since.map_or(Duration::ZERO, |since| since.elapsed());
        self.started.elapsed().saturating_sub(held)
    }
}

impl QueueState {
    /// Whether a render is running.
    pub fn is_rendering(&self) -> bool {
        self.running.is_some()
    }

    /// Whether the running render is held.
    pub fn is_paused(&self) -> bool {
        self.running.as_ref().is_some_and(|running| running.paused_since.is_some())
    }
}

fn dispatch(app: &mut FrankApp, ops: Vec<MotionOp>) -> Option<Vec<u64>> {
    let command = Command::Motion(MotionCommand::Apply(MotionApply { board: app.current, ops }));
    app.dispatch(command).ok().map(|outcome| outcome.items)
}

/// Add to queue (Ctrl+M): the compositions picked in the browser, else the active one, each with its output
/// settings. Shows the queue tab.
pub fn add_to_queue(app: &mut FrankApp) -> Option<u64> {
    let picks = std::mem::take(&mut app.motion_ui.queue.picks);
    let added = if picks.is_empty() {
        let id = super::edit::queue_add(app)?;
        app.motion_ui.queue.statuses.insert(id, ItemStatus::Queued);
        vec![id]
    } else {
        add_compositions(app, &picks)?
    };
    app.motion_ui.bottom_tab = super::BottomTab::RenderQueue;
    app.status = match added.len() {
        1 => "Added to the render queue".into(),
        count => format!("Added {count} compositions to the render queue"),
    };
    added.first().copied()
}

/// One queue item per composition (`Composition::id`), as one undo step (MO23.1.1, and what dropping on the tab
/// does). Returns their ids.
pub fn add_compositions(app: &mut FrankApp, compositions: &[Id]) -> Option<Vec<u64>> {
    let ops = compositions
        .iter()
        .map(|id| MotionOp::RenderQueueAdd(RenderQueueAdd { composition: Some(NodeRef::Id(*id)), ..Default::default() }))
        .collect();
    let ids = dispatch(app, ops)?;
    for id in &ids {
        app.motion_ui.queue.statuses.insert(*id, ItemStatus::Queued);
    }
    Some(ids)
}

/// A composition dropped on the Render queue tab (`tab`): it is queued, with the others picked in the browser when
/// it is one of them.
pub fn accept_drop(app: &mut FrankApp, ui: &Ui, tab: Rect) {
    app.motion_ui.queue.tab = super::LastRect(tab);
    let ctx = ui.ctx();
    let carries = egui::DragAndDrop::has_payload_of_type::<QueueDrag>(ctx)
        || egui::DragAndDrop::has_payload_of_type::<super::browser::NestDrag>(ctx);
    if !carries || !ctx.pointer_hover_pos().is_some_and(|pointer| tab.contains(pointer)) {
        return;
    }
    ui.painter().rect_stroke(tab, theme::RADIUS_MD, egui::Stroke::new(2.0, theme::accent()), egui::StrokeKind::Inside);
    if !ctx.input(|input| input.pointer.any_released()) {
        return;
    }
    let queue_drag = egui::DragAndDrop::take_payload::<QueueDrag>(ctx).map(|drag| drag.0);
    let nest_drag = || egui::DragAndDrop::take_payload::<super::browser::NestDrag>(ctx).map(|drag| drag.0);
    let Some(dragged) = queue_drag.or_else(nest_drag) else { return };
    let picks = std::mem::take(&mut app.motion_ui.queue.picks);
    let wanted = if picks.contains(&dragged) { picks } else { vec![dragged] };
    if add_compositions(app, &wanted).is_some() {
        app.motion_ui.bottom_tab = super::BottomTab::RenderQueue;
    }
}

/// Export: adds the composition to the queue and renders that item now.
pub fn export_now(app: &mut FrankApp) {
    if let Some(id) = add_to_queue(app) {
        app.motion_ui.queue.pending.push_back(id);
        start_next(app);
    }
}

/// Render: every checked item that isn't done, in order.
pub fn render_all(app: &mut FrankApp) {
    let wanted: Vec<u64> = app.doc.timeline.render_queue.iter().filter(|item| item.enabled).map(|item| item.id).collect();
    queue_for_render(app, &wanted);
    start_next(app);
}

/// Renders the items `ids` now, checked or not, one after another.
fn render_ids(app: &mut FrankApp, ids: &[u64]) {
    queue_for_render(app, ids);
    start_next(app);
}

fn queue_for_render(app: &mut FrankApp, ids: &[u64]) {
    let state = &mut app.motion_ui.queue;
    for id in ids {
        let is_waiting = !state.statuses.get(id).is_some_and(|status| status.is_finished() || matches!(status, ItemStatus::Rendering { .. }));
        if is_waiting && !state.pending.contains(id) {
            state.pending.push_back(*id);
            state.statuses.insert(*id, ItemStatus::Queued);
        }
    }
}

/// Render again (MO23.6): a done item is copied with its settings, and the copy renders.
fn render_again(app: &mut FrankApp, id: u64) {
    let Some(copies) = dispatch(app, vec![MotionOp::RenderQueueDuplicate(RenderQueueDuplicate { ids: vec![id] })]) else {
        return;
    };
    for copy in &copies {
        app.motion_ui.queue.statuses.insert(*copy, ItemStatus::Queued);
    }
    render_ids(app, &copies);
}

/// Pause: the worker holds between two frames until Resume.
pub fn pause(app: &mut FrankApp) {
    if let Some(running) = app.motion_ui.queue.running.as_mut()
        && running.paused_since.is_none()
    {
        running.paused.store(true, Ordering::Relaxed);
        running.paused_since = Some(Instant::now());
    }
}

/// Resume: the worker goes on from the frame it held at.
pub fn resume(app: &mut FrankApp) {
    if let Some(running) = app.motion_ui.queue.running.as_mut()
        && let Some(since) = running.paused_since.take()
    {
        running.held += since.elapsed();
        running.paused.store(false, Ordering::Relaxed);
    }
}

/// Stop: ends the running render (its partial files are deleted) and empties what waits.
pub fn stop(app: &mut FrankApp) {
    resume(app);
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
        let Some(item) = app.doc.timeline.render_queue.iter().find(|item| item.id == id).cloned() else { continue };
        if app.doc.timeline.composition_by_id(item.composition).is_none() {
            app.motion_ui.queue.statuses.insert(id, ItemStatus::Failed("The composition is missing".into()));
            continue;
        }
        if start(app, &item) {
            return;
        }
    }
}

/// Starts rendering `item` on the worker; `false` when it can't start (its range doesn't resolve, a file is in the
/// way and the rule is to ask, no thread), with the reason as its status.
fn start(app: &mut FrankApp, item: &RenderItem) -> bool {
    register_project_fonts(app);
    let assets = fc_core::project::assets_dir(&app.root);
    let mut job = match Job::for_item(app.doc.clone(), item, &app.root, assets) {
        Ok(job) => job,
        Err(error) => {
            app.motion_ui.queue.statuses.insert(item.id, ItemStatus::Failed(error));
            return false;
        }
    };
    if let Some(rule) = app.motion_ui.queue.decisions.remove(&item.id) {
        job.options.overwrite = rule;
    }
    if job.options.overwrite == Overwrite::Ask {
        match video::existing_files(&job) {
            Ok(files) if !files.is_empty() => {
                let names = files.iter().map(|path| path.display().to_string()).collect();
                app.motion_ui.queue.statuses.insert(item.id, ItemStatus::NeedsDecision { files: names });
                return false;
            }
            Ok(_) => {}
            Err(error) => {
                app.motion_ui.queue.statuses.insert(item.id, ItemStatus::Failed(error));
                return false;
            }
        }
    }
    let done = Arc::new(AtomicU32::new(0));
    let total = Arc::new(AtomicU32::new(0));
    let should_stop = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let (thread_done, thread_total) = (Arc::clone(&done), Arc::clone(&total));
    let (thread_stop, thread_paused) = (Arc::clone(&should_stop), Arc::clone(&paused));
    let spawned = std::thread::Builder::new().name("fc-motion-render".to_owned()).spawn(move || {
        video::render(&job, |frames_done, frames_total| {
            thread_done.store(frames_done, Ordering::Relaxed);
            thread_total.store(frames_total, Ordering::Relaxed);
            while thread_paused.load(Ordering::Relaxed) && !thread_stop.load(Ordering::Relaxed) {
                std::thread::sleep(PAUSE_POLL);
            }
            if thread_stop.load(Ordering::Relaxed) { Flow::Stop } else { Flow::Continue }
        })
    });
    match spawned {
        Ok(handle) => {
            let state = &mut app.motion_ui.queue;
            state.statuses.insert(item.id, ItemStatus::Rendering { done: 0, total: 0, elapsed_ms: 0 });
            state.started_at.insert(item.id, crate::clock::now().time);
            state.running = Some(Running {
                item: item.id,
                handle,
                done,
                total,
                should_stop,
                paused,
                started: Instant::now(),
                held: Duration::ZERO,
                paused_since: None,
            });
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
        let progress = ItemStatus::Rendering {
            done: running.done.load(Ordering::Relaxed),
            total: running.total.load(Ordering::Relaxed),
            elapsed_ms: running.elapsed().as_millis(),
        };
        app.motion_ui.queue.statuses.insert(item, progress);
        ctx.request_repaint_after(POLL);
        return;
    }
    let Some(running) = app.motion_ui.queue.running.take() else { return };
    let render_ms = running.elapsed().as_millis();
    let result = running.handle.join().unwrap_or_else(|_| Err("the render stopped unexpectedly".into()));
    let status = match result {
        Ok(written) => {
            let status = finished(app, ctx, &written, render_ms);
            if let ItemStatus::Done { path, .. } = &status {
                let name = std::path::Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned());
                crate::reminders::render_finished(app, "Render finished", name.unwrap_or_default());
            }
            after_render(app, ctx, item, &written);
            status
        }
        Err(error) if error == "stopped" => ItemStatus::Stopped,
        Err(error) => {
            crate::toast::push(ctx, crate::toast::Toast::error(format!("The render failed: {error}")));
            crate::reminders::render_finished(app, "Render failed", error.clone());
            ItemStatus::Failed(error)
        }
    };
    app.motion_ui.queue.statuses.insert(item, status);
    // The finished render added its block to the log: a log window that is open shows it.
    if let Some(view) = app.motion_ui.queue.log_view.as_mut().filter(|view| view.item == item) {
        view.text = video::log::read(&app.root, item);
    }
    start_next(app);
    ctx.request_repaint();
}

/// The status of an item whose render ended well, with its toast.
fn finished(app: &mut FrankApp, ctx: &egui::Context, written: &[Written], render_ms: u128) -> ItemStatus {
    let drawn: Vec<&Written> = written.iter().filter(|file| !file.is_skipped).collect();
    // A file that wasn't written (its encoder is missing) still says why.
    let warned: Vec<&Written> = written.iter().filter(|file| file.is_skipped && !file.notes.is_empty()).collect();
    let Some(first) = drawn.first().copied().or(written.first()) else {
        return ItemStatus::Failed("the render wrote no file".into());
    };
    let path = first.path.display().to_string();
    if drawn.is_empty() {
        return ItemStatus::Skipped { path };
    }
    app.motion_ui.queue.last_written = Some(first.path.clone());
    let name = first.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let message = match drawn.len() {
        1 => format!("Rendered {name}"),
        count => format!("Rendered {count} files, {name} first"),
    };
    crate::toast::push(ctx, crate::toast::Toast::success(message).with_action("Show file", SHOW_FILE));
    let files = drawn.iter().map(|file| file.path.display().to_string()).collect();
    let notes = drawn.iter().chain(&warned).flat_map(|file| file.notes.iter().cloned()).collect();
    ItemStatus::Done { path, files, render_ms, notes }
}

/// What the item asked for when it renders well (MO23.3.2).
fn after_render(app: &mut FrankApp, ctx: &egui::Context, id: u64, written: &[Written]) {
    let after = app.doc.timeline.render_queue.iter().find(|item| item.id == id).map(|item| item.after);
    match after.unwrap_or_default() {
        AfterRender::Nothing => {}
        AfterRender::OpenFolder => show_folder(app),
        AfterRender::ImportToDraft => import_to_draft(app, ctx, written),
    }
}

/// "Import into Draft": the first file that can be a card goes into the project's assets and onto the Draft board
/// above the design space.
// ponytail: the copy into assets runs on the UI thread once, when the render ends; a render over 100 MB would hitch
// for a moment. Move it to the worker when a scenario renders ProRes at length.
fn import_to_draft(app: &mut FrankApp, ctx: &egui::Context, written: &[Written]) {
    let say_no = |message: String| crate::toast::push(ctx, crate::toast::Toast::error(message));
    let Some(file) = video::first_card_file(written) else {
        return say_no("Nothing to import: a video, GIF, APNG or WebP is needed to make a Draft card".into());
    };
    let space = app.current;
    let target = match app.read_workspace(|ws| fc_core::kinds::frame_preview::draft_board_above(ws, space)) {
        Ok(target) => target,
        Err(error) => return say_no(format!("Can't import into Draft: {}", error.0)),
    };
    let assets = fc_core::project::assets_dir(&app.root);
    let asset = match fc_core::assets::import_file(&assets, &file.path) {
        Ok(asset) => asset,
        Err(error) => return say_no(format!("Can't import {}: {error}", file.path.display())),
    };
    let name = file.path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let command = app.read_workspace(|ws| ws.board(target).map(|board| output::media_card(&board.doc, target, &asset, &name)));
    if let Some(command) = command
        && app.dispatch(command).is_ok()
    {
        app.motion_ui.lightbox.sent_to = Some(target);
        let message = format!("“{name}” was added to Draft");
        crate::toast::push(ctx, crate::toast::Toast::success(message).with_action("Open in Draft", super::lightbox::OPEN_DRAFT));
    }
}

fn toast_clicked(ctx: &egui::Context) -> bool {
    crate::toast::take_clicked(ctx, SHOW_FILE)
}

/// Opens the folder of the last render in the system's file manager.
fn show_folder(app: &FrankApp) {
    let folder = match &app.motion_ui.queue.last_written {
        Some(path) => path.parent().map(std::path::Path::to_path_buf).unwrap_or_else(|| app.root.join(output::RENDERS_DIR)),
        None => app.root.join(output::RENDERS_DIR),
    };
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
    let count = app.doc.timeline.render_queue.len();
    let checked = app.doc.timeline.render_queue.iter().filter(|item| item.enabled).count();
    let rendering = app.doc.timeline.render_queue.iter().position(|item| {
        matches!(app.motion_ui.queue.statuses.get(&item.id), Some(ItemStatus::Rendering { .. }))
    });
    let summary = match rendering {
        Some(index) => format!("Rendering {} of {count}", index + 1),
        None if count == 0 => {
            let keys = crate::shortcuts::hint("motion.add_to_render_queue");
            format!("The queue is empty: Add to queue ({keys}) in the Output section, or drag compositions here")
        }
        None => format!("{count} in the queue, {checked} checked"),
    };
    ui.painter().text(pos2(header.left() + 16.0, header.center().y), Align2::LEFT_CENTER, summary, theme::regular(theme::UI_SM), theme::text_primary());
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let mut buttons = ui.new_child(egui::UiBuilder::new().max_rect(header.shrink2(vec2(12.0, 4.0))).layout(layout));
    let is_rendering = app.motion_ui.queue.is_rendering();
    let render = buttons.add_enabled_ui(!is_rendering && checked > 0, |ui| {
        widgets::button(ui, ButtonKind::Primary, ButtonSize::Small, Some(Icon::Play), "Render")
    });
    if render.inner.clicked() {
        render_all(app);
    }
    let stop_button = buttons.add_enabled_ui(is_rendering, |ui| widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::StopCircle), "Stop"));
    if stop_button.inner.clicked() {
        stop(app);
    }
    let templates_menu = templates_button(app, &mut buttons);
    let is_paused = app.motion_ui.queue.is_paused();
    let (icon, label) = if is_paused { (Icon::Play, "Resume") } else { (Icon::Pause, "Pause") };
    let pause_button = buttons.add_enabled_ui(is_rendering, |ui| widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(icon), label));
    if pause_button.inner.clicked() {
        if is_paused { resume(app) } else { pause(app) }
    }
    ui.painter().hline(rect.x_range(), header.bottom(), egui::Stroke::new(1.0, theme::border()));
    let body = Rect::from_min_max(pos2(rect.left(), header.bottom()), rect.max);
    let mut body_ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
    let actions = row::list(app, &mut body_ui, count);
    for (id, action) in actions {
        apply_action(app, id, action);
    }
    if let Some(op) = templates_menu {
        dispatch(app, vec![op]);
    }
    log_window(app, ui.ctx());
}

/// The header's Templates menu (MO22.7): which template new items start from, and deleting one. Returns the
/// operation the pick is. Saving and applying a template are on each row's menu.
fn templates_button(app: &FrankApp, ui: &mut Ui) -> Option<MotionOp> {
    let templates = &app.doc.timeline.output_templates;
    let default = app.doc.timeline.default_template.as_deref();
    let mut op = None;
    let label = match default {
        Some(name) => format!("Templates · {name}"),
        None => "Templates".to_owned(),
    };
    widgets::select_menu(ui, "queue-templates", &label, 200.0, |ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        widgets::menu_header(ui, "New items start from");
        let kind = |is_current: bool| if is_current { widgets::MenuRowKind::Checked } else { widgets::MenuRowKind::Default };
        if widgets::menu_row(ui, kind(default.is_none()), None, "The composition's output", "").clicked() {
            op = Some(MotionOp::RenderTemplateDefault(RenderTemplateDefault { name: None }));
            ui.close();
        }
        for template in templates {
            let is_default = default.is_some_and(|name| name == template.name);
            if widgets::menu_row(ui, kind(is_default), None, &template.name, template.format.short_label()).clicked() {
                op = Some(MotionOp::RenderTemplateDefault(RenderTemplateDefault { name: Some(template.name.clone()) }));
                ui.close();
            }
        }
        if templates.is_empty() {
            ui.add_enabled_ui(false, |ui| {
                widgets::menu_row(ui, widgets::MenuRowKind::Default, None, "No templates yet", "Row menu: Save as template")
            });
            return;
        }
        widgets::menu_separator(ui);
        widgets::menu_header(ui, "Delete a template");
        for template in templates {
            let label = format!("Delete {}", template.name);
            if widgets::menu_row(ui, widgets::MenuRowKind::Danger, Some(Icon::Trash), &label, "").clicked() {
                op = Some(MotionOp::RenderTemplateDelete(RenderTemplateDelete { name: template.name.clone() }));
                ui.close();
            }
        }
    })
    .on_hover_text("Output templates: saved settings that new items can start from");
    op
}

/// The render log window ("View log" on a row, MO23.6.1): the item's text file, with Clear.
fn log_window(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(view) = &app.motion_ui.queue.log_view else { return };
    let (item, text) = (view.item, view.text.clone());
    let (mut is_open, mut should_clear) = (true, false);
    egui::Window::new(format!("Render log · item {item}")).open(&mut is_open).default_size([560.0, 320.0]).show(ctx, |ui| {
        if widgets::button(ui, ButtonKind::Secondary, ButtonSize::Small, Some(Icon::Trash), "Clear log").clicked() {
            should_clear = true;
        }
        ui.add_space(4.0);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if text.is_empty() {
                ui.label(egui::RichText::new("This item has not rendered yet.").color(theme::text_secondary()));
            } else {
                ui.label(egui::RichText::new(&text).monospace().size(theme::UI_XS).color(theme::text_primary()));
            }
        });
    });
    if should_clear {
        if let Err(error) = video::log::clear(&app.root, item) {
            app.status = error;
        }
        if let Some(view) = app.motion_ui.queue.log_view.as_mut() {
            view.text.clear();
        }
    }
    if !is_open {
        app.motion_ui.queue.log_view = None;
    }
}

/// What a row asked for, sent as the operation it is.
fn apply_action(app: &mut FrankApp, id: u64, action: RowAction) {
    match action {
        RowAction::Remove => {
            let state = &mut app.motion_ui.queue;
            state.statuses.remove(&id);
            state.pending.retain(|pending| *pending != id);
            dispatch(app, vec![MotionOp::RenderQueueRemove(RenderQueueRemove { ids: vec![id] })]);
        }
        RowAction::Duplicate => {
            if let Some(copies) = dispatch(app, vec![MotionOp::RenderQueueDuplicate(RenderQueueDuplicate { ids: vec![id] })]) {
                for copy in copies {
                    app.motion_ui.queue.statuses.insert(copy, ItemStatus::Queued);
                }
            }
        }
        RowAction::RenderAgain => render_again(app, id),
        RowAction::MoveBefore(before) => {
            dispatch(app, vec![MotionOp::RenderQueueMove(RenderQueueMove { id, before })]);
        }
        RowAction::ViewLog => {
            let text = video::log::read(&app.root, id);
            app.motion_ui.queue.log_view = Some(LogView { item: id, text });
        }
        RowAction::SaveTemplate(name) => {
            let save = RenderTemplateSave { name, item: id, is_default: None };
            dispatch(app, vec![MotionOp::RenderTemplateSave(save)]);
        }
        RowAction::Decide(rule) => {
            let state = &mut app.motion_ui.queue;
            state.decisions.insert(id, rule);
            // A skipped item renders again when the answer changes.
            state.statuses.insert(id, ItemStatus::Queued);
            render_ids(app, &[id]);
        }
        RowAction::Update(mut update) => {
            update.id = id;
            let only_checkbox = RenderQueueUpdate { id, enabled: update.enabled, ..Default::default() } == update;
            // A new setting makes a finished item render again.
            if !only_checkbox && let Some(status) = app.motion_ui.queue.statuses.get_mut(&id) && !matches!(status, ItemStatus::Rendering { .. }) {
                *status = ItemStatus::Queued;
            }
            dispatch(app, vec![MotionOp::RenderQueueUpdate(update)]);
        }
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
