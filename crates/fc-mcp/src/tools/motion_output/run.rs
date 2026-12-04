//! A render queue run in this process (MO23.5): the items render one after another on a worker thread, so a tool
//! call never holds the server for a long render. `render_queue_status` reads the progress, `render_queue_pause`
//! and `render_queue_stop` steer it. One run at a time (one worker, like the app's queue).

use super::{ExportedFile, exported_file};
use crate::Server;
use fc_core::motion::output::{self, AfterRender, Overwrite, RenderItem};
use fc_core::{BoardId, Document, Id};
use fc_render::video::{self, Flow, Job};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// How long a paused render waits between looks at the pause flag.
const PAUSE_POLL: Duration = Duration::from_millis(50);

/// Where an item is in the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum ItemState {
    Queued,
    Rendering,
    Done,
    /// Every file already existed and the item's rule was to skip.
    Skipped,
    /// A file exists and the item's rule is `ask`: say `on_exists` to go on.
    NeedsDecision,
    Failed,
    Stopped,
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct ItemProgress {
    pub id: u64,
    pub composition: Id,
    pub state: ItemState,
    /// The stretch rendered, in composition time.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_ms: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<f32>,
    pub frames_done: u32,
    pub frames_total: u32,
    /// Time spent on it so far (while it renders) or in all.
    pub elapsed_ms: u128,
    /// How long it still needs, worked out from the frames done so far; only while it renders.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eta_ms: Option<u128>,
    /// The first file written (the one `render_queue_render` always gave).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<ExportedFile>,
    /// Every output module's file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<ExportedFile>,
    /// The files that stop an `ask` item.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub existing: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What the item does when it renders well (MO23.3.2), when not nothing.
    #[serde(skip_serializing_if = "AfterRender::is_nothing")]
    pub after: AfterRender,
    /// The Draft card `import_to_draft` made.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub draft_item: Option<Id>,
    /// What the after-render action did or couldn't do.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_note: Option<String>,
    /// The file `import_to_draft` still has to import (needs the server, so a tool call settles it).
    #[serde(skip)]
    pending_import: Option<PathBuf>,
    #[serde(skip)]
    started: Option<Instant>,
}

/// One run: its flags and the progress its worker writes.
pub(super) struct Run {
    /// The design space the items are on.
    board: BoardId,
    stop: AtomicBool,
    paused: AtomicBool,
    finished: AtomicBool,
    items: Mutex<Vec<ItemProgress>>,
}

/// What `render_queue_render`, `render_queue_status`, `render_queue_stop` and `render_queue_pause` answer.
#[derive(Serialize)]
pub(super) struct Status {
    pub running: bool,
    pub paused: bool,
    pub items: Vec<ItemProgress>,
}

/// The run in progress or the last one of each project (a server has one project; tests run several servers in one
/// process).
fn runs() -> MutexGuard<'static, HashMap<PathBuf, Arc<Run>>> {
    static RUNS: OnceLock<Mutex<HashMap<PathBuf, Arc<Run>>>> = OnceLock::new();
    RUNS.get_or_init(Default::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Run {
    fn items(&self) -> MutexGuard<'_, Vec<ItemProgress>> {
        self.items.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn update(&self, id: u64, change: impl FnOnce(&mut ItemProgress)) {
        if let Some(item) = self.items().iter_mut().find(|item| item.id == id) {
            change(item);
        }
    }

    fn is_running(&self) -> bool {
        !self.finished.load(Ordering::Relaxed)
    }

    pub(super) fn status(&self) -> Status {
        let items = self
            .items()
            .iter()
            .map(|item| {
                let mut item = item.clone();
                if let (ItemState::Rendering, Some(started)) = (item.state, item.started) {
                    item.elapsed_ms = started.elapsed().as_millis();
                    item.eta_ms = output::estimate_remaining_ms(item.elapsed_ms, item.frames_done, item.frames_total);
                }
                item
            })
            .collect();
        Status { running: self.is_running(), paused: self.paused.load(Ordering::Relaxed), items }
    }

    /// Waits up to `limit` for the run to end. `true` when it did.
    pub(super) fn wait(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        while self.is_running() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        !self.is_running()
    }
}

/// Does what the finished items asked for that needs the server: `import_to_draft` adds the file to the project's
/// assets and puts a card on the Draft board above the design space. Called when a tool reports the run.
pub(super) fn settle(server: &mut Server, run: &Run) {
    let pending: Vec<(u64, PathBuf)> =
        run.items().iter().filter_map(|item| item.pending_import.clone().map(|path| (item.id, path))).collect();
    for (id, path) in pending {
        let outcome = import_card(server, run.board, &path);
        run.update(id, |progress| {
            progress.pending_import = None;
            match outcome {
                Ok(card) => progress.draft_item = Some(card),
                Err(error) => progress.after_note = Some(error),
            }
        });
    }
}

fn import_card(server: &mut Server, board: BoardId, path: &Path) -> Result<Id, String> {
    let draft = super::draft_board_above(server, board)?;
    let assets = fc_core::project::assets_dir(server.root());
    let asset = fc_core::assets::import_file(&assets, path).map_err(|error| format!("can't import {}: {error}", path.display()))?;
    let (doc, _) = server.board_doc(draft)?;
    let name = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let outcome = server.apply(output::media_card(&doc, draft, &asset, &name))?;
    outcome.items.first().copied().ok_or_else(|| "the card was not created".to_owned())
}

/// The run in progress or the last one of the project at `root`.
pub(super) fn current(root: &Path) -> Option<Arc<Run>> {
    runs().get(root).cloned()
}

/// What an item with the rule `ask` does when its file exists, said by the caller of the whole run.
pub(super) type OnExists = Option<Overwrite>;

/// Everything the worker needs: a copy of the board, where the project is, and the items.
pub(super) struct Start {
    pub board: BoardId,
    pub doc: Document,
    pub root: PathBuf,
    pub assets: PathBuf,
    pub items: Vec<RenderItem>,
    pub on_exists: OnExists,
}

/// Starts a run on its own thread. Refuses when one is still going.
pub(super) fn start(start: Start) -> Result<Arc<Run>, String> {
    let mut runs = runs();
    if runs.get(&start.root).is_some_and(|run| run.is_running()) {
        return Err("a render is already running; follow it with render_queue_status or end it with render_queue_stop".into());
    }
    let items = start.items.iter().map(queued_progress).collect();
    let run = Arc::new(Run {
        board: start.board,
        stop: AtomicBool::new(false),
        paused: AtomicBool::new(false),
        finished: AtomicBool::new(false),
        items: Mutex::new(items),
    });
    let worker = Arc::clone(&run);
    let root = start.root.clone();
    let spawned = std::thread::Builder::new().name("fc-mcp-render".into()).spawn(move || {
        for item in &start.items {
            render_item(&worker, &start, item);
        }
        worker.finished.store(true, Ordering::Relaxed);
    });
    spawned.map_err(|error| format!("could not start the render: {error}"))?;
    runs.insert(root, Arc::clone(&run));
    Ok(run)
}

fn queued_progress(item: &RenderItem) -> ItemProgress {
    ItemProgress {
        id: item.id,
        composition: item.composition,
        state: ItemState::Queued,
        start_ms: None,
        end_ms: None,
        frames_done: 0,
        frames_total: 0,
        elapsed_ms: 0,
        eta_ms: None,
        file: None,
        files: Vec::new(),
        existing: Vec::new(),
        error: None,
        after: item.after,
        draft_item: None,
        after_note: None,
        pending_import: None,
        started: None,
    }
}

fn render_item(run: &Run, start: &Start, item: &RenderItem) {
    if run.stop.load(Ordering::Relaxed) {
        run.update(item.id, |progress| progress.state = ItemState::Stopped);
        return;
    }
    let job = Job::for_item(start.doc.clone(), item, &start.root, start.assets.clone());
    let mut job = match job {
        Ok(job) => job,
        Err(error) => return fail(run, item.id, error),
    };
    if job.options.overwrite == Overwrite::Ask
        && let Some(rule) = start.on_exists.filter(|rule| *rule != Overwrite::Ask)
    {
        job.options.overwrite = rule;
    }
    let (start_ms, end_ms) = job.span.map_or((None, None), |span| (Some(span.start_ms), Some(span.end_ms)));
    run.update(item.id, |progress| {
        progress.start_ms = start_ms;
        progress.end_ms = end_ms;
    });
    if job.options.overwrite == Overwrite::Ask {
        match video::existing_files(&job) {
            Ok(existing) if !existing.is_empty() => return needs_decision(run, item.id, &existing),
            Ok(_) => {}
            Err(error) => return fail(run, item.id, error),
        }
    }
    run.update(item.id, |progress| {
        progress.state = ItemState::Rendering;
        progress.started = Some(Instant::now());
    });
    let result = video::render(&job, |done, total| {
        run.update(item.id, |progress| (progress.frames_done, progress.frames_total) = (done, total));
        while run.paused.load(Ordering::Relaxed) && !run.stop.load(Ordering::Relaxed) {
            std::thread::sleep(PAUSE_POLL);
        }
        if run.stop.load(Ordering::Relaxed) { Flow::Stop } else { Flow::Continue }
    });
    run.update(item.id, |progress| {
        progress.elapsed_ms = progress.started.map_or(0, |started| started.elapsed().as_millis());
        progress.eta_ms = None;
        match &result {
            Ok(written) => {
                progress.files = written.iter().map(|file| exported_file(file, &item.settings)).collect();
                progress.file = written.iter().find(|file| !file.is_skipped).map(|file| exported_file(file, &item.settings));
                match item.after {
                    AfterRender::Nothing => {}
                    AfterRender::OpenFolder => {
                        progress.after_note = Some("open_folder is for the app: nothing was opened from here".into());
                    }
                    AfterRender::ImportToDraft => match video::first_card_file(written) {
                        Some(file) => progress.pending_import = Some(file.path.clone()),
                        None => {
                            progress.after_note = Some("no file of this render can be a card (video, GIF, APNG or WebP)".into());
                        }
                    },
                }
                let all_kept = !written.is_empty() && written.iter().all(|file| file.is_skipped);
                progress.state = if all_kept { ItemState::Skipped } else { ItemState::Done };
            }
            Err(error) if error == "stopped" => progress.state = ItemState::Stopped,
            Err(error) => {
                progress.state = ItemState::Failed;
                progress.error = Some(error.clone());
            }
        }
    });
}

fn fail(run: &Run, id: u64, error: String) {
    run.update(id, |progress| {
        progress.state = ItemState::Failed;
        progress.error = Some(error);
    });
}

fn needs_decision(run: &Run, id: u64, existing: &[PathBuf]) {
    let files: Vec<String> = existing.iter().map(|path| path.display().to_string()).collect();
    run.update(id, |progress| {
        progress.state = ItemState::NeedsDecision;
        progress.error = Some(format!(
            "{} already exists. Say `on_exists`: \"replace\", \"rename\" (keep both) or \"skip\", or set the item's \
             `overwrite` with render_queue_update",
            files.join(", ")
        ));
        progress.existing = files;
    });
}

/// `render_queue_stop`: the item rendering stops and its partial files are deleted; the ones waiting are marked
/// stopped. Returns what the run looks like, or `None` when there has been no run.
pub(super) fn stop(root: &Path) -> Option<Status> {
    let run = current(root)?;
    run.stop.store(true, Ordering::Relaxed);
    // A paused run wakes to see the flag; give it a moment to say so.
    run.wait(Duration::from_secs(5));
    Some(run.status())
}

/// `render_queue_pause`: holds the render between frames, or lets it go on.
pub(super) fn pause(root: &Path, paused: bool) -> Option<Status> {
    let run = current(root)?;
    if run.is_running() {
        run.paused.store(paused, Ordering::Relaxed);
    }
    Some(run.status())
}
