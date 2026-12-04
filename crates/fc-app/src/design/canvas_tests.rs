//! Headless canvas in a design space: painted shapes draw without trouble, clicks pick groups, a double-click
//! enters a group and a path's points, a hidden frame's content can't be clicked, and a frame's title selects it.

use crate::app::FrankApp;
use crate::canvas::show;
use eframe::egui::{self, Modifiers, PointerButton, Pos2, Rect, vec2};
use fc_core::kinds::{Frame, Polygon};
use fc_core::paint::{
    Effect, EffectKind, Fill, FillKind, GradientStop, Paint, Shadow, StrokeAlign, StrokeCap, StrokeStyle,
};
use fc_core::{BoardKind, Command, Id, ItemKind, PathPoint, Rgba, V2, command, v2};

/// Seconds between two clicks that egui must not read as a double-click.
pub(super) const CLICK_PAUSE_SECS: f64 = 1.0;

#[test]
fn smart_reflow_canvas_drags_a_handle_but_ignores_outside_drops() {
    let mut scene = Harness::new("smart-reflow-handle");
    let make = |scene: &mut Harness, x: f32, y: f32| {
        scene.create(ItemKind::Rect { radius: 0.0 }, v2(x + 24.0, y + 24.0), v2(48.0, 48.0))
    };
    let a = make(&mut scene, 0.0, 0.0);
    let b = make(&mut scene, 64.0, 0.0);
    let c = make(&mut scene, 0.0, 64.0);
    let d = make(&mut scene, 64.0, 64.0);
    let selection = vec![a, b, c, d];
    scene.app.sel.items = selection.clone();
    let order = |scene: &Harness| {
        fc_core::arrange::tidy::smart_selection(&scene.app.doc, &selection).unwrap().unwrap().order
    };
    scene.drag(v2(34.0, 88.0), v2(140.0, 24.0));
    assert_eq!(order(&scene), [a, b, c, d]);
    scene.drag(v2(34.0, 88.0), v2(60.0, 24.0));
    assert_eq!(order(&scene), [a, c, b, d]);
    let before = scene.app.doc.item(a).unwrap().transform.pos;
    scene.drag(v2(16.0, 24.0), v2(36.0, 56.0));
    assert_eq!(order(&scene), [a, c, b, d]);
    assert!(scene.app.doc.item(a).unwrap().transform.pos.y > before.y);
}

pub(super) struct Harness {
    pub ctx: egui::Context,
    pub app: FrankApp,
    pub time_secs: f64,
}

impl Harness {
    /// An app on a fresh design space.
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-design-test-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let project = app.dispatch(Command::ProjectCreate(command::ProjectCreate { name: "Test".into() })).unwrap();
        let space = command::BoardCreate {
            parent: project.boards[0],
            name: "Space".into(),
            kind: BoardKind::Design,
            at: None,
            wall: None,
            index: None,
        };
        let space = app.dispatch(Command::BoardCreate(space)).unwrap().boards[0];
        app.open_board(space);
        let mut harness = Harness { ctx: egui::Context::default(), app, time_secs: 0.0 };
        for _ in 0..12 {
            harness.frame(vec![]);
        }
        harness.app.canvas.cam.zoom = 1.0;
        harness.app.canvas.cam.offset = vec2(600.0, 400.0);
        harness.frame(vec![]);
        harness
    }

    pub fn frame(&mut self, events: Vec<egui::Event>) {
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
        output.textures_delta.clear();
    }

    pub fn screen(&self, world: V2) -> Pos2 {
        self.app.canvas.cam.to_screen(self.app.canvas.rect, world)
    }

    fn button(&mut self, pos: Pos2, pressed: bool, modifiers: Modifiers) {
        let event = egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers };
        self.frame(vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(pos), event]);
    }

    fn click_screen(&mut self, pos: Pos2) {
        self.click_screen_with(pos, Modifiers::NONE);
    }

    pub fn click_screen_with(&mut self, pos: Pos2, modifiers: Modifiers) {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        self.button(pos, true, modifiers);
        self.button(pos, false, modifiers);
        self.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
    }

    pub fn click(&mut self, world: V2) {
        let pos = self.screen(world);
        self.click_screen(pos);
    }

    pub fn double_click(&mut self, world: V2) {
        self.time_secs += CLICK_PAUSE_SECS;
        self.click(world);
        self.click(world);
    }

    pub fn drag(&mut self, from: V2, to: V2) {
        self.drag_with(from, to, Modifiers::NONE);
    }

    pub fn drag_with(&mut self, from: V2, to: V2, modifiers: Modifiers) {
        let (start, end) = (self.screen(from), self.screen(to));
        self.frame(vec![egui::Event::PointerMoved(start)]);
        self.button(start, true, modifiers);
        for step in 1..=10 {
            let pos = start + (end - start) * (step as f32 / 10.0);
            self.frame(vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(pos)]);
        }
        self.button(end, false, modifiers);
        self.frame(vec![egui::Event::ModifiersChanged(Modifiers::NONE)]);
    }

    pub fn key(&mut self, key: egui::Key, modifiers: Modifiers) {
        let event = |pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![egui::Event::ModifiersChanged(modifiers), event(true)]);
        self.frame(vec![event(false), egui::Event::ModifiersChanged(Modifiers::NONE)]);
    }

    pub fn create(&mut self, kind: ItemKind, pos: V2, size: V2) -> Id {
        let board = self.app.current;
        let cmd =
            command::ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall: None, index: None };
        self.app.dispatch(Command::ItemCreate(cmd)).unwrap().items[0]
    }
}

#[test]
fn design_arrow_and_pencil_shortcuts_draw_on_the_page() {
    use crate::tool::Tool;
    use egui::Key;

    let mut harness = Harness::new("design-arrow-pencil");
    harness.key(Key::L, Modifiers::SHIFT);
    assert_eq!(harness.app.tool, Tool::Arrow);
    harness.drag(v2(-120.0, -80.0), v2(20.0, -40.0));
    assert!(harness.app.doc.items.iter().any(|item| item.name == "Arrow" &&
        matches!(&item.kind, ItemKind::Path { points, closed: false, .. } if points.len() == 5)));

    harness.key(Key::P, Modifiers::SHIFT);
    assert_eq!(harness.app.tool, Tool::Draw);
    harness.drag(v2(-120.0, 40.0), v2(20.0, 80.0));
    assert!(harness.app.doc.items.iter().any(|item| matches!(item.kind, ItemKind::Drawing(_))));
}

#[test]
fn design_scale_tool_drags_one_layer_uniformly_around_its_center() {
    let mut harness = Harness::new("design-scale");
    let center = v2(-60.0, -30.0);
    let item = harness.create(ItemKind::Rect { radius: 0.0 }, center, v2(40.0, 20.0));
    harness.click(center);
    harness.key(egui::Key::K, Modifiers::NONE);
    assert_eq!(harness.app.tool, crate::tool::Tool::Scale);
    harness.drag(center + v2(24.0, 14.0), center + v2(48.0, 28.0));
    let transform = harness.app.doc.item(item).unwrap().transform;
    assert_eq!(transform.pos, center);
    assert!((transform.size - v2(80.0, 40.0)).length() < 0.01, "{:?}", transform.size);
}

#[test]
fn design_section_drag_wraps_only_fully_contained_layers() {
    let mut harness = Harness::new("design-section");
    let inside = harness.create(ItemKind::Frame(Frame::default()), v2(-60.0, 0.0), v2(40.0, 40.0));
    let crossing = harness.create(ItemKind::Rect { radius: 0.0 }, v2(100.0, 50.0), v2(80.0, 40.0));
    harness.frame(vec![]);
    harness.key(egui::Key::S, Modifiers::SHIFT);
    assert_eq!(harness.app.tool, crate::tool::Tool::Section);
    harness.drag(v2(-160.0, -100.0), v2(105.0, 100.0));
    let section = harness.app.sel.single().unwrap();
    assert!(matches!(&harness.app.doc.item(section).unwrap().kind, ItemKind::Frame(frame) if frame.role == fc_core::kinds::frame::FrameRole::Section));
    assert_eq!(harness.app.doc.item(inside).unwrap().frame, Some(section));
    assert_eq!(harness.app.doc.item(crossing).unwrap().frame, None);
}

#[test]
fn keyboard_marquee_selects_layers_without_moving_them_and_escape_keeps_the_selection() {
    let mut harness = Harness::new("keyboard-marquee");
    let center = harness.app.canvas.cam.to_world(harness.app.canvas.rect, harness.app.canvas.rect.center());
    let kind = || ItemKind::Rect { radius: 0.0 };
    let first = harness.create(kind(), center, v2(8.0, 8.0));
    let second_position = center + v2(48.0, 0.0);
    let second = harness.create(kind(), second_position, v2(8.0, 8.0));
    let other = harness.create(kind(), center + v2(90.0, 0.0), v2(8.0, 8.0));
    harness.app.sel.set(other);
    harness.key(egui::Key::F6, Modifiers::SHIFT);
    for _ in 0..3 {
        harness.key(egui::Key::ArrowRight, Modifiers::NONE);
    }
    harness.key(egui::Key::Enter, Modifiers::NONE);
    assert_eq!(harness.app.sel.items, [first, second]);
    assert_eq!(harness.app.doc.item(second).unwrap().transform.pos, second_position);
    harness.key(egui::Key::F6, Modifiers::SHIFT);
    harness.key(egui::Key::Escape, Modifiers::NONE);
    assert_eq!(harness.app.sel.items, [first, second]);
}

#[test]
fn design_snap_to_items_does_not_disable_ruler_guides_or_layout_tracks() {
    use super::guides::{snap_move, snap_resized};
    use fc_core::layout_guides::LayoutGuide;
    use fc_core::ruler_guides::{GuideAxis, RulerGuideAdd, RulerGuideCommand};

    let mut harness = Harness::new("design-snap-preference");
    let frame = Frame { guides: vec![LayoutGuide { count: 1, margin: 20.0, ..Default::default() }], ..Default::default() };
    harness.create(ItemKind::Frame(frame), V2::ZERO, v2(400.0, 400.0));
    let rect = || ItemKind::Rect { radius: 0.0 };
    let moving = harness.create(rect(), v2(-60.0, 0.0), v2(20.0, 20.0));
    harness.create(rect(), v2(60.0, 40.0), v2(20.0, 20.0));
    harness.frame(vec![]);

    let app = &mut harness.app;
    let transform = app.doc.item(moving).unwrap().transform;
    let resize = |app: &FrankApp, right: f32| {
        let center = v2((right - 70.0) * 0.5, 0.0);
        let size = v2(right + 70.0, 20.0);
        let (center, size) = snap_resized(app, moving, &transform, center, size, v2(1.0, 0.0));
        center.x + size.x * 0.5
    };
    let drag = v2(82.0, 85.0);
    app.canvas.view.prefs.snaps_to_items = true;
    assert_eq!(snap_move(app, moving, drag), v2(80.0, 85.0));
    assert_eq!(resize(app, 67.0), 70.0);

    app.canvas.view.prefs.snaps_to_items = false;
    assert_eq!(snap_move(app, moving, drag), drag);
    assert_eq!(resize(app, 67.0), 67.0);
    assert_eq!(resize(app, 177.0), 180.0);

    let guide = RulerGuideAdd { board: app.current, axis: GuideAxis::Vertical, at: 80.0, id: None };
    app.dispatch(Command::RulerGuide(RulerGuideCommand::Add(guide))).unwrap();
    assert_eq!(snap_move(app, moving, v2(88.0, 85.0)), v2(90.0, 85.0));
}

#[test]
fn shapes_with_every_kind_of_paint_draw_and_a_group_member_click_picks_the_group() {
    let mut harness = Harness::new("paint");
    let star = harness.create(ItemKind::Polygon(Polygon::star()), v2(-200.0, 0.0), v2(150.0, 150.0));
    let stops = vec![
        GradientStop::new(0.0, Rgba::rgb(255, 0, 0)),
        GradientStop::new(1.0, Rgba::rgb(0, 0, 255)),
    ];
    let paint = Paint {
        fills: vec![
            Fill {
                kind: FillKind::Linear { angle_degrees: 45.0, stops: stops.clone() },
                opacity: 1.0,
                is_visible: true,
            },
            Fill { kind: FillKind::Radial { stops: stops.clone() }, opacity: 0.5, is_visible: true },
            Fill { kind: FillKind::Angular { angle_degrees: -90.0, stops }, opacity: 0.8, is_visible: true },
        ],
        stroke: StrokeStyle {
            align: Some(StrokeAlign::Outside),
            dashes: vec![6.0, 3.0],
            cap: StrokeCap::Round,
            ..Default::default()
        },
        effects: vec![
            Effect { kind: EffectKind::DropShadow(Shadow::new_drop()), is_visible: true },
            Effect { kind: EffectKind::InnerShadow(Shadow::new_drop()), is_visible: true },
            Effect { kind: EffectKind::LayerBlur { radius: 2.0 }, is_visible: true },
        ],
        blend: Default::default(),
        ..Default::default()
    };
    let fills = Some(paint.fills.clone());
    let update = fc_core::paint::PaintUpdate {
        board: harness.app.current,
        item: star,
        fills,
        stroke: Some(paint.stroke.clone()),
        effects: Some(paint.effects.clone()),
        blend: None,
        ..Default::default()
    };
    harness.app.dispatch(Command::Paint(fc_core::paint::PaintCommand::Update(update))).unwrap();
    let first = harness.create(ItemKind::Rect { radius: 4.0 }, v2(100.0, 0.0), v2(60.0, 60.0));
    let second = harness.create(ItemKind::Ellipse, v2(200.0, 0.0), v2(60.0, 60.0));
    harness.app.sel.items = vec![first, second];
    super::groups::group_selection(&mut harness.app, false);
    let group = harness.app.sel.single().expect("the group is selected");
    harness.frame(vec![]);

    harness.app.sel.clear();
    harness.click(v2(100.0, 0.0));
    assert_eq!(harness.app.sel.items, vec![group], "a click on a member picks its group");
    harness.double_click(v2(200.0, 0.0));
    assert_eq!(harness.app.sel.items, vec![second], "a double-click enters the group");
    harness.time_secs += CLICK_PAUSE_SECS;
    harness.click(v2(-200.0, 0.0));
    assert_eq!(harness.app.sel.items, vec![star]);
    harness.time_secs += CLICK_PAUSE_SECS;
    harness.click(v2(100.0, 0.0));
    assert_eq!(harness.app.sel.items, vec![group], "a click outside the group's members picks the group again");
}

#[test]
fn a_hidden_frames_content_cant_be_clicked_and_a_frames_title_selects_it() {
    let mut harness = Harness::new("frames");
    let frame = harness.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 300.0));
    let rect = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(50.0, 50.0));
    harness.click(v2(0.0, 0.0));
    assert_eq!(harness.app.sel.items, vec![rect]);
    let title = harness.screen(v2(-200.0, -150.0)) + vec2(6.0, -8.0);
    harness.time_secs += CLICK_PAUSE_SECS;
    harness.click_screen(title);
    assert_eq!(harness.app.sel.items, vec![frame], "the title picks the frame");
    let hide = fc_core::layers::LayerHide { board: harness.app.current, items: vec![frame], is_hidden: true };
    harness.app.dispatch(Command::Layer(fc_core::layers::LayerCommand::Hide(hide))).unwrap();
    harness.frame(vec![]);
    harness.app.sel.clear();
    harness.time_secs += CLICK_PAUSE_SECS;
    harness.click(v2(0.0, 0.0));
    assert!(harness.app.sel.items.is_empty(), "{:?}", harness.app.sel.items);
}

#[test]
fn a_double_click_on_a_path_edits_its_points_and_a_drag_moves_one() {
    let mut harness = Harness::new("vector");
    let corner = |x: f32, y: f32| PathPoint { p: v2(x, y), handle: V2::ZERO };
    // An L: concave, so its fill also checks the triangulated paint.
    let points = vec![
        corner(0.0, 0.0),
        corner(120.0, 0.0),
        corner(120.0, 40.0),
        corner(40.0, 40.0),
        corner(40.0, 120.0),
        corner(0.0, 120.0),
    ];
    let create = command::PathCreate { board: harness.app.current, points, closed: true, name: None };
    let path = harness.app.dispatch(Command::PathCreate(create)).unwrap().items[0];
    harness.frame(vec![]);
    harness.double_click(v2(20.0, 20.0));
    assert!(harness.app.design_ui.vector_edit.is_some(), "the double-click enters vector edit");
    harness.drag(v2(120.0, 0.0), v2(160.0, -20.0));
    let ItemKind::Path { points, .. } = &harness.app.doc.item(path).unwrap().kind else { panic!("a path") };
    let transform = harness.app.doc.item(path).unwrap().transform;
    let moved = transform.local_to_world(points[1].p);
    assert!((moved - v2(160.0, -20.0)).length() < 1.0, "{moved:?}");
}

#[test]
fn a_shape_with_stacked_strokes_of_different_weights_hidden_ones_and_a_hidden_fill_draws() {
    use fc_core::paint::{PaintCommand, PaintUpdate, StrokeAlign, StrokeLayer, StrokeStyle};
    let mut harness = Harness::new("stacked-strokes");
    let rect = harness.create(ItemKind::Rect { radius: 8.0 }, v2(0.0, 0.0), v2(120.0, 120.0));
    let style = fc_core::command::ItemStyle {
        board: harness.app.current,
        item: rect,
        fill: Some(Rgba::rgb(220, 220, 220)),
        stroke: Some(Rgba::rgb(255, 0, 0)),
        stroke_width: Some(8.0),
        ..Default::default()
    };
    harness.app.dispatch(Command::ItemStyle(style)).unwrap();
    let mut hidden = StrokeLayer::new(Rgba::rgb(0, 255, 0), 40.0);
    hidden.is_visible = false;
    let update = PaintUpdate {
        board: harness.app.current,
        item: rect,
        strokes: Some(vec![StrokeLayer::new(Rgba::rgb(0, 0, 255), 24.0), hidden]),
        stroke: Some(StrokeStyle { align: Some(StrokeAlign::Outside), ..Default::default() }),
        is_fill_visible: Some(false),
        ..Default::default()
    };
    harness.app.dispatch(Command::Paint(PaintCommand::Update(update))).unwrap();
    harness.frame(vec![]);
    let item = harness.app.doc.item(rect).unwrap();
    assert_eq!(fc_core::paint::strokes(item).map(|stroke| stroke.width).collect::<Vec<_>>(), [8.0, 24.0]);
    assert_eq!(item.style.fill, Rgba::TRANSPARENT, "a hidden fill is not drawn");
}
