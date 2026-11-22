//! Frame time of a board with 300 rich notes (the A16 brief, code-style §6.7). Ignored by default; run with
//! `cargo test -p fc-app rich_bench -- --ignored --nocapture` (add `--release` for the numbers users get).

use super::show;
use crate::app::FrankApp;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::{Command, ItemKind, command, v2};
use std::time::{Duration, Instant};

const COLUMNS: usize = 20;
const ROWS: usize = 15;
/// Distance between two notes (world units).
const PITCH: f32 = 300.0;
const FRAMES: usize = 60;
const WARM_UP_FRAMES: usize = 5;

/// A note that uses most of the dialect: heading, marks, a list, a checklist, a link, a callout.
fn sample_note(index: usize) -> String {
    format!(
        "## Scene {index}\nThe **lighthouse** keeper hears *something* in the ~~fog~~ ==rocks==.\n\
         - Cold teal for the sea\n- Rust orange for the lamp\n- [ ] Find a reference\n- [x] Pick the palette\n\
         ! See [the board](fc://board/1) before shooting\n"
    )
}

fn board_of_rich_notes() -> FrankApp {
    let dir = std::env::temp_dir().join(format!("fc-rich-bench-{}", std::process::id()));
    let mut app = FrankApp::new(Some(dir));
    let outcome = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Bench".into() })).unwrap();
    app.open_board(outcome.boards[0]);
    let board = app.current;
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let index = row * COLUMNS + column;
            let create = command::ItemCreate {
                board,
                kind: ItemKind::Note { text: sample_note(index) },
                pos: Some(v2(column as f32 * PITCH, row as f32 * PITCH)),
                size: Some(v2(240.0, 200.0)),
                name: None,
                wall: None,
                index: None,
            };
            app.dispatch(Command::ItemCreate(create)).unwrap();
        }
    }
    app
}

/// Median and worst frame time of `FRAMES` frames, each after `before_frame` changes the view.
fn measure(ctx: &egui::Context, app: &mut FrankApp, mut before_frame: impl FnMut(&mut FrankApp, usize)) -> (Duration, Duration) {
    let mut times = Vec::with_capacity(FRAMES);
    for frame in 0..WARM_UP_FRAMES + FRAMES {
        before_frame(app, frame);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
            time: Some(frame as f64 / 60.0),
            ..Default::default()
        };
        let start = Instant::now();
        let mut output = ctx.run_ui(input, |ui| show(app, ui));
        let elapsed = start.elapsed();
        output.textures_delta.clear();
        if frame >= WARM_UP_FRAMES {
            times.push(elapsed);
        }
    }
    times.sort();
    (times[times.len() / 2], times[times.len() - 1])
}

#[test]
#[ignore = "measurement, not a check: run by hand"]
fn rich_bench_300_notes() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let mut app = board_of_rich_notes();
    let world_center = v2(COLUMNS as f32 * PITCH * 0.5, ROWS as f32 * PITCH * 0.5);
    let center = |app: &mut FrankApp, zoom: f32| {
        app.canvas.cam.zoom = zoom;
        let rect = app.canvas.rect;
        app.canvas.cam.center_on(rect, world_center);
        app.canvas.fit_requested = false;
        app.canvas.startup_frames = 0;
    };
    let at_100 = measure(&ctx, &mut app, |app, _| center(app, 1.0));
    let at_50 = measure(&ctx, &mut app, |app, _| center(app, 0.5));
    let fit = measure(&ctx, &mut app, |app, _| center(app, 0.18));
    // A zoom animation: every frame a new zoom, so the cache lays out again whenever the zoom step changes.
    let zooming = measure(&ctx, &mut app, |app, frame| center(app, 0.5 + frame as f32 * 0.01));
    println!("300 rich notes, median / worst frame:");
    println!("  100 %  (about 20 notes on screen): {:?} / {:?}", at_100.0, at_100.1);
    println!("   50 %  (about 70 notes):           {:?} / {:?}", at_50.0, at_50.1);
    println!("   18 %  (all 300, bars):            {:?} / {:?}", fit.0, fit.1);
    println!("  zooming 50 → 115 %:                {:?} / {:?}", zooming.0, zooming.1);
}
