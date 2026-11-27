//! Headless Figma-like behaviour in a design space: which layer clicks and keys select, how handles resize,
//! where the Text tool puts its text, and that a layer dragged into a frame joins it.

use super::canvas_tests::{CLICK_PAUSE_SECS, Harness};
use eframe::egui::{Key, Modifiers};
use fc_core::kinds::Frame;
use fc_core::typography::TextResize;
use fc_core::{Id, ItemKind, v2};

/// A screen frame at the origin (400 × 300) holding a card frame (200 × 100) that holds a rect, all centred.
fn nested(harness: &mut Harness) -> [Id; 3] {
    let screen = harness.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 300.0));
    let card = harness.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(200.0, 100.0));
    let rect = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(40.0, 40.0));
    harness.frame(vec![]);
    assert_eq!(harness.app.doc.item(card).unwrap().frame, Some(screen));
    assert_eq!(harness.app.doc.item(rect).unwrap().frame, Some(card));
    [screen, card, rect]
}

#[test]
fn a_click_picks_the_screens_child_a_double_click_goes_deeper_and_ctrl_click_the_deepest() {
    let mut harness = Harness::new("ux-pick");
    let [_, card, rect] = nested(&mut harness);
    harness.click(v2(0.0, 0.0));
    assert_eq!(harness.app.sel.items, vec![card]);
    harness.double_click(v2(0.0, 0.0));
    assert_eq!(harness.app.sel.items, vec![rect]);
    harness.app.sel.clear();
    harness.time_secs += CLICK_PAUSE_SECS;
    let pos = harness.screen(v2(0.0, 0.0));
    harness.click_screen_with(pos, Modifiers::COMMAND);
    assert_eq!(harness.app.sel.items, vec![rect]);
}

#[test]
fn shift_enter_selects_the_parent_and_enter_the_children() {
    let mut harness = Harness::new("ux-keys");
    let [screen, card, rect] = nested(&mut harness);
    harness.app.sel.set(rect);
    harness.key(Key::Enter, Modifiers::SHIFT);
    assert_eq!(harness.app.sel.items, vec![card]);
    harness.key(Key::Enter, Modifiers::SHIFT);
    assert_eq!(harness.app.sel.items, vec![screen]);
    harness.key(Key::Enter, Modifiers::NONE);
    assert_eq!(harness.app.sel.items, vec![card]);
}

#[test]
fn a_marquee_from_a_screens_empty_area_selects_its_children() {
    let mut harness = Harness::new("ux-marquee");
    let [screen, card, _] = nested(&mut harness);
    let side = harness.create(ItemKind::Ellipse, v2(150.0, 0.0), v2(20.0, 20.0));
    harness.frame(vec![]);
    harness.drag(v2(-190.0, -140.0), v2(190.0, 140.0));
    let mut selected = harness.app.sel.items.clone();
    selected.sort();
    let mut expected = vec![card, side];
    expected.sort();
    assert_eq!(selected, expected, "not the screen {screen}");
}

#[test]
fn the_right_edge_resizes_only_the_width_and_alt_resizes_from_the_centre() {
    let mut harness = Harness::new("ux-resize");
    let shape = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(100.0, 60.0));
    harness.app.sel.set(shape);
    harness.frame(vec![]);
    harness.drag(v2(50.0, 10.0), v2(90.0, 30.0));
    let transform = harness.app.doc.item(shape).unwrap().transform;
    assert_eq!(transform.size, v2(140.0, 60.0));
    assert_eq!(transform.pos, v2(20.0, 0.0), "the left edge stays");
    harness.drag_with(v2(-50.0, -30.0), v2(-60.0, -40.0), Modifiers::ALT);
    let transform = harness.app.doc.item(shape).unwrap().transform;
    assert_eq!(transform.pos, v2(20.0, 0.0), "from the centre");
    assert_eq!(transform.size, v2(160.0, 80.0));
}

#[test]
fn the_text_tool_types_where_clicked_and_an_empty_label_is_dropped() {
    let mut harness = Harness::new("ux-text");
    harness.app.set_tool(crate::tool::Tool::Text);
    harness.click(v2(100.0, 100.0));
    let id = harness.app.sel.single().expect("the new label is selected");
    assert!(harness.app.canvas.editing.is_some_and(|(editing, _)| editing == id));
    let bounds = harness.app.doc.item(id).unwrap().transform.aabb();
    assert!((bounds.min - v2(100.0, 100.0)).length() < 1.0, "{bounds:?}");
    harness.key(Key::Escape, Modifiers::NONE);
    harness.frame(vec![]);
    assert!(harness.app.doc.item(id).is_none(), "left empty, it is gone");
}

#[test]
fn resizing_an_auto_width_label_by_its_edge_fixes_its_width() {
    let mut harness = Harness::new("ux-text-resize");
    let kind = ItemKind::Text { text: "Hello there".into(), font_size: 16.0 };
    let label = harness.create(kind, v2(0.0, 0.0), v2(80.0, 20.0));
    harness.frame(vec![]);
    harness.app.sel.set(label);
    harness.frame(vec![]);
    let right = harness.app.doc.item(label).unwrap().transform.aabb().max.x;
    harness.drag(v2(right, 0.0), v2(right + 60.0, 0.0));
    let item = harness.app.doc.item(label).unwrap();
    let resize = item.typeface.as_ref().map(|typeface| typeface.typography.resize);
    assert_eq!(resize, Some(TextResize::AutoHeight));
    assert_eq!(item.kind, ItemKind::Text { text: "Hello there".into(), font_size: 16.0 }, "the font stays");
}

#[test]
fn a_layer_dragged_onto_a_frame_joins_it_and_dragged_off_leaves_it() {
    let mut harness = Harness::new("ux-reparent");
    let frame = harness.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(300.0, 300.0));
    let dot = harness.create(ItemKind::Ellipse, v2(500.0, 0.0), v2(20.0, 20.0));
    harness.frame(vec![]);
    harness.drag(v2(500.0, 0.0), v2(0.0, 0.0));
    assert_eq!(harness.app.doc.item(dot).unwrap().frame, Some(frame));
    harness.time_secs += CLICK_PAUSE_SECS;
    harness.drag(v2(0.0, 0.0), v2(600.0, 0.0));
    assert_eq!(harness.app.doc.item(dot).unwrap().frame, None);
}


#[test]
fn a_fill_bound_to_a_variable_follows_it_and_detaching_keeps_the_colour() {
    use fc_core::design_tree::apply::UpdateOp;
    use fc_core::design_tree::spec::ColorValue;
    use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
    use fc_core::variables::{VariableSpec, VariableValue, VariablesCommand, VariablesSet};
    use fc_core::{Command, Rgba};
    let mut harness = Harness::new("ux-tokens");
    let shape = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(40.0, 40.0));
    let board = harness.app.current;
    let spec = VariableSpec {
        name: "surface".into(),
        value: Some(VariableValue::Text("#0070D6".into())),
        values: Default::default(),
        kind: None,
    };
    let set = VariablesSet { board, variables: vec![spec], remove: vec![], rename: vec![], modes: None };
    harness.app.dispatch(Command::Variables(VariablesCommand::Set(set))).unwrap();
    // What the Fill row's variable list sends.
    let bind = |value| {
        let props = NodeProps { fill: Some(value), ..Default::default() };
        let ops = vec![DesignOp::Update(UpdateOp { node: NodeRef::Id(shape), props })];
        Command::Design(DesignCommand::Apply(DesignApply { board, ops }))
    };
    harness.app.dispatch(bind(ColorValue::Text("$surface".into()))).unwrap();
    let item = harness.app.doc.item(shape).unwrap();
    assert_eq!(item.style.fill, Rgba::rgb(0, 112, 214));
    assert_eq!(item.tokens.as_ref().and_then(|tokens| tokens.fill.clone()), Some("surface".into()));
    harness.app.dispatch(bind(ColorValue::Rgba([0, 112, 214, 255]))).unwrap();
    let item = harness.app.doc.item(shape).unwrap();
    assert!(item.tokens.as_ref().is_none_or(|tokens| tokens.fill.is_none()), "detached");
    assert_eq!(item.style.fill, Rgba::rgb(0, 112, 214));
    harness.frame(vec![]);
}
