//! The Design properties panel at the kit's width: whatever is selected, in both themes and at every display scale,
//! no section is wider than its column and the panel stays 240 points (a row that is too wide would widen the docked
//! panel into the canvas, or be cut off at its edge).

use crate::app::FrankApp;
use crate::theme::{self, ThemeMode};
use crate::tool::Tool;
use crate::widgets::{self, panel::overflow};
use eframe::egui::{self, Pos2, Rect, vec2};
use fc_core::auto_layout::{LayoutChild, LayoutCommand, LayoutSet};
use fc_core::command::{self, ItemStyle};
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::spec::NumberValue;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::kinds::{Frame, Polygon};
use fc_core::paint::{
    Effect, EffectKind, Fill, FillKind, GradientStop, PaintCommand, PaintUpdate, Shadow, StrokeCap, StrokeStyle,
};
use fc_core::{BoardKind, Command, Id, ItemKind, Rgba, v2};

const WINDOW: egui::Vec2 = vec2(1440.0, 900.0);
/// Display scales a Windows machine runs at.
const SCALES: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

struct Panel {
    ctx: egui::Context,
    app: FrankApp,
    /// Every piece of text the last frame painted.
    texts: Vec<String>,
}

/// The text of every text shape in `shape`, nested ones included.
fn collect_texts(shape: &egui::Shape, texts: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(text) => texts.push(text.galley.text().to_owned()),
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|inner| collect_texts(inner, texts)),
        _ => {}
    }
}

impl Panel {
    /// An app on a fresh design space.
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("fc-design-panel-{}-{name}", std::process::id()));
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
        app.show_inspector = true;
        let ctx = egui::Context::default();
        theme::apply(&ctx);
        Panel { ctx, app, texts: Vec::new() }
    }

    fn create(&mut self, kind: ItemKind, pos: fc_core::V2, size: fc_core::V2) -> Id {
        let board = self.app.current;
        let create =
            command::ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall: None, index: None };
        self.app.dispatch(Command::ItemCreate(create)).unwrap().items[0]
    }

    fn design_apply(&mut self, item: Id, props: NodeProps) {
        let ops = vec![DesignOp::Update(UpdateOp { node: NodeRef::Id(item), props })];
        let apply = DesignApply { board: self.app.current, ops };
        self.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap();
    }

    /// Draws the panel as the shell docks it, a few frames, and returns its rect, its content's rect and the
    /// sections that went past their column in the last frame.
    fn show(&mut self, mode: ThemeMode, scale: f32) -> (Rect, Rect, Vec<(String, f32)>) {
        theme::set_mode(&self.ctx, mode);
        self.ctx.set_pixels_per_point(scale);
        let mut rects = (Rect::NOTHING, Rect::NOTHING);
        for _ in 0..4 {
            overflow::clear(&self.ctx);
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW)),
                ..Default::default()
            };
            let app = &mut self.app;
            self.texts.clear();
            let mut output = self.ctx.run_ui(input, |ui| {
                let panel = egui::Panel::right("inspector")
                    .resizable(false)
                    .exact_size(theme::PANEL_RIGHT_WIDTH)
                    .frame(widgets::docked_frame())
                    .show(ui, |ui| {
                        crate::inspector::show(app, ui);
                        ui.min_rect()
                    });
                rects = (panel.response.rect, panel.inner);
            });
            output.textures_delta.clear(); // no renderer in tests
            for clipped in &output.shapes {
                collect_texts(&clipped.shape, &mut self.texts);
            }
        }
        (rects.0, rects.1, overflow::found(&self.ctx))
    }

    /// Selects `items`, shows the panel in both themes at every scale and checks that it fits.
    fn assert_fits(&mut self, what: &str, items: &[Id]) {
        self.app.sel.items = items.to_vec();
        for mode in [ThemeMode::Light, ThemeMode::Dark] {
            for scale in SCALES {
                let (panel, content, over) = self.show(mode, scale);
                let at = format!("{what}, {mode:?}, scale {scale}");
                assert!(over.is_empty(), "{at}: sections wider than their column: {over:?}");
                assert_eq!(panel.width(), theme::PANEL_RIGHT_WIDTH, "{at}: the panel is 240 wide ({panel:?})");
                let docked = (panel.left() - (WINDOW.x - theme::PANEL_RIGHT_WIDTH)).abs() < 0.5; // pixel snapping
                assert!(docked, "{at}: docked on the right ({panel:?})");
                assert!(content.right() <= panel.right() + 0.5, "{at}: content {content:?} past the panel {panel:?}");
            }
        }
    }
}

fn gradient(kind: fn(Vec<GradientStop>) -> FillKind) -> Fill {
    let stops = vec![GradientStop::new(0.0, Rgba::rgb(255, 0, 0)), GradientStop::new(1.0, Rgba::rgb(0, 0, 255))];
    Fill { kind: kind(stops), opacity: 0.5, is_visible: true }
}

/// A rectangle with everything the panel has rows for: a stroke with dashes and caps, extra fills of each kind, three
/// effects, a radius per corner and a blend mode.
fn loaded_rectangle(panel: &mut Panel) -> Id {
    let board = panel.app.current;
    let rect = panel.create(ItemKind::Rect { radius: 8.0 }, v2(0.0, 0.0), v2(160.0, 90.0));
    let style = ItemStyle {
        board,
        item: rect,
        fill: Some(Rgba([14, 124, 123, 128])),
        stroke: Some(Rgba::rgb(0, 0, 0)),
        stroke_width: Some(2.0),
        ..Default::default()
    };
    panel.app.dispatch(Command::ItemStyle(style)).unwrap();
    let fills = vec![
        Fill::solid(Rgba([10, 20, 30, 255])),
        gradient(|stops| FillKind::Linear { angle_degrees: 90.0, stops }),
        gradient(|stops| FillKind::Radial { stops }),
    ];
    let effects = vec![
        Effect { kind: EffectKind::DropShadow(Shadow::new_drop()), is_visible: true },
        Effect { kind: EffectKind::InnerShadow(Shadow::new_drop()), is_visible: false },
        Effect { kind: EffectKind::BackgroundBlur { radius: 12.0 }, is_visible: true },
    ];
    let stroke = StrokeStyle { dashes: vec![6.0, 3.0], cap: StrokeCap::Round, ..Default::default() };
    let update = PaintUpdate {
        board,
        item: rect,
        fills: Some(fills),
        effects: Some(effects),
        stroke: Some(stroke),
        blend: Some(fc_core::paint::BlendMode::ColorDodge),
        ..Default::default()
    };
    panel.app.dispatch(Command::Paint(PaintCommand::Update(update))).unwrap();
    let corners = fc_core::corners::CornerRadiiUpdate { top_left: Some(12.0), top_right: Some(0.0), ..Default::default() };
    panel.design_apply(rect, NodeProps { corner_radii: Some(corners), ..Default::default() });
    rect
}

#[test]
fn the_column_is_216_wide_and_two_fields_share_it_as_the_kit_does() {
    assert_eq!(widgets::panel::COLUMN_WIDTH, 216.0);
    let ctx = egui::Context::default();
    let mut widths = (0.0, 0.0);
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        ui.set_max_width(widgets::panel::COLUMN_WIDTH);
        widths = (super::rows::half(ui), super::rows::half_with_button(ui));
    });
    output.textures_delta.clear(); // no renderer in tests
    assert_eq!(widths, (104.0, 88.0), "X and Y are 104 wide; W, H and the lock button leave 88 for each field");
}

#[test]
fn a_quarter_turn_stays_between_zero_and_a_full_turn() {
    use super::Turn::{Clockwise, CounterClockwise};
    let quarter = std::f32::consts::FRAC_PI_2;
    assert!((super::turned_a_quarter(0.0, Clockwise) - quarter).abs() < 1e-6);
    let is_zero = |turn: f32| turn < 1e-4 || std::f32::consts::TAU - turn < 1e-4;
    assert!(is_zero(super::turned_a_quarter(3.0 * quarter, Clockwise)), "a full turn is no turn");
    assert!(is_zero(super::turned_a_quarter(-quarter, Clockwise)));
    assert!((super::turned_a_quarter(0.0, CounterClockwise) - 3.0 * quarter).abs() < 1e-5);
    assert!(is_zero(super::turned_a_quarter(quarter, CounterClockwise)));
}

#[test]
fn the_position_row_turns_both_ways_then_flips_in_the_kits_order() {
    use super::Turn::{Clockwise, CounterClockwise};
    let icons: Vec<_> = super::QUARTER_TURNS.iter().map(|(turn, icon, _)| (*turn, *icon)).collect();
    assert_eq!(
        icons,
        vec![(Clockwise, crate::icons::Icon::ArrowArcRight), (CounterClockwise, crate::icons::Icon::ArrowArcLeft)]
    );
}

#[test]
fn turning_a_layer_counterclockwise_sends_the_rotation_item_transform_takes() {
    let mut panel = Panel::new("turn");
    let rect = panel.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(80.0, 40.0));
    let board = panel.app.current;
    let rotation = Some(super::turned_a_quarter(0.0, super::Turn::CounterClockwise));
    let turn = command::ItemTransform { board, item: rect, rotation, ..Default::default() };
    panel.app.dispatch(Command::ItemTransform(turn)).unwrap();
    let turned = panel.app.doc.item(rect).unwrap().transform.rotation;
    assert!((turned.to_degrees() - 270.0).abs() < 1e-3, "a quarter turn back is 270 degrees: {turned}");
}

#[test]
fn a_loaded_rectangle_with_every_row_fits_the_column() {
    let mut panel = Panel::new("rectangle");
    let rect = loaded_rectangle(&mut panel);
    panel.assert_fits("a loaded rectangle", &[rect]);
}

#[test]
fn text_a_polygon_and_an_empty_selection_fit_the_column() {
    let mut panel = Panel::new("others");
    let text = panel.create(
        ItemKind::Text { text: "A headline long enough to be cut off in a field".into(), font_size: 24.0 },
        v2(0.0, 0.0),
        v2(200.0, 40.0),
    );
    let star = panel.create(ItemKind::Polygon(Polygon::star()), v2(300.0, 0.0), v2(100.0, 100.0));
    panel.assert_fits("a text label", &[text]);
    assert!(panel.texts.iter().any(|painted| painted == "fi"), "the OpenType button is on the Text title");
    panel.assert_fits("a star", &[star]);
    panel.assert_fits("two layers", &[text, star]);
    panel.assert_fits("nothing selected", &[]);
    panel.app.tool = Tool::Frame;
    panel.assert_fits("the frame tool", &[text]);
}

#[test]
fn a_frame_with_auto_layout_and_its_children_fit_the_column() {
    let mut panel = Panel::new("auto-layout");
    let frame = panel.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(600.0, 160.0));
    let a = panel.create(ItemKind::Rect { radius: 0.0 }, v2(-150.0, 0.0), v2(100.0, 40.0));
    let b = panel.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(100.0, 40.0));
    let board = panel.app.current;
    let set = LayoutSet { board, item: frame, ..Default::default() };
    panel.app.dispatch(Command::Layout(LayoutCommand::Set(set))).unwrap();
    let limits = LayoutChild { board, item: a, min_width: Some(40.0), max_width: Some(300.0), ..Default::default() };
    panel.app.dispatch(Command::Layout(LayoutCommand::Child(limits))).unwrap();
    panel.assert_fits("a frame with auto layout", &[frame]);
    panel.assert_fits("a child with limits", &[a]);
    panel.assert_fits("a child without", &[b]);
}

#[test]
fn a_frame_without_auto_layout_shows_its_constraints_and_presets_folded() {
    let mut panel = Panel::new("plain-frame");
    let frame = panel.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 300.0));
    let child = panel.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(80.0, 40.0));
    panel.design_apply(child, NodeProps { radius: Some(NumberValue::Number(4.0)), ..Default::default() });
    panel.assert_fits("a plain frame", &[frame]);
    panel.assert_fits("a rectangle in a plain frame", &[child]);
}

// ---------------------------------------------------------------------------------------------------------------
// Kit match: Component, Layout, Typography, Position actions, track constraints
// ---------------------------------------------------------------------------------------------------------------

/// What a segmented row of icons measures in the 216 point column, as the kit's `Props/*` rows have them.
fn segmented_width(kind: widgets::SegmentedKind, count: usize) -> f32 {
    use widgets::{Segment, SegmentContent};
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    let mut width = 0.0;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let segments: Vec<Segment<'_, usize>> = (0..count)
            .map(|index| Segment::new(index, SegmentContent::Icon(crate::icons::Icon::ArrowRight, "Option")))
            .collect();
        let mut current = 0;
        width = widgets::segmented_as(ui, kind, &mut current, &segments).rect.width();
    });
    output.textures_delta.clear(); // no renderer in tests
    width
}

#[test]
fn the_panels_segments_are_32_wide_and_2_apart_so_four_make_138_and_three_make_104() {
    assert_eq!(segmented_width(widgets::SegmentedKind::Props, 4), 138.0, "direction and resizing: 4 × 32 + 3 × 2 + 4");
    assert_eq!(segmented_width(widgets::SegmentedKind::Props, 3), 104.0, "alignment: 3 × 32 + 2 × 2 + 4");
    assert_eq!(segmented_width(widgets::SegmentedKind::Control, 3), 88.0, "the other rows keep their 28");
}

#[test]
fn an_instances_header_has_go_to_main_reset_and_detach_and_a_linked_copy_cannot_detach() {
    use super::component::{InstanceButton, instance_buttons};
    let order = |buttons: Vec<(InstanceButton, _)>| buttons.into_iter().map(|(button, _)| button).collect::<Vec<_>>();
    // The first button is the rightmost, so these read Go to main, Reset, Detach, More from the left.
    assert_eq!(
        order(instance_buttons(true, true, Some(true))),
        [InstanceButton::More, InstanceButton::Detach, InstanceButton::ResetChanges, InstanceButton::GoToMain]
    );
    assert_eq!(
        order(instance_buttons(false, true, Some(true))),
        [InstanceButton::More, InstanceButton::ResetChanges, InstanceButton::GoToMain],
        "a copy of a component of another page has no detach"
    );
    assert_eq!(
        order(instance_buttons(true, true, None)),
        [InstanceButton::More, InstanceButton::Detach, InstanceButton::ResetChanges],
        "several instances have no main to go to"
    );
    let buttons = instance_buttons(true, false, Some(false));
    assert!(buttons[0].1.is_enabled, "the menu is always there");
    assert!(buttons[1].1.is_enabled);
    assert!(!buttons[2].1.is_enabled, "nothing to reset until something is overridden");
    assert!(!buttons[3].1.is_enabled, "a missing main has nothing to go to");
}

#[test]
fn a_main_component_a_set_and_an_instance_fit_the_column() {
    let mut panel = Panel::new("components");
    let ops = serde_json::json!([
        { "op": "insert", "node": { "type": "frame", "key": "button", "layout": "horizontal", "children": [
            { "type": "text", "name": "label", "text": "Button" } ] } },
        { "op": "component_create", "node": "@button" },
        { "op": "insert", "node": { "type": "instance", "key": "copy", "component": "@button" } },
    ]);
    let apply: DesignApply =
        serde_json::from_value(serde_json::json!({ "board": panel.app.current, "ops": ops })).unwrap();
    let names = panel.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap().names;
    panel.assert_fits("a main component", &[names["button"]]);
    panel.assert_fits("an instance", &[names["copy"]]);
}

#[test]
fn a_frame_without_auto_layout_shows_fixed_and_fit_on_every_layer_that_nothing_lays_out() {
    let mut panel = Panel::new("resting-sizing");
    let frame = panel.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 300.0));
    let text = panel.create(ItemKind::Text { text: "Hi".into(), font_size: 16.0 }, v2(0.0, 0.0), v2(40.0, 20.0));
    panel.assert_fits("a plain frame", &[frame]);
    panel.assert_fits("a text label", &[text]);
}

/// A 1200 wide frame with a twelve column guide and a four row guide, and a rect inside it bound to a band of each.
fn frame_with_a_bound_child(panel: &mut Panel) -> (Id, Id) {
    use fc_core::auto_layout::{Constraint, ConstraintReference};
    use fc_core::layout_guides::{GuideKind, LayoutGuide};
    let frame = panel.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(1200.0, 800.0));
    let child = panel.create(ItemKind::Rect { radius: 0.0 }, v2(-500.0, -300.0), v2(40.0, 40.0));
    let guides = vec![
        LayoutGuide::default(),
        LayoutGuide { kind: GuideKind::Rows, count: 4, ..LayoutGuide::default() },
    ];
    panel.design_apply(frame, NodeProps { guides: Some(guides), ..Default::default() });
    let board = panel.app.current;
    let bind = LayoutChild {
        board,
        item: child,
        horizontal: Some(Constraint::Center),
        horizontal_reference: Some(ConstraintReference::Track { guide: 0, track: 3 }),
        vertical_reference: Some(ConstraintReference::Track { guide: 1, track: 1 }),
        ..Default::default()
    };
    panel.app.dispatch(Command::Layout(LayoutCommand::Child(bind))).unwrap();
    (frame, child)
}

#[test]
fn a_child_bound_to_guide_bands_fits_the_column_with_its_reference_rows() {
    let mut panel = Panel::new("bound-constraints");
    let (frame, child) = frame_with_a_bound_child(&mut panel);
    panel.assert_fits("a frame with guides", &[frame]);
    panel.assert_fits("a child bound to a column and a row", &[child]);
    let shown = |text: &str| panel.texts.iter().any(|painted| painted == text);
    assert!(shown("Constraints"), "its own section, not a folded one: {:?}", panel.texts);
    assert!(shown("Horizontal reference") && shown("Vertical reference"));
    assert!(shown("Columns 1") && shown("Column 4"), "the bound column reads by name: {:?}", panel.texts);
    assert!(shown("Rows 1") && shown("Row 2"));
    assert!(shown("Choose Frame to remove a binding."));
}

#[test]
fn the_reference_rows_offer_the_frame_and_only_the_stretching_guides_of_their_axis() {
    use super::layout::{Axis, Reference};
    use fc_core::auto_layout::ConstraintReference;
    use fc_core::layout_guides::{GuideAlignment, GuideKind, LayoutGuide};
    let guides = vec![
        LayoutGuide::default(),
        LayoutGuide { kind: GuideKind::Rows, count: 4, ..LayoutGuide::default() },
        LayoutGuide { alignment: GuideAlignment::Center, ..LayoutGuide::default() },
        LayoutGuide { count: 3, ..LayoutGuide::default() },
    ];
    let columns = Reference::new(Axis::Horizontal, &guides, ConstraintReference::Track { guide: 3, track: 2 });
    let names: Vec<&str> = columns.guides.iter().map(|(_, name)| name.as_str()).collect();
    assert_eq!(names, ["Columns 1", "Columns 3"], "the fixed-size guide is left out, the rows guide is another axis");
    assert_eq!(columns.bound, Some((3, 2)));
    assert_eq!(columns.band_names(3), ["Column 1", "Column 2", "Column 3"]);
    let rows = Reference::new(Axis::Vertical, &guides, ConstraintReference::Frame);
    assert_eq!(rows.guides, [(1, "Rows 1".to_owned())]);
    assert_eq!(rows.bound, None);
    assert_eq!(rows.band_names(1), ["Row 1", "Row 2", "Row 3", "Row 4"]);
}

#[test]
fn a_binding_the_guides_no_longer_back_reads_as_the_frame() {
    use super::layout::{Axis, Reference};
    use fc_core::auto_layout::ConstraintReference;
    use fc_core::layout_guides::LayoutGuide;
    let guides = vec![LayoutGuide { count: 2, ..LayoutGuide::default() }];
    let stale = |guide, track| Reference::new(Axis::Horizontal, &guides, ConstraintReference::Track { guide, track });
    assert!(stale(0, 1).is_bound());
    assert!(!stale(0, 2).is_bound(), "the guide has two bands now");
    assert!(!stale(5, 0).is_bound(), "the guide is gone");
}

#[test]
fn the_component_panels_fit_the_column_in_every_state() {
    let mut panel = Panel::new("component-states");
    let variant = |key: &str, state: &str, x: i32| {
        serde_json::json!({ "op": "insert", "node": { "type": "component", "key": key, "name": "Button",
            "variant": { "state": state }, "x": x, "layout": "horizontal", "gap": 8, "padding": 12, "fill": "#2563EB",
            "children": [
                { "type": "text", "key": "label", "name": "label", "text": "Save", "color": "#FFFFFF" },
                { "type": "ellipse", "key": "dot", "name": "dot", "width": 8, "height": 8, "fill": "#FFFFFF" },
                { "type": "frame", "key": "body", "name": "Trailing", "layout": "vertical", "width": 40, "height": 20 }
            ] } })
    };
    let ops = serde_json::json!([
        variant("v1", "default", 0), variant("v2", "hover", 300),
        { "op": "component_combine", "nodes": ["@v1", "@v2"], "key": "set" },
        { "op": "slot", "node": "@v1/body", "slot": true },
        { "op": "slot", "node": "@v2/body", "slot": true },
        { "op": "component_properties", "node": "@set", "add": [
            { "name": "Label", "kind": "text", "target": "label", "default": "Save" },
            { "name": "Has dot", "kind": "boolean", "target": "dot", "default": true } ] },
        { "op": "insert", "node": { "type": "instance", "key": "a", "component": "@v1", "y": 400 } },
        { "op": "insert", "node": { "type": "instance", "key": "b", "component": "@v1", "x": 300, "y": 400 } },
        { "op": "insert", "node": { "type": "instance", "key": "gone", "component": "@v2", "y": 600 } },
    ]);
    let apply: DesignApply =
        serde_json::from_value(serde_json::json!({ "board": panel.app.current, "ops": ops })).unwrap();
    let names = panel.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap().names;
    let (a, b, v1, set) = (names["a"], names["b"], names["v1"], names["set"]);
    // Changes on the first instance: a property value and a fill.
    let dot = {
        let doc = &panel.app.doc;
        fc_core::components::Tree::of(doc).find(doc, a, "dot").unwrap()
    };
    let ops = serde_json::json!([
        { "op": "update", "node": dot, "fill": "#FF0000" },
        { "op": "instance_set", "node": a, "properties": { "Label": "Go" } },
    ]);
    let apply: DesignApply =
        serde_json::from_value(serde_json::json!({ "board": panel.app.current, "ops": ops })).unwrap();
    panel.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap();
    panel.assert_fits("an instance with changes", &[a]);
    panel.assert_fits("several instances (Mixed)", &[a, b]);
    panel.assert_fits("a variant main", &[v1]);
    panel.assert_fits("a component set", &[set]);
    panel.assert_fits("a layer inside an instance", &[dot]);
    let doc = &panel.app.doc;
    let label = fc_core::components::Tree::of(doc).find(doc, v1, "label").unwrap();
    let slot = fc_core::components::Tree::of(doc).find(doc, v1, "body").unwrap();
    panel.assert_fits("a layer inside a main", &[label]);
    panel.assert_fits("a slot inside a main", &[slot]);
    // The missing main: its instance keeps the look and shows the warning.
    let gone = names["gone"];
    let ops = serde_json::json!([{ "op": "delete", "node": names["v2"] }]);
    let apply: DesignApply =
        serde_json::from_value(serde_json::json!({ "board": panel.app.current, "ops": ops })).unwrap();
    panel.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap();
    panel.assert_fits("an instance whose main was deleted", &[gone]);
}
