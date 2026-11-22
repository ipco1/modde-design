//! Frame-time measurement of the canvas on a heavy board (code-style §6.7). Ignored by default; run with
//! `cargo test -p fc-app --release canvas::bench -- --ignored --nocapture` (or without `--release` to compare
//! debug builds). Media is left out: it decodes on workers and its cost is the media cache's, not the canvas's.

use super::show;
use crate::app::FrankApp;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::{Command, ItemKind, command, v2};
use std::time::{Duration, Instant};

/// Cards on the bench board: a 40 × 30 grid of notes and rectangles, plus walls with stacked notes.
const COLUMNS: usize = 40;
const ROWS: usize = 30;
const WALLS: usize = 20;
const CARDS_PER_WALL: usize = 8;
/// Distance between two grid cards (world units).
const PITCH: f32 = 320.0;
/// Frames measured per scenario, after a few warm-up frames.
const FRAMES: usize = 120;
const WARM_UP_FRAMES: usize = 10;

fn heavy_board() -> FrankApp {
    let dir = std::env::temp_dir().join(format!("fc-canvas-bench-{}", std::process::id()));
    let mut app = FrankApp::new(Some(dir));
    let outcome = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Bench".into() })).unwrap();
    app.open_board(outcome.boards[0]);
    let board = app.current;
    let create = |kind: ItemKind, x: f32, y: f32, wall: Option<fc_core::Id>| {
        Command::ItemCreate(command::ItemCreate {
            board,
            kind,
            pos: Some(v2(x, y)),
            size: Some(v2(220.0, 140.0)),
            name: None,
            wall,
            index: None,
        })
    };
    for row in 0..ROWS {
        for column in 0..COLUMNS {
            let (x, y) = (column as f32 * PITCH, row as f32 * PITCH);
            let kind = if (row + column) % 2 == 0 {
                ItemKind::Note { text: format!("Note {row}·{column}: a few words of mood board text") }
            } else {
                ItemKind::Rect { radius: 8.0 }
            };
            app.dispatch(create(kind, x, y, None)).unwrap();
        }
    }
    for wall_index in 0..WALLS {
        let x = wall_index as f32 * PITCH * 2.0;
        let y = ROWS as f32 * PITCH + 400.0;
        let wall = app.dispatch(create(ItemKind::Wall { title: "Wall".into() }, x, y, None)).unwrap().items[0];
        for card in 0..CARDS_PER_WALL {
            app.dispatch(create(ItemKind::Note { text: format!("Stacked {card}") }, x, y, Some(wall))).unwrap();
        }
    }
    app.commit_history();
    app
}

/// Average and worst time of `show` over [`FRAMES`] frames, with the pointer moving over the canvas.
fn measure(ctx: &egui::Context, app: &mut FrankApp, start_secs: f64) -> (Duration, Duration) {
    let mut total = Duration::ZERO;
    let mut worst = Duration::ZERO;
    for frame in 0..WARM_UP_FRAMES + FRAMES {
        let pointer = Pos2::new(200.0 + (frame % 50) as f32 * 10.0, 300.0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))),
            time: Some(start_secs + frame as f64 / 60.0),
            events: vec![egui::Event::PointerMoved(pointer)],
            ..Default::default()
        };
        let started = Instant::now();
        let mut output = ctx.run_ui(input, |ui| show(app, ui));
        let elapsed = started.elapsed();
        output.textures_delta.clear();
        if frame >= WARM_UP_FRAMES {
            total += elapsed;
            worst = worst.max(elapsed);
        }
    }
    (total / FRAMES as u32, worst)
}

#[test]
#[ignore = "measurement, run by hand"]
fn heavy_board_frame_time() {
    let mut app = heavy_board();
    let ctx = egui::Context::default();
    let item_count = app.doc.items.len();
    // Zoomed out: every card on screen.
    app.canvas.fit_requested = true;
    // Settle first: stacked notes size themselves to their text over the first frames.
    measure(&ctx, &mut app, 0.0);
    let (average, worst) = measure(&ctx, &mut app, 10.0);
    println!("{item_count} items, all on screen (zoom {:.2}): avg {average:?}, worst {worst:?}", app.canvas.cam.zoom);
    // Zoomed in: a handful of cards on screen.
    app.canvas.startup_frames = 0;
    app.canvas.cam.zoom = 1.0;
    let rect = app.canvas.rect;
    app.canvas.cam.center_on(rect, v2(PITCH * 5.0, PITCH * 5.0));
    let (average, worst) = measure(&ctx, &mut app, 20.0);
    println!("{item_count} items, zoomed in at 100 %: avg {average:?}, worst {worst:?}");
    app.canvas.view.prefs.is_minimap_shown = false;
    let (average, worst) = measure(&ctx, &mut app, 30.0);
    println!("{item_count} items, zoomed in at 100 %, no minimap: avg {average:?}, worst {worst:?}");
}

