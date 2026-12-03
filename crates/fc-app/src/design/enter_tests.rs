//! Entering a design space (DR5.21.5) through the whole app frame, panels included: the first visit frames
//! everything in it, later visits come back to the camera the user left there.

use crate::app::FrankApp;
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::kinds::frame::FrameCreate;
use fc_core::{BoardId, BoardKind, Command, Id, command, v2};

struct AppHarness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl AppHarness {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-design-enter-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = FrankApp::new(Some(dir));
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        app.open_board(project.boards[0]);
        let mut harness = AppHarness { ctx: egui::Context::default(), app, time_secs: 0.0 };
        harness.frames(6);
        harness
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.time_secs += 1.0 / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))),
                time: Some(self.time_secs),
                ..Default::default()
            };
            let app = &mut self.app;
            let mut output = self.ctx.run_ui(input, |ui| app.frame_ui(ui));
            output.textures_delta.clear();
        }
    }

    /// A design space on the open board with two screens far from the origin and from each other.
    fn space_with_far_screens(&mut self) -> (BoardId, [Id; 2]) {
        let create = command::BoardCreate {
            parent: self.app.current,
            name: "App screens".into(),
            kind: BoardKind::Design,
            at: Some(v2(0.0, 0.0)),
            wall: None,
            index: None,
        };
        let space = self.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
        let mut screens = [0; 2];
        for (screen, x) in screens.iter_mut().zip([4_000.0, 6_500.0]) {
            let frame = FrameCreate {
                board: space,
                pos: Some(v2(x, 3_000.0)),
                size: Some(v2(1_440.0, 1_024.0)),
                ..Default::default()
            };
            *screen = self.app.dispatch(Command::FrameCreate(frame)).unwrap().items[0];
        }
        (space, screens)
    }

    /// Whether `item` lies inside the canvas on screen.
    fn is_on_screen(&self, item: Id) -> bool {
        let bounds = self.app.doc.item(item).unwrap().transform.aabb();
        let canvas = &self.app.canvas;
        let min = canvas.cam.to_screen(canvas.rect, bounds.min);
        let max = canvas.cam.to_screen(canvas.rect, bounds.max);
        canvas.rect.contains(min) && canvas.rect.contains(max)
    }
}

#[test]
fn the_first_visit_frames_every_screen_and_the_next_comes_back_to_the_users_camera() {
    let mut harness = AppHarness::new("first-visit");
    let (space, screens) = harness.space_with_far_screens();
    super::open_design_space(&mut harness.app, space);
    harness.frames(4);
    assert_eq!(harness.app.current, space);
    for screen in screens {
        assert!(harness.is_on_screen(screen), "screen {screen} is framed on the first visit");
    }
    let zoom = harness.app.canvas.cam.zoom * 2.0;
    harness.app.canvas.set_zoom_centered(zoom);
    let left_there = harness.app.canvas.cam;
    super::back_to_draft(&mut harness.app);
    harness.frames(2);
    super::open_design_space(&mut harness.app, space);
    harness.frames(4);
    let camera = harness.app.canvas.cam;
    assert_eq!((camera.zoom, camera.offset), (left_there.zoom, left_there.offset), "the user's last camera there");
}
