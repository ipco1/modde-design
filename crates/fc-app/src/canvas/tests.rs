//! Headless canvas: drives `show` with synthetic pointer events and checks that the model
//! changed through commands as a user would expect.

use super::{Field, show};
use crate::app::FrankApp;
use crate::tool::Tool;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::{BoardId, BoardKind, Command, Id, ItemKind, PathPoint, V2, command, v2, wall};

/// Seconds between two clicks that egui must not read as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
    _dir: std::path::PathBuf,
}

impl Harness {
    /// An app on a fresh, empty project board.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-canvas-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let create = command::ProjectCreate { name: "Test".into() };
        let outcome = app.dispatch(Command::ProjectCreate(create)).unwrap();
        app.open_board(outcome.boards[0]);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0, _dir: dir };
        for _ in 0..12 {
            harness.frame(vec![]); // let the startup fit settle
        }
        harness
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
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

    fn screen(&self, world: V2) -> Pos2 {
        self.app.canvas.cam.to_screen(self.app.canvas.rect, world)
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        let button = PointerButton::Primary;
        let event = egui::Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(pos), event]);
    }

    fn click(&mut self, world: V2) {
        let pos = self.screen(world);
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.button(pos, true);
        self.button(pos, false);
        self.frame(vec![]);
    }

    fn double_click(&mut self, world: V2) {
        self.time_secs += CLICK_PAUSE_SECS;
        self.click(world);
        self.click(world);
    }

    fn drag(&mut self, from: V2, to: V2) {
        let (start, end) = (self.screen(from), self.screen(to));
        self.frame(vec![egui::Event::PointerMoved(start)]);
        self.button(start, true);
        for step in 1..=10 {
            self.frame(vec![egui::Event::PointerMoved(start + (end - start) * (step as f32 / 10.0))]);
        }
        self.button(end, false);
        self.frame(vec![]);
    }

    fn key(&mut self, key: egui::Key, modifiers: Modifiers) {
        let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![event(true)]);
        self.frame(vec![event(false)]);
        self.frame(vec![]);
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

    fn text_of(&self, id: Id) -> String {
        match &self.app.doc.item(id).unwrap().kind {
            ItemKind::Note { text } => text.clone(),
            _ => panic!("not a note"),
        }
    }
}

#[test]
fn note_tool_click_creates_a_note_and_typing_edits_it() {
    let mut harness = Harness::new("note");
    harness.app.set_tool(Tool::Note);
    harness.click(v2(100.0, 50.0));
    assert_eq!(harness.app.doc.items.len(), 1);
    let note = &harness.app.doc.items[0];
    assert!(matches!(note.kind, ItemKind::Note { .. }));
    assert!((note.transform.pos - v2(100.0, 50.0)).length() < 1.0, "{:?}", note.transform.pos);
    assert_eq!(harness.app.tool, Tool::Select);
    assert_eq!(harness.app.canvas.editing.map(|(id, _)| id), Some(note.id));
    let id = note.id;

    harness.frame(vec![egui::Event::Text("Boo".into())]);
    harness.frame(vec![]);
    assert_eq!(harness.text_of(id), "Boo");
}

/// Board tool click → name editor; returns the new board's id after typing `name` and pressing `end`.
fn new_board_named(harness: &mut Harness, name: &str, end: egui::Key) -> BoardId {
    harness.time_secs += CLICK_PAUSE_SECS;
    harness.app.set_tool(Tool::Board);
    harness.click(v2(0.0, 0.0));
    let card = harness.app.sel.single().unwrap();
    let ItemKind::BoardRef { board } = harness.app.doc.item(card).unwrap().kind else { panic!("not a board card") };
    assert!(harness.app.canvas.editing == Some((card, Field::Title)));
    // Select the whole name and replace it.
    let select_all = egui::Event::Key {
        key: egui::Key::A,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::COMMAND,
    };
    harness.frame(vec![select_all, egui::Event::Text(name.into())]);
    assert_eq!(harness.app.ws.board(board).unwrap().name, "New board", "renamed only on commit");
    harness.key(end, Modifiers::NONE);
    assert!(harness.app.canvas.editing.is_none());
    board
}

#[test]
fn board_card_rename_commits_on_enter_and_cancels_on_escape() {
    let mut harness = Harness::new("rename");
    let board = new_board_named(&mut harness, "Crypt", egui::Key::Enter);
    assert_eq!(harness.app.ws.board(board).unwrap().name, "Crypt");
    let board = new_board_named(&mut harness, "Nope", egui::Key::Escape);
    assert_eq!(harness.app.ws.board(board).unwrap().name, "New board");
}

#[test]
fn double_clicking_a_board_card_opens_the_board() {
    let mut harness = Harness::new("open");
    let create = command::BoardCreate {
        parent: harness.app.current,
        name: "Crypt".into(),
        kind: BoardKind::Board,
        at: Some(v2(0.0, 0.0)),
        wall: None,
        index: None,
    };
    let card = harness.app.dispatch(Command::BoardCreate(create)).unwrap().items[0];
    let card_item = harness.app.doc.item(card).unwrap();
    let ItemKind::BoardRef { board } = card_item.kind else { panic!("not a board card") };
    // Above the name row, which renames instead.
    let thumbnail = card_item.transform.pos - v2(0.0, card_item.transform.size.y * 0.25);
    harness.frame(vec![]);
    harness.double_click(thumbnail);
    assert_eq!(harness.app.current, board);
}

#[test]
fn double_clicking_empty_space_adds_a_note_and_edits_it() {
    let mut harness = Harness::new("double-click");
    harness.double_click(v2(0.0, 0.0));
    assert_eq!(harness.app.doc.items.len(), 1);
    let note = &harness.app.doc.items[0];
    assert!(matches!(note.kind, ItemKind::Note { .. }));
    assert_eq!(harness.app.canvas.editing, Some((note.id, Field::Main)));
}

#[test]
fn a_connect_drag_from_a_note_to_empty_space_branches_a_new_linked_note() {
    let mut harness = Harness::new("branch");
    let from = harness.create(ItemKind::Note { text: "a".into() }, v2(0.0, 0.0), v2(220.0, 120.0));
    harness.frame(vec![]);
    harness.app.set_tool(Tool::Connect);
    harness.drag(v2(0.0, 0.0), v2(500.0, 0.0));
    assert_eq!(harness.app.doc.items.len(), 2);
    let branch = harness.app.doc.items.iter().find(|item| item.id != from).unwrap();
    assert!(matches!(branch.kind, ItemKind::Note { .. }));
    let link = &harness.app.doc.links[0];
    assert_eq!((link.from.item_id(), link.to.item_id()), (Some(from), Some(branch.id)));
    assert_eq!(harness.app.sel.link, Some(link.id));
}

#[test]
fn dragging_a_card_moves_it() {
    let mut harness = Harness::new("move");
    let id = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(120.0, 120.0));
    harness.frame(vec![]);
    harness.drag(v2(0.0, 0.0), v2(150.0, 40.0));
    let pos = harness.app.doc.item(id).unwrap().transform.pos;
    assert!((pos - v2(150.0, 40.0)).length() < 1.0, "{pos:?}");
    assert_eq!(harness.app.sel.items, vec![id]);
}

#[test]
fn dropping_a_card_on_a_wall_stacks_it_and_dragging_out_detaches_it() {
    let mut harness = Harness::new("wall");
    let wall_size = v2(wall::DEFAULT_WIDTH, wall::EMPTY_HEIGHT);
    let wall_id = harness.create(ItemKind::Wall { title: "Mood".into() }, v2(0.0, 0.0), wall_size);
    let note = harness.create(ItemKind::Note { text: "a".into() }, v2(600.0, 0.0), v2(220.0, 120.0));
    harness.frame(vec![]);
    harness.drag(v2(600.0, 0.0), v2(0.0, 10.0));
    assert_eq!(harness.app.doc.item(note).unwrap().parent, Some(wall_id));
    let pos = harness.app.doc.item(note).unwrap().transform.pos;
    harness.drag(pos, pos + v2(700.0, 0.0));
    assert_eq!(harness.app.doc.item(note).unwrap().parent, None);
}

/// Drags the bottom-right resize handle of `id` by `delta` (world units).
fn resize(harness: &mut Harness, id: Id, delta: V2) {
    harness.app.sel.set(id);
    harness.frame(vec![]);
    let corner = harness.app.doc.item(id).unwrap().transform.corners()[2];
    harness.time_secs += CLICK_PAUSE_SECS;
    harness.drag(corner, corner + delta);
}

#[test]
fn resizing_a_path_scales_its_points_from_the_drag_start() {
    let mut harness = Harness::new("resize-path");
    let points =
        vec![PathPoint { p: v2(0.0, 0.0), handle: V2::ZERO }, PathPoint { p: v2(100.0, 100.0), handle: V2::ZERO }];
    let create = command::PathCreate { board: harness.app.current, points, closed: false, name: None };
    let path = harness.app.dispatch(Command::PathCreate(create)).unwrap().items[0];
    resize(&mut harness, path, v2(100.0, 100.0));
    let item = harness.app.doc.item(path).unwrap();
    assert!((item.transform.size - v2(200.0, 200.0)).length() < 1.0, "{:?}", item.transform.size);
    let ItemKind::Path { points, .. } = &item.kind else { unreachable!() };
    assert!((points[1].p - v2(100.0, 100.0)).length() < 1.0, "{:?}", points[1].p);
}

#[test]
fn resizing_a_text_label_scales_its_font_from_the_drag_start() {
    let mut harness = Harness::new("resize-text");
    let label = ItemKind::Text { text: "Boo".into(), font_size: 24.0 };
    let text = harness.create(label, v2(400.0, 0.0), v2(60.0, 30.0));
    harness.frame(vec![]); // auto-fit to the text
    let start_size = harness.app.doc.item(text).unwrap().transform.size;
    resize(&mut harness, text, start_size); // aspect is locked: double both sides
    let ItemKind::Text { font_size, .. } = harness.app.doc.item(text).unwrap().kind else { unreachable!() };
    assert!((font_size - 48.0).abs() < 1.5, "{font_size}");
}

#[test]
fn rect_tool_drag_creates_a_rect_of_that_size() {
    let mut harness = Harness::new("rect");
    harness.app.set_tool(Tool::Rect);
    harness.drag(v2(0.0, 0.0), v2(200.0, 100.0));
    assert_eq!(harness.app.doc.items.len(), 1);
    let transform = harness.app.doc.items[0].transform;
    assert!((transform.size - v2(200.0, 100.0)).length() < 2.0, "{:?}", transform.size);
    assert!((transform.pos - v2(100.0, 50.0)).length() < 2.0, "{:?}", transform.pos);
    assert_eq!(harness.app.tool, Tool::Select);
}

#[test]
fn every_new_item_kind_draws_a_card_that_selects_and_moves() {
    let mut harness = Harness::new("kinds");
    // Swatch and Font point at a project colour or font, so they are left out here (fc-mcp's tests create them).
    let kinds = [
        serde_json::json!({ "Page": { "title": "Plot", "content": "# Act I" } }),
        serde_json::json!({ "Bookmark": { "url": "https://vimeo.com/76979871" } }),
        serde_json::json!({ "Map": { "name": "Manor" } }),
        serde_json::json!({ "File": { "file_name": "script.pdf" } }),
        serde_json::json!({
            "ImageStack": { "images": [{ "asset": "a.png", "media": "Image", "size": { "x": 100, "y": 80 } }] }
        }),
        serde_json::json!({ "Todo": { "title": "Props" } }),
        serde_json::json!({ "Table": {} }),
        serde_json::json!({ "Kanban": {} }),
        serde_json::json!({ "Drawing": {} }),
        serde_json::json!({ "Comment": {} }),
        serde_json::json!({ "Audio": { "url": "https://example.com/howl.mp3" } }),
    ];
    let mut cards = Vec::new();
    for (index, kind) in kinds.into_iter().enumerate() {
        let kind: ItemKind = serde_json::from_value(kind).unwrap();
        let pos = v2(index as f32 * 700.0, 0.0);
        cards.push((harness.create(kind, pos, v2(240.0, 160.0)), pos));
    }
    harness.frame(vec![]);
    let rect = harness.app.canvas.rect;
    super::camera::fit(&mut harness.app, rect);
    harness.frame(vec![]);
    for (id, pos) in cards {
        harness.click(pos);
        assert_eq!(harness.app.sel.items, vec![id]);
        harness.drag(pos, pos + v2(0.0, 400.0));
        let moved = harness.app.doc.item(id).unwrap().transform.pos;
        assert!((moved.y - 400.0).abs() < 1.0, "{moved:?}");
    }
}

#[test]
fn editing_a_part_the_card_does_not_have_ends_editing() {
    let mut harness = Harness::new("part");
    let note = harness.create(ItemKind::Note { text: "a".into() }, v2(0.0, 0.0), v2(220.0, 120.0));
    let part = super::Part { id: 7, aspect: 0 };
    harness.app.canvas.start_editing(note, Field::Part(part));
    harness.frame(vec![]);
    assert_eq!(harness.app.canvas.editing, None, "a note has no parts, so its card's edit_part says None");
}

/// Every string painted in one frame, in paint order.
fn painted_texts(harness: &mut Harness) -> Vec<String> {
    fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_owned()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|inner| collect(inner, out)),
            _ => {}
        }
    }
    harness.time_secs += 1.0 / 60.0;
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
    let input = egui::RawInput { screen_rect: Some(screen), time: Some(harness.time_secs), ..Default::default() };
    let app = &mut harness.app;
    let output = harness.ctx.run_ui(input, |ui| show(app, ui));
    let mut texts = Vec::new();
    output.shapes.iter().for_each(|clipped| collect(&clipped.shape, &mut texts));
    texts
}

#[test]
fn a_to_do_task_shared_with_a_kanban_shows_the_name_of_its_column_as_a_chip() {
    use fc_core::tasks::{TaskCommand, TaskLink, TodoTaskAt};
    let mut harness = Harness::new("state-chip");
    let board = harness.app.current;
    let tasks = serde_json::json!({ "Todo": { "tasks": [{ "text": "Fog" }] } });
    let todo: ItemKind = serde_json::from_value(tasks).unwrap();
    let list = harness.create(todo, v2(0.0, 0.0), v2(320.0, 160.0));
    let columns = serde_json::json!([{ "name": "Backlog" }, { "name": "Haunting" }]);
    let kanban: ItemKind = serde_json::from_value(serde_json::json!({ "Kanban": { "columns": columns } })).unwrap();
    // Far outside the view, so the only "Backlog" on screen is the chip.
    let kanban = harness.create(kanban, v2(9_000.0, 0.0), v2(900.0, 500.0));
    harness.frame(vec![]);
    let ItemKind::Todo(list_data) = &harness.app.doc.item(list).unwrap().kind else { panic!("a to-do list") };
    let task = TodoTaskAt { board, item: list, task: list_data.tasks[0].id };
    let before = painted_texts(&mut harness);
    assert!(!before.iter().any(|text| text == "Backlog"), "an unshared task has no state chip: {before:?}");

    let link = TaskLink { task, kanban_board: None, kanban, column: None };
    harness.app.dispatch(Command::Task(TaskCommand::Link(link))).unwrap();
    harness.frame(vec![]);
    let after = painted_texts(&mut harness);

    assert!(after.iter().any(|text| text == "Backlog"), "the first column is its state: {after:?}");
}

