//! Motion's output tools: render a composition to MP4, GIF, WebM, MOV, APNG, WebP, Lottie or a PNG sequence (`composition_export`,
//! Export in the output section), render what is in a board's render queue (`render_queue_render`, the queue tab's
//! Render), and put a frame's playing preview on its Draft board (`frame_send_to_draft`, right-click a frame or a
//! composition → Send to Draft). Adding to and removing from the queue are `motion_apply` operations
//! (`render_queue_add`, `render_queue_remove`, in `motion.rs`).
//!
//! Renders run in this process with `fc_render::video` (the same code the app's render queue runs), live or offline,
//! on the board as it is when the call starts; they write files and change nothing on the board.

mod run;

use super::{Desc, Tool, parse, to_json};
use crate::Server;
use fc_core::command::{Command, ItemCreate};
use fc_core::design_tree::NodeRef;
use fc_core::kinds::{FramePreview, frame_preview};
use fc_core::motion::markers::RangeInput;
use fc_core::motion::output::{self, CompatibilityNote, ExportFormat, Overwrite};
use fc_core::motion::target;
use fc_core::{BoardId, BoardKind, Id, ItemKind};
use fc_render::video::{self, Flow, Job, Options, Written};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Most ancestors `frame_send_to_draft` climbs looking for a Draft board (design spaces inside design spaces).
const MAX_ANCESTORS: usize = 32;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "composition_export",
            desc: Desc::Schema("Renders a composition to MP4, GIF, WebM, MOV, APNG, WebP, Lottie or PNG files."),
            schema: || schemars::schema_for!(CompositionExport),
            run: composition_export,
        },
        Tool {
            name: "render_queue_render",
            desc: Desc::Schema("Renders the items of a board's render queue."),
            schema: || schemars::schema_for!(RenderQueueRender),
            run: render_queue_render,
        },
        Tool {
            name: "render_queue_status",
            desc: Desc::Schema("Shows how the render queue run is going."),
            schema: || schemars::schema_for!(RenderQueueStatus),
            run: render_queue_status,
        },
        Tool {
            name: "render_queue_log",
            desc: Desc::Schema("Reads or clears the log of a render queue item."),
            schema: || schemars::schema_for!(RenderQueueLog),
            run: render_queue_log,
        },
        Tool {
            name: "render_queue_stop",
            desc: Desc::Schema("Stops the render queue run."),
            schema: || schemars::schema_for!(RenderQueueStop),
            run: render_queue_stop,
        },
        Tool {
            name: "render_queue_pause",
            desc: Desc::Schema("Pauses or resumes the render queue run."),
            schema: || schemars::schema_for!(RenderQueuePause),
            run: render_queue_pause,
        },
        Tool {
            name: "frame_send_to_draft",
            desc: Desc::Schema("Puts a frame's preview card on its Draft board."),
            schema: || schemars::schema_for!(FrameSendToDraft),
            run: frame_send_to_draft,
        },
    ]
}

// ------------------------------------------------------------------ composition_export

/// Renders a composition to files you can play (Motion: Export in the output section at the top of the properties
/// panel). Each format is one file (a PNG sequence is a folder of frames) named after the composition, in the
/// project's `renders/` folder unless `save_to` names another. All formats are drawn from the same frames, at the
/// composition's fps; a GIF plays at 30 fps at most. For the web: `webm` (VP9 with an alpha channel) and `lottie`
/// (JSON for lottie-web and other players) keep transparency where the composition has no background and the
/// frame no fill (set the frame's fill to `none` for a see-through animation); MP4 and GIF show white there.
/// Returns each file with its size, frame count, whether it keeps transparency and its compatibility notes (what
/// the format can't carry, such as texts drawn as pictures inside a Lottie file). Nothing on the board changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CompositionExport {
    pub board: BoardId,
    /// The composition: its name (`"Hover"`), its frame (the frame's default), or `"Frame/Name"`. Default: the
    /// board's only one.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// `mp4`, `gif`, `png_sequence`, `webm`, `lottie`, `mov` (ProRes 4444 with alpha), `apng`, `webp` (animated, with
    /// alpha), one or several. Default: the composition's format (MP4 unless changed).
    #[serde(default)]
    pub formats: Option<Vec<ExportFormat>>,
    /// × the frame's size, 0.25–4. Default: the composition's (1).
    #[serde(default)]
    pub scale: Option<f32>,
    /// An absolute folder for the files. Default: `<project>/renders`.
    #[serde(default)]
    pub save_to: Option<String>,
    /// What to render: `"whole"` (default), `"work_area"`, `{"from_marker": "Intro end", "to_marker": "Loop end"}`
    /// (names or ids) or `{"start_ms": 600, "end_ms": 1800}`. A range is cut from the timeline: one frame per frame
    /// of the composition's fps from its start, up to its end (the end frame too only when the composition plays
    /// once); a Lottie file starts at the range's start and carries the markers inside it.
    #[serde(default)]
    pub range: Option<RangeInput>,
    /// Codec, colour and alpha.
    #[serde(default)]
    pub settings: Option<output::EncodeUpdate>,
}

#[derive(Serialize)]
struct Exported {
    /// The composition's id (`composition_list`).
    composition: Id,
    name: String,
    /// The stretch rendered, in composition time.
    start_ms: f32,
    end_ms: f32,
    files: Vec<ExportedFile>,
    /// How long the render took.
    render_ms: u128,
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct ExportedFile {
    format: ExportFormat,
    path: String,
    frames: u32,
    width: u32,
    height: u32,
    /// Bytes on disk (for a PNG sequence, of its folder's frames).
    bytes: u64,
    /// Whether the file keeps transparency (PNG, WebM, MOV, APNG, WebP, Lottie; not when `alpha` is off).
    has_alpha: bool,
    /// What the format couldn't carry as Motion shows it; empty when nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<CompatibilityNote>,
    /// The file existed and the item's rule kept it: nothing was written.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    skipped: bool,
}

fn composition_export(server: &mut Server, args: Value) -> Result<Value, String> {
    let export = parse::<CompositionExport>(args)?;
    crate::fonts::register_board(server, export.board);
    let (doc, _) = server.board_doc(export.board)?;
    let composition = super::motion::chosen_composition(&doc, &export.composition)?;
    let id = composition.id();
    let formats = export.formats.clone().unwrap_or_else(|| vec![composition.output.format]);
    let scale = export.scale.unwrap_or(composition.output.scale);
    let fixed_size = composition.output.fixed_size;
    let name = composition.name.clone();
    let range = match &export.range {
        Some(range) => range.resolve(composition)?,
        None => composition.output.range,
    };
    let span = range.span(composition)?;
    let folder = output_folder(server, export.save_to.as_deref())?;
    let mut settings = output::EncodeSettings::default();
    if let Some(update) = &export.settings {
        settings.patched(update)?;
    }
    let job = Job {
        doc,
        composition: id,
        formats,
        scale,
        folder,
        assets: fc_core::project::assets_dir(server.root()),
        span: Some(span),
        options: Options { fixed_size, settings, ..Options::default() },
    };
    let started = Instant::now();
    let written = video::render(&job, |_, _| Flow::Continue)?;
    let files = written.iter().map(|file| exported_file(file, &settings)).collect();
    let render_ms = started.elapsed().as_millis();
    to_json(Exported { composition: id, name, start_ms: span.start_ms, end_ms: span.end_ms, files, render_ms })
}

fn output_folder(server: &Server, save_to: Option<&str>) -> Result<PathBuf, String> {
    let Some(path) = save_to else { return Ok(server.root().join(output::RENDERS_DIR)) };
    let path = crate::media::expand_tilde(path);
    if !path.is_absolute() {
        return Err("save_to must be an absolute folder".into());
    }
    Ok(path)
}

pub(super) fn exported_file(written: &Written, settings: &output::EncodeSettings) -> ExportedFile {
    ExportedFile {
        format: written.format,
        path: written.path.display().to_string(),
        frames: written.frames,
        width: written.width,
        height: written.height,
        bytes: size_on_disk(&written.path),
        has_alpha: settings.keeps_alpha(written.format),
        notes: written.notes.clone(),
        skipped: written.is_skipped,
    }
}

fn size_on_disk(path: &std::path::Path) -> u64 {
    if path.is_file() {
        return std::fs::metadata(path).map(|metadata| metadata.len()).unwrap_or(0);
    }
    let Ok(entries) = std::fs::read_dir(path) else { return 0 };
    entries.flatten().filter_map(|entry| entry.metadata().ok()).map(|metadata| metadata.len()).sum()
}

// ------------------------------------------------------------------ render_queue_render

/// Renders the checked items of a board's render queue in order (Motion: Render in the render queue tab), each with
/// its own settings (`render_queue_update`: range, format and more output modules, resolution or fixed size,
/// fps, quality, folder, file name), into the project's `renders/` folder unless the item names another. It works
/// on a copy of the board, on its own thread. It waits up to `wait_seconds` (default 20) and answers with how the
/// items are doing; a longer render goes on in the background: follow it with `render_queue_status`, hold it with
/// `render_queue_pause`, end it with `render_queue_stop`. An item whose composition or markers were deleted is
/// reported (`failed`), not rendered. An item whose file exists and whose rule is `ask` waits (`needs_decision`)
/// until `on_exists` or its `overwrite` says what to do. The queue stays as it is (remove items with
/// `render_queue_remove`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueRender {
    pub board: BoardId,
    /// Only these items, checked or not. Default: every checked item.
    #[serde(default)]
    pub ids: Option<Vec<u64>>,
    /// For items whose `overwrite` is `ask` and whose file exists: `replace`, `rename` (keep both) or `skip`.
    #[serde(default)]
    pub on_exists: Option<Overwrite>,
    /// Seconds to wait for the render before answering with its progress (it keeps going). Default 20; 0 answers
    /// at once.
    #[serde(default)]
    pub wait_seconds: Option<f32>,
}

/// How the run in progress, or the last one, is going: each item's state, frames, elapsed and estimated time, and
/// files.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueStatus {}

/// Stops the run: the item rendering ends and its partial files are deleted; the items waiting are marked
/// `stopped`. Returns the status.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueStop {}

/// Pauses the run between two frames (`paused: true`, the default) or lets it go on (`paused: false`). Returns
/// the status.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueuePause {
    #[serde(default)]
    pub paused: Option<bool>,
}

/// Longest `render_queue_render` waits however much it is told to (a client gives up on a call before long).
const MAX_WAIT_SECONDS: f32 = 55.0;
const DEFAULT_WAIT_SECONDS: f32 = 20.0;

fn render_queue_render(server: &mut Server, args: Value) -> Result<Value, String> {
    let render = parse::<RenderQueueRender>(args)?;
    crate::fonts::register_board(server, render.board);
    let (doc, _) = server.board_doc(render.board)?;
    let queue: Vec<_> = match &render.ids {
        Some(ids) => doc.timeline.render_queue.iter().filter(|item| ids.contains(&item.id)).cloned().collect(),
        None => doc.timeline.render_queue.iter().filter(|item| item.enabled).cloned().collect(),
    };
    if queue.is_empty() {
        let hint = if render.ids.is_none() && !doc.timeline.render_queue.is_empty() {
            "every item is unchecked; check one with render_queue_update `enabled`, or name items in `ids`"
        } else {
            "add with render_queue_add"
        };
        return Err(format!("the render queue has nothing to render; {hint}"));
    }
    let start = run::Start {
        board: render.board,
        root: server.root().to_path_buf(),
        assets: fc_core::project::assets_dir(server.root()),
        items: queue,
        on_exists: render.on_exists,
        doc,
    };
    let running = run::start(start)?;
    let wait = render.wait_seconds.unwrap_or(DEFAULT_WAIT_SECONDS).clamp(0.0, MAX_WAIT_SECONDS);
    running.wait(Duration::from_secs_f32(wait));
    run::settle(server, &running);
    to_json(running.status())
}

fn render_queue_status(server: &mut Server, args: Value) -> Result<Value, String> {
    parse::<RenderQueueStatus>(args)?;
    match run::current(server.root()) {
        Some(running) => {
            run::settle(server, &running);
            to_json(running.status())
        }
        None => to_json(run::Status { running: false, paused: false, items: Vec::new() }),
    }
}

/// Reads the log of a render queue item (Motion: the row's "View log"): one block per render, with when it started
/// and ended, the settings used, each file with its size and frames, every warning (what the format couldn't
/// carry, a missing encoder) and the error if it failed. `clear: true` empties it (the history of finished
/// renders), after reading it. The log is a text file in the project's `.render-logs/`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueLog {
    /// The item's id (`render_queue_add` gave it).
    pub id: u64,
    #[serde(default)]
    pub clear: Option<bool>,
}

fn render_queue_log(server: &mut Server, args: Value) -> Result<Value, String> {
    let call = parse::<RenderQueueLog>(args)?;
    let root = server.root().to_path_buf();
    let log = video::log::read(&root, call.id);
    let is_cleared = call.clear == Some(true);
    if is_cleared {
        video::log::clear(&root, call.id)?;
    }
    Ok(serde_json::json!({ "id": call.id, "log": log, "cleared": is_cleared }))
}

fn render_queue_stop(server: &mut Server, args: Value) -> Result<Value, String> {
    parse::<RenderQueueStop>(args)?;
    run::stop(server.root()).map_or_else(|| Err("no render has run in this session".into()), to_json)
}

fn render_queue_pause(server: &mut Server, args: Value) -> Result<Value, String> {
    let pause = parse::<RenderQueuePause>(args)?;
    run::pause(server.root(), pause.paused.unwrap_or(true)).map_or_else(|| Err("no render has run in this session".into()), to_json)
}

// ------------------------------------------------------------------ frame_send_to_draft

/// Puts a preview card of a Design frame on the Draft board its design space lives on (Design or Motion:
/// right-click a frame or a composition → Send to Draft). The card plays the composition in a loop when the frame
/// has one, and shows the frame still otherwise; double-clicking it opens a lightbox with "Edit in Motion". The
/// card only points at the frame, so later edits show on it. Returns the Draft board and the new card.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FrameSendToDraft {
    /// The design space the frame is in.
    pub board: BoardId,
    /// A top-level frame: its id, layer name or path, or `"@key"`.
    pub frame: NodeRef,
    /// The Draft board to put the card on. Default: the nearest board above the design space that isn't one.
    #[serde(default)]
    pub to: Option<BoardId>,
}

#[derive(Serialize)]
struct Sent {
    board: BoardId,
    item: Id,
    is_animated: bool,
}

fn frame_send_to_draft(server: &mut Server, args: Value) -> Result<Value, String> {
    let send = parse::<FrameSendToDraft>(args)?;
    let (design, _) = server.board_doc(send.board)?;
    let frame = target::frame(&design, &send.frame)?;
    let to = match send.to {
        Some(to) => to,
        None => draft_board_above(server, send.board)?,
    };
    let (draft, _) = server.board_doc(to)?;
    let placement = frame_preview::placement(&design, send.board, frame, &draft).map_err(|error| error.0)?;
    let name = design.timeline.composition(frame).map(|composition| composition.name.clone());
    let name = name.or_else(|| design.item(frame).map(|item| item.name.clone()));
    let create = ItemCreate {
        board: to,
        kind: ItemKind::FramePreview(FramePreview { board: send.board, frame }),
        pos: Some(placement.pos),
        size: Some(placement.size),
        name,
        wall: None,
        index: None,
    };
    let outcome = server.apply(Command::ItemCreate(create))?;
    let item = outcome.items.first().copied().ok_or("the card was not created")?;
    to_json(Sent { board: to, item, is_animated: placement.is_animated })
}

/// The nearest board above `space` that isn't a design space, read the same way live and offline.
fn draft_board_above(server: &mut Server, space: BoardId) -> Result<BoardId, String> {
    let view = crate::fonts::board_view(server, space)?;
    for crumb in view.path.iter().rev().skip(1).take(MAX_ANCESTORS) {
        let ancestor = crate::fonts::board_view(server, crumb.id)?;
        if ancestor.kind != BoardKind::Design {
            return Ok(ancestor.id);
        }
    }
    Err(format!("board {space} has no Draft board above it; say which in `to`"))
}
