//! Headless tests of a design space card on a Draft board: its hover button "Open in Design" and a double-click
//! both take the app into Design mode on that space (the mode is the open board's kind, `design::is_design_board`).

use super::show;
use crate::app::FrankApp;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::{BoardId, BoardKind, Command, Id, command, v2};

/// Seconds between two gestures that egui must not read as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;
/// A space card's body under its preview (`board.rs` `SPACE_BODY_HEIGHT`).
const SPACE_BODY_HEIGHT: f32 = 56.0;

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
    draft: BoardId,
    space: BoardId,
    card: Id,
    _dir: std::path::PathBuf,
}

impl Harness {
    /// A Draft board with the card of one design space, at zoom 1 with the world origin in the middle of the view.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-space-card-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let create = command::ProjectCreate { name: "Test".into() };
        let draft = app.dispatch(Command::ProjectCreate(create)).unwrap().boards[0];
        app.open_board(draft);
        let create = command::BoardCreate {
            parent: draft,
            name: "Site".into(),
            kind: BoardKind::Design,
            at: Some(v2(0.0, 0.0)),
            wall: None,
            index: None,
        };
        let outcome = app.dispatch(Command::BoardCreate(create)).unwrap();
        let (space, card) = (outcome.boards[0], outcome.items[0]);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0, draft, space, card, _dir: dir };
        for _ in 0..12 {
            harness.frame(vec![]); // let the startup fit settle
        }
        harness.app.canvas.cam = super::Camera { offset: vec2(600.0, 400.0), zoom: 1.0 };
        harness.frame(vec![]);
        harness
    }

    /// One frame as the app runs it: the canvas, then the board requests it left.
    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            show(app, ui);
            crate::boards::show(app, ui.ctx());
        });
        output.textures_delta.clear(); // no renderer in tests
    }

    /// The screen point of the middle of the card's preview, where the hover button sits.
    fn preview_middle(&self) -> Pos2 {
        let transform = self.app.doc.item(self.card).unwrap().transform;
        let world = v2(transform.pos.x, transform.pos.y - transform.size.y * 0.5 + (transform.size.y - SPACE_BODY_HEIGHT) * 0.5);
        self.app.canvas.cam.to_screen(self.app.canvas.rect, world)
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        let event = egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(pos), event]);
    }

    /// Moves onto `pos`, waits a few frames the way a hand does, then presses and releases.
    fn click(&mut self, pos: Pos2) {
        for _ in 0..4 {
            self.frame(vec![egui::Event::PointerMoved(pos)]);
        }
        self.button(pos, true);
        self.button(pos, false);
        self.frame(vec![]);
    }
}

#[test]
fn the_open_in_design_button_opens_the_space_in_design_mode() {
    let mut harness = Harness::new("button");
    assert!(!crate::design::is_design_board(&harness.app), "starts on a Draft board");
    let at = harness.preview_middle();
    harness.click(at);
    assert_eq!(harness.app.current, harness.space);
    assert!(crate::design::is_design_board(&harness.app), "the app is in Design mode");
}

#[test]
fn a_double_click_on_the_space_card_opens_it_in_design_mode() {
    let mut harness = Harness::new("double");
    // On the preview but left of the button, which sits in its middle.
    let middle = harness.preview_middle();
    let at = middle - vec2(80.0, 0.0);
    harness.time_secs += CLICK_PAUSE_SECS;
    harness.click(at);
    harness.click(at);
    assert_eq!(harness.app.current, harness.space);
    assert!(crate::design::is_design_board(&harness.app));
    assert_ne!(harness.app.current, harness.draft);
}
