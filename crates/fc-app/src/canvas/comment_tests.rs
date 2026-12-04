//! Headless tests of comments on a place of an item and on selected words (DR10.5.1): synthetic pointer events
//! through the canvas, as one app frame runs them, and the starters the menu and the text bar call.

use super::{Camera, Field, cards, show};
use crate::app::FrankApp;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::kinds::comment::{CommentCommand, CommentResolve, CommentStart, CommentThread, Spot, TextQuote};
use fc_core::{Command, Id, ItemKind, V2, command, v2};

pub(super) struct Harness {
    pub(super) ctx: egui::Context,
    pub(super) app: FrankApp,
    time_secs: f64,
}

impl Harness {
    /// An app on a fresh project board, at zoom 1 with the world origin at (600, 400) of a 1200 × 800 view.
    pub(super) fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-comment-canvas-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let create = command::ProjectCreate { name: "Test".into() };
        let board = app.dispatch(Command::ProjectCreate(create)).unwrap().boards[0];
        app.open_board(board);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0 };
        for _ in 0..12 {
            harness.frame(vec![]); // let the startup fit settle
        }
        harness.app.canvas.cam = Camera { offset: vec2(600.0, 400.0), zoom: 1.0 };
        harness.frame(vec![]);
        harness
    }

    pub(super) fn frame(&mut self, events: Vec<egui::Event>) {
        self.time_secs += 1.0 / 60.0;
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

    pub(super) fn screen(&self, world: V2) -> Pos2 {
        self.app.canvas.cam.to_screen(self.app.canvas.rect, world)
    }

    pub(super) fn button(&mut self, pos: Pos2, is_pressed: bool) {
        let button = PointerButton::Primary;
        let press = egui::Event::PointerButton { pos, button, pressed: is_pressed, modifiers: Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(pos), press]);
    }

    pub(super) fn click(&mut self, world: V2) {
        let pos = self.screen(world);
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.button(pos, true);
        self.button(pos, false);
        self.frame(vec![]);
    }

    /// The pointer moves to `world` and stays there for a frame.
    pub(super) fn hover(&mut self, world: V2) {
        let pos = self.screen(world);
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![]);
    }

    /// Press at `from`, move to `to` in a few steps, release.
    pub(super) fn drag(&mut self, from: V2, to: V2) {
        let (start, end) = (self.screen(from), self.screen(to));
        self.frame(vec![egui::Event::PointerMoved(start)]);
        self.button(start, true);
        for step in 1..=4 {
            let at = start + (end - start) * (step as f32 / 4.0);
            self.frame(vec![egui::Event::PointerMoved(at)]);
        }
        self.button(end, false);
        self.frame(vec![]);
    }

    /// A key press and release in one frame.
    pub(super) fn key(&mut self, key: egui::Key, modifiers: Modifiers) {
        let press = |pressed| egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers };
        self.frame(vec![egui::Event::ModifiersChanged(modifiers), press(true), press(false)]);
        if modifiers != Modifiers::NONE {
            self.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
        }
    }

    /// Typed text.
    pub(super) fn text(&mut self, text: &str) {
        self.frame(vec![egui::Event::Text(text.to_owned())]);
    }

    pub(super) fn create(&mut self, kind: ItemKind, pos: V2, size: V2) -> Id {
        let board = self.app.current;
        let (pos, size) = (Some(pos), Some(size));
        let create = command::ItemCreate { board, kind, pos, size, name: None, wall: None, index: None };
        self.app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    pub(super) fn start(&mut self, start: CommentStart) -> Id {
        self.app.dispatch(Command::Comment(CommentCommand::Start(start))).unwrap().items[0]
    }

    /// A thread on `item` that points at `spot`.
    fn start_at(&mut self, item: Id, spot: Spot) -> Id {
        let board = self.app.current;
        self.start(CommentStart { board, item: Some(item), spot: Some(spot), ..Default::default() })
    }
}

/// A 400 × 300 rectangle around the origin: a picture of a fixed size to comment on.
fn picture(harness: &mut Harness) -> Id {
    harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(400.0, 300.0))
}

#[test]
fn a_click_on_the_pin_at_a_place_of_an_item_selects_its_thread() {
    let mut harness = Harness::new("pin-click");
    let image = picture(&mut harness);
    let thread = harness.start_at(image, Spot { x: 0.25, y: 0.5 });
    harness.frame(vec![]);
    harness.click(v2(-100.0, 0.0));
    assert_eq!(harness.app.sel.single(), Some(thread), "the pin is a quarter across, half way down");
}

#[test]
fn a_click_elsewhere_on_the_item_selects_the_item_and_not_the_thread() {
    let mut harness = Harness::new("pin-miss");
    let image = picture(&mut harness);
    harness.start_at(image, Spot { x: 0.25, y: 0.5 });
    harness.frame(vec![]);
    harness.click(v2(120.0, 60.0));
    assert_eq!(harness.app.sel.single(), Some(image));
}

#[test]
fn a_resolved_thread_or_hidden_comments_leave_no_pin_to_click() {
    let mut harness = Harness::new("pin-gone");
    let image = picture(&mut harness);
    let thread = harness.start_at(image, Spot { x: 0.25, y: 0.5 });
    harness.app.canvas.view.are_comments_hidden = true;
    harness.frame(vec![]);
    harness.click(v2(-100.0, 0.0));
    assert_eq!(harness.app.sel.single(), Some(image), "hidden comments have no pins");

    harness.app.canvas.view.are_comments_hidden = false;
    let board = harness.app.current;
    let resolve = CommentResolve { board, item: thread, is_resolved: true };
    harness.app.dispatch(Command::Comment(CommentCommand::Resolve(resolve))).unwrap();
    harness.app.sel.clear();
    harness.frame(vec![]);
    harness.click(v2(-100.0, 0.0));
    assert_eq!(harness.app.sel.single(), Some(image), "a resolved thread has no pin");
}

#[test]
fn the_pin_follows_its_item_when_the_item_moves() {
    let mut harness = Harness::new("pin-follows");
    let image = picture(&mut harness);
    let thread = harness.start_at(image, Spot { x: 0.25, y: 0.5 });
    let board = harness.app.current;
    let moves = vec![command::ItemPos { item: image, pos: v2(300.0, 100.0) }];
    let slide = command::ItemsMove { board, moves, time: 0.0, record: false };
    harness.app.dispatch(Command::ItemsMove(slide)).unwrap();
    harness.frame(vec![]);
    harness.click(v2(200.0, 100.0));
    assert_eq!(harness.app.sel.single(), Some(thread), "a quarter across the item, now at x = 200");
}

#[test]
fn commenting_on_selected_words_starts_a_thread_that_quotes_them_and_opens_it_for_the_first_message() {
    let mut harness = Harness::new("on-words");
    let text = "too dark for the cover";
    let note = harness.create(ItemKind::Note { text: text.into() }, v2(0.0, 0.0), v2(300.0, 100.0));
    let quote = TextQuote { text: "dark".into(), start: 4 };
    cards::comment_on_words(&mut harness.app, note, quote.clone());
    let thread = harness.app.sel.single().expect("the new thread is selected");
    let ItemKind::Comment(CommentThread { anchor, quote: saved, .. }) = &harness.app.doc.item(thread).unwrap().kind
    else {
        panic!("not a thread");
    };
    assert_eq!((*anchor, saved.as_ref()), (Some(note), Some(&quote)));
    assert!(matches!(harness.app.canvas.editing, Some((id, Field::Part(_))) if id == thread), "ready for a reply");
}

#[test]
fn words_that_are_not_in_the_note_start_no_thread() {
    let mut harness = Harness::new("on-missing-words");
    let note = harness.create(ItemKind::Note { text: "too dark".into() }, v2(0.0, 0.0), v2(300.0, 100.0));
    let before = harness.app.doc.items.len();
    cards::comment_on_words(&mut harness.app, note, TextQuote { text: "bright".into(), start: 0 });
    assert_eq!(harness.app.doc.items.len(), before, "a refused command adds nothing");
    assert_eq!(harness.app.canvas.editing, None);
}

#[test]
fn starting_a_comment_while_comments_are_hidden_shows_them_again() {
    let mut harness = Harness::new("on-hidden");
    let image = picture(&mut harness);
    harness.app.canvas.view.are_comments_hidden = true;
    cards::comment_start(&mut harness.app, image);
    assert!(!harness.app.canvas.view.are_comments_hidden, "the new thread is there to be typed in");
    let thread = harness.app.sel.single().expect("the new thread is selected");
    assert!(matches!(harness.app.doc.item(thread).unwrap().kind, ItemKind::Comment(_)));
}
