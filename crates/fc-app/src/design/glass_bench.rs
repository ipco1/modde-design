//! Frame-time measurement of background blur on a heavy board (code-style §6.8): 20 frosted frames over 100 rectangles
//! and 1 000 more items. Ignored by default; run with
//! `cargo test -p fc-app design::glass_bench -- --ignored --nocapture`. It measures the canvas frame on the CPU
//! (the egui scene, no GPU): once with every picture ready, and while the board's revision moves every frame, which
//! is what dragging a layer does (each frosted frame picks its backdrop again and hashes it).

use super::canvas_tests::Harness;
use crate::media::glass::{GlassFrame, GlassRequest};
use fc_core::paint::{Effect, EffectKind, PaintCommand, PaintUpdate};
use fc_core::{Command, ItemKind, v2};
use std::time::{Duration, Instant};

const FROSTED: usize = 20;
const BACKDROP_RECTS: usize = 100;
const OTHER_ITEMS: usize = 1_000;
const FRAMES: usize = 120;
const WARM_UP_FRAMES: usize = 10;

fn average(harness: &mut Harness, frames: usize, moves_revision: bool) -> Duration {
    let mut total = Duration::ZERO;
    for frame in 0..WARM_UP_FRAMES + frames {
        if moves_revision {
            let revision = harness.app.doc_revision + frame as u64 + 1;
            harness.app.media.glasses.begin_frame(revision);
        }
        let started = Instant::now();
        harness.frame(vec![]);
        if frame >= WARM_UP_FRAMES {
            total += started.elapsed();
        }
    }
    total / frames as u32
}

#[test]
#[ignore = "measurement, run by hand"]
fn twenty_frosted_frames_on_a_heavy_board_frame_time() {
    let mut harness = Harness::new("glass-bench");
    let board = harness.app.current;
    for index in 0..BACKDROP_RECTS {
        let (column, row) = ((index % 10) as f32, (index / 10) as f32);
        let center = v2(-540.0 + column * 120.0, -360.0 + row * 76.0);
        harness.create(ItemKind::Rect { radius: 0.0 }, center, v2(110.0, 70.0));
    }
    for index in 0..OTHER_ITEMS {
        let x = 2_000.0 + (index % 40) as f32 * 160.0;
        harness.create(ItemKind::Rect { radius: 4.0 }, v2(x, (index / 40) as f32 * 120.0), v2(140.0, 100.0));
    }
    let mut frosted = Vec::new();
    for index in 0..FROSTED {
        let (column, row) = ((index % 5) as f32, (index / 5) as f32);
        let center = v2(-440.0 + column * 220.0, -280.0 + row * 170.0);
        let id = harness.create(ItemKind::Rect { radius: 12.0 }, center, v2(160.0, 100.0));
        let blur = Effect { kind: EffectKind::BackgroundBlur { radius: 12.0 }, is_visible: true };
        let update = PaintUpdate { board, item: id, effects: Some(vec![blur]), ..Default::default() };
        harness.app.dispatch(Command::Paint(PaintCommand::Update(update))).unwrap();
        frosted.push(id);
    }
    let started = Instant::now();
    loop {
        harness.frame(vec![]);
        let ready = frosted.iter().all(|id| {
            let item = harness.app.doc.item(*id).unwrap().clone();
            let request = GlassRequest { board, doc: &harness.app.doc, item: &item, display_px: 160.0 };
            matches!(harness.app.media.glasses.frame(&harness.ctx, &request), GlassFrame::Ready { .. })
        });
        if ready || started.elapsed() > Duration::from_secs(60) {
            println!("{FROSTED} pictures made in {:?} (ready: {ready})", started.elapsed());
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let items = harness.app.doc.items.len();
    println!("{items} items, {FROSTED} frosted: pictures ready, avg frame {:?}", average(&mut harness, FRAMES, false));
    println!("{items} items, {FROSTED} frosted: revision moving, avg frame {:?}", average(&mut harness, FRAMES, true));
}
