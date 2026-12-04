//! A board of 300 notes, zoomed through the whole canvas: how many text layouts each frame makes. The zoom rules
//! (`richtext::zoom`) must not lay out more per frame than drawing each zoom step's own layout did: one layout per
//! note on screen when the zoom crosses a step, none in between, and one more per note when the zoom stops, to
//! sharpen it.

use super::show;
use crate::app::FrankApp;
use crate::richtext::cache;
use crate::richtext::zoom::SETTLE;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::{Command, ItemKind, command, v2};

const COLUMNS: usize = 20;
const ROWS: usize = 15;
const NOTES: usize = COLUMNS * ROWS;
/// Distance between two notes (world units): all 300 fit the screen below at the zoom of the sweep.
const PITCH: f32 = 260.0;
const SCREEN: egui::Vec2 = vec2(3000.0, 2000.0);
/// The zoom sweep: a short pinch over 30 frames, every note readable and on screen the whole time.
const ZOOM_FROM: f32 = 0.45;
const ZOOM_TO: f32 = 0.52;
const ZOOM_FRAMES: usize = 30;

fn note_text(index: usize) -> String {
    format!("Scene {index}: the **lighthouse** keeper hears something in the fog by the rocks, twice.")
}

fn board_of_notes() -> FrankApp {
    let dir = std::env::temp_dir().join(format!("fc-zoom-text-{}", std::process::id()));
    let mut app = FrankApp::new(Some(dir));
    let outcome = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Zoom".into() })).unwrap();
    app.open_board(outcome.boards[0]);
    let board = app.current;
    for index in 0..NOTES {
        let column = index % COLUMNS;
        let row = index / COLUMNS;
        let create = command::ItemCreate {
            board,
            kind: ItemKind::Note { text: note_text(index) },
            pos: Some(v2(column as f32 * PITCH, row as f32 * PITCH)),
            size: Some(v2(240.0, 120.0)),
            name: None,
            wall: None,
            index: None,
        };
        app.dispatch(Command::ItemCreate(create)).unwrap();
    }
    app
}

struct Run {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl Run {
    /// One frame at `zoom`, centred on the board. Returns the layouts the frame made.
    fn frame(&mut self, zoom: f32) -> u64 {
        let center = v2(COLUMNS as f32 * PITCH * 0.5, ROWS as f32 * PITCH * 0.5);
        self.app.canvas.cam.zoom = zoom;
        let rect = self.app.canvas.rect;
        self.app.canvas.cam.center_on(rect, center);
        self.app.canvas.fit_requested = false;
        self.app.canvas.startup_frames = 0;
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            time: Some(self.time_secs),
            ..Default::default()
        };
        let before = cache::shared(&self.ctx).lock().layouts_made();
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| show(app, ui));
        output.textures_delta.clear();
        cache::shared(&self.ctx).lock().layouts_made() - before
    }

    /// Frames at `zoom` until it has settled and every note is sharp. Returns the layouts they made.
    fn rest(&mut self, zoom: f32) -> u64 {
        let frames = (SETTLE.as_secs_f64() * 60.0).ceil() as usize + 3;
        (0..frames).map(|_| self.frame(zoom)).sum()
    }
}

#[test]
fn zooming_a_board_of_300_notes_lays_out_each_note_once_per_zoom_step_and_once_more_when_it_stops() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let mut run = Run { ctx, app: board_of_notes(), time_secs: 0.0 };
    // Measure every note and settle at the starting zoom.
    for _ in 0..4 {
        run.frame(ZOOM_FROM);
    }
    run.rest(ZOOM_FROM);
    assert_eq!(run.frame(ZOOM_FROM), 0, "a board at rest lays nothing out");

    let mut per_frame = Vec::with_capacity(ZOOM_FRAMES);
    let mut steps_crossed = 0;
    let mut previous_step = cache::scale_step(ZOOM_FROM);
    for frame in 1..=ZOOM_FRAMES {
        let zoom = ZOOM_FROM + (ZOOM_TO - ZOOM_FROM) * frame as f32 / ZOOM_FRAMES as f32;
        let step = cache::scale_step(zoom);
        if step != previous_step || frame == 1 {
            steps_crossed += 1;
        }
        previous_step = step;
        per_frame.push(run.frame(zoom));
    }
    let worst = per_frame.iter().copied().max().unwrap_or(0);
    let total: u64 = per_frame.iter().sum();
    println!("zooming 300 notes: {total} layouts in {ZOOM_FRAMES} frames, {steps_crossed} steps, worst frame {worst}");
    assert!(worst <= NOTES as u64, "never more than one layout per note in a frame: {worst}");
    let per_step = NOTES as u64 * steps_crossed;
    assert!(total <= per_step, "one layout per note per zoom step: {total} for {steps_crossed} steps");
    let sharpening = run.rest(ZOOM_TO);
    println!("stopping at {ZOOM_TO}: {sharpening} layouts");
    assert_eq!(sharpening, NOTES as u64, "each note is laid out once at the zoom it stopped at");
    assert_eq!(run.frame(ZOOM_TO), 0);
}
