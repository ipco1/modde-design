//! Frame-time measurement of a design space of 500 layers (20 screens of 24 layers each, plus their frames and
//! a few loose shapes). Ignored by default; run with
//! `cargo test -p fc-app design::bench -- --ignored --nocapture`. Two scenarios: the pointer hovering over the
//! layers (hover outline, pick, handles), and a layer dragged inside its screen (a move command, the board's
//! revision and every per-revision cache rebuilt each frame, plus the smart guides).

use crate::app::FrankApp;
use crate::canvas::show;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::kinds::Frame;
use fc_core::{BoardKind, Command, ItemKind, command, v2};
use std::time::{Duration, Instant};

const SCREENS: usize = 20;
const LAYERS_PER_SCREEN: usize = 24;
const SCREEN_SIZE: (f32, f32) = (390.0, 844.0);
const SCREEN_GAP: f32 = 80.0;
/// Frames measured per scenario, after a few warm-up frames.
const FRAMES: usize = 120;
const WARM_UP_FRAMES: usize = 10;

fn design_space() -> FrankApp {
    let dir = std::env::temp_dir().join(format!("fc-design-bench-{}", std::process::id()));
    let mut app = FrankApp::new(Some(dir));
    let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Bench".into() })).unwrap();
    let space = command::BoardCreate {
        parent: project.boards[0],
        name: "Screens".into(),
        kind: BoardKind::Design,
        at: None,
        wall: None,
        index: None,
    };
    let space = app.dispatch(Command::BoardCreate(space)).unwrap().boards[0];
    app.open_board(space);
    let board = app.current;
    let create = |kind: ItemKind, x: f32, y: f32, width: f32, height: f32| {
        Command::ItemCreate(command::ItemCreate {
            board,
            kind,
            pos: Some(v2(x, y)),
            size: Some(v2(width, height)),
            name: None,
            wall: None,
            index: None,
        })
    };
    for screen in 0..SCREENS {
        let left = screen as f32 * (SCREEN_SIZE.0 + SCREEN_GAP);
        let frame = ItemKind::Frame(Frame::default());
        app.dispatch(create(frame, left + SCREEN_SIZE.0 * 0.5, SCREEN_SIZE.1 * 0.5, SCREEN_SIZE.0, SCREEN_SIZE.1))
            .unwrap();
        for layer in 0..LAYERS_PER_SCREEN {
            let y = 40.0 + layer as f32 * 32.0;
            let kind = if layer % 2 == 0 {
                ItemKind::Text { text: format!("Row {layer} of screen {screen}"), font_size: 14.0 }
            } else {
                ItemKind::Rect { radius: 6.0 }
            };
            app.dispatch(create(kind, left + 120.0, y, 200.0, 24.0)).unwrap();
        }
    }
    app.commit_history();
    app
}

fn frame(ctx: &egui::Context, app: &mut FrankApp, time_secs: f64, events: Vec<egui::Event>) -> Duration {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 1000.0))),
        time: Some(time_secs),
        events,
        ..Default::default()
    };
    let started = Instant::now();
    let mut output = ctx.run_ui(input, |ui| show(app, ui));
    let elapsed = started.elapsed();
    output.textures_delta.clear();
    elapsed
}

fn report(name: &str, times: &[Duration]) {
    let total: Duration = times.iter().sum();
    let worst = times.iter().max().copied().unwrap_or_default();
    let average = total / times.len().max(1) as u32;
    println!("{name}: average {average:?}, worst {worst:?} over {} frames", times.len());
}

#[test]
#[ignore = "a measurement, not a check; run with --ignored --nocapture"]
fn five_hundred_layers_hover_and_drag() {
    let mut app = design_space();
    assert!(app.doc.items.len() >= 500, "{} layers", app.doc.items.len());
    let ctx = egui::Context::default();
    for step in 0..12 {
        frame(&ctx, &mut app, step as f64 / 60.0, vec![]);
    }
    app.canvas.cam.zoom = 0.35;
    app.canvas.cam.offset = vec2(40.0, 40.0);
    let mut time_secs = 1.0;
    let mut hover_times = Vec::new();
    for step in 0..WARM_UP_FRAMES + FRAMES {
        time_secs += 1.0 / 60.0;
        let pointer = Pos2::new(60.0 + (step % 100) as f32 * 14.0, 60.0 + (step % 30) as f32 * 9.0);
        let elapsed = frame(&ctx, &mut app, time_secs, vec![egui::Event::PointerMoved(pointer)]);
        if step >= WARM_UP_FRAMES {
            hover_times.push(elapsed);
        }
    }
    report("hover", &hover_times);
    // Drag the second layer of the first screen around inside it.
    let layer_world = v2(120.0, 72.0);
    let start = app.canvas.cam.to_screen(app.canvas.rect, layer_world);
    let press = |pressed| egui::Event::PointerButton {
        pos: start,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(&ctx, &mut app, time_secs, vec![egui::Event::PointerMoved(start), press(true)]);
    let mut drag_times = Vec::new();
    for step in 0..WARM_UP_FRAMES + FRAMES {
        time_secs += 1.0 / 60.0;
        let pointer = start + vec2((step % 40) as f32 * 2.0, (step % 25) as f32 * 3.0);
        let elapsed = frame(&ctx, &mut app, time_secs, vec![egui::Event::PointerMoved(pointer)]);
        if step >= WARM_UP_FRAMES {
            drag_times.push(elapsed);
        }
    }
    report("drag", &drag_times);
    assert!(matches!(app.canvas.drag(), crate::canvas::drag::Drag::Move { .. }), "the layer is being dragged");
}
