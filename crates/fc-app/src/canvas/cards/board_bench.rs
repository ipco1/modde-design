//! Frame-time measurement of a board that holds many board cards (DR1.4.1). Ignored by default; run with
//! `cargo test -p fc-app --release canvas::cards::board_bench -- --ignored --nocapture`. It compares the same board
//! with board cards that are empty (their tile is an icon) and with board cards that hold [`ITEMS_PER_BOARD`] cards
//! each, so the difference is the cost of drawing the thumbnails.

use crate::app::FrankApp;
use crate::canvas::show;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::{BoardKind, Command, ItemKind, command, v2};
use std::time::{Duration, Instant};

/// Board cards on the parent board (a grid), all on screen.
const BOARD_CARDS: usize = 36;
const GRID_COLUMNS: usize = 6;
/// Cards inside each child board; the thumbnail draws at most 200.
const ITEMS_PER_BOARD: usize = 200;
/// Distance between two board cards (world units).
const PITCH: f32 = 420.0;
const FRAMES: usize = 120;
const WARM_UP_FRAMES: usize = 10;

/// A project whose root board holds [`BOARD_CARDS`] board cards, each with `items_per_board` notes inside.
fn board_of_boards(items_per_board: usize) -> FrankApp {
    let dir = std::env::temp_dir().join(format!("fc-board-bench-{}-{items_per_board}", std::process::id()));
    let mut app = FrankApp::new(Some(dir));
    let project = command::ProjectCreate { name: "Bench".into() };
    let root = app.dispatch(Command::ProjectCreate(project)).unwrap().boards[0];
    app.open_board(root);
    for index in 0..BOARD_CARDS {
        let at = v2((index % GRID_COLUMNS) as f32 * PITCH, (index / GRID_COLUMNS) as f32 * PITCH);
        let create = command::BoardCreate {
            parent: root,
            name: format!("Board {index}"),
            kind: BoardKind::Board,
            at: Some(at),
            wall: None,
            index: None,
        };
        let child = app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
        for note in 0..items_per_board {
            let pos = v2((note % 20) as f32 * 260.0, (note / 20) as f32 * 200.0);
            let create = command::ItemCreate {
                board: child,
                kind: ItemKind::Note { text: format!("Note {note}") },
                pos: Some(pos),
                size: Some(v2(220.0, 140.0)),
                name: None,
                wall: None,
                index: None,
            };
            app.dispatch(Command::ItemCreate(create)).unwrap();
        }
    }
    app.commit_history();
    app
}

/// Average and worst time of `show` over [`FRAMES`] frames, with the pointer parked off the cards.
fn measure(ctx: &egui::Context, app: &mut FrankApp, start_secs: f64) -> (Duration, Duration) {
    let mut total = Duration::ZERO;
    let mut worst = Duration::ZERO;
    for frame in 0..WARM_UP_FRAMES + FRAMES {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))),
            time: Some(start_secs + frame as f64 / 60.0),
            events: vec![egui::Event::PointerMoved(Pos2::new(10.0, 10.0))],
            ..Default::default()
        };
        let started = Instant::now();
        let mut output = ctx.run_ui(input, |ui| show(app, ui));
        app.media.end_frame();
        let elapsed = started.elapsed();
        output.textures_delta.clear();
        if frame >= WARM_UP_FRAMES {
            total += elapsed;
            worst = worst.max(elapsed);
        }
    }
    (total / FRAMES as u32, worst)
}

fn run(items_per_board: usize) -> (Duration, Duration) {
    let mut app = board_of_boards(items_per_board);
    let ctx = egui::Context::default();
    app.canvas.fit_requested = true;
    measure(&ctx, &mut app, 0.0);
    measure(&ctx, &mut app, 10.0)
}

#[test]
#[ignore = "measurement, run by hand"]
fn board_cards_with_thumbnails_frame_time() {
    let (empty_average, empty_worst) = run(0);
    println!("{BOARD_CARDS} empty board cards: avg {empty_average:?}, worst {empty_worst:?}");
    let (full_average, full_worst) = run(ITEMS_PER_BOARD);
    println!("{BOARD_CARDS} board cards with {ITEMS_PER_BOARD} cards each: avg {full_average:?}, worst {full_worst:?}");
    println!("thumbnails cost per frame: {:?}", full_average.saturating_sub(empty_average));
}
