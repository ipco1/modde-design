//! Headless tests of draw mode and the line handles (DR5.16, DR5.17): synthetic pointer events through `show`,
//! checking that the board changed through commands as a user would expect.

use super::draw_mode::DrawTool;
use super::show;
use crate::app::FrankApp;
use crate::tool::Tool;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::link::{Anchor, Endpoint};
use fc_core::{Command, Id, ItemKind, V2, command, v2};

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl Harness {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-draw-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let create = command::ProjectCreate { name: "Test".into() };
        let outcome = app.dispatch(Command::ProjectCreate(create)).unwrap();
        app.open_board(outcome.boards[0]);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0 };
        for _ in 0..12 {
            harness.frame(vec![], Modifiers::NONE); // let the startup fit settle
        }
        harness
    }

    fn frame(&mut self, mut events: Vec<egui::Event>, modifiers: Modifiers) {
        self.time_secs += 1.0 / 60.0;
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| show(app, ui));
        output.textures_delta.clear(); // no renderer in tests
    }

    fn screen(&self, world: V2) -> Pos2 {
        self.app.canvas.cam.to_screen(self.app.canvas.rect, world)
    }

    fn button(&mut self, pos: Pos2, pressed: bool, modifiers: Modifiers) {
        let event = egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers };
        self.frame(vec![egui::Event::PointerMoved(pos), event], modifiers);
    }

    /// Drags through `points` (world units), holding `modifiers`.
    fn drag_through(&mut self, points: &[V2], modifiers: Modifiers) {
        let screens: Vec<Pos2> = points.iter().map(|point| self.screen(*point)).collect();
        self.frame(vec![egui::Event::PointerMoved(screens[0])], modifiers);
        self.button(screens[0], true, modifiers);
        for pair in screens.windows(2) {
            for step in 1..=10 {
                let at = pair[0] + (pair[1] - pair[0]) * (step as f32 / 10.0);
                self.frame(vec![egui::Event::PointerMoved(at)], modifiers);
            }
        }
        self.button(*screens.last().unwrap(), false, modifiers);
        self.frame(vec![], modifiers);
    }

    fn drag(&mut self, from: V2, to: V2) {
        self.drag_through(&[from, to], Modifiers::NONE);
    }

    fn create(&mut self, kind: ItemKind, pos: V2, size: V2) -> Id {
        let cmd = command::ItemCreate {
            board: self.app.current,
            kind,
            pos: Some(pos),
            size: Some(size),
            name: None,
            wall: None,
            index: None,
        };
        self.app.dispatch(Command::ItemCreate(cmd)).unwrap().items[0]
    }

    fn drawings(&self) -> Vec<(Id, fc_core::kinds::Drawing)> {
        let drawing = |item: &fc_core::Item| match &item.kind {
            ItemKind::Drawing(drawing) => Some((item.id, drawing.clone())),
            _ => None,
        };
        self.app.doc.items.iter().filter_map(drawing).collect()
    }
}

/// A card that keeps the size it is given (a note would fit its height to its text).
fn rect_card() -> ItemKind {
    ItemKind::Rect { radius: 0.0 }
}

#[test]
fn two_nearby_strokes_make_one_drawing_and_a_far_one_starts_another() {
    let mut harness = Harness::new("strokes");
    harness.app.set_tool(Tool::Draw);
    harness.drag_through(&[v2(0.0, 0.0), v2(80.0, 20.0)], Modifiers::NONE);
    harness.drag_through(&[v2(0.0, 40.0), v2(80.0, 60.0)], Modifiers::NONE);
    harness.drag_through(&[v2(600.0, 0.0), v2(680.0, 20.0)], Modifiers::NONE);
    let drawings = harness.drawings();
    let strokes: Vec<usize> = drawings.iter().map(|(_, drawing)| drawing.strokes.len()).collect();
    assert_eq!(strokes, vec![2, 1]);
}

#[test]
fn a_session_is_one_undo_step_and_shift_draws_a_straight_line() {
    let mut harness = Harness::new("session");
    let before = harness.app.doc.items.len();
    harness.app.set_tool(Tool::Draw);
    harness.frame(vec![], Modifiers::NONE);
    assert!(harness.app.canvas.draw.is_in_session());
    harness.drag_through(&[v2(0.0, 0.0), v2(50.0, 80.0), v2(100.0, 0.0)], Modifiers::SHIFT);
    harness.drag_through(&[v2(0.0, 30.0), v2(100.0, 30.0)], Modifiers::NONE);
    let drawings = harness.drawings();
    assert_eq!(drawings[0].1.strokes[0].points.len(), 2, "Shift keeps only the ends");
    harness.app.set_tool(Tool::Select);
    harness.frame(vec![], Modifiers::NONE);
    assert!(!harness.app.canvas.draw.is_in_session());
    harness.app.undo();
    assert_eq!(harness.app.doc.items.len(), before, "one undo takes the whole session");
}

#[test]
fn a_drawing_on_a_card_sticks_to_it_and_moves_with_it() {
    let mut harness = Harness::new("magnet");
    let card = harness.create(rect_card(), v2(0.0, 0.0), v2(240.0, 160.0));
    harness.app.set_tool(Tool::Draw);
    harness.drag_through(&[v2(-40.0, 0.0), v2(40.0, 10.0)], Modifiers::NONE);
    let (drawing, data) = harness.drawings().remove(0);
    assert_eq!(data.attached_to, Some(card));
    harness.app.set_tool(Tool::Select);
    let position = |harness: &Harness, id| harness.app.doc.item(id).unwrap().transform.pos;
    let (card_before, before) = (position(&harness, card), position(&harness, drawing));
    harness.drag(v2(-100.0, -60.0), v2(200.0, -60.0));
    let (card_after, after) = (position(&harness, card), position(&harness, drawing));
    // The card may land a little off the pointer (smart guides snap it); the drawing moves exactly as the card.
    assert!((card_after - card_before).x > 290.0, "the card moved");
    assert!((after - before - (card_after - card_before)).length() < 0.01, "{before:?} → {after:?}");
}

#[test]
fn the_stroke_eraser_takes_a_stroke_and_discard_brings_it_back() {
    let mut harness = Harness::new("erase");
    harness.app.set_tool(Tool::Draw);
    harness.drag_through(&[v2(0.0, 0.0), v2(100.0, 0.0)], Modifiers::NONE);
    harness.app.set_tool(Tool::Select);
    harness.frame(vec![], Modifiers::NONE);
    harness.app.commit_history();
    harness.app.set_tool(Tool::Draw);
    harness.app.canvas.draw.set_tool(DrawTool::StrokeEraser);
    harness.drag_through(&[v2(50.0, -30.0), v2(50.0, 30.0)], Modifiers::NONE);
    assert!(harness.drawings().is_empty(), "the drawing went with its only stroke");
    super::draw_mode::discard(&mut harness.app);
    harness.frame(vec![], Modifiers::NONE);
    assert_eq!(harness.drawings().len(), 1, "discard undid the eraser");
    assert_eq!(harness.app.tool, Tool::Select);
}

#[test]
fn dragging_a_side_handle_onto_another_card_draws_a_line_between_them() {
    let mut harness = Harness::new("side-handle");
    let hall = harness.create(rect_card(), v2(0.0, 0.0), v2(200.0, 100.0));
    let attic = harness.create(rect_card(), v2(500.0, 0.0), v2(200.0, 100.0));
    let zoom = harness.app.canvas.cam.zoom;
    // The bottom handle sits 12 screen points below the middle of the bottom edge.
    let handle = v2(0.0, 50.0 + 12.0 / zoom);
    harness.drag(handle, v2(500.0, 0.0));
    let link = harness.app.doc.links.first().expect("a line was drawn").clone();
    assert_eq!(link.from, Endpoint::Item { item: hall, anchor: Anchor::Bottom });
    assert_eq!(link.to.item_id(), Some(attic));
    assert_eq!(harness.app.sel.link, Some(link.id));
}

#[test]
fn dragging_a_selected_lines_end_to_empty_space_frees_it() {
    let mut harness = Harness::new("line-end");
    let hall = harness.create(rect_card(), v2(0.0, 0.0), v2(200.0, 100.0));
    let attic = harness.create(rect_card(), v2(500.0, 0.0), v2(200.0, 100.0));
    let create = command::LinkCreate { board: harness.app.current, from: hall, to: attic, label: None };
    let link = harness.app.dispatch(Command::LinkCreate(create)).unwrap().links[0];
    harness.app.sel.link = Some(link);
    harness.frame(vec![], Modifiers::NONE);
    // The end sits where the line enters the attic card: its left edge.
    harness.drag(v2(400.0, 0.0), v2(300.0, 300.0));
    let saved = harness.app.doc.links.iter().find(|found| found.id == link).unwrap();
    let Endpoint::Point { point } = saved.to else { panic!("still on a card: {:?}", saved.to) };
    assert!((point - v2(300.0, 300.0)).length() < 1.0, "{point:?}");
    assert_eq!(saved.from.item_id(), Some(hall));
}
