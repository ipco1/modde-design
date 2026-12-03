//! Headless tests of the canvas view (DR3): pan, zoom, fits, minimap, scrollbars and the double-click setting,
//! driven through `show` with synthetic input like a user would.

use super::show;
use crate::app::FrankApp;
use eframe::egui::{self, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::{Command, Id, ItemKind, V2, command, v2};

/// Seconds between two clicks that egui must not read as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;
const SCREEN: Rect = Rect { min: Pos2::ZERO, max: Pos2 { x: 1200.0, y: 800.0 } };

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
}

impl Harness {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-canvas-view-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let create = command::ProjectCreate { name: "View".into() };
        let outcome = app.dispatch(Command::ProjectCreate(create)).unwrap();
        app.open_board(outcome.boards[0]);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0 };
        for _ in 0..12 {
            harness.frame(vec![]);
        }
        harness
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.frame_with(events, Modifiers::NONE);
    }

    fn frame_with(&mut self, mut events: Vec<egui::Event>, modifiers: Modifiers) {
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| show(app, ui));
        output.textures_delta.clear();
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
        let id = self.app.dispatch(Command::ItemCreate(cmd)).unwrap().items[0];
        self.frame(vec![]);
        id
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.ctx_frame_with_shortcuts(vec![event(true)], modifiers);
        self.ctx_frame_with_shortcuts(vec![event(false)], modifiers);
    }

    /// A frame that runs the shortcuts first, as the app's frame loop does.
    fn ctx_frame_with_shortcuts(&mut self, mut events: Vec<egui::Event>, modifiers: Modifiers) {
        events.insert(0, egui::Event::ModifiersChanged(modifiers));
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            crate::shortcuts::handle(app, ui.ctx());
            show(app, ui);
        });
        output.textures_delta.clear();
    }

    /// A primary-button drag from `start` to `end` (screen points), in 10 steps, with `modifiers` held.
    fn drag_screen(&mut self, start: Pos2, end: Pos2, modifiers: Modifiers) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        };
        self.frame_with(vec![egui::Event::PointerMoved(start)], modifiers);
        self.frame_with(vec![button(start, true)], modifiers);
        for step in 1..=10 {
            let pos = start + (end - start) * (step as f32 / 10.0);
            self.frame_with(vec![egui::Event::PointerMoved(pos)], modifiers);
        }
        self.frame_with(vec![button(end, false)], modifiers);
        self.frame(vec![]);
    }

    fn screen(&self, world: V2) -> Pos2 {
        self.app.canvas.cam.to_screen(self.app.canvas.rect, world)
    }
}

fn space_down() -> egui::Event {
    egui::Event::Key { key: Key::Space, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE }
}

#[test]
fn space_drag_pans_the_view_instead_of_moving_the_card_under_it() {
    let mut harness = Harness::new("space-pan");
    let card = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(200.0, 200.0));
    let start = harness.screen(v2(0.0, 0.0));
    let offset_before = harness.app.canvas.cam.offset;
    harness.frame(vec![space_down()]);
    harness.drag_screen(start, start + vec2(150.0, 60.0), Modifiers::NONE);
    let moved = harness.app.canvas.cam.offset - offset_before;
    assert!((moved - vec2(150.0, 60.0)).length() < 2.0, "{moved:?}");
    assert_eq!(harness.app.doc.item(card).unwrap().transform.pos, v2(0.0, 0.0), "the card stays put");
}

#[test]
fn a_pinch_zooms_around_the_pointer() {
    let mut harness = Harness::new("pinch");
    let pointer = Pos2::new(400.0, 300.0);
    let world_before = harness.app.canvas.cam.to_world(harness.app.canvas.rect, pointer);
    let zoom_before = harness.app.canvas.cam.zoom;
    harness.frame(vec![egui::Event::PointerMoved(pointer), egui::Event::Zoom(1.5)]);
    assert!((harness.app.canvas.cam.zoom / zoom_before - 1.5).abs() < 1e-3, "{}", harness.app.canvas.cam.zoom);
    let world_after = harness.app.canvas.cam.to_world(harness.app.canvas.rect, pointer);
    assert!((world_after - world_before).length() < 0.5, "the point under the fingers stays there");
}

#[test]
fn shift_2_fits_the_selection_and_shift_0_goes_back_to_100_percent() {
    let mut harness = Harness::new("fit-selection");
    harness.create(ItemKind::Rect { radius: 0.0 }, v2(-3000.0, 0.0), v2(100.0, 100.0));
    let small = harness.create(ItemKind::Rect { radius: 0.0 }, v2(3000.0, 500.0), v2(100.0, 100.0));
    harness.app.sel.set(small);
    harness.key(Key::Num2, Modifiers::SHIFT);
    harness.frame(vec![]);
    let rect = harness.app.canvas.rect;
    let center = harness.app.canvas.cam.to_world(rect, rect.center());
    assert!((center - v2(3000.0, 500.0)).length() < 1.0, "{center:?}");
    assert!(harness.app.canvas.cam.zoom > 1.0, "a small card fills the view: {}", harness.app.canvas.cam.zoom);
    harness.key(Key::Num0, Modifiers::SHIFT);
    assert!((harness.app.canvas.cam.zoom - 1.0).abs() < 1e-6);
}

impl Harness {
    fn double_click_screen(&mut self, pos: Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.time_secs += CLICK_PAUSE_SECS;
        for _ in 0..2 {
            self.frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            self.frame(vec![button(false)]);
        }
        self.frame(vec![]);
    }
}

#[test]
fn with_the_setting_off_double_clicking_empty_canvas_adds_nothing() {
    let mut harness = Harness::new("double-click-off");
    harness.app.canvas.view.prefs.double_click_creates_note = false;
    harness.double_click_screen(harness.screen(v2(0.0, 0.0)));
    assert!(harness.app.doc.items.is_empty());
    harness.app.canvas.view.prefs.double_click_creates_note = true;
    harness.double_click_screen(harness.screen(v2(400.0, 0.0)));
    assert_eq!(harness.app.doc.items.len(), 1, "back on, the same gesture adds a note");
}

#[test]
fn clicking_the_minimap_centres_the_view_on_that_spot() {
    let mut harness = Harness::new("minimap");
    harness.create(ItemKind::Rect { radius: 0.0 }, v2(-2000.0, -1000.0), v2(200.0, 200.0));
    harness.create(ItemKind::Rect { radius: 0.0 }, v2(2000.0, 1000.0), v2(200.0, 200.0));
    harness.app.canvas.cam.zoom = 1.0;
    let rect = harness.app.canvas.rect;
    harness.app.canvas.cam.center_on(rect, v2(-2000.0, -1000.0));
    harness.frame(vec![]);
    // The map's bottom-right corner shows the bottom-right corner of the board.
    let map = super::minimap::map_rect(rect, false);
    let target = map.right_bottom() - vec2(10.0, 10.0);
    let button = |pressed| egui::Event::PointerButton {
        pos: target,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![egui::Event::PointerMoved(target)]);
    harness.frame(vec![button(true)]);
    harness.frame(vec![button(false)]);
    let center = harness.app.canvas.cam.to_world(rect, rect.center());
    assert!(center.x > 1000.0 && center.y > 500.0, "{center:?}");
    assert!(harness.app.doc.items.len() == 2, "a click on the map adds nothing to the board");
}

#[test]
fn dragging_the_horizontal_scrollbar_pans_the_view_sideways() {
    let mut harness = Harness::new("scrollbar");
    harness.create(ItemKind::Rect { radius: 0.0 }, v2(-3000.0, 0.0), v2(200.0, 200.0));
    harness.create(ItemKind::Rect { radius: 0.0 }, v2(3000.0, 0.0), v2(200.0, 200.0));
    harness.app.canvas.cam.zoom = 1.0;
    let rect = harness.app.canvas.rect;
    harness.app.canvas.cam.center_on(rect, v2(0.0, 0.0));
    harness.frame(vec![]);
    let before = harness.app.canvas.cam.to_world(rect, rect.center());
    // The thumb is in the middle of the bottom edge; drag it 100 points right.
    let thumb = Pos2::new(rect.center().x, rect.bottom() - 5.0);
    harness.drag_screen(thumb, thumb + vec2(100.0, 0.0), Modifiers::NONE);
    let after = harness.app.canvas.cam.to_world(rect, rect.center());
    assert!(after.x - before.x > 100.0, "the view moves further than the thumb: {before:?} → {after:?}");
    assert!((after.y - before.y).abs() < 1e-3);
}

#[test]
fn holding_ctrl_snaps_a_moved_card_to_the_grid() {
    let mut harness = Harness::new("ctrl-snap");
    let card = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(96.0, 96.0));
    harness.app.canvas.cam.zoom = 1.0;
    let rect = harness.app.canvas.rect;
    harness.app.canvas.cam.center_on(rect, v2(0.0, 0.0));
    harness.frame(vec![]);
    let start = harness.screen(v2(0.0, 0.0));
    harness.drag_screen(start, start + vec2(37.0, 13.0), Modifiers::COMMAND);
    let transform = harness.app.doc.item(card).unwrap().transform;
    let top_left = transform.pos - transform.size * 0.5;
    let cell = fc_core::board_settings::DEFAULT_GRID_SIZE;
    assert_eq!((top_left.x % cell, top_left.y % cell), (0.0, 0.0), "{top_left:?}");
}

/// From a board card's bottom edge up to the middle of its name row (`cards/board.rs`: a 44 unit row).
const NAME_ROW_MIDDLE: f32 = 22.0;

impl Harness {
    /// A design space's card on the open board and a shortcut to the same space beside it: (space, card, shortcut).
    fn design_space_with_a_shortcut(&mut self) -> (fc_core::BoardId, Id, Id) {
        let create = command::BoardCreate {
            parent: self.app.current,
            name: "App screens".into(),
            kind: fc_core::BoardKind::Design,
            at: Some(v2(-200.0, 0.0)),
            wall: None,
            index: None,
        };
        let outcome = self.app.dispatch(Command::BoardCreate(create)).unwrap();
        let (space, card) = (outcome.boards[0], outcome.items[0]);
        let shortcut = self.create(ItemKind::BoardShortcut { board: space }, v2(200.0, 0.0), v2(280.0, 220.0));
        self.app.sel.clear();
        for _ in 0..3 {
            self.frame(vec![]);
        }
        (space, card, shortcut)
    }

    fn click_screen(&mut self, pos: Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.time_secs += CLICK_PAUSE_SECS;
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.frame(vec![egui::Event::PointerMoved(pos), button(true)]);
        self.frame(vec![button(false)]);
        self.frame(vec![]);
    }
}

#[test]
fn a_shortcut_to_a_trashed_design_space_restores_it_with_its_restore_button() {
    let mut harness = Harness::new("space-restore");
    harness.app.canvas.cam.zoom = 1.0;
    harness.app.canvas.cam.center_on(harness.app.canvas.rect, v2(0.0, 0.0));
    let (space, card, shortcut) = harness.design_space_with_a_shortcut();
    let delete = command::ItemsDelete { board: harness.app.current, items: vec![card] };
    harness.app.dispatch(Command::ItemsDelete(delete)).unwrap();
    assert!(harness.app.ws.board(space).is_none(), "the space went to the trash with its card");
    harness.frame(vec![]);
    // The Restore button sits at the right end of the shortcut's name row (`board.rs`, `restore_button`).
    let bounds = harness.app.doc.item(shortcut).unwrap().transform.aabb();
    let button = v2(bounds.max.x - 8.0 - 20.0, bounds.max.y - NAME_ROW_MIDDLE);
    harness.click_screen(harness.screen(button));
    assert!(harness.app.ws.board(space).is_some(), "Restore brought the space back");
    assert!(harness.app.ws.trash.is_empty(), "through the trash's own restore");
    assert!(harness.app.doc.item(card).is_some(), "with its card");
}

#[test]
fn a_click_on_a_live_shortcuts_name_row_restores_nothing() {
    let mut harness = Harness::new("space-no-restore");
    harness.app.canvas.cam.zoom = 1.0;
    harness.app.canvas.cam.center_on(harness.app.canvas.rect, v2(0.0, 0.0));
    let (_, _, shortcut) = harness.design_space_with_a_shortcut();
    let commands_before = harness.app.doc_revision;
    let bounds = harness.app.doc.item(shortcut).unwrap().transform.aabb();
    let row = v2(bounds.max.x - 28.0, bounds.max.y - NAME_ROW_MIDDLE);
    harness.click_screen(harness.screen(row));
    assert_eq!(harness.app.sel.items, vec![shortcut], "the click selects the card, as on any card");
    assert_eq!(harness.app.doc_revision, commands_before);
}
