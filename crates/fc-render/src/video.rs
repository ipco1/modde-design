//! A composition rendered to files (spec MO22, MO23.5): MP4 (H.264), GIF, WebM (VP9 with an alpha channel) and
//! PNG sequence, from the same frames the viewer draws (`fc_core::motion::pose_cache`) through the SVG export and
//! [`crate::raster`]; and Lottie, which [`crate::lottie`] writes from the same poses.
//!
//! [`render`] draws every frame once and hands it to each output: one `ffmpeg` process per video format (the copy
//! the release bundles, `fc_core::bundled::program`), fed raw RGBA on its stdin, and PNG files for a sequence. It
//! works on a copy of the board taken when the render starts, so the user keeps editing meanwhile (MO23.5), and it
//! blocks: callers run it on a worker thread. `on_frame` reports progress and may stop the render; a stopped or
//! failed render deletes what it had written.
//!
//! **Transparency (MO22.6).** Where the composition has no background and nothing is drawn, PNG, WebM and Lottie
//! stay transparent; MP4 and GIF show white there. Each written file carries the compatibility notes of its format
//! (`fc_core::motion::output::compatibility`, MO22.4.1).

mod plan;

use crate::blur::Accumulator;
use crate::raster;
use fc_core::motion::blur::BlurSample;
use fc_core::motion::composition::{Composition, Repeat};
use fc_core::motion::markers::{self, TimeSpan};
use fc_core::motion::output::{self, CompatibilityNote, ExportFormat, FixedSize, Overwrite, Quality, RenderItem};
use fc_core::motion::pose_cache::PosedBoard;
use fc_core::{Document, Id, Rgba};
use resvg::tiny_skia;
use std::cell::RefCell;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};

/// Most frames one render draws (ten minutes at 60 fps): a cap so a long composition at a high frame rate can't
/// keep a worker busy for hours.
pub const MAX_FRAMES: u32 = 36_000;
/// A GIF plays at most this many frames per second: GIF delays are hundredths of a second and browsers slow
/// anything faster than 50 fps down to 10.
pub const GIF_MAX_FPS: f32 = 30.0;
/// What shows under a video where the composition is transparent and has no background (MP4 and GIF have no alpha).
const VIDEO_BACKDROP: Rgba = Rgba::rgb(255, 255, 255);
/// WebM quality: VP9's constant quality (0 best, 63 worst). 30 keeps flat UI colours clean at a few hundred KB for
/// a two-second screen.
const WEBM_QUALITY: &str = "30";

/// What to render.
#[derive(Clone, Debug)]
pub struct Job {
    /// The board, copied when the render was asked for.
    pub doc: Document,
    /// The composition (`Composition::id`; a frame's id names its default composition).
    pub composition: Id,
    pub formats: Vec<ExportFormat>,
    /// × the frame's size (`output::MIN_SCALE`–`MAX_SCALE`).
    pub scale: f32,
    /// Where the files go (the project's `renders/`, or a folder an agent named).
    pub folder: PathBuf,
    /// The project's `assets/`, for the images the frame shows.
    pub assets: PathBuf,
    /// The stretch to render (a queue item's or an export's range, MO23.2); `None`: the whole composition.
    pub span: Option<TimeSpan>,
    /// How the files are encoded, sized and named (MO22.3, MO23.2, MO23.3).
    pub options: Options,
}

/// What a queue item changes about its files. `Default` is what a render always did: best quality, the frame
/// times its scale, named after the composition, replacing a file that exists.
#[derive(Clone, Debug)]
pub struct Options {
    pub quality: Quality,
    /// An exact size that fits or crops the frame, instead of `Job::scale`.
    pub fixed_size: Option<FixedSize>,
    /// The file name template (`fc_core::motion::output::expand_template`); `None`: the composition's name.
    pub name: Option<String>,
    /// What to do when a file exists.
    pub overwrite: Overwrite,
}

impl Default for Options {
    fn default() -> Self {
        Options { quality: Quality::Best, fixed_size: None, name: None, overwrite: Overwrite::Replace }
    }
}

impl Job {
    /// The render a queue item asks for on `doc` (a copy of the board): its modules, range, frame rate, size,
    /// quality, folder (inside `project_root`), name, overwrite rule and motion blur choice. Fails when its composition is gone or its
    /// range doesn't resolve (a deleted marker, no work area).
    pub fn for_item(mut doc: Document, item: &RenderItem, project_root: &Path, assets: PathBuf) -> Result<Job, String> {
        // The item's own motion blur choice goes onto this copy of the board only (MO23.2).
        item.apply_motion_blur_choice(&mut doc);
        let composition = doc.timeline.composition_by_id(item.composition).ok_or("the composition is missing")?;
        let span = item.range.span(composition)?;
        if let Some(fps) = item.fps {
            let compositions = &mut doc.timeline.compositions;
            let found = compositions.iter().position(|each| each.id == Some(item.composition));
            let index = found.or_else(|| compositions.iter().position(|each| each.frame == item.composition));
            if let Some(index) = index {
                compositions[index].fps = output::check_fps(fps)?;
            }
        }
        Ok(Job {
            doc,
            composition: item.composition,
            formats: item.formats(),
            scale: item.scale,
            folder: project_root.join(item.folder_or_default()),
            assets,
            span: Some(span),
            options: Options {
                quality: item.quality,
                fixed_size: item.fixed_size,
                name: item.name.clone(),
                overwrite: item.overwrite,
            },
        })
    }
}

/// A file a render wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub format: ExportFormat,
    /// The file, or the folder of a PNG sequence.
    pub path: PathBuf,
    pub frames: u32,
    pub width: u32,
    pub height: u32,
    /// What the format couldn't carry (MO22.4.1).
    pub notes: Vec<CompatibilityNote>,
    /// The file existed and the overwrite rule said to keep it: nothing was written (`frames` is 0).
    pub is_skipped: bool,
}

/// Whether the render goes on after a frame (`on_frame` decides).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Stop,
}

/// The composition times a render of the whole composition draws at `fps` (see `markers::frame_times`).
pub fn frame_times(composition: &Composition, fps: f32) -> Vec<f32> {
    markers::frame_times(composition, TimeSpan { start_ms: 0.0, end_ms: composition.duration_ms }, fps)
}

/// Renders `job`, calling `on_frame(done, total)` after each frame. Returns the files written.
pub fn render(job: &Job, mut on_frame: impl FnMut(u32, u32) -> Flow) -> Result<Vec<Written>, String> {
    let composition = job.doc.timeline.composition_by_id(job.composition).ok_or("the composition is missing")?.clone();
    let frame = job.doc.item(composition.frame).ok_or("the composition's frame is gone")?;
    output::check_scale(job.scale)?;
    if job.formats.is_empty() {
        return Err("pick at least one format".into());
    }
    let span = job.span.unwrap_or(TimeSpan { start_ms: 0.0, end_ms: composition.duration_ms });
    let times = markers::frame_times(&composition, span, composition.fps);
    let total = u32::try_from(times.len()).unwrap_or(u32::MAX);
    if total > MAX_FRAMES {
        return Err(format!("a render draws at most {MAX_FRAMES} frames; this one needs {total}"));
    }
    std::fs::create_dir_all(&job.folder).map_err(|error| format!("can't create {}: {error}", job.folder.display()))?;
    let area = frame.transform.aabb();
    let size = area.max - area.min;
    let modules = planned_modules(job, &composition, size)?;
    // A file the rule keeps is reported, not drawn.
    let mut written: Vec<Written> = modules.iter().filter(|module| module.is_skipped).map(skipped).collect();
    let mut lottie = None;
    if let Some(module) = modules.iter().find(|module| !module.is_skipped && module.format == ExportFormat::Lottie) {
        lottie = Some(write_lottie(job, &composition, size, module)?);
    }
    let mut outputs = Vec::new();
    let drawn = modules.iter().filter(|module| !module.is_skipped && module.format != ExportFormat::Lottie);
    for module in drawn {
        match Output::start(module, &composition, job.options.quality) {
            Ok(started) => outputs.push(started),
            Err(error) => {
                outputs.into_iter().for_each(Output::discard);
                if let Some(lottie) = &lottie {
                    let _ = std::fs::remove_file(&lottie.path);
                }
                return Err(error);
            }
        }
    }
    if outputs.is_empty() {
        on_frame(1, 1);
        written.extend(lottie);
        written.sort_by_key(|file| job.formats.iter().position(|format| *format == file.format));
        return Ok(written);
    }
    let result = draw_frames(job, &composition, &times, &mut outputs, &mut on_frame);
    let finished: Result<Vec<Written>, String> = match result {
        Ok(Flow::Continue) => outputs.into_iter().map(Output::finish).collect(),
        Ok(Flow::Stop) => {
            outputs.into_iter().for_each(Output::discard);
            Err("stopped".into())
        }
        Err(error) => {
            outputs.into_iter().for_each(Output::discard);
            Err(error)
        }
    };
    let drawn_files = match finished {
        Ok(files) => files,
        Err(error) => {
            if let Some(lottie) = &lottie {
                // A file this render wrote; a failed render leaves nothing behind.
                let _ = std::fs::remove_file(&lottie.path);
            }
            return Err(error);
        }
    };
    written.extend(drawn_files);
    for file in written.iter_mut().filter(|file| !file.is_skipped && file.format != ExportFormat::Lottie) {
        file.notes = output::compatibility(&job.doc, &composition, file.format);
    }
    // In the order the formats were asked for.
    written.extend(lottie);
    written.sort_by_key(|file| job.formats.iter().position(|format| *format == file.format));
    Ok(written)
}

/// The modules `job` writes, named and with the overwrite rule applied (`Ask` refuses when a file exists).
fn planned_modules(job: &Job, composition: &Composition, size: fc_core::V2) -> Result<Vec<plan::Planned>, String> {
    let planned = plan::plan(job, composition, size, &today());
    plan::resolve(planned, job.options.overwrite)
}

/// The files `job` would write that already exist: what the queue asks about before a render whose rule is `Ask`.
pub fn existing_files(job: &Job) -> Result<Vec<PathBuf>, String> {
    let composition = job.doc.timeline.composition_by_id(job.composition).ok_or("the composition is missing")?;
    let frame = job.doc.item(composition.frame).ok_or("the composition's frame is gone")?;
    let area = frame.transform.aabb();
    Ok(plan::existing(&plan::plan(job, composition, area.max - area.min, &today())))
}

/// What a module the rule kept reports.
fn skipped(module: &plan::Planned) -> Written {
    Written {
        format: module.format,
        path: module.path.clone(),
        frames: 0,
        width: module.width,
        height: module.height,
        notes: Vec::new(),
        is_skipped: true,
    }
}

/// Today's date (UTC) for the `{date}` in name templates.
fn today() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    output::civil_date(seconds)
}

/// Writes the Lottie file of `job` (its pictures are drawn here, before any frame).
fn write_lottie(job: &Job, composition: &Composition, size: fc_core::V2, module: &plan::Planned) -> Result<Written, String> {
    let path = module.path.clone();
    let export = crate::lottie::write_range(&job.doc, job.composition, job.span, job.scale, &job.assets, &path)?;
    let (width, height) = output::pixel_size(size.x, size.y, job.scale, ExportFormat::Lottie);
    let mut notes = output::compatibility(&job.doc, composition, ExportFormat::Lottie);
    // The export knows of pictures that couldn't be drawn; the check before it can't.
    for note in export.notes {
        if !notes.contains(&note) {
            notes.push(note);
        }
    }
    Ok(Written { format: ExportFormat::Lottie, path, frames: export.frame_count, width, height, notes, is_skipped: false })
}

fn draw_frames(
    job: &Job,
    composition: &Composition,
    times: &[f32],
    outputs: &mut [Output],
    on_frame: &mut impl FnMut(u32, u32) -> Flow,
) -> Result<Flow, String> {
    let mut posed = PosedBoard::default();
    let framing = fc_core::export::svg::Framing {
        area: job.doc.item(composition.frame).map(|frame| frame.transform.aabb()),
        background: composition.background,
        mattes: fc_core::motion::evaluate::mattes(&job.doc, composition),
    };
    // The same images show in every frame; each file is read once per render.
    let asset_cache: RefCell<HashMap<String, Option<Vec<u8>>>> = RefCell::new(HashMap::new());
    let read_asset = |id: &str| -> Option<Vec<u8>> {
        let mut cache = asset_cache.borrow_mut();
        let bytes = cache
            .entry(id.to_owned())
            .or_insert_with(|| std::fs::read(fc_core::assets::asset_path(&job.assets, id)).ok());
        bytes.clone()
    };
    let total = u32::try_from(times.len()).unwrap_or(u32::MAX);
    let blur_offsets = crate::blur::offsets(&job.doc, composition);
    for (index, &time_ms) in times.iter().enumerate() {
        let samples = match &blur_offsets {
            Some(offsets) => posed.blur_samples(&job.doc, 0, composition, time_ms, offsets),
            None => Vec::new(),
        };
        if samples.len() > 1 {
            draw_blurred_frame(job, composition, &mut posed, &framing, &read_asset, &samples, time_ms, outputs, index)?;
        } else {
            // One sample: nothing moved in the shutter (or blur is off), so the frame is drawn once at that instant.
            let offset_ms = samples.first().map_or(0.0, |sample| sample.offset_ms);
            posed.pose_sampled_at(&job.doc, 0, composition, time_ms, offset_ms);
            let export = fc_core::export::svg::export_framed(&posed.doc, &[composition.frame], &read_asset, framing.clone())
                .map_err(|error| error.to_string())?;
            let pictures = draw_pictures(&export, job.options.fixed_size, outputs)?;
            for output in outputs.iter_mut() {
                output.write(picture_of(&pictures, output), index)?;
            }
        }
        let done = u32::try_from(index + 1).unwrap_or(u32::MAX);
        if on_frame(done, total) == Flow::Stop {
            return Ok(Flow::Stop);
        }
    }
    Ok(Flow::Continue)
}

/// One frame drawn at each of `samples` and averaged (`blur.rs`), written to every output.
#[expect(clippy::too_many_arguments, reason = "one frame's inputs; a struct would only rename the same values")]
fn draw_blurred_frame(
    job: &Job,
    composition: &Composition,
    posed: &mut PosedBoard,
    framing: &fc_core::export::svg::Framing,
    read_asset: &dyn Fn(&str) -> Option<Vec<u8>>,
    samples: &[BlurSample],
    time_ms: f32,
    outputs: &mut [Output],
    index: usize,
) -> Result<(), String> {
    let mut sums: Vec<Accumulator> =
        outputs.iter().map(|output| Accumulator::new(output.written.width, output.written.height)).collect();
    for sample in samples {
        posed.pose_sampled_at(&job.doc, 0, composition, time_ms, sample.offset_ms);
        let export = fc_core::export::svg::export_framed(&posed.doc, &[composition.frame], read_asset, framing.clone())
            .map_err(|error| error.to_string())?;
        let pictures = draw_pictures(&export, job.options.fixed_size, outputs)?;
        for (output, sum) in outputs.iter().zip(&mut sums) {
            sum.add(picture_of(&pictures, output), sample.weight)?;
        }
    }
    for (output, sum) in outputs.iter_mut().zip(sums) {
        output.write(&sum.finish(), index)?;
    }
    Ok(())
}

/// One drawing of a frame for each distinct output size, `(width, height)` first.
type Pictures = Vec<((u32, u32), tiny_skia::Pixmap)>;

/// A picture of `export` for each distinct output size, at that size, as a fixed size asks (`None`: the frame
/// stretched). Modules of the same size share one drawing; find it with [`picture_of`].
fn draw_pictures(
    export: &fc_core::export::svg::SvgExport,
    fixed_size: Option<FixedSize>,
    outputs: &[Output],
) -> Result<Pictures, String> {
    let mut drawn: Pictures = Vec::new();
    for output in outputs {
        let pixels = (output.written.width, output.written.height);
        if drawn.iter().any(|(size, _)| *size == pixels) {
            continue;
        }
        let pixmap = match fixed_size {
            Some(fixed) => raster::pixels_fixed(&export.svg, export.size, pixels, fixed.mode)?,
            None => raster::pixels(&export.svg, export.size, pixels.0, pixels.1)?,
        };
        drawn.push((pixels, pixmap));
    }
    Ok(drawn)
}

/// The picture [`draw_pictures`] made for `output`'s size.
fn picture_of<'a>(pictures: &'a Pictures, output: &Output) -> &'a tiny_skia::Pixmap {
    let pixels = (output.written.width, output.written.height);
    pictures.iter().find(|(size, _)| *size == pixels).map(|(_, pixmap)| pixmap).expect("drawn for every output size")
}

/// One file being written.
struct Output {
    written: Written,
    sink: Sink,
    backdrop: Rgba,
}

enum Sink {
    /// An `ffmpeg` reading raw RGBA frames, and the thread collecting what it says on stderr.
    Ffmpeg { child: Child, stdin: Option<ChildStdin>, errors: std::thread::JoinHandle<String> },
    /// PNG files in a folder.
    Pngs,
}

impl Output {
    fn start(module: &plan::Planned, composition: &Composition, quality: Quality) -> Result<Output, String> {
        let written = Written {
            format: module.format,
            path: module.path.clone(),
            frames: 0,
            width: module.width,
            height: module.height,
            notes: Vec::new(),
            is_skipped: false,
        };
        let backdrop = composition.background.unwrap_or(VIDEO_BACKDROP);
        let sink = match module.format {
            ExportFormat::PngSequence => {
                if written.path.exists() {
                    std::fs::remove_dir_all(&written.path)
                        .map_err(|error| format!("can't replace {}: {error}", written.path.display()))?;
                }
                std::fs::create_dir_all(&written.path)
                    .map_err(|error| format!("can't create {}: {error}", written.path.display()))?;
                Sink::Pngs
            }
            ExportFormat::Mp4 | ExportFormat::Gif | ExportFormat::WebM => {
                start_ffmpeg(module.format, composition, &written, quality)?
            }
            ExportFormat::Lottie => {
                return Err("a Lottie file is written by fc_render::lottie, not frame by frame".into());
            }
        };
        Ok(Output { written, sink, backdrop })
    }

    fn write(&mut self, pixmap: &tiny_skia::Pixmap, index: usize) -> Result<(), String> {
        self.written.frames += 1;
        match &mut self.sink {
            Sink::Pngs => {
                let file = self.written.path.join(format!("frame-{:05}.png", index + 1));
                pixmap.save_png(&file).map_err(|error| format!("can't write {}: {error}", file.display()))
            }
            Sink::Ffmpeg { stdin, .. } => {
                let Some(stdin) = stdin.as_mut() else { return Err("ffmpeg stopped".into()) };
                let has_alpha = self.written.format.has_alpha();
                let frame = if has_alpha { straight(pixmap) } else { flatten(pixmap, self.backdrop) };
                stdin.write_all(&frame).map_err(|error| format!("ffmpeg stopped taking frames: {error}"))
            }
        }
    }

    /// Closes the file and checks ffmpeg finished well.
    fn finish(self) -> Result<Written, String> {
        let Output { written, sink, .. } = self;
        let Sink::Ffmpeg { mut child, stdin, errors } = sink else { return Ok(written) };
        drop(stdin);
        let status = child.wait().map_err(|error| format!("ffmpeg didn't finish: {error}"))?;
        let said = errors.join().unwrap_or_default();
        if !status.success() {
            let _ = std::fs::remove_file(&written.path);
            return Err(format!("ffmpeg failed on {}: {}", written.path.display(), said.trim()));
        }
        Ok(written)
    }

    /// Stops and deletes what this output wrote.
    fn discard(self) {
        match self.sink {
            Sink::Ffmpeg { mut child, stdin, errors } => {
                drop(stdin);
                // Killing an ffmpeg that already exited fails, which is what we want anyway.
                let _ = child.kill();
                let _ = child.wait();
                let _ = errors.join();
                let _ = std::fs::remove_file(&self.written.path);
            }
            Sink::Pngs => {
                // A folder this render made; nothing else is in it.
                let _ = std::fs::remove_dir_all(&self.written.path);
            }
        }
    }
}

/// Starts `ffmpeg` writing `written.path` from raw RGBA frames of `written`'s size at the composition's fps.
fn start_ffmpeg(
    format: ExportFormat,
    composition: &Composition,
    written: &Written,
    quality: Quality,
) -> Result<Sink, String> {
    let size = format!("{}x{}", written.width, written.height);
    let fps = format!("{}", composition.fps);
    let mut command = Command::new(fc_core::bundled::program("ffmpeg"));
    command.args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &size, "-framerate", &fps]);
    command.args(["-i", "-"]);
    match format {
        ExportFormat::Mp4 => {
            let (crf, preset) = match quality {
                Quality::Best => ("18", "medium"),
                Quality::Good => ("23", "medium"),
                Quality::Draft => ("30", "veryfast"),
            };
            command.args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", crf, "-preset", preset]);
            command.args(["-movflags", "+faststart"]);
        }
        ExportFormat::Gif => {
            let gif_fps = composition.fps.min(GIF_MAX_FPS);
            let (palette, dither) = match quality {
                Quality::Best => ("stats_mode=diff", "dither=bayer:bayer_scale=4"),
                Quality::Good => ("stats_mode=diff:max_colors=192", "dither=bayer:bayer_scale=5"),
                Quality::Draft => ("stats_mode=single:max_colors=64", "dither=none"),
            };
            let filter = format!(
                "fps={gif_fps},split[frames][again];[again]palettegen={palette}[palette];\
                 [frames][palette]paletteuse={dither}"
            );
            let repeat = if composition.repeat == Repeat::Once { "-1" } else { "0" };
            command.args(["-vf", &filter, "-loop", repeat]);
        }
        ExportFormat::WebM => {
            // yuva420p keeps the alpha channel (the WebM's `alpha_mode` tag); row-mt and cpu-used 4 keep a dev
            // build's render near the MP4's time.
            let (crf, speed) = match quality {
                Quality::Best => (WEBM_QUALITY, "4"),
                Quality::Good => ("36", "4"),
                Quality::Draft => ("45", "8"),
            };
            command.args(["-c:v", "libvpx-vp9", "-pix_fmt", "yuva420p", "-b:v", "0", "-crf", crf]);
            command.args(["-deadline", "good", "-cpu-used", speed, "-row-mt", "1"]);
        }
        ExportFormat::PngSequence | ExportFormat::Lottie => return Err(format!("{} needs no ffmpeg", format.label())),
    }
    command.arg(&written.path);
    command.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| format!("can't start ffmpeg ({error}); is it installed?"))?;
    let stdin = child.stdin.take();
    let mut stderr = child.stderr.take();
    let errors = std::thread::spawn(move || {
        let mut said = String::new();
        if let Some(stderr) = stderr.as_mut() {
            // What ffmpeg says only explains a failure; an unreadable pipe leaves it empty.
            let _ = stderr.read_to_string(&mut said);
        }
        said
    });
    Ok(Sink::Ffmpeg { child, stdin, errors })
}

/// The frame as straight (not premultiplied) RGBA, as ffmpeg reads `rgba`: for formats that keep transparency.
fn straight(pixmap: &tiny_skia::Pixmap) -> Vec<u8> {
    let mut frame = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.pixels() {
        let color = pixel.demultiply();
        frame.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    frame
}

/// The frame as straight RGBA over `backdrop`, opaque: MP4 and GIF have no transparency.
fn flatten(pixmap: &tiny_skia::Pixmap, backdrop: Rgba) -> Vec<u8> {
    let [red, green, blue, _] = backdrop.0;
    let mut frame = Vec::with_capacity(pixmap.data().len());
    for pixel in pixmap.pixels() {
        // Premultiplied: colour + backdrop × (1 − alpha).
        let rest = 255 - u16::from(pixel.alpha());
        let over = |channel: u8, under: u8| (u16::from(channel) + (u16::from(under) * rest + 127) / 255).min(255) as u8;
        frame.extend_from_slice(&[over(pixel.red(), red), over(pixel.green(), green), over(pixel.blue(), blue), 255]);
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::motion::composition::Composition;

    #[test]
    fn a_loop_draws_one_frame_per_step_and_a_single_play_ends_on_the_last_instant() {
        let mut composition = Composition::new(1, "Card".into());
        composition.duration_ms = 1_000.0;
        let looped = frame_times(&composition, 30.0);
        assert_eq!(looped.len(), 30);
        assert!(looped.last().is_some_and(|last| *last < 1_000.0));
        composition.repeat = Repeat::Once;
        let once = frame_times(&composition, 30.0);
        assert_eq!((once.len(), once.last().copied()), (31, Some(1_000.0)));
        composition.repeat = Repeat::PingPong;
        let ping_pong = frame_times(&composition, 30.0);
        assert_eq!(ping_pong.len(), 30 + 1 + 28, "there and back without repeating either end");
    }

    #[test]
    fn a_transparent_format_gets_straight_alpha_from_premultiplied_pixels() {
        let mut pixmap = tiny_skia::Pixmap::new(2, 1).unwrap();
        pixmap.pixels_mut()[1] = tiny_skia::PremultipliedColorU8::from_rgba(100, 0, 0, 128).unwrap();
        let frame = straight(&pixmap);
        assert_eq!(&frame[..4], &[0, 0, 0, 0], "nothing drawn stays transparent");
        assert_eq!(frame[7], 128);
        assert!((frame[4] as i32 - 199).abs() <= 1, "red un-premultiplied: {}", frame[4]);
    }

    #[test]
    fn transparent_pixels_take_the_backdrop_and_opaque_ones_stay() {
        let mut pixmap = tiny_skia::Pixmap::new(2, 1).unwrap();
        pixmap.pixels_mut()[1] = tiny_skia::PremultipliedColorU8::from_rgba(10, 20, 30, 255).unwrap();
        let frame = flatten(&pixmap, Rgba::rgb(255, 0, 0));
        assert_eq!(frame, vec![255, 0, 0, 255, 10, 20, 30, 255]);
    }
}
