//! Headless organisation UI: drives the canvas and the bottom-left island with synthetic input and checks the model
//! changed through commands.

use super::{badges, favourites, labels, tray};
use crate::app::FrankApp;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::favourites::{FavouriteAdd, FavouriteCommand, FavouriteTarget};
use fc_core::labels::{LabelCommand, LabelDelete};
use fc_core::trash::{TrashCommand, TrashRestore};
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

    /// One frame of the sidebar's Favourites section alone.
    fn sidebar_frame(&mut self, events: Vec<egui::Event>) {
        self.time_secs += 1.0 / 60.0;
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 800.0));
        let time = Some(self.time_secs);
        let input = egui::RawInput { screen_rect: Some(screen), time, events, ..Default::default() };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| favourites::sidebar(app, ui));
        output.textures_delta.clear();
    }

    /// Drags from `from` to `to` over the sidebar: press, six moves, let go.
    fn drag_in_sidebar(&mut self, from: Pos2, to: Pos2) {
        let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
        self.sidebar_frame(vec![egui::Event::PointerMoved(from)]);
        self.sidebar_frame(vec![egui::Event::PointerButton { pos: from, button, pressed: true, modifiers }]);
        for step in 1..=6 {
            let pos = from + (to - from) * (step as f32 / 6.0);
            self.sidebar_frame(vec![egui::Event::PointerMoved(pos)]);
        }
        self.sidebar_frame(vec![egui::Event::PointerButton { pos: to, button, pressed: false, modifiers }]);
        self.sidebar_frame(vec![]);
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

#[test]
fn the_trash_button_of_a_tray_entry_deletes_it_and_the_trash_restores_it_into_the_tray() {
    let mut harness = Harness::new("tray-delete");
    let note = harness.note(V2::ZERO);
    let send = TraySend { board: harness.app.current, items: vec![note] };
    harness.app.dispatch(Command::Tray(TrayCommand::Send(send))).unwrap();
    harness.app.organise_ui.is_tray_open = true;
    for _ in 0..3 {
        harness.frame(vec![], None);
    }
    let row = harness.ctx.read_response(tray::island_entry_id(note)).expect("the entry is listed").rect;
    // The button shows while the pointer is on the row.
    harness.frame(vec![egui::Event::PointerMoved(row.center())], None);
    harness.frame(vec![egui::Event::PointerMoved(row.center())], None);
    let button = tray::delete_button_rect(row).center();
    harness.frame(vec![egui::Event::PointerMoved(button)], None);

    harness.button(button, true, None);
    harness.button(button, false, None);
    harness.frame(vec![], None);

    assert_eq!(harness.app.doc.tray.count(), 0, "the entry left the tray");
    assert!(harness.app.doc.item(note).is_none(), "and was not placed on the canvas on the way");
    assert_eq!(harness.app.ws.trash.len(), 1);
    assert!(harness.app.status.contains("trash"), "{}", harness.app.status);

    let entry = harness.app.ws.trash[0].id;
    harness.app.dispatch(Command::Trash(TrashCommand::Restore(TrashRestore { entries: vec![entry] }))).unwrap();
    assert_eq!(harness.app.doc.tray.count(), 1, "restoring puts it back in the tray");
}

#[test]
fn clicking_a_tray_entry_places_it_and_does_not_delete_it() {
    let mut harness = Harness::new("tray-click");
    let note = harness.note(V2::ZERO);
    let send = TraySend { board: harness.app.current, items: vec![note] };
    harness.app.dispatch(Command::Tray(TrayCommand::Send(send))).unwrap();
    harness.app.organise_ui.is_tray_open = true;
    for _ in 0..3 {
        harness.frame(vec![], None);
    }
    let row = harness.ctx.read_response(tray::island_entry_id(note)).expect("the entry is listed").rect;
    // Away from the trash button, on the thumbnail.
    let on_thumbnail = row.left_center() + vec2(30.0, 0.0);
    harness.frame(vec![egui::Event::PointerMoved(on_thumbnail)], None);
    harness.button(on_thumbnail, true, None);
    harness.button(on_thumbnail, false, None);
    harness.frame(vec![], None);

    assert!(harness.app.doc.item(note).is_some(), "it is on the canvas");
    assert!(harness.app.ws.trash.is_empty(), "nothing went to the trash");
}

#[test]
fn right_clicking_a_tray_entry_opens_its_menu() {
    let mut harness = Harness::new("tray-menu");
    let note = harness.note(V2::ZERO);
    let send = TraySend { board: harness.app.current, items: vec![note] };
    harness.app.dispatch(Command::Tray(TrayCommand::Send(send))).unwrap();
    harness.app.organise_ui.is_tray_open = true;
    for _ in 0..3 {
        harness.frame(vec![], None);
    }
    let row = harness.ctx.read_response(tray::island_entry_id(note)).expect("the entry is listed").rect;
    let at = row.left_center() + vec2(30.0, 0.0);
    harness.frame(vec![egui::Event::PointerMoved(at)], None);
    let secondary = |pressed| egui::Event::PointerButton {
        pos: at,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![secondary(true)], None);
    harness.frame(vec![secondary(false)], None);
    harness.frame(vec![], None);
    assert!(egui::Popup::is_any_open(&harness.ctx), "the entry's menu is open");
}

#[test]
fn dragging_a_favourite_in_front_of_another_reorders_the_list_and_letting_go_outside_it_does_nothing() {
    let mut harness = Harness::new("favourite-drag");
    let home = harness.app.current;
    let mut targets = vec![FavouriteTarget::Board { board: home }];
    for name in ["Cellar", "Attic"] {
        let kind = BoardKind::Board;
        let create = command::BoardCreate { parent: home, name: name.into(), kind, at: None, wall: None, index: None };
        let board = harness.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
        targets.push(FavouriteTarget::Board { board });
    }
    for target in &targets {
        let add = FavouriteCommand::Add(FavouriteAdd { target: *target });
        harness.app.dispatch(Command::Favourite(add)).unwrap();
    }
    for _ in 0..3 {
        harness.sidebar_frame(vec![]);
    }
    let rect_of = |harness: &Harness, target: FavouriteTarget| {
        harness.ctx.read_response(favourites::row_id(target)).expect("the row is listed").rect
    };

    let last = rect_of(&harness, targets[2]).center();
    let above_first = rect_of(&harness, targets[0]).left_top() + vec2(40.0, 3.0);
    harness.drag_in_sidebar(last, above_first);
    assert_eq!(harness.app.ws.favourites, [targets[2], targets[0], targets[1]]);

    for _ in 0..2 {
        harness.sidebar_frame(vec![]);
    }
    let first = rect_of(&harness, targets[2]).center();
    harness.drag_in_sidebar(first, Pos2::new(200.0, 700.0));
    assert_eq!(harness.app.ws.favourites, [targets[2], targets[0], targets[1]], "dropped outside the list");
}

#[test]
fn a_click_on_a_favourite_row_opens_it_and_does_not_move_it() {
    let mut harness = Harness::new("favourite-click");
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
    let targets = [FavouriteTarget::Board { board: home }, FavouriteTarget::Board { board: cellar }];
    for target in targets {
        let add = FavouriteCommand::Add(FavouriteAdd { target });
        harness.app.dispatch(Command::Favourite(add)).unwrap();
    }
    for _ in 0..3 {
        harness.sidebar_frame(vec![]);
    }
    let at = harness.ctx.read_response(favourites::row_id(targets[1])).expect("listed").rect.center();
    let (button, modifiers) = (PointerButton::Primary, Modifiers::NONE);
    harness.sidebar_frame(vec![egui::Event::PointerMoved(at)]);
    harness.sidebar_frame(vec![egui::Event::PointerButton { pos: at, button, pressed: true, modifiers }]);
    harness.sidebar_frame(vec![egui::Event::PointerButton { pos: at, button, pressed: false, modifiers }]);
    harness.sidebar_frame(vec![]);

    assert_eq!(harness.app.current, cellar);
    assert_eq!(harness.app.ws.favourites, targets, "the order is as it was");
}
