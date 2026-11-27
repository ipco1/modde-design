//! Headless organisation UI: drives the canvas and the bottom-left island with synthetic input and checks the model
//! changed through commands.

use super::{badges, favourites, labels, tray};
use crate::app::FrankApp;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::favourites::FavouriteTarget;
use fc_core::labels::{LabelCommand, LabelDelete};
use fc_core::tray::{TrayCommand, TraySend};
use fc_core::{BoardKind, Command, Id, ItemKind, V2, command, v2};

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl Harness {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-organise-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let outcome = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Manor".into() })).unwrap();
        app.open_board(outcome.boards[0]);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0 };
        for _ in 0..12 {
            harness.frame(vec![], None);
        }
        harness
    }

    /// One frame of the canvas and the island. `dragging` is put in egui's drag-and-drop slot first.
    fn frame(&mut self, events: Vec<egui::Event>, dragging: Option<tray::TrayDrag>) {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            if let Some(payload) = dragging {
                egui::DragAndDrop::set_payload(ui.ctx(), payload);
            }
            crate::canvas::show(app, ui);
            let rect = app.canvas.rect;
            tray::show(app, ui, rect);
        });
        output.textures_delta.clear();
    }

    fn button(&mut self, pos: Pos2, pressed: bool, dragging: Option<tray::TrayDrag>) {
        let button = PointerButton::Primary;
        let event = egui::Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        self.frame(vec![egui::Event::PointerMoved(pos), event], dragging);
    }

    fn note(&mut self, pos: V2) -> Id {
        let create = command::ItemCreate {
            board: self.app.current,
            kind: ItemKind::Note { text: "fog".into() },
            pos: Some(pos),
            size: Some(v2(240.0, 120.0)),
            name: None,
            wall: None,
            index: None,
        };
        self.app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    fn screen(&self, world: V2) -> Pos2 {
        self.app.canvas.cam.to_screen(self.app.canvas.rect, world)
    }
}

#[test]
fn clicking_your_reaction_chip_takes_it_off() {
    let mut harness = Harness::new("chip");
    let note = harness.note(V2::ZERO);
    badges::set_reaction(&mut harness.app, note, Some("👻".into()));
    harness.frame(vec![], None);
    harness.frame(vec![], None);
    let item = harness.app.doc.item(note).unwrap().transform;
    // The chip sits in the card's footer: 12 world units in from the right and the bottom, 20 tall.
    let on_chip = harness.screen(item.pos + item.size * 0.5 - v2(20.0, 22.0));
    harness.frame(vec![egui::Event::PointerMoved(on_chip)], None);
    harness.button(on_chip, true, None);
    harness.button(on_chip, false, None);
    harness.frame(vec![], None);
    assert!(harness.app.doc.item(note).unwrap().reactions.is_empty(), "the chip click took the reaction off");
}

#[test]
fn a_label_made_from_the_picker_goes_on_the_selection_and_the_filter_finds_it() {
    let mut harness = Harness::new("labels");
    let tagged = harness.note(V2::ZERO);
    let other = harness.note(v2(600.0, 0.0));
    labels::create_and_assign(&mut harness.app, "Fog", &[tagged]);
    let label = harness.app.doc.item(tagged).unwrap().labels[0];
    assert!(harness.app.doc.item(other).unwrap().labels.is_empty());

    labels::toggle_filter(&mut harness.app, label);
    let matches = labels::filter_matches(&mut harness.app).unwrap().clone();
    assert_eq!(matches.into_iter().collect::<Vec<_>>(), vec![tagged]);
    harness.frame(vec![], None);

    harness.app.dispatch(Command::Label(LabelCommand::Delete(LabelDelete { label }))).unwrap();
    assert!(labels::filter_matches(&mut harness.app).is_none(), "the filter ends with its label");
}

#[test]
fn a_tray_entry_dropped_on_the_canvas_lands_under_the_pointer_and_is_selected() {
    let mut harness = Harness::new("tray");
    let note = harness.note(V2::ZERO);
    let send = TraySend { board: harness.app.current, items: vec![note] };
    harness.app.dispatch(Command::Tray(TrayCommand::Send(send))).unwrap();
    harness.frame(vec![], None);
    let target = v2(300.0, 200.0);
    let screen = harness.screen(target);
    let dragging = Some(tray::TrayDrag(note));
    harness.frame(vec![egui::Event::PointerMoved(screen)], dragging);
    harness.button(screen, true, dragging);
    harness.frame(vec![egui::Event::PointerMoved(screen + vec2(1.0, 1.0))], dragging);
    harness.button(screen, false, dragging);
    harness.frame(vec![], None);

    let placed = harness.app.doc.item(note).expect("placed on the canvas").transform.pos;
    assert!((placed - target).length() < 4.0, "{placed:?}");
    assert_eq!(harness.app.sel.items, vec![note]);
    assert_eq!(harness.app.doc.tray.count(), 0);
}

#[test]
fn opening_a_favourite_item_opens_its_board_with_the_item_selected() {
    let mut harness = Harness::new("favourite");
    let home = harness.app.current;
    let create = command::BoardCreate {
        parent: home,
        name: "Cellar".into(),
        kind: BoardKind::Board,
        at: None,
        wall: None,
        index: None,
    };
    let cellar = harness.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
    harness.app.open_board(cellar);
    let note = harness.note(V2::ZERO);
    harness.app.open_board(home);

    favourites::open_target(&mut harness.app, FavouriteTarget::Item { board: cellar, item: note });

    assert_eq!(harness.app.current, cellar);
    assert_eq!(harness.app.sel.items, vec![note]);
}
