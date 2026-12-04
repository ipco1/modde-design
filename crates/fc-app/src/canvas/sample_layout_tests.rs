//! The shipped sample project in the app's own canvas, headless: opens every Draft board of "Hollow Pines" the way a
//! first run does, lets the canvas size what it sizes on its own (pictures to their files, notes to their text, walls
//! to their cards) and checks that nothing ended up on top of something else.
//!
//! The owner saw the sample overlap itself in the app while `board_render` and the build script's own checks did not:
//! the app measures after the import. `fc-core`'s `sample.rs` checks the stored sizes against the app's rules; this is
//! the same check with the app doing the measuring, so it also covers text.

use super::show;
use crate::app::FrankApp;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::{BoardId, BoardKind, Id, ItemKind, V2};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// A screen big enough that a whole board is on it near 1:1, so every card draws.
const SCREEN: egui::Vec2 = vec2(3600.0, 2000.0);
/// How long a board may take to settle (the pictures decode on worker threads).
const SETTLE_LIMIT: Duration = Duration::from_secs(60);
/// Frames in a row with no size changing before a board counts as settled.
const QUIET_FRAMES: usize = 45;
/// The app moves a card when its height is off by more than this (`media.rs`, `aspect_fit`).
const FIT_TOLERANCE: f32 = 1.0;

/// Every item's size on the open board, by id.
fn sizes(app: &FrankApp) -> BTreeMap<Id, V2> {
    app.doc.items.iter().map(|item| (item.id, item.transform.size)).collect()
}

/// Runs frames until no size changes for [`QUIET_FRAMES`] and every picture has been sized, or the limit passes.
fn settle(app: &mut FrankApp, ctx: &egui::Context, clock: &mut f64) -> bool {
    let started = Instant::now();
    let mut quiet = 0;
    let mut last = sizes(app);
    while started.elapsed() < SETTLE_LIMIT {
        *clock += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
            time: Some(*clock),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| show(app, ui));
        output.textures_delta.clear();
        app.media.end_frame();
        std::thread::sleep(Duration::from_millis(4));
        let now = sizes(app);
        quiet = if now == last { quiet + 1 } else { 0 };
        last = now;
        let is_every_picture_sized = pictures(app).iter().all(|id| app.canvas.sized.contains(&(app.current, *id)));
        if quiet >= QUIET_FRAMES && is_every_picture_sized {
            return true;
        }
    }
    false
}

/// The still pictures and GIFs of the open board (videos are decoded by ffmpeg, which a test can't count on).
fn pictures(app: &FrankApp) -> Vec<Id> {
    let is_picture = |kind: &ItemKind| matches!(kind, ItemKind::Media { media, .. } if *media != fc_core::MediaKind::Video);
    app.doc.items.iter().filter(|item| is_picture(&item.kind)).map(|item| item.id).collect()
}

#[test]
fn the_sample_boards_settle_in_the_app_without_anything_landing_on_something_else() {
    let dir = std::env::temp_dir().join(format!("fc-sample-layout-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = FrankApp::new(Some(dir.clone()));
    let assets_dir = fc_core::project::assets_dir(&app.root);
    let command = fc_core::sample::import_command(fc_core::sample::ARCHIVE, &assets_dir, Some("Sample under test".into())).unwrap();
    let imported = app.dispatch(command).unwrap().boards;
    let draft_boards: Vec<BoardId> =
        imported.iter().copied().filter(|id| app.ws.board(*id).is_some_and(|board| board.kind == BoardKind::Board)).collect();
    assert!(draft_boards.len() >= 3, "the project canvas, the mood board and the trailer story: {draft_boards:?}");

    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let mut clock = 0.0;
    let mut problems: Vec<String> = Vec::new();
    for board in draft_boards {
        app.open_board(board);
        let name = app.ws.board(board).map(|found| found.name.clone()).unwrap_or_default();
        let before = sizes(&app);
        let is_settled = settle(&mut app, &ctx, &mut clock);
        if !is_settled {
            problems.push(format!("{name}: still changing after {SETTLE_LIMIT:?}"));
        }
        for item in &app.doc.items {
            let Some(old) = before.get(&item.id) else { continue };
            let new = item.transform.size;
            let is_media = matches!(item.kind, ItemKind::Media { .. });
            if is_media && ((new.y - old.y).abs() > FIT_TOLERANCE || (new.x - old.x).abs() > FIT_TOLERANCE) {
                problems.push(format!("{name}: picture \"{}\" changed from {old:?} to {new:?}", item.name));
            }
        }
        let item_name = |id: Id| {
            app.doc.item(id).map_or_else(
                || id.to_string(),
                |item| {
                    let bounds = item.transform.aabb();
                    let (min, max) = (bounds.min, bounds.max);
                    format!("{} \"{}\" ({:.0},{:.0})-({:.0},{:.0})", item.kind.label(), item.name, min.x, min.y, max.x, max.y)
                },
            )
        };
        for (a, b) in fc_core::draft_check::top_level_overlaps(&app.doc) {
            problems.push(format!("{name}: {} on {}", item_name(a), item_name(b)));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(problems.is_empty(), "the sample lays itself out differently in the app:\n{}", problems.join("\n"));
}
