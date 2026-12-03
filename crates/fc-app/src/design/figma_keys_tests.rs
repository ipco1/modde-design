//! Headless tests of Design's Figma keys: Ctrl+Y redoes, Alt+W A S D H V align, Alt+Shift+H V distribute,
//! Ctrl+Shift+] and [ restack, Alt+Shift+A removes auto layout, and one keyboard-only run of a small task.

use super::canvas_tests::Harness;
use eframe::egui::{Key, Modifiers};
use fc_core::auto_layout::{LayoutCommand, LayoutSet};
use fc_core::kinds::Frame;
use fc_core::{Command, Id, ItemKind, V2, v2};

fn rect(harness: &mut Harness, pos: V2) -> Id {
    harness.create(ItemKind::Rect { radius: 0.0 }, pos, v2(40.0, 20.0))
}

fn left_edge(harness: &Harness, item: Id) -> f32 {
    harness.app.doc.item(item).unwrap().transform.aabb().min.x
}

fn top_edge(harness: &Harness, item: Id) -> f32 {
    harness.app.doc.item(item).unwrap().transform.aabb().min.y
}

fn select(harness: &mut Harness, items: &[Id]) {
    harness.app.sel.clear();
    harness.app.sel.items = items.to_vec();
}

#[test]
fn ctrl_y_redoes_what_ctrl_z_undid_on_the_design_canvas() {
    let mut harness = Harness::new("keys-redo");
    let layer = rect(&mut harness, v2(0.0, 0.0));
    harness.app.commit_history();
    let board = harness.app.current;
    let moved = fc_core::command::ItemTransform { board, item: layer, pos: Some(v2(100.0, 0.0)), ..Default::default() };
    harness.app.dispatch(Command::ItemTransform(moved)).unwrap();
    harness.app.commit_history();
    let x = |harness: &Harness| harness.app.doc.item(layer).unwrap().transform.pos.x;
    harness.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(x(&harness), 0.0, "Ctrl+Z undid the move");
    harness.key(Key::Y, Modifiers::COMMAND);
    assert_eq!(x(&harness), 100.0, "Ctrl+Y redid it");
}

#[test]
fn alt_a_and_alt_w_line_the_selected_layers_up_on_their_left_and_top_edges() {
    let mut harness = Harness::new("keys-align");
    let a = rect(&mut harness, v2(-100.0, -60.0));
    let b = rect(&mut harness, v2(60.0, 80.0));
    select(&mut harness, &[a, b]);
    harness.key(Key::A, Modifiers::ALT);
    assert_eq!(left_edge(&harness, a), left_edge(&harness, b));
    assert_eq!(left_edge(&harness, a), -120.0);
    harness.key(Key::W, Modifiers::ALT);
    assert_eq!(top_edge(&harness, a), top_edge(&harness, b));
    harness.key(Key::D, Modifiers::ALT);
    let right = |harness: &Harness, item: Id| harness.app.doc.item(item).unwrap().transform.aabb().max.x;
    assert_eq!(right(&harness, a), right(&harness, b));
}

#[test]
fn alt_h_centres_a_single_layer_in_its_frame() {
    let mut harness = Harness::new("keys-align-frame");
    let frame = harness.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(400.0, 300.0));
    let child = rect(&mut harness, v2(-120.0, 50.0));
    harness.frame(vec![]);
    assert_eq!(harness.app.doc.item(child).unwrap().frame, Some(frame));
    select(&mut harness, &[child]);
    harness.key(Key::H, Modifiers::ALT);
    assert_eq!(harness.app.doc.item(child).unwrap().transform.pos.x, 0.0);
    assert_eq!(harness.app.doc.item(child).unwrap().transform.pos.y, 50.0, "only across, not down");
}

#[test]
fn a_single_layer_on_the_board_has_nothing_to_align_to() {
    let mut harness = Harness::new("keys-align-alone");
    let alone = rect(&mut harness, v2(30.0, 30.0));
    select(&mut harness, &[alone]);
    harness.key(Key::A, Modifiers::ALT);
    assert_eq!(harness.app.doc.item(alone).unwrap().transform.pos, v2(30.0, 30.0));
}

#[test]
fn alt_shift_h_spreads_three_layers_with_equal_gaps() {
    let mut harness = Harness::new("keys-distribute");
    let a = rect(&mut harness, v2(0.0, 0.0));
    let b = rect(&mut harness, v2(50.0, 0.0));
    let c = rect(&mut harness, v2(300.0, 0.0));
    select(&mut harness, &[a, b, c]);
    harness.key(Key::H, Modifiers::ALT | Modifiers::SHIFT);
    let gap_ab = left_edge(&harness, b) - (left_edge(&harness, a) + 40.0);
    let gap_bc = left_edge(&harness, c) - (left_edge(&harness, b) + 40.0);
    assert!((gap_ab - gap_bc).abs() < 0.01, "{gap_ab} {gap_bc}");
    assert!(gap_ab > 0.0);
}

#[test]
fn ctrl_shift_brackets_send_a_layer_to_the_front_and_the_back() {
    let mut harness = Harness::new("keys-stacking");
    let [a, b, c] = [v2(0.0, 0.0), v2(100.0, 0.0), v2(200.0, 0.0)].map(|pos| rect(&mut harness, pos));
    select(&mut harness, &[a]);
    harness.key(Key::CloseCurlyBracket, Modifiers::COMMAND | Modifiers::SHIFT);
    let order: Vec<Id> = harness.app.doc.items.iter().map(|item| item.id).collect();
    assert_eq!(order, vec![b, c, a]);
    select(&mut harness, &[c]);
    harness.key(Key::OpenBracket, Modifiers::COMMAND | Modifiers::SHIFT);
    let order: Vec<Id> = harness.app.doc.items.iter().map(|item| item.id).collect();
    assert_eq!(order, vec![c, b, a]);
    select(&mut harness, &[c]);
    harness.key(Key::CloseBracket, Modifiers::COMMAND);
    let order: Vec<Id> = harness.app.doc.items.iter().map(|item| item.id).collect();
    assert_eq!(order, vec![b, c, a], "Ctrl+] is one step forward");
}

#[test]
fn alt_shift_a_removes_auto_layout_and_keeps_the_children_where_they_are() {
    let mut harness = Harness::new("keys-remove-layout");
    let frame = harness.create(ItemKind::Frame(Frame::default()), v2(0.0, 0.0), v2(300.0, 100.0));
    let child = rect(&mut harness, v2(0.0, 0.0));
    let board = harness.app.current;
    let set = LayoutSet { board, item: frame, ..Default::default() };
    harness.app.dispatch(Command::Layout(LayoutCommand::Set(set))).unwrap();
    harness.frame(vec![]);
    let placed = harness.app.doc.item(child).unwrap().transform.pos;
    select(&mut harness, &[frame]);
    harness.key(Key::A, Modifiers::ALT | Modifiers::SHIFT);
    let ItemKind::Frame(data) = &harness.app.doc.item(frame).unwrap().kind else { panic!("a frame") };
    assert!(data.layout.is_none());
    assert_eq!(harness.app.doc.item(child).unwrap().transform.pos, placed);
}

/// Three layers are edited with the keyboard alone: select all, line the tops up, wrap them in an auto layout, pick
/// one child (Enter, Tab) and move it along the flow with an arrow key.
#[test]
fn a_small_layout_is_built_with_the_keyboard_alone() {
    let mut harness = Harness::new("keys-end-to-end");
    let a = rect(&mut harness, v2(-100.0, -30.0));
    let b = rect(&mut harness, v2(20.0, 40.0));
    let c = rect(&mut harness, v2(140.0, -10.0));
    harness.frame(vec![]);
    harness.key(Key::A, Modifiers::COMMAND);
    assert_eq!(harness.app.sel.items.len(), 3, "Ctrl+A selects the layers");
    harness.key(Key::W, Modifiers::ALT);
    assert_eq!(top_edge(&harness, a), top_edge(&harness, c), "Alt+W lines their tops up");
    harness.key(Key::A, Modifiers::SHIFT);
    let frame = harness.app.sel.single().expect("Shift+A wraps them in a frame and selects it");
    let ItemKind::Frame(data) = &harness.app.doc.item(frame).unwrap().kind else { panic!("a frame") };
    assert!(data.layout.is_some(), "with auto layout");
    harness.key(Key::Enter, Modifiers::NONE);
    assert_eq!(harness.app.sel.items.len(), 3, "Enter selects the frame's children");
    harness.key(Key::Tab, Modifiers::NONE);
    let picked = harness.app.sel.single().expect("Tab picks one sibling");
    assert!([a, b, c].contains(&picked));
    assert!(harness.ctx.memory(|memory| memory.focused()).is_none(), "Tab left the keyboard on the canvas");
    harness.key(Key::ArrowLeft, Modifiers::NONE);
    let flow = fc_core::auto_layout::flow_children(&harness.app.doc, frame);
    assert_eq!(flow.len(), 3);
    let before = [a, b, c].iter().position(|id| *id == picked).unwrap();
    let after = flow.iter().position(|id| *id == picked).unwrap();
    assert_eq!(after, before.saturating_sub(1), "the arrow moved the picked layer one place earlier");
}
