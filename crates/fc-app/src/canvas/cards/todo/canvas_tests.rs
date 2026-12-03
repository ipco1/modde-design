//! Headless tests of the to-do card on the canvas: synthetic pointer and key events through `canvas::show`.
//! Every change must arrive as a `TodoCommand`, so the model is what the tests read.

use super::edit::task_part;
use super::layout::{GRIP_CENTER_X, LINE_HEIGHT};
use super::measure::measure;
use crate::app::FrankApp;
use crate::canvas::paint::Geo;
use crate::canvas::rich_card::RichContext;
use crate::canvas::{Field, show};
use crate::theme::vec;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::kinds::{Task, TodoList};
use fc_core::{Command, Id, ItemKind, V2, command, v2};

/// Seconds between two clicks that egui must not read as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;
/// Pointer steps of a drag, so egui sees it move past its drag threshold.
const DRAG_STEPS: usize = 6;

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl Harness {
    /// An app on a fresh, empty project board.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-todo-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let create = command::ProjectCreate { name: "Test".into() };
        let outcome = app.dispatch(Command::ProjectCreate(create)).unwrap();
        app.open_board(outcome.boards[0]);
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut harness = Harness { ctx, app, time_secs: 0.0 };
        for _ in 0..12 {
            harness.frame(vec![]); // let the startup fit settle
        }
        harness
    }

    /// The project's text look, as the cards get it.
    fn context(&self) -> RichContext {
        RichContext::for_board(&self.ctx, &self.app.ws, self.app.current)
    }

    /// One frame of the app's input order: shortcuts first, then the canvas.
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
            crate::shortcuts::handle(app, ui.ctx());
            show(app, ui);
        });
        output.textures_delta.clear(); // no renderer in tests
    }

    fn button(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    fn click_screen(&mut self, pos: Pos2) {
        self.time_secs += CLICK_PAUSE_SECS;
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![egui::Event::PointerMoved(pos), Self::button(pos, true)]);
        self.frame(vec![egui::Event::PointerMoved(pos), Self::button(pos, false)]);
        self.frame(vec![]);
    }

    fn double_click_screen(&mut self, pos: Pos2) {
        self.time_secs += CLICK_PAUSE_SECS;
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        for _ in 0..2 {
            self.frame(vec![egui::Event::PointerMoved(pos), Self::button(pos, true)]);
            self.frame(vec![egui::Event::PointerMoved(pos), Self::button(pos, false)]);
        }
        self.frame(vec![]);
        self.frame(vec![]);
    }

    fn drag_screen(&mut self, from: Pos2, to: Pos2) {
        self.time_secs += CLICK_PAUSE_SECS;
        self.frame(vec![egui::Event::PointerMoved(from)]);
        self.frame(vec![egui::Event::PointerMoved(from)]);
        self.frame(vec![egui::Event::PointerMoved(from), Self::button(from, true)]);
        for step in 1..=DRAG_STEPS {
            let at = from + (to - from) * (step as f32 / DRAG_STEPS as f32);
            self.frame(vec![egui::Event::PointerMoved(at)]);
        }
        self.frame(vec![egui::Event::PointerMoved(to), Self::button(to, false)]);
        self.frame(vec![]);
    }

    fn key(&mut self, key: egui::Key, modifiers: Modifiers) {
        let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![event(true)]);
        self.frame(vec![event(false)]);
        self.frame(vec![]);
    }

    fn type_text(&mut self, text: &str) {
        self.frame(vec![egui::Event::Text(text.into())]);
        self.frame(vec![]);
    }

    fn list(&mut self, texts: &[&str], pos: V2) -> Id {
        let tasks = texts.iter().map(|text| Task { text: (*text).into(), ..Default::default() }).collect();
        let cmd = command::ItemCreate {
            board: self.app.current,
            kind: ItemKind::Todo(TodoList { title: String::new(), tasks }),
            pos: Some(pos),
            size: Some(v2(260.0, 120.0)),
            name: None,
            wall: None,
            index: None,
        };
        let id = self.app.dispatch(Command::ItemCreate(cmd)).unwrap().items[0];
        self.frame(vec![]);
        self.frame(vec![]);
        id
    }

    fn list_of(&self, id: Id) -> TodoList {
        match &self.app.doc.item(id).unwrap().kind {
            ItemKind::Todo(list) => list.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn texts(&self, id: Id) -> Vec<String> {
        self.list_of(id).tasks.iter().map(|task| task.text.clone()).collect()
    }

    /// A point on screen, from a local point of the card (world units from its top-left corner).
    fn screen(&self, id: Id, local: egui::Vec2) -> Pos2 {
        let item = self.app.doc.item(id).unwrap();
        let transform = self.app.doc.transform_at(item, self.app.time);
        Geo::new(&self.app.canvas.cam, self.app.canvas.rect, &transform).at(local)
    }

    /// The middle of task `index`'s text, its checkbox, or its drag handle, on screen.
    fn row_point(&self, id: Id, index: usize, spot: RowSpot) -> Pos2 {
        let list = self.list_of(id);
        let width = self.app.doc.item(id).unwrap().transform.size.x;
        let row = measure(&self.ctx, &list, width, &self.context()).rows[index];
        let local = match spot {
            RowSpot::Text => vec(v2(row.text_x + 20.0, row.top + LINE_HEIGHT * 0.5)),
            RowSpot::Checkbox => vec(row.checkbox_min()) + egui::Vec2::splat(super::layout::CHECKBOX_SIZE * 0.5),
            RowSpot::Grip => vec(row.grip_center()),
        };
        self.screen(id, local)
    }
}

#[derive(Clone, Copy)]
enum RowSpot {
    Text,
    Checkbox,
    Grip,
}

#[test]
fn enter_adds_the_next_task_and_enter_on_an_empty_task_leaves_the_list() {
    let mut harness = Harness::new("enter");
    let list = harness.list(&["Fog"], v2(0.0, 0.0));
    let at = harness.row_point(list, 0, RowSpot::Text);
    harness.double_click_screen(at);
    let first = harness.list_of(list).tasks[0].id;
    assert_eq!(harness.app.canvas.editing, Some((list, Field::Part(task_part(first)))));
    harness.key(egui::Key::Enter, Modifiers::NONE);
    harness.type_text("Bats");
    assert_eq!(harness.texts(list), ["Fog", "Bats"]);
    harness.key(egui::Key::Enter, Modifiers::NONE);
    assert_eq!(harness.texts(list), ["Fog", "Bats", ""], "a new empty task to type in");
    harness.key(egui::Key::Enter, Modifiers::NONE);
    assert_eq!(harness.texts(list), ["Fog", "Bats"], "the empty task is gone");
    assert_eq!(harness.app.canvas.editing, None, "editing left the list");
}

#[test]
fn tab_makes_a_task_a_subtask_and_shift_tab_brings_it_back() {
    let mut harness = Harness::new("tab");
    let list = harness.list(&["Party", "Cake"], v2(0.0, 0.0));
    let at = harness.row_point(list, 1, RowSpot::Text);
    harness.double_click_screen(at);
    harness.key(egui::Key::Tab, Modifiers::NONE);
    assert_eq!(harness.list_of(list).tasks[1].indent, 1);
    assert_eq!(harness.list_of(list).progress(0).map(|progress| progress.total), Some(1));
    harness.key(egui::Key::Tab, Modifiers::SHIFT);
    assert_eq!(harness.list_of(list).tasks[1].indent, 0);
}

#[test]
fn clicking_a_checkbox_marks_the_task_done_and_again_reopens_it() {
    let mut harness = Harness::new("check");
    let list = harness.list(&["Carve pumpkin"], v2(0.0, 0.0));
    let at = harness.row_point(list, 0, RowSpot::Checkbox);
    harness.click_screen(at);
    assert!(harness.list_of(list).tasks[0].is_done);
    harness.click_screen(at);
    assert!(!harness.list_of(list).tasks[0].is_done);
}

#[test]
fn dragging_a_task_by_its_handle_reorders_it_and_drops_onto_another_list() {
    let mut harness = Harness::new("drag");
    let list = harness.list(&["Fog", "Bats", "Candles"], v2(0.0, 0.0));
    let other = harness.list(&["Rent hall"], v2(400.0, 0.0));
    let card_pos = harness.app.doc.item(list).unwrap().transform.pos;
    let from = harness.row_point(list, 0, RowSpot::Grip);
    let below_candles = harness.row_point(list, 2, RowSpot::Grip) + vec2(0.0, LINE_HEIGHT * 0.4);
    harness.drag_screen(from, below_candles);
    assert_eq!(harness.texts(list), ["Bats", "Candles", "Fog"]);
    let grip = harness.row_point(list, 0, RowSpot::Grip);
    let width = harness.app.doc.item(other).unwrap().transform.size.x;
    let rows = measure(&harness.ctx, &harness.list_of(other), width, &harness.context()).rows;
    let under_rent = harness.screen(other, vec2(GRIP_CENTER_X, rows[0].bottom() + 4.0));
    harness.drag_screen(grip, under_rent);
    assert_eq!(harness.texts(list), ["Candles", "Fog"]);
    assert_eq!(harness.texts(other), ["Rent hall", "Bats"]);
    let card_pos_after = harness.app.doc.item(list).unwrap().transform.pos;
    assert_eq!(card_pos_after, card_pos, "the handle moved the task, not the card");
}

#[test]
fn the_bin_in_the_title_row_deletes_the_done_tasks() {
    let mut harness = Harness::new("bin");
    let list = harness.list(&["Fog", "Bats"], v2(0.0, 0.0));
    let at = harness.row_point(list, 0, RowSpot::Checkbox);
    harness.click_screen(at);
    let width = harness.app.doc.item(list).unwrap().transform.size.x;
    let bin = vec(super::layout::trash_min(width)) + egui::Vec2::splat(super::layout::TRASH_SIZE * 0.5);
    let bin = harness.screen(list, bin);
    harness.click_screen(bin);
    assert_eq!(harness.texts(list), ["Bats"]);
}

#[test]
fn the_details_button_of_a_hovered_task_opens_its_popup_and_escape_closes_it() {
    let mut harness = Harness::new("details");
    let list = harness.list(&["Fog"], v2(0.0, 0.0));
    let width = harness.app.doc.item(list).unwrap().transform.size.x;
    let row = measure(&harness.ctx, &harness.list_of(list), width, &harness.context()).rows[0];
    let button = harness.screen(list, vec2(width - GRIP_CENTER_X, row.top + LINE_HEIGHT * 0.5));
    harness.click_screen(button);
    assert!(super::details::is_open_on(&harness.ctx, list));
    harness.key(egui::Key::Escape, Modifiers::NONE);
    assert!(!super::details::is_open_on(&harness.ctx, list));
}

#[test]
fn escape_in_the_details_popup_keeps_the_card_selected_until_the_next_escape() {
    let mut harness = Harness::new("details-escape-selection");
    let list = harness.list(&["Fog"], v2(0.0, 0.0));
    let width = harness.app.doc.item(list).unwrap().transform.size.x;
    let row = measure(&harness.ctx, &harness.list_of(list), width, &harness.context()).rows[0];
    let button = harness.screen(list, vec2(width - GRIP_CENTER_X, row.top + LINE_HEIGHT * 0.5));
    harness.app.sel.set(list);
    harness.click_screen(button);
    assert!(super::details::is_open_on(&harness.ctx, list));
    harness.key(egui::Key::Escape, Modifiers::NONE);
    assert!(!super::details::is_open_on(&harness.ctx, list), "the first Escape closes the popup");
    assert_eq!(harness.app.sel.items, [list], "and leaves the selection alone");
    harness.key(egui::Key::Escape, Modifiers::NONE);
    assert!(harness.app.sel.items.is_empty(), "the next Escape is the canvas's");
}
