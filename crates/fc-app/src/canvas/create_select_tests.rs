//! Headless tests of creating, selecting, moving and resizing (DR4.1–DR4.4): synthetic pointer and key events
//! through the shortcuts and the canvas, as one app frame runs them.

use super::selection_keys::{NUDGE_BIG_STEP, NUDGE_STEP};
use super::{Field, show};
use crate::app::FrankApp;
use crate::shortcuts;
use crate::tool::{DraggedTool, Tool};
use eframe::egui::{self, Key, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::{BoardKind, Command, Id, ItemKind, V2, command, v2, wall};

/// Seconds between two gestures that egui must not read as a double-click.
const CLICK_PAUSE_SECS: f64 = 1.0;

struct Harness {
    ctx: egui::Context,
    app: FrankApp,
    time_secs: f64,
    _dir: std::path::PathBuf,
}

impl Harness {
    /// An app on a fresh, empty project board, at zoom 1 with the world origin in the middle of the view.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-create-select-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir.clone()));
        let create = command::ProjectCreate { name: "Test".into() };
        let outcome = app.dispatch(Command::ProjectCreate(create)).unwrap();
        app.open_board(outcome.boards[0]);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0, _dir: dir };
        for _ in 0..12 {
            harness.frame(vec![]); // let the startup fit settle
        }
        harness.app.canvas.cam = super::Camera { offset: vec2(600.0, 400.0), zoom: 1.0 };
        harness.frame(vec![]);
        harness
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.frame_with(events, |_| {});
    }

    /// One frame of the app: shortcuts first, then the canvas. `before` runs at the start of the frame.
    fn frame_with(&mut self, events: Vec<egui::Event>, before: impl Fn(&egui::Context)) {
        self.time_secs += 1.0 / 60.0;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            time: Some(self.time_secs),
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        let mut output = self.ctx.run_ui(input, |ui| {
            before(ui.ctx());
            shortcuts::handle(app, ui.ctx());
            show(app, ui);
        });
        output.textures_delta.clear(); // no renderer in tests
    }

    fn screen(&self, world: V2) -> Pos2 {
        self.app.canvas.cam.to_screen(self.app.canvas.rect, world)
    }

    fn button(&mut self, pos: Pos2, pressed: bool, modifiers: Modifiers) {
        let button = PointerButton::Primary;
        let event = egui::Event::PointerButton { pos, button, pressed, modifiers };
        self.frame(vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(pos), event]);
    }

    fn click(&mut self, world: V2, modifiers: Modifiers) {
        self.time_secs += CLICK_PAUSE_SECS;
        let pos = self.screen(world);
        self.frame(vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(pos)]);
        self.button(pos, true, modifiers);
        self.button(pos, false, modifiers);
        self.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
    }

    /// Drags from `from` through `via` (in order) with `modifiers` held, in world units.
    fn drag_through(&mut self, points: &[V2], modifiers: Modifiers) {
        self.time_secs += CLICK_PAUSE_SECS;
        let screens: Vec<Pos2> = points.iter().map(|point| self.screen(*point)).collect();
        let start = screens[0];
        self.frame(vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(start)]);
        self.button(start, true, modifiers);
        for pair in screens.windows(2) {
            for step in 1..=6 {
                let pos = pair[0] + (pair[1] - pair[0]) * (step as f32 / 6.0);
                self.frame(vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(pos)]);
            }
        }
        let end = *screens.last().unwrap();
        self.button(end, false, modifiers);
        self.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
    }

    fn drag(&mut self, from: V2, to: V2, modifiers: Modifiers) {
        self.drag_through(&[from, to], modifiers);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![egui::Event::ModifiersChanged(modifiers), event(true)]);
        self.frame(vec![event(false), egui::Event::ModifiersChanged(Modifiers::NONE)]);
    }

    fn hover(&mut self, world: V2) {
        let pos = self.screen(world);
        self.frame(vec![egui::Event::PointerMoved(pos)]);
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

    fn rect_item(&mut self, pos: V2) -> Id {
        self.create(ItemKind::Rect { radius: 0.0 }, pos, v2(100.0, 100.0))
    }

    fn pos(&self, id: Id) -> V2 {
        self.app.doc.item(id).unwrap().transform.pos
    }

    fn size(&self, id: Id) -> V2 {
        self.app.doc.item(id).unwrap().transform.size
    }
}

fn is_near(a: V2, b: V2) -> bool {
    (a - b).length() < 1.5
}

#[test]
fn a_tool_key_over_the_canvas_adds_its_card_at_the_pointer_and_opens_it() {
    let mut harness = Harness::new("key-at-pointer");
    harness.hover(v2(100.0, 60.0));
    harness.key(Key::N, Modifiers::NONE);
    assert_eq!(harness.app.doc.items.len(), 1);
    let note = &harness.app.doc.items[0];
    assert!(matches!(&note.kind, ItemKind::Note { text } if text.is_empty()), "{:?}", note.kind);
    assert!(is_near(note.transform.pos, v2(100.0, 60.0)), "{:?}", note.transform.pos);
    assert_eq!(harness.app.canvas.editing, Some((note.id, Field::Main)));
    assert_eq!(harness.app.tool, Tool::Select);
}

#[test]
fn a_shape_key_picks_its_tool_instead_of_adding() {
    let mut harness = Harness::new("shape-key");
    harness.hover(v2(0.0, 0.0));
    harness.key(Key::R, Modifiers::NONE);
    assert_eq!(harness.app.tool, Tool::Rect);
    assert!(harness.app.doc.items.is_empty());
}

#[test]
fn a_tool_dropped_from_the_toolbar_adds_its_card_where_it_lands() {
    let mut harness = Harness::new("toolbar-drop");
    let pos = harness.screen(v2(-200.0, 100.0));
    let button = PointerButton::Primary;
    let press = egui::Event::PointerButton { pos, button, pressed: true, modifiers: Modifiers::NONE };
    harness.frame_with(vec![egui::Event::PointerMoved(pos), press], |ctx| {
        egui::DragAndDrop::set_payload(ctx, DraggedTool(Tool::Wall));
    });
    harness.button(pos, false, Modifiers::NONE);
    assert_eq!(harness.app.doc.items.len(), 1);
    let wall_item = &harness.app.doc.items[0];
    assert!(matches!(wall_item.kind, ItemKind::Wall { .. }));
    assert!(is_near(wall_item.transform.pos, v2(-200.0, 100.0)), "{:?}", wall_item.transform.pos);
}

/// A drag that is not a tool button's: a design asset, a calendar pill, a sidebar row.
struct OtherDrag;

#[test]
fn another_drag_released_over_the_canvas_keeps_its_payload_for_the_widget_that_owns_it() {
    let mut harness = Harness::new("other-drop");
    let pos = harness.screen(v2(-200.0, 100.0));
    let press = egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE };
    harness.frame_with(vec![egui::Event::PointerMoved(pos), press], |ctx| {
        egui::DragAndDrop::set_payload(ctx, OtherDrag);
    });
    let release =
        egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE };
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
        time: Some(harness.time_secs + 1.0 / 60.0),
        events: vec![egui::Event::PointerMoved(pos), release],
        ..Default::default()
    };
    let app = &mut harness.app;
    let mut is_payload_left = false;
    let mut output = harness.ctx.run_ui(input, |ui| {
        shortcuts::handle(app, ui.ctx());
        show(app, ui);
        // What a design asset's or a calendar pill's own drop handler asks for after the canvas ran.
        is_payload_left = egui::DragAndDrop::has_payload_of_type::<OtherDrag>(ui.ctx());
    });
    output.textures_delta.clear(); // no renderer in tests
    assert!(is_payload_left, "the toolbar's drop must not take a payload that is not a tool");
    assert!(harness.app.doc.items.is_empty(), "and it adds nothing");
}

#[test]
fn shift_enter_adds_the_next_note_to_the_right_and_ctrl_enter_links_it() {
    let mut harness = Harness::new("next");
    let source = harness.create(ItemKind::Note { text: "a".into() }, v2(0.0, 0.0), v2(220.0, 120.0));
    harness.app.sel.set(source);
    harness.key(Key::Enter, Modifiers::SHIFT);
    let next = harness.app.sel.single().unwrap();
    assert_ne!(next, source);
    assert!(harness.pos(next).x > harness.pos(source).x + 200.0);
    assert_eq!(harness.app.canvas.editing, Some((next, Field::Main)));
    assert!(harness.app.doc.links.is_empty());

    harness.app.canvas.editing = None;
    harness.frame(vec![]);
    harness.key(Key::Enter, Modifiers::COMMAND);
    let linked = harness.app.sel.single().unwrap();
    let link = &harness.app.doc.links[0];
    assert_eq!((link.from.item_id(), link.to.item_id()), (Some(next), Some(linked)));
}

#[test]
fn ctrl_click_adds_an_item_and_takes_it_out_again() {
    let mut harness = Harness::new("ctrl-click");
    let first = harness.rect_item(v2(-200.0, 0.0));
    let second = harness.rect_item(v2(200.0, 0.0));
    harness.click(v2(-200.0, 0.0), Modifiers::NONE);
    harness.click(v2(200.0, 0.0), Modifiers::COMMAND);
    assert_eq!(harness.app.sel.items, vec![first, second]);
    harness.click(v2(-200.0, 0.0), Modifiers::COMMAND);
    assert_eq!(harness.app.sel.items, vec![second]);
}

#[test]
fn an_alt_drag_on_empty_space_lassoes_what_it_touches() {
    let mut harness = Harness::new("lasso");
    let inside = harness.rect_item(v2(0.0, 0.0));
    let outside = harness.rect_item(v2(400.0, 0.0));
    let around = [v2(-120.0, -120.0), v2(120.0, -120.0), v2(120.0, 120.0), v2(-120.0, 120.0)];
    harness.drag_through(&around, Modifiers::ALT);
    assert_eq!(harness.app.sel.items, vec![inside]);
    assert!(!harness.app.sel.items.contains(&outside));
}

#[test]
fn ctrl_a_with_a_wall_selected_selects_its_cards_then_everything() {
    let mut harness = Harness::new("select-contents");
    let wall_size = v2(wall::DEFAULT_WIDTH, wall::EMPTY_HEIGHT);
    let wall_id = harness.create(ItemKind::Wall { title: "Fog".into() }, v2(0.0, 0.0), wall_size);
    let card = harness.create(ItemKind::Note { text: "a".into() }, v2(600.0, 0.0), v2(200.0, 80.0));
    let insert = command::WallInsert { board: harness.app.current, wall: wall_id, items: vec![card], index: None };
    harness.app.dispatch(Command::WallInsert(insert)).unwrap();
    let loose = harness.rect_item(v2(900.0, 0.0));
    harness.app.sel.set(wall_id);
    harness.key(Key::A, Modifiers::COMMAND);
    assert_eq!(harness.app.sel.items, vec![card]);
    harness.key(Key::A, Modifiers::COMMAND);
    assert_eq!(harness.app.sel.items.len(), 3);
    assert!(harness.app.sel.items.contains(&loose));
}

#[test]
fn alt_dragging_an_item_moves_a_copy_and_leaves_the_original() {
    let mut harness = Harness::new("alt-drag");
    let original = harness.rect_item(v2(0.0, 0.0));
    harness.drag(v2(0.0, 0.0), v2(300.0, 0.0), Modifiers::ALT);
    assert_eq!(harness.app.doc.items.len(), 2);
    assert!(is_near(harness.pos(original), v2(0.0, 0.0)));
    let copy = harness.app.sel.single().unwrap();
    assert_ne!(copy, original);
    assert!(is_near(harness.pos(copy), v2(300.0, 0.0)), "{:?}", harness.pos(copy));
}

#[test]
fn moving_a_selection_leaves_its_locked_items_where_they_are() {
    let mut harness = Harness::new("locked-move");
    let free = harness.rect_item(v2(0.0, 0.0));
    let locked = harness.rect_item(v2(300.0, 0.0));
    let lock = fc_core::items::ItemsLock { board: harness.app.current, items: vec![locked], is_locked: true };
    harness.app.dispatch(Command::Items(fc_core::items::ItemsCommand::Lock(lock))).unwrap();
    harness.app.sel.items = vec![free, locked];
    harness.drag(v2(0.0, 0.0), v2(0.0, 200.0), Modifiers::NONE);
    assert!(is_near(harness.pos(free), v2(0.0, 200.0)), "{:?}", harness.pos(free));
    assert!(is_near(harness.pos(locked), v2(300.0, 0.0)));
}

#[test]
fn arrow_keys_nudge_the_selection_a_small_or_a_big_step() {
    let mut harness = Harness::new("nudge");
    let id = harness.rect_item(v2(0.0, 0.0));
    harness.app.sel.set(id);
    harness.key(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(harness.pos(id), v2(NUDGE_STEP, 0.0));
    harness.key(Key::ArrowDown, Modifiers::SHIFT);
    assert_eq!(harness.pos(id), v2(NUDGE_STEP, NUDGE_BIG_STEP));
}

#[test]
fn dropping_a_card_on_a_board_card_moves_it_into_that_board() {
    let mut harness = Harness::new("board-drop");
    let create = command::BoardCreate {
        parent: harness.app.current,
        name: "Crypt".into(),
        kind: BoardKind::Board,
        at: Some(v2(400.0, 0.0)),
        wall: None,
        index: None,
    };
    let crypt = harness.app.dispatch(Command::BoardCreate(create)).unwrap().boards[0];
    let note = harness.create(ItemKind::Note { text: "bones".into() }, v2(-200.0, 0.0), v2(200.0, 100.0));
    harness.drag(v2(-200.0, 0.0), v2(400.0, 0.0), Modifiers::NONE);
    assert!(harness.app.doc.item(note).is_none(), "the note left this board");
    let inside = &harness.app.ws.board(crypt).unwrap().doc.tray.items;
    assert!(inside.iter().any(|item| matches!(&item.kind, ItemKind::Note { text } if text == "bones")));
}

/// Drags the bottom-right resize handle of the single item `id` by `delta` (world units).
fn resize(harness: &mut Harness, id: Id, delta: V2, modifiers: Modifiers) {
    harness.app.sel.set(id);
    harness.frame(vec![]);
    let corner = harness.app.doc.item(id).unwrap().transform.corners()[2];
    harness.drag(corner, corner + delta, modifiers);
}

#[test]
fn a_note_grabbed_by_a_corner_snaps_its_width_and_keeps_its_height_on_a_mood_board() {
    let mut harness = Harness::new("resize-width-only-snap");
    harness.app.canvas.cam.zoom = 1.0;
    // A rectangle whose bottom edge sits 3 units under the note's, and whose right edge sits 3 units right of
    // where the note's right edge is dragged to.
    harness.create(ItemKind::Rect { radius: 0.0 }, v2(500.0, 3.0), v2(100.0, 100.0));
    let note = harness.create(ItemKind::Note { text: "a".into() }, v2(0.0, 0.0), v2(200.0, 100.0));
    let height = harness.size(note).y;
    resize(&mut harness, note, v2(247.0, 40.0), Modifiers::NONE);
    let size = harness.size(note);
    assert!((size.y - height).abs() < 0.01, "a note changes its width only: {size:?}");
    assert!(size.x >= 8.0, "{size:?}");
}

/// Drags the middle of the single item `id`'s right (`1`) or bottom (`2`) side by `delta` (world units).
fn drag_edge(harness: &mut Harness, id: Id, side: usize, delta: V2) {
    harness.app.sel.set(id);
    harness.frame(vec![]);
    let corners = harness.app.doc.item(id).unwrap().transform.corners();
    let middle = (corners[side] + corners[(side + 1) % 4]) * 0.5;
    harness.drag(middle, middle + delta, Modifiers::NONE);
}

#[test]
fn an_edge_handle_changes_one_side_only_and_a_note_has_no_top_or_bottom_one() {
    let mut harness = Harness::new("resize-edge");
    let shape = harness.create(ItemKind::Ellipse, v2(-300.0, 0.0), v2(100.0, 100.0));
    drag_edge(&mut harness, shape, 1, v2(60.0, 25.0));
    assert!(is_near(harness.size(shape), v2(160.0, 100.0)), "the right edge changes the width only: {:?}", harness.size(shape));
    assert!(is_near(harness.pos(shape), v2(-270.0, 0.0)), "the left side stays: {:?}", harness.pos(shape));
    drag_edge(&mut harness, shape, 2, v2(30.0, 40.0));
    assert!(is_near(harness.size(shape), v2(160.0, 140.0)), "the bottom edge changes the height only");

    let note = harness.create(ItemKind::Note { text: "a".into() }, v2(300.0, 0.0), v2(200.0, 100.0));
    let height = harness.size(note).y;
    drag_edge(&mut harness, note, 2, v2(0.0, 80.0));
    assert!((harness.size(note).y - height).abs() < 0.5, "a note's height follows its text, not a handle");
    drag_edge(&mut harness, note, 1, v2(40.0, 0.0));
    assert!((harness.size(note).x - 240.0).abs() < 1.5, "its right edge still sets the width: {:?}", harness.size(note));
}

/// The signs of the resize handles of an ellipse of `size` world units, at zoom 1.
fn resize_signs_of(size: V2) -> Vec<V2> {
    let transform = fc_core::Transform::new(v2(0.0, 0.0), size);
    let cam = super::Camera { offset: vec2(0.0, 0.0), zoom: 1.0 };
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0));
    let handles = super::handles::handles(&transform, &cam, rect);
    let item = fc_core::Item::new(1, "Shape".into(), ItemKind::Ellipse, transform);
    super::handles::resize_handles(&item, handles).map(|(_, sign)| sign).collect()
}

#[test]
fn an_item_too_small_on_screen_for_edge_handles_keeps_only_its_corners() {
    assert_eq!(resize_signs_of(v2(100.0, 100.0)).len(), 8, "four corners and four sides");
    for size in [v2(20.0, 200.0), v2(200.0, 20.0), v2(31.0, 7.0)] {
        assert_eq!(resize_signs_of(size).len(), 4, "{size:?}: a side handle would sit on a corner or the middle");
    }
}

#[test]
fn a_shape_resizes_freely_and_an_image_keeps_its_ratio_unless_shift_frees_it() {
    let mut harness = Harness::new("resize-rules");
    let shape = harness.create(ItemKind::Ellipse, v2(-300.0, 0.0), v2(100.0, 100.0));
    resize(&mut harness, shape, v2(100.0, 0.0), Modifiers::NONE);
    assert!(is_near(harness.size(shape), v2(200.0, 100.0)), "{:?}", harness.size(shape));

    let media = ItemKind::Media { asset: "a.png".into(), media: fc_core::MediaKind::Image };
    let image = harness.create(media, v2(200.0, 0.0), v2(200.0, 100.0));
    harness.app.canvas.sized.insert((harness.app.current, image)); // no file: keep the size given
    resize(&mut harness, image, v2(200.0, 0.0), Modifiers::NONE);
    let kept = harness.size(image);
    assert!((kept.x / kept.y - 2.0).abs() < 0.05, "{kept:?}");
    resize(&mut harness, image, v2(0.0, 200.0), Modifiers::SHIFT);
    let freed = harness.size(image);
    assert!((freed.x / freed.y - 2.0).abs() > 0.2, "{freed:?}");
}

#[test]
fn an_image_resized_by_a_corner_keeps_its_ratio_and_snaps_the_pulled_edge_to_a_nearby_edge() {
    let mut harness = Harness::new("resize-aspect-snap");
    harness.app.canvas.cam.zoom = 1.0;
    // A rectangle whose left edge is at x = 400.
    harness.create(ItemKind::Rect { radius: 0.0 }, v2(450.0, 0.0), v2(100.0, 100.0));
    let media = ItemKind::Media { asset: "a.png".into(), media: fc_core::MediaKind::Image };
    let image = harness.create(media, v2(200.0, 0.0), v2(200.0, 100.0));
    harness.app.canvas.sized.insert((harness.app.current, image)); // no file: keep the size given
    // The corner is pulled to (397, 98.5): a 2:1 box whose right edge is 3 units short of the rectangle's.
    resize(&mut harness, image, v2(97.0, 48.5), Modifiers::NONE);
    let size = harness.size(image);
    assert!(is_near(size, v2(300.0, 150.0)), "the right edge snapped to 400 and the height followed: {size:?}");
    assert!((size.x / size.y - 2.0).abs() < 0.01, "the ratio holds: {size:?}");
}

#[test]
fn an_image_resized_far_from_every_edge_does_not_snap_and_keeps_its_ratio() {
    let mut harness = Harness::new("resize-aspect-no-snap");
    harness.app.canvas.cam.zoom = 1.0;
    harness.create(ItemKind::Rect { radius: 0.0 }, v2(450.0, 0.0), v2(100.0, 100.0));
    let media = ItemKind::Media { asset: "a.png".into(), media: fc_core::MediaKind::Image };
    let image = harness.create(media, v2(200.0, 0.0), v2(200.0, 100.0));
    harness.app.canvas.sized.insert((harness.app.current, image));
    resize(&mut harness, image, v2(60.0, 30.0), Modifiers::NONE);
    let size = harness.size(image);
    assert!(is_near(size, v2(260.0, 130.0)), "{size:?}");
}

#[test]
fn dragging_a_corner_of_a_multi_selection_scales_it_from_the_opposite_corner() {
    let mut harness = Harness::new("scale-selection");
    let left = harness.rect_item(v2(-100.0, 0.0));
    let right = harness.rect_item(v2(100.0, 0.0));
    harness.app.sel.items = vec![left, right];
    harness.frame(vec![]);
    let bounds = super::handles::selection_box(&harness.app).unwrap();
    // The handle sits a few points outside the items. Pull it twice as far from the opposite corner.
    let grab = harness.app.canvas.cam.to_world(harness.app.canvas.rect, {
        super::handles::selection_corners(&harness.app, bounds, harness.app.canvas.rect)[2]
    });
    let width = bounds.max.x - bounds.min.x;
    harness.drag(grab, grab + (grab - bounds.min), Modifiers::NONE);
    assert!(is_near(harness.size(left), v2(200.0, 200.0)), "{:?}", harness.size(left));
    let new_bounds = super::handles::selection_box(&harness.app).unwrap();
    assert!(is_near(new_bounds.min, bounds.min), "the top-left corner stays: {new_bounds:?}");
    assert!((new_bounds.max.x - new_bounds.min.x - 2.0 * width).abs() < 4.0, "{new_bounds:?}");
}
