//! Motion blur in a render (MO18.1): a PNG sequence of a fast box, drawn sharp and drawn with the switches on.

use fc_core::author::{Author, Stamp};
use fc_core::command::{self, Command};
use fc_core::design_tree::{DesignApply, DesignCommand};
use fc_core::motion::{MotionApply, MotionCommand};
use fc_core::workspace::Workspace;
use fc_core::{Document, Id};
use fc_render::video::{self, Flow, Job};
use resvg::tiny_skia::Pixmap;
use serde_json::json;
use std::path::Path;

/// A 200 × 100 white frame with a black 20 px box that flies 160 px right in one second, at 10 fps, and a second
/// box of the same kind that stays at the top.
fn board(blur_ops: serde_json::Value) -> (Document, Id) {
    let stamp = Stamp { by: Author::User, at_ms: 0 };
    let mut ws = Workspace::default();
    let board = ws.add_project("Blur");
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "stage", "name": "Stage", "width": 200,
        "height": 100, "fill": "#FFFFFF", "children": [
            { "type": "rect", "key": "ball", "x": 10, "y": 40, "width": 20, "height": 20, "fill": "#000000" },
            { "type": "rect", "key": "still", "x": 90, "y": 5, "width": 20, "height": 20, "fill": "#000000" }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp).unwrap();
    let mut motion = json!([
        { "op": "composition_create", "frame": "@stage", "duration_ms": 1000, "fps": 10 },
        { "op": "keys_set", "nodes": ["@ball"], "property": "x", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 160 }] }
    ]);
    motion.as_array_mut().unwrap().extend(blur_ops.as_array().unwrap().clone());
    let apply: MotionApply = serde_json::from_value(json!({ "board": board, "ops": motion })).unwrap();
    command::apply(&mut ws, &Command::Motion(MotionCommand::Apply(apply)), &stamp).unwrap();
    (ws.board(board).unwrap().doc.clone(), outcome.names["stage"])
}

/// Renders the composition as a PNG sequence into `folder` and returns the pictures' folder.
fn render(doc: Document, frame: Id, folder: &Path) -> std::path::PathBuf {
    let job = Job {
        doc,
        composition: frame,
        formats: vec![fc_core::motion::output::ExportFormat::PngSequence],
        scale: 1.0,
        folder: folder.to_owned(),
        assets: folder.join("assets"),
        span: None,
        options: video::Options::default(),
    };
    let written = video::render(&job, |_, _| Flow::Continue).unwrap();
    written[0].path.clone()
}

/// The red channel along the picture's row `y`.
fn row(folder: &Path, index: u32, y: u32) -> Vec<u8> {
    let pixmap = Pixmap::load_png(folder.join(format!("frame-{index:05}.png"))).unwrap();
    (0..pixmap.width()).map(|x| pixmap.pixel(x, y).unwrap().red()).collect()
}

fn grey_pixels(row: &[u8]) -> usize {
    row.iter().filter(|value| (20..=235).contains(*value)).count()
}

#[test]
fn a_blurred_frame_smears_the_fast_layer_and_leaves_the_others_and_the_sharp_render_alone() {
    let sharp_folder = tempfile::tempdir().unwrap();
    let (doc, frame) = board(json!([]));
    let sharp = render(doc, frame, sharp_folder.path());

    let blurred_folder = tempfile::tempdir().unwrap();
    let blur_ops = json!([
        { "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true },
        { "op": "composition_update", "has_motion_blur": true }
    ]);
    let (doc, frame) = board(blur_ops);
    let blurred = render(doc, frame, blurred_folder.path());

    // Frame 6 is at 500 ms: the box sits at x 90 to 110, and moves 0.16 px per ms.
    let (sharp_ball, blurred_ball) = (row(&sharp, 6, 50), row(&blurred, 6, 50));
    assert_eq!(grey_pixels(&sharp_ball), 0, "a sharp box has hard edges");
    assert!(grey_pixels(&blurred_ball) >= 4, "a blurred box has soft edges: {:?}", &blurred_ball[80..120]);
    let darkest = |row: &[u8]| row.iter().copied().min().unwrap();
    assert_eq!(darkest(&sharp_ball), 0);
    assert!(darkest(&blurred_ball) < 40, "the middle of the box stays dark");
    // The box that has no switch stays sharp in the blurred render, and is the same as in the sharp one.
    assert_eq!(row(&sharp, 6, 15), row(&blurred, 6, 15));
}

#[test]
fn a_blurred_render_without_the_composition_switch_is_the_sharp_one() {
    let sharp_folder = tempfile::tempdir().unwrap();
    let (doc, frame) = board(json!([]));
    let sharp = render(doc, frame, sharp_folder.path());
    let layer_only_folder = tempfile::tempdir().unwrap();
    let (doc, frame) = board(json!([{ "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true }]));
    let layer_only = render(doc, frame, layer_only_folder.path());
    assert_eq!(row(&sharp, 6, 50), row(&layer_only, 6, 50));
}

#[test]
fn a_queue_items_blur_choice_reaches_the_job_a_queue_render_runs() {
    use fc_core::motion::output::{ExportFormat, RenderItem};
    let blur_ops = json!([
        { "op": "layer_update", "nodes": ["@ball"], "has_motion_blur": true },
        { "op": "composition_update", "has_motion_blur": true }
    ]);
    let (doc, frame) = board(blur_ops);
    let item_render = |choice: Option<bool>| {
        let mut item = RenderItem::new(1, frame, ExportFormat::PngSequence, 1.0, Default::default());
        item.has_motion_blur = choice;
        let folder = tempfile::tempdir().unwrap();
        let mut job = Job::for_item(doc.clone(), &item, folder.path(), folder.path().join("assets")).unwrap();
        job.folder = folder.path().to_owned();
        let written = video::render(&job, |_, _| Flow::Continue).unwrap();
        row(&written[0].path, 6, 50)
    };
    assert_eq!(grey_pixels(&item_render(Some(false))), 0, "the item turns the blur off for its render");
    assert!(grey_pixels(&item_render(None)) >= 4, "an item without a choice follows the composition");
}
