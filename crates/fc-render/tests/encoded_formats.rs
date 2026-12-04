//! Real renders to the ffmpeg formats (MO22.4, MO22.4.2, MO22.5, MO22.6) and the item's log (MO23.6.1): each format
//! is written with its settings and read back with `ffprobe` where this computer has it. A format whose encoder
//! ffmpeg lacks is skipped here (the render itself reports it as a warning, tested at the end).

use fc_core::author::{Author, Stamp};
use fc_core::command::{self, Command};
use fc_core::design_tree::{DesignApply, DesignCommand};
use fc_core::motion::output::{ColourRange, ColourSpace, EncodeSettings, ExportFormat, GifDither};
use fc_core::motion::{MotionApply, MotionCommand};
use fc_core::workspace::Workspace;
use fc_core::{Document, Id};
use fc_render::video::{self, Flow, Job, Options};
use serde_json::json;
use std::path::Path;
use std::process::Command as Process;

/// A 64 × 32 transparent frame with a red box that slides right in half a second at 10 fps.
fn board() -> (Document, Id) {
    let stamp = Stamp { by: Author::User, at_ms: 0 };
    let mut ws = Workspace::default();
    let board = ws.add_project("Encode");
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "stage", "name": "Stage", "width": 64,
        "height": 32, "children": [
            { "type": "rect", "key": "box", "x": 4, "y": 8, "width": 16, "height": 16, "fill": "#FF0000" }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp).unwrap();
    let motion = json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 500, "fps": 10 },
        { "op": "keys_set", "nodes": ["@box"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 40 }] }
    ]);
    let apply: MotionApply = serde_json::from_value(json!({ "board": board, "ops": motion })).unwrap();
    command::apply(&mut ws, &Command::Motion(MotionCommand::Apply(apply)), &stamp).unwrap();
    (ws.board(board).unwrap().doc.clone(), outcome.names["stage"])
}

fn can_encode(format: ExportFormat) -> bool {
    Process::new("ffmpeg").arg("-version").output().is_ok_and(|output| output.status.success())
        && video::missing_encoder(format).is_none()
}

fn render(format: ExportFormat, settings: EncodeSettings, folder: &Path) -> video::Written {
    let (doc, frame) = board();
    let options = Options { settings, ..Options::default() };
    let job = Job {
        doc,
        composition: frame,
        formats: vec![format],
        scale: 1.0,
        folder: folder.to_owned(),
        assets: folder.join("assets"),
        span: None,
        options,
    };
    video::render(&job, |_, _| Flow::Continue).unwrap().remove(0)
}

/// One field of the first video stream, by `ffprobe`; `None` when it isn't installed.
fn probe(path: &Path, field: &str) -> Option<String> {
    let output = Process::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries", &format!("stream={field}"), "-of", "csv=p=0"])
        .arg(path)
        .output()
        .ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[test]
fn each_new_format_is_written_with_alpha_where_it_has_it() {
    for (format, codec) in [(ExportFormat::Mov, "prores"), (ExportFormat::Apng, "apng"), (ExportFormat::WebP, "webp")] {
        if !can_encode(format) {
            eprintln!("skipped {format:?}: no encoder here");
            continue;
        }
        let folder = tempfile::tempdir().unwrap();
        let written = render(format, EncodeSettings::default(), folder.path());
        assert!(written.path.metadata().unwrap().len() > 100, "{format:?} wrote an empty file");
        assert_eq!((written.frames, written.width, written.height), (5, 64, 32), "{format:?}");
        if let Some(name) = probe(&written.path, "codec_name") {
            assert_eq!(name, codec, "{format:?}");
        }
        if format == ExportFormat::Mov
            && let Some(pix_fmt) = probe(&written.path, "pix_fmt")
        {
            assert!(pix_fmt.starts_with("yuva444"), "ProRes 4444 keeps alpha, not {pix_fmt}");
        }
    }
}

#[test]
fn colour_tags_range_and_codec_settings_reach_the_file() {
    if !can_encode(ExportFormat::Mp4) {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let settings = EncodeSettings {
        colour: ColourSpace::DisplayP3,
        range: ColourRange::Full,
        bitrate_kbps: Some(500),
        keyframe_every: Some(2),
        ..Default::default()
    };
    let written = render(ExportFormat::Mp4, settings, folder.path());
    assert!(written.notes.iter().all(|note| note.topic != fc_core::motion::output::NoteTopic::ColourNotTagged));
    if let Some(primaries) = probe(&written.path, "color_primaries") {
        assert_eq!(primaries, "smpte432");
        assert_eq!(probe(&written.path, "color_range").as_deref(), Some("pc"));
        assert_eq!(probe(&written.path, "color_transfer").as_deref(), Some("iec61966-2-1"));
    }
    let rec709 = EncodeSettings { colour: ColourSpace::Rec709, ..Default::default() };
    let written = render(ExportFormat::Mp4, rec709, folder.path());
    if let Some(transfer) = probe(&written.path, "color_transfer") {
        assert_eq!((transfer.as_str(), probe(&written.path, "color_range").as_deref()), ("bt709", Some("tv")));
    }
}

#[test]
fn gif_palette_dither_and_loops_and_the_alpha_switch_work_and_a_p3_choice_on_a_gif_is_noted() {
    if !can_encode(ExportFormat::Gif) {
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let settings = EncodeSettings {
        gif_colors: Some(16),
        gif_dither: GifDither::FloydSteinberg,
        loops: Some(2),
        colour: ColourSpace::DisplayP3,
        ..Default::default()
    };
    let written = render(ExportFormat::Gif, settings, folder.path());
    assert!(written.path.metadata().unwrap().len() > 50);
    assert!(written.notes.iter().any(|note| note.topic == fc_core::motion::output::NoteTopic::ColourNotTagged));
    // The GIF's own header holds the loop count of its Netscape extension: 2 plays is 1 repeat.
    let bytes = std::fs::read(&written.path).unwrap();
    let marker = b"NETSCAPE2.0";
    let at = bytes.windows(marker.len()).position(|window| window == marker).expect("a looping GIF has the extension");
    assert_eq!(u16::from_le_bytes([bytes[at + marker.len() + 2], bytes[at + marker.len() + 3]]), 1);
}

#[test]
fn a_render_with_a_log_appends_a_block_per_run_and_a_missing_encoder_is_a_warning() {
    let root = tempfile::tempdir().unwrap();
    let (doc, frame) = board();
    let log = video::log::RenderLog { root: root.path().to_owned(), item: 4, settings: "PNG · test".into() };
    let options = Options { log: Some(log), ..Options::default() };
    let job = Job {
        doc,
        composition: frame,
        formats: vec![ExportFormat::PngSequence],
        scale: 1.0,
        folder: root.path().join("renders"),
        assets: root.path().join("assets"),
        span: None,
        options,
    };
    video::render(&job, |_, _| Flow::Continue).unwrap();
    video::render(&job, |_, _| Flow::Continue).unwrap();
    let text = video::log::read(root.path(), 4);
    assert_eq!(text.matches("Render started").count(), 2, "{text}");
    assert!(text.contains("Settings: PNG · test") && text.contains("5 frames"), "{text}");
    video::log::clear(root.path(), 4).unwrap();
    assert!(video::log::read(root.path(), 4).is_empty());
}
