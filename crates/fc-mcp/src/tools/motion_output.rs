//! Motion's output tools: render a composition to MP4, GIF, WebM, Lottie or a PNG sequence (`composition_export`,
//! Export in the output section), render what is in a board's render queue (`render_queue_render`, the queue tab's
//! Render), and put a frame's playing preview on its Draft board (`frame_send_to_draft`, right-click a frame or a
//! composition → Send to Draft). Adding to and removing from the queue are `motion_apply` operations
//! (`render_queue_add`, `render_queue_remove`, in `motion.rs`).
//!
//! Renders run in this process with `fc_render::video` (the same code the app's render queue runs), live or offline,
//! on the board as it is when the call starts; they write files and change nothing on the board.

use super::{Desc, Tool, parse, to_json};
use crate::Server;
use fc_core::command::{Command, ItemCreate};
use fc_core::design_tree::NodeRef;
use fc_core::kinds::{FramePreview, frame_preview};
use fc_core::motion::markers::{RangeInput, RenderRange};
use fc_core::motion::output::{self, CompatibilityNote, ExportFormat};
use fc_core::motion::target;
use fc_core::{BoardId, BoardKind, Document, Id, ItemKind};
use fc_render::video::{self, Flow, Job, Written};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Instant;

/// Most ancestors `frame_send_to_draft` climbs looking for a Draft board (design spaces inside design spaces).
const MAX_ANCESTORS: usize = 32;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "composition_export",
            desc: Desc::Schema("Renders a composition to MP4, GIF, WebM (transparent), Lottie or PNG files."),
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
    /// The composition (its frame). Default: the board's only one.
    #[serde(default)]
    pub composition: Option<NodeRef>,
    /// `mp4`, `gif`, `png_sequence`, `webm`, `lottie`, one or several. Default: the composition's format (MP4
    /// unless changed).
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
}

#[derive(Serialize)]
struct Exported {
    composition: Id,
    name: String,
    /// The stretch rendered, in composition time.
    start_ms: f32,
    end_ms: f32,
    files: Vec<ExportedFile>,
    /// How long the render took.
    render_ms: u128,
}

#[derive(Serialize)]
struct ExportedFile {
    format: ExportFormat,
    path: String,
    frames: u32,
    width: u32,
    height: u32,
    /// Bytes on disk (for a PNG sequence, of its folder's frames).
    bytes: u64,
    /// Whether the file keeps transparency (PNG, WebM, Lottie).
    has_alpha: bool,
    /// What the format couldn't carry as Motion shows it; empty when nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    notes: Vec<CompatibilityNote>,
}

fn composition_export(server: &mut Server, args: Value) -> Result<Value, String> {
    let export = parse::<CompositionExport>(args)?;
    crate::fonts::register_board(server, export.board);
    let (doc, _) = server.board_doc(export.board)?;
    let frame = composition_frame(&doc, &export.composition)?;
    let composition = doc.timeline.composition(frame).ok_or(format!("frame {frame} has no composition"))?;
    let formats = export.formats.clone().unwrap_or_else(|| vec![composition.output.format]);
    let scale = export.scale.unwrap_or(composition.output.scale);
    let name = composition.name.clone();
    let range = match &export.range {
        Some(range) => range.resolve(composition)?,
        None => RenderRange::Whole,
    };
    let span = range.span(composition)?;
    let folder = output_folder(server, export.save_to.as_deref())?;
    let job = Job {
        doc,
        composition: frame,
        formats,
        scale,
        folder,
        assets: fc_core::project::assets_dir(server.root()),
        span: Some(span),
    };
    let started = Instant::now();
    let written = video::render(&job, |_, _| Flow::Continue)?;
    let files = written.iter().map(exported_file).collect();
    let render_ms = started.elapsed().as_millis();
    to_json(Exported { composition: frame, name, start_ms: span.start_ms, end_ms: span.end_ms, files, render_ms })
}

/// The frame of the composition `reference` names, or the board's only composition's.
fn composition_frame(doc: &Document, reference: &Option<NodeRef>) -> Result<Id, String> {
    match reference {
        Some(reference) => target::frame(doc, reference),
        None => match doc.timeline.compositions.as_slice() {
            [only] => Ok(only.frame),
            [] => Err("this board has no composition; start with composition_create".into()),
            _ => Err("this board has several compositions; say which in `composition`".into()),
        },
    }
}

fn output_folder(server: &Server, save_to: Option<&str>) -> Result<PathBuf, String> {
    let Some(path) = save_to else { return Ok(server.root().join(output::RENDERS_DIR)) };
    let path = crate::media::expand_tilde(path);
    if !path.is_absolute() {
        return Err("save_to must be an absolute folder".into());
    }
    Ok(path)
}

fn exported_file(written: &Written) -> ExportedFile {
    ExportedFile {
        format: written.format,
        path: written.path.display().to_string(),
        frames: written.frames,
        width: written.width,
        height: written.height,
        bytes: size_on_disk(&written.path),
        has_alpha: written.format.has_alpha(),
        notes: written.notes.clone(),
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

/// Renders the items of a board's render queue in order (Motion: Render in the render queue tab), each with its own
/// format, scale and range (the whole composition, the work area or between two markers; `render_queue_update`
/// changes it), into the project's `renders/` folder. An item whose composition or markers were deleted is
/// reported, not rendered. The queue stays as it is (remove items with `render_queue_remove`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RenderQueueRender {
    pub board: BoardId,
    /// Only these items. Default: every item.
    #[serde(default)]
    pub ids: Option<Vec<u64>>,
}

#[derive(Serialize)]
struct QueueRendered {
    items: Vec<QueueItemResult>,
}

#[derive(Serialize)]
struct QueueItemResult {
    id: u64,
    composition: Id,
    /// The stretch rendered, in composition time.
    #[serde(skip_serializing_if = "Option::is_none")]
    start_ms: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    end_ms: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<ExportedFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

fn render_queue_render(server: &mut Server, args: Value) -> Result<Value, String> {
    let render = parse::<RenderQueueRender>(args)?;
    crate::fonts::register_board(server, render.board);
    let (doc, _) = server.board_doc(render.board)?;
    let wanted = |id: u64| render.ids.as_ref().is_none_or(|ids| ids.contains(&id));
    let queue: Vec<_> = doc.timeline.render_queue.iter().filter(|item| wanted(item.id)).copied().collect();
    if queue.is_empty() {
        return Err("the render queue has nothing to render; add with render_queue_add".into());
    }
    let folder = server.root().join(output::RENDERS_DIR);
    let assets = fc_core::project::assets_dir(server.root());
    let mut items = Vec::new();
    for item in queue {
        let span = match doc.timeline.composition(item.composition) {
            Some(composition) => item.range.span(composition),
            None => Err("the composition is missing".to_owned()),
        };
        let job = Job {
            doc: doc.clone(),
            composition: item.composition,
            formats: vec![item.format],
            scale: item.scale,
            folder: folder.clone(),
            assets: assets.clone(),
            span: span.as_ref().ok().copied(),
        };
        let result = match &span {
            Ok(_) => video::render(&job, |_, _| Flow::Continue),
            Err(error) => Err(error.clone()),
        };
        let (file, error) = match result {
            Ok(written) => (written.first().map(exported_file), None),
            Err(error) => (None, Some(error)),
        };
        let (start_ms, end_ms) = match span {
            Ok(span) => (Some(span.start_ms), Some(span.end_ms)),
            Err(_) => (None, None),
        };
        items.push(QueueItemResult { id: item.id, composition: item.composition, start_ms, end_ms, file, error });
    }
    to_json(QueueRendered { items })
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
