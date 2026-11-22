//! Headless tests of the kanban on the canvas: synthetic pointer events through `canvas::show`, checking that each
//! gesture arrives in the model as a kanban command.

use super::layout;
use crate::app::FrankApp;
use crate::canvas::{Field, show};
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::ids::{ColumnId, TicketId};
use fc_core::kinds::kanban::TICKET_CARD_SIZE;
use fc_core::kinds::{Kanban, KanbanColumn, Ticket};
use fc_core::{Command, Id, ItemKind, V2, command, v2};

/// Seconds between two clicks that egui must not read as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;
const KANBAN_WIDTH: f32 = 600.0;
const TODO: ColumnId = ColumnId(1);
const DONE: ColumnId = ColumnId(2);
const SCRIPT: TicketId = TicketId(1);

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl Harness {
    /// An app on a fresh project board.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-kanban-test-{}-{name}", std::process::id()));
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

    /// A kanban "To do" (Script, Cast) / "Done" (empty), centred on the origin, sized to its layout.
    fn kanban(&mut self) -> Id {
        let kanban = production();
        let size = layout::layout(&kanban, KANBAN_WIDTH).size;
        let create = command::ItemCreate {
            board: self.app.current,
            kind: ItemKind::Kanban(kanban),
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

    fn kanban_of(&self, id: Id) -> Kanban {
        match &self.app.doc.item(id).unwrap().kind {
            ItemKind::Kanban(kanban) => kanban.clone(),
            other => panic!("not a kanban: {other:?}"),
        }
    }

    /// The world point at a kanban's local point (world units from its top-left corner).
    fn world(&self, id: Id, local: Pos2) -> V2 {
        let transform = &self.app.doc.item(id).unwrap().transform;
        transform.pos - transform.size * 0.5 + v2(local.x, local.y)
    }

    fn ticket_center(&self, id: Id, ticket: TicketId) -> V2 {
        let kanban = self.kanban_of(id);
        let layout = layout::layout(&kanban, self.app.doc.item(id).unwrap().transform.size.x);
        self.world(id, layout.ticket(ticket).unwrap().rect.center())
    }

    fn column_center(&self, id: Id, column: ColumnId) -> V2 {
        let kanban = self.kanban_of(id);
        let layout = layout::layout(&kanban, self.app.doc.item(id).unwrap().transform.size.x);
        self.world(id, layout.column(column).unwrap().frame.center())
    }

    /// Opens the kanban with a double-click on the empty space of its Done column.
    fn open(&mut self, id: Id) {
        let done = self.column_center(id, DONE);
        self.double_click(done);
        assert!(matches!(self.app.canvas.editing, Some((editing, Field::Part(_))) if editing == id));
    }
}

fn production() -> Kanban {
    let column = |id: ColumnId, name: &str| KanbanColumn { id, name: name.into(), color: None };
    let ticket = |id: u64, title: &str| {
        Ticket { id: TicketId(id), column: TODO, title: title.into(), ..Default::default() }
    };
    Kanban {
        title: "Shoot".into(),
        columns: vec![column(TODO, "To do"), column(DONE, "Done")],
        tickets: vec![ticket(SCRIPT.0, "Script"), ticket(2, "Cast")],
    }
}

fn titles_in(kanban: &Kanban, column: ColumnId) -> Vec<String> {
    kanban.tickets_in(column).map(|ticket| ticket.title.clone()).collect()
}

#[test]
fn double_clicking_a_ticket_opens_the_kanban_on_that_ticket() {
    let mut harness = Harness::new("open-ticket");
    let id = harness.kanban();
    let script = harness.ticket_center(id, SCRIPT);
    harness.double_click(script);
    assert!(matches!(harness.app.canvas.editing, Some((editing, Field::Part(_))) if editing == id));
}

#[test]
fn dragging_a_ticket_to_another_column_moves_it_there_with_its_data() {
    let mut harness = Harness::new("drag-ticket");
    let id = harness.kanban();
    harness.open(id);
    let (script, done) = (harness.ticket_center(id, SCRIPT), harness.column_center(id, DONE));
    harness.drag(script, done);
    let kanban = harness.kanban_of(id);
    assert_eq!(titles_in(&kanban, DONE), ["Script"]);
    assert_eq!(titles_in(&kanban, TODO), ["Cast"]);
}

#[test]
fn dragging_a_ticket_out_of_the_kanban_makes_it_a_ticket_card() {
    let mut harness = Harness::new("detach-ticket");
    let id = harness.kanban();
    harness.open(id);
    let script = harness.ticket_center(id, SCRIPT);
    let outside = harness.world(id, Pos2::new(KANBAN_WIDTH + 300.0, 40.0));
    harness.drag(script, outside);
    assert_eq!(titles_in(&harness.kanban_of(id), TODO), ["Cast"]);
    let card = harness.app.doc.items.iter().find(|item| matches!(&item.kind, ItemKind::Ticket(_)));
    let card = card.expect("a ticket card on the board");
    assert!(matches!(&card.kind, ItemKind::Ticket(ticket) if ticket.title == "Script"));
}

#[test]
fn a_ticket_card_dragged_onto_a_column_goes_into_it() {
    let mut harness = Harness::new("attach-card");
    let id = harness.kanban();
    let at = harness.world(id, Pos2::new(KANBAN_WIDTH + 300.0, 40.0));
    let create = command::ItemCreate {
        board: harness.app.current,
        kind: ItemKind::Ticket(Ticket { title: "Fog".into(), ..Default::default() }),
        pos: Some(at),
        size: Some(TICKET_CARD_SIZE),
        name: None,
        wall: None,
        index: None,
    };
    let card = harness.app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
    harness.frame(vec![]);
    let done = harness.column_center(id, DONE);
    harness.drag(at, done);
    assert!(harness.app.doc.item(card).is_none(), "the card became a ticket");
    assert_eq!(titles_in(&harness.kanban_of(id), DONE), ["Fog"]);
}

#[test]
fn dragging_a_column_header_past_another_reorders_the_columns() {
    let mut harness = Harness::new("drag-column");
    let id = harness.kanban();
    harness.open(id);
    let kanban = harness.kanban_of(id);
    let kanban_layout = layout::layout(&kanban, KANBAN_WIDTH);
    let todo_header = harness.world(id, kanban_layout.column(TODO).unwrap().header.center());
    let past_done = harness.world(id, kanban_layout.column(DONE).unwrap().header.right_center());
    harness.drag(todo_header, past_done);
    let order: Vec<ColumnId> = harness.kanban_of(id).columns.iter().map(|column| column.id).collect();
    assert_eq!(order, [DONE, TODO]);
}

#[test]
fn add_ticket_takes_a_title_and_enter_adds_it_to_the_column() {
    let mut harness = Harness::new("add-ticket");
    let id = harness.kanban();
    harness.open(id);
    let kanban = harness.kanban_of(id);
    let add = harness.world(id, layout::layout(&kanban, KANBAN_WIDTH).column(DONE).unwrap().add_ticket.center());
    harness.click(add);
    harness.frame(vec![egui::Event::Text("Rent a hearse".into())]);
    let enter = |pressed| egui::Event::Key {
        key: egui::Key::Enter,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![enter(true)]);
    harness.frame(vec![enter(false)]);
    harness.frame(vec![]);
    assert_eq!(titles_in(&harness.kanban_of(id), DONE), ["Rent a hearse"]);
}
