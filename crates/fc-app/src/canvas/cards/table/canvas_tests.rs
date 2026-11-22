//! Headless tests of the table on the canvas: synthetic pointer and key events through `canvas::show`, checking
//! that each gesture arrives in the model as a table command.

use super::layout::{TableHit, TableLayout};
use super::layout_of;
use crate::app::FrankApp;
use crate::canvas::{Field, show};
use eframe::egui::{self, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::ids::{ColumnId, RowId};
use fc_core::kinds::table::cell::Region;
use fc_core::kinds::{ColumnKind, Page, Table, TableColumn, TableRow};
use fc_core::{Command, Id, ItemKind, V2, command, v2};

/// Seconds between two clicks that egui must not read as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;
const SHOT: ColumnId = ColumnId(1);
const LENGTH: ColumnId = ColumnId(2);
const DONE: ColumnId = ColumnId(3);
const PAGE: ColumnId = ColumnId(4);

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl Harness {
    /// An app on a fresh project board.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-table-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let create = command::ProjectCreate { name: "Test".into() };
        let outcome = app.dispatch(Command::ProjectCreate(create)).unwrap();
        app.open_board(outcome.boards[0]);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0 };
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
        self.time_secs += CLICK_PAUSE_SECS;
        let pos = self.screen(world);
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.button(pos, true);
        self.button(pos, false);
        self.frame(vec![]);
    }

    fn double_click(&mut self, world: V2) {
        self.click(world);
        let pos = self.screen(world);
        self.button(pos, true);
        self.button(pos, false);
        self.frame(vec![]);
    }

    fn drag(&mut self, from: V2, to: V2) {
        self.time_secs += CLICK_PAUSE_SECS;
        let (start, end) = (self.screen(from), self.screen(to));
        self.frame(vec![egui::Event::PointerMoved(start)]);
        self.button(start, true);
        for step in 1..=10 {
            self.frame(vec![egui::Event::PointerMoved(start + (end - start) * (step as f32 / 10.0))]);
        }
        self.button(end, false);
        self.frame(vec![]);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![event(true)]);
        self.frame(vec![event(false)]);
    }

    fn type_text(&mut self, text: &str) {
        self.frame(vec![egui::Event::Text(text.into())]);
    }

    /// A shot list: Shot (text), Length (number), Done (checkbox), Page (document); rows Gate and Hall.
    fn table(&mut self) -> Id {
        let column = |id: ColumnId, name: &str, kind: ColumnKind| TableColumn { id, kind, ..TableColumn::named(name) };
        let row = |id: u64, shot: &str| {
            let cells = [(SHOT, shot.to_owned())].into_iter().collect();
            TableRow { id: RowId(id), cells, ..Default::default() }
        };
        let table = Table {
            title: "Shots".into(),
            columns: vec![
                column(SHOT, "Shot", ColumnKind::Text),
                column(LENGTH, "Length", ColumnKind::Number),
                column(DONE, "Done", ColumnKind::Checkbox),
                column(PAGE, "Page", ColumnKind::Document),
            ],
            rows: vec![row(1, "Gate"), row(2, "Hall")],
            region: Some(Region::EnUs),
            ..Default::default()
        };
        let size = layout_of(&table).size;
        let create = command::ItemCreate {
            board: self.app.current,
            kind: ItemKind::Table(table),
            pos: Some(V2::ZERO),
            size: Some(v2(size.x, size.y)),
            name: None,
            wall: None,
            index: None,
        };
        let id = self.app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
        self.frame(vec![]);
        id
    }

    fn table_of(&self, id: Id) -> Table {
        match &self.app.doc.item(id).unwrap().kind {
            ItemKind::Table(table) => table.clone(),
            other => panic!("not a table: {other:?}"),
        }
    }

    fn layout(&self, id: Id) -> TableLayout {
        layout_of(&self.table_of(id))
    }

    /// The world point at a table's local point (world units from its top-left corner).
    fn world(&self, id: Id, local: Pos2) -> V2 {
        let transform = &self.app.doc.item(id).unwrap().transform;
        transform.pos - transform.size * 0.5 + v2(local.x, local.y)
    }

    fn cell_center(&self, id: Id, row: usize, column: usize) -> V2 {
        let center = self.layout(id).cell_rect(row, column).unwrap().center();
        self.world(id, center)
    }

    /// Opens the table with a double-click on its title, then drops the title edit with Escape.
    fn open(&mut self, id: Id) {
        let title = self.world(id, self.layout(id).title.center());
        self.double_click(title);
        self.key(Key::Escape, Modifiers::NONE);
        self.frame(vec![]);
        assert!(self.is_open(id), "Escape drops the title edit, not the table");
    }

    fn is_open(&self, id: Id) -> bool {
        matches!(self.app.canvas.editing, Some((editing, Field::Part(_))) if editing == id)
    }
}

#[test]
fn typing_on_a_selected_cell_and_pressing_enter_stores_it_and_moves_down() {
    let mut harness = Harness::new("type-enter");
    let id = harness.table();
    harness.open(id);
    let first = harness.cell_center(id, 0, 0);
    harness.click(first);
    harness.type_text("Fog");
    harness.frame(vec![]);
    harness.key(Key::Enter, Modifiers::NONE);
    harness.frame(vec![]);
    assert_eq!(harness.table_of(id).cell(0, 0), "Fog");
    // Enter moved to the row below: typing there replaces Hall.
    harness.type_text("Lab");
    harness.frame(vec![]);
    harness.key(Key::Enter, Modifiers::NONE);
    harness.frame(vec![]);
    assert_eq!(harness.table_of(id).cell(1, 0), "Lab");
    assert!(harness.is_open(id), "the table stays open");
}

#[test]
fn double_clicking_a_cell_opens_the_table_editing_it() {
    let mut harness = Harness::new("double-click-cell");
    let id = harness.table();
    let hall = harness.cell_center(id, 1, 0);
    harness.double_click(hall);
    assert!(harness.is_open(id));
    let ctx = harness.ctx.clone();
    assert!(super::open::editing_cell(&ctx, id).is_some_and(|at| at.row == RowId(2) && at.column == SHOT));
    harness.key(Key::Escape, Modifiers::NONE);
    assert_eq!(harness.table_of(id).cell(1, 0), "Hall", "Escape keeps the cell as it was");
    assert!(super::open::editing_cell(&ctx, id).is_none());
}

#[test]
fn tab_stores_a_number_typed_in_the_users_format_and_moves_right() {
    let mut harness = Harness::new("tab-number");
    let id = harness.table();
    harness.open(id);
    let length = harness.cell_center(id, 0, 1);
    harness.click(length);
    harness.type_text("1,234.5");
    harness.frame(vec![]);
    harness.key(Key::Tab, Modifiers::NONE);
    harness.frame(vec![]);
    assert_eq!(harness.table_of(id).cell(0, 1), "1234.5");
    // Tab landed on the checkbox; Enter toggles it.
    harness.key(Key::Enter, Modifiers::NONE);
    harness.frame(vec![]);
    assert_eq!(harness.table_of(id).cell(0, 2), "true");
}

#[test]
fn a_click_on_a_checkbox_cell_of_an_open_table_toggles_it() {
    let mut harness = Harness::new("checkbox");
    let id = harness.table();
    harness.open(id);
    let check = harness.cell_center(id, 1, 2);
    harness.click(check);
    assert_eq!(harness.table_of(id).cell(1, 2), "true");
    harness.click(check);
    assert_eq!(harness.table_of(id).cell(1, 2), "");
}

#[test]
fn add_row_adds_a_row_and_starts_typing_in_it() {
    let mut harness = Harness::new("add-row");
    let id = harness.table();
    harness.open(id);
    let add_row = harness.world(id, harness.layout(id).add_row.center());
    harness.click(add_row);
    harness.frame(vec![]);
    harness.type_text("Crypt");
    harness.key(Key::Enter, Modifiers::NONE);
    harness.frame(vec![]);
    let table = harness.table_of(id);
    assert_eq!(table.rows.len(), 3);
    assert_eq!(table.cell(2, 0), "Crypt");
}

#[test]
fn dragging_a_header_edge_resizes_the_column() {
    let mut harness = Harness::new("resize");
    let id = harness.table();
    harness.open(id);
    let layout = harness.layout(id);
    let edge = Pos2::new(layout.column_x[1], layout.header.center().y);
    assert_eq!(layout.hit(edge), Some(TableHit::ColumnEdge(0)));
    let width = harness.table_of(id).columns[0].width;
    harness.drag(harness.world(id, edge), harness.world(id, edge + vec2(40.0, 0.0)));
    assert_eq!(harness.table_of(id).columns[0].width, width + 40.0);
}

#[test]
fn a_page_card_dropped_on_a_row_becomes_its_page_and_a_double_click_opens_it() {
    let mut harness = Harness::new("row-page");
    let id = harness.table();
    let page = Page { title: "Gate notes".into(), ..Default::default() };
    let below = harness.layout(id).size.y + 120.0;
    let beside = harness.world(id, Pos2::new(140.0, below));
    let create = command::ItemCreate {
        board: harness.app.current,
        kind: ItemKind::Page(page),
        pos: Some(beside),
        size: Some(v2(240.0, 160.0)),
        name: None,
        wall: None,
        index: None,
    };
    let page_id = harness.app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
    harness.frame(vec![]);
    let second_row = harness.cell_center(id, 1, 1);
    harness.drag(beside, second_row);
    let table = harness.table_of(id);
    assert_eq!(table.rows[1].page, Some(page_id));
    assert_eq!(table.cell(1, 0), "Gate notes", "the page's title names the row");
    // Put the page back beside the table, then open it from the row's page cell.
    harness.drag(second_row, beside);
    let page_cell = harness.cell_center(id, 1, 3);
    harness.app.sel.clear();
    harness.double_click(page_cell);
    assert_eq!(harness.app.sel.items, [page_id]);
}
