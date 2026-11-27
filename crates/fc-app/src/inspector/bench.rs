//! Frame-time measurement of the right panel on a heavy board (code-style §6.8), with nothing selected and with
//! every item selected. Ignored by default; run with
//! `cargo test -p fc-app inspector::bench -- --ignored --nocapture`.

use super::show;
use crate::app::FrankApp;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::{Command, ItemKind, command, v2};
use std::time::{Duration, Instant};

/// Cards on the bench board: a 40 × 30 grid of notes and rectangles, plus walls with stacked notes (1 380 items,
/// the same board as `canvas::bench`).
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
    let dir = std::env::temp_dir().join(format!("fc-inspector-bench-{}", std::process::id()));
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
                ItemKind::Note { text: format!("Note {row}·{column}") }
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

/// Average time of the panel over [`FRAMES`] frames, drawn alone in a 240 px wide window.
fn measure(ctx: &egui::Context, app: &mut FrankApp) -> Duration {
    let mut total = Duration::ZERO;
    for frame in 0..WARM_UP_FRAMES + FRAMES {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(crate::theme::PANEL_RIGHT_WIDTH, 1000.0))),
            time: Some(frame as f64 / 60.0),
            ..Default::default()
        };
        let started = Instant::now();
        let mut output = ctx.run_ui(input, |ui| show(app, ui));
        let elapsed = started.elapsed();
        output.textures_delta.clear();
        if frame >= WARM_UP_FRAMES {
            total += elapsed;
        }
    }
    total / FRAMES as u32
}

#[test]
#[ignore = "measurement, run by hand"]
fn heavy_board_panel_time() {
    let mut app = heavy_board();
    let ctx = egui::Context::default();
    let item_count = app.doc.items.len();
    app.sel.items.clear();
    println!("{item_count} items, nothing selected: avg {:?}", measure(&ctx, &mut app));
    app.sel.items = app.doc.items.iter().take(2).map(|item| item.id).collect();
    println!("{item_count} items, two selected: avg {:?}", measure(&ctx, &mut app));
    app.sel.items = app.doc.items.iter().map(|item| item.id).collect();
    println!("{item_count} items, all selected: avg {:?}", measure(&ctx, &mut app));
}
