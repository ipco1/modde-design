//! Headless tests of reordering in an auto layout flow: dropping at the slot under the pointer, the arrow keys,
//! and Ctrl+D.

use super::canvas_tests::Harness;
use eframe::egui::{Key, Modifiers};
use fc_core::auto_layout::{self, LayoutCommand, LayoutSet};
use fc_core::kinds::Frame;
use fc_core::{Command, Id, ItemKind, v2};

/// A frame with a horizontal flow of three 100 × 40 rects (gap and padding 16), as `[frame, a, b, c]`.
fn row_of_three(harness: &mut Harness) -> [Id; 4] {
    let frame = harness.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(600.0, 120.0));
    let rect = || ItemKind::Rect { radius: 0.0 };
    let a = harness.create(rect(), v2(-150.0, 0.0), v2(100.0, 40.0));
    let b = harness.create(rect(), v2(0.0, 0.0), v2(100.0, 40.0));
    let c = harness.create(rect(), v2(150.0, 0.0), v2(100.0, 40.0));
    let board = harness.app.current;
    let set = LayoutSet { board, item: frame, ..Default::default() };
    harness.app.dispatch(Command::Layout(LayoutCommand::Set(set))).unwrap();
    harness.frame(vec![]);
    [frame, a, b, c]
}

fn flow(harness: &Harness, frame: Id) -> Vec<Id> {
    auto_layout::flow_children(&harness.app.doc, frame)
}

fn centre(harness: &Harness, item: Id) -> fc_core::V2 {
    harness.app.doc.item(item).unwrap().transform.pos
}

#[test]
fn a_child_dropped_on_the_right_half_of_the_last_one_lands_after_it() {
    let mut harness = Harness::new("flow-drop-end");
    let [frame, a, b, c] = row_of_three(&mut harness);
    let from = centre(&harness, a);
    let to = centre(&harness, c) + v2(30.0, 0.0);
    harness.drag(from, to);
    assert_eq!(flow(&harness, frame), vec![b, c, a]);
    assert!(centre(&harness, a).x > centre(&harness, c).x, "the layout followed");
}

#[test]
fn a_layer_dropped_from_outside_lands_in_the_slot_under_the_pointer_not_at_the_end() {
    let mut harness = Harness::new("flow-drop-slot");
    let [frame, a, b, c] = row_of_three(&mut harness);
    let dot = harness.create(ItemKind::Ellipse, v2(500.0, 0.0), v2(20.0, 20.0));
    harness.frame(vec![]);
    let to = centre(&harness, b) - v2(30.0, 0.0);
    harness.drag(v2(500.0, 0.0), to);
    assert_eq!(flow(&harness, frame), vec![a, dot, b, c]);
    assert_eq!(harness.app.doc.item(dot).unwrap().frame, Some(frame));
}

#[test]
fn while_dragging_over_a_flow_the_slot_is_known_and_the_layer_waits_where_it_is() {
    let mut harness = Harness::new("flow-drag-line");
    let [_, a, _, c] = row_of_three(&mut harness);
    let before = centre(&harness, a);
    let start = harness.screen(before);
    let over_c = harness.screen(centre(&harness, c) + v2(30.0, 0.0));
    harness.frame(vec![eframe::egui::Event::PointerMoved(start)]);
    let press = eframe::egui::Event::PointerButton {
        pos: start,
        button: eframe::egui::PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![press]);
    harness.frame(vec![eframe::egui::Event::PointerMoved(over_c)]);
    harness.frame(vec![eframe::egui::Event::PointerMoved(over_c)]);
    let crate::canvas::drag::Drag::Move { flow_drop, .. } = harness.app.canvas.drag() else { panic!("a move drag") };
    assert!(flow_drop.is_some_and(|slot| slot.index == 2), "{flow_drop:?}");
    assert_eq!(centre(&harness, a), before);
}

#[test]
fn arrow_keys_move_the_selected_child_along_the_flow_and_shift_sends_it_to_the_end() {
    let mut harness = Harness::new("flow-arrows");
    let [frame, a, b, c] = row_of_three(&mut harness);
    harness.app.sel.set(b);
    harness.key(Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(flow(&harness, frame), vec![b, a, c]);
    harness.key(Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(flow(&harness, frame), vec![b, a, c], "the first stays first");
    harness.key(Key::ArrowRight, Modifiers::SHIFT);
    assert_eq!(flow(&harness, frame), vec![a, c, b]);
    let before = centre(&harness, b);
    harness.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(centre(&harness, b), before, "across the flow nothing moves");
}

#[test]
fn arrow_keys_still_nudge_a_layer_that_is_not_in_a_flow() {
    let mut harness = Harness::new("flow-arrows-free");
    let [_, ..] = row_of_three(&mut harness);
    let free = harness.create(ItemKind::Rect { radius: 0.0 }, v2(500.0, 200.0), v2(20.0, 20.0));
    harness.frame(vec![]);
    harness.app.sel.set(free);
    harness.key(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(centre(&harness, free).x, 501.0);
}

#[test]
fn ctrl_d_on_a_child_of_a_flow_puts_the_copy_right_after_it_and_selects_it() {
    let mut harness = Harness::new("flow-duplicate");
    let [frame, a, b, c] = row_of_three(&mut harness);
    harness.app.sel.set(a);
    harness.key(Key::D, Modifiers::COMMAND);
    let copy = harness.app.sel.single().expect("the copy is selected");
    assert_ne!(copy, a);
    assert_eq!(flow(&harness, frame), vec![a, copy, b, c]);
}
