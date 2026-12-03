//! Tests of space-around, space-evenly and baseline alignment, and of the flow queries behind reordering
//! (insertion slots, arrow-key steps) and duplicating inside a flow.

use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, ItemCreate, ItemsDuplicate, Outcome};
use crate::kinds::frame::Frame;
use crate::layers::LayerSlot;
use crate::math::{V2, v2};
use crate::model::{Id, ItemKind};
use crate::workspace::{BoardId, Workspace};

fn child(width: f32, height: f32) -> FlowChild {
    FlowChild { size: v2(width, height), layout: ChildLayout::default(), baseline: None }
}

fn text_child(width: f32, height: f32, baseline: f32) -> FlowChild {
    FlowChild { baseline: Some(baseline), ..child(width, height) }
}

fn fixed_row(distribution: Distribution, gap: f32) -> AutoLayout {
    AutoLayout {
        gap,
        padding: Padding::uniform(10.0),
        distribution,
        width: FrameSizing::Fixed,
        height: FrameSizing::Fixed,
        ..AutoLayout::default()
    }
}

fn xs(arranged: &Arranged) -> Vec<f32> {
    arranged.boxes.iter().map(|placed| placed.unwrap().min.x).collect()
}

fn ys(arranged: &Arranged) -> Vec<f32> {
    arranged.boxes.iter().map(|placed| placed.unwrap().min.y).collect()
}

#[test]
fn space_around_gives_the_ends_half_of_the_room_between_children() {
    let layout = fixed_row(Distribution::SpaceAround, 0.0);
    let arranged = arrange(v2(320.0, 50.0), &layout, &[child(50.0, 10.0), child(50.0, 10.0), child(50.0, 10.0)]);
    // 300 inside, 150 used: 150 free over three children is 50 around each.
    assert_eq!(xs(&arranged), vec![35.0, 135.0, 235.0]);
}

#[test]
fn space_evenly_makes_every_gap_and_both_ends_the_same() {
    let layout = fixed_row(Distribution::SpaceEvenly, 0.0);
    let arranged = arrange(v2(320.0, 50.0), &layout, &[child(50.0, 10.0), child(50.0, 10.0), child(50.0, 10.0)]);
    // 150 free over four gaps of 37.5.
    assert_eq!(xs(&arranged), vec![47.5, 135.0, 222.5]);
}

#[test]
fn space_around_and_evenly_keep_the_gap_as_the_least_room_and_centre_one_child() {
    let layout = fixed_row(Distribution::SpaceEvenly, 20.0);
    let arranged = arrange(v2(320.0, 50.0), &layout, &[child(50.0, 10.0), child(50.0, 10.0)]);
    // 300 inside, 100 used, 20 gap: 180 free over three shares of 60.
    assert_eq!(xs(&arranged), vec![70.0, 200.0]);
    let alone = arrange(v2(320.0, 50.0), &fixed_row(Distribution::SpaceAround, 0.0), &[child(100.0, 10.0)]);
    assert_eq!(xs(&alone), vec![110.0]);
}

#[test]
fn space_around_falls_back_to_packed_when_the_children_do_not_fit() {
    let layout = fixed_row(Distribution::SpaceAround, 10.0);
    let arranged = arrange(v2(100.0, 50.0), &layout, &[child(60.0, 10.0), child(60.0, 10.0)]);
    assert_eq!(xs(&arranged), vec![10.0, 80.0]);
}

#[test]
fn a_baseline_row_lines_texts_of_different_sizes_up_on_their_first_baseline() {
    let layout = AutoLayout { is_baseline_aligned: true, ..fixed_row(Distribution::Packed, 0.0) };
    let big = text_child(80.0, 40.0, 30.0);
    let small = text_child(40.0, 20.0, 15.0);
    let arranged = arrange(v2(200.0, 100.0), &layout, &[big, small]);
    assert_eq!(ys(&arranged), vec![10.0, 25.0]);
}

#[test]
fn a_child_without_text_lines_up_on_its_bottom_edge_and_a_hugging_row_grows_to_fit() {
    let layout = AutoLayout {
        is_baseline_aligned: true,
        height: FrameSizing::Hug,
        ..fixed_row(Distribution::Packed, 0.0)
    };
    let icon = child(16.0, 16.0);
    let label = text_child(60.0, 24.0, 18.0);
    let arranged = arrange(v2(200.0, 100.0), &layout, &[icon, label]);
    // The label's baseline is 18 down, the icon's bottom is 16 down: the icon sits 2 lower.
    assert_eq!(ys(&arranged), vec![12.0, 10.0]);
    assert_eq!(arranged.frame_size.y, 24.0 + 20.0);
}

#[test]
fn baseline_alignment_is_for_rows_only() {
    let layout = AutoLayout { direction: Direction::Vertical, is_baseline_aligned: true, ..fixed_row(Distribution::Packed, 0.0) };
    let arranged = arrange(v2(200.0, 200.0), &layout, &[text_child(80.0, 40.0, 30.0), text_child(40.0, 20.0, 15.0)]);
    assert_eq!(ys(&arranged), vec![10.0, 50.0]);
}

// ------------------------------------------------------------------ the board

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn run(workspace: &mut Workspace, cmd: Command) -> Outcome {
    command::apply(workspace, &cmd, &stamp()).unwrap()
}

fn create(workspace: &mut Workspace, board: BoardId, kind: ItemKind, pos: V2, size: V2) -> Id {
    let create = ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall: None, index: None };
    run(workspace, Command::ItemCreate(create)).items[0]
}

fn layout_set(board: BoardId, frame: Id) -> LayoutSet {
    LayoutSet { board, item: frame, ..Default::default() }
}

/// A 600 × 100 frame at the origin with a horizontal flow of three 100 × 40 rects (gap 16, padding 16).
fn row_of_three() -> (Workspace, BoardId, Id, [Id; 3]) {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Design");
    let frame = create(&mut workspace, board, ItemKind::Frame(Frame::default()), V2::ZERO, v2(600.0, 100.0));
    let rect = || ItemKind::Rect { radius: 0.0 };
    let a = create(&mut workspace, board, rect(), v2(-200.0, 0.0), v2(100.0, 40.0));
    let b = create(&mut workspace, board, rect(), v2(0.0, 0.0), v2(100.0, 40.0));
    let c = create(&mut workspace, board, rect(), v2(200.0, 0.0), v2(100.0, 40.0));
    run(&mut workspace, Command::Layout(LayoutCommand::Set(layout_set(board, frame))));
    (workspace, board, frame, [a, b, c])
}

fn doc(workspace: &Workspace, board: BoardId) -> &crate::model::Document {
    &workspace.board(board).unwrap().doc
}

#[test]
fn a_pointer_before_a_childs_centre_drops_behind_it_and_after_it_drops_in_front() {
    let (workspace, board, frame, [a, b, c]) = row_of_three();
    let doc = doc(&workspace, board);
    let centre_of_b = doc.item(b).unwrap().transform.pos;
    let before = flow_slot(doc, frame, centre_of_b - v2(10.0, 0.0), &[]).unwrap();
    assert_eq!((before.slot, before.index), (Some(LayerSlot::Behind(b)), 1));
    let after = flow_slot(doc, frame, centre_of_b + v2(10.0, 0.0), &[]).unwrap();
    assert_eq!((after.slot, after.index), (Some(LayerSlot::InFrontOf(b)), 2));
    // The line sits in the middle of the gap, and spans the child's height.
    let b_box = doc.item(b).unwrap().transform.aabb();
    assert_eq!(after.line.from.x, b_box.max.x + 8.0);
    assert_eq!((after.line.from.y, after.line.to.y), (b_box.min.y, b_box.max.y));
    let past_the_end = flow_slot(doc, frame, v2(290.0, 0.0), &[]).unwrap();
    assert_eq!(past_the_end.slot, Some(LayerSlot::InFrontOf(c)));
    assert_eq!(past_the_end.index, 3);
    assert_eq!(flow_slot(doc, frame, v2(-290.0, 0.0), &[]).unwrap().slot, Some(LayerSlot::Behind(a)));
}

#[test]
fn the_dragged_child_is_not_counted_among_the_slots() {
    let (workspace, board, frame, [a, b, _]) = row_of_three();
    let doc = doc(&workspace, board);
    let centre_of_a = doc.item(a).unwrap().transform.pos;
    let slot = flow_slot(doc, frame, centre_of_a, &[a]).unwrap();
    assert_eq!(slot.slot, Some(LayerSlot::Behind(b)));
    assert_eq!(slot.index, 0);
}

#[test]
fn a_frame_with_nothing_else_in_its_flow_gives_an_empty_slot() {
    let (workspace, board, frame, [a, b, c]) = row_of_three();
    let slot = flow_slot(doc(&workspace, board), frame, V2::ZERO, &[a, b, c]).unwrap();
    assert_eq!((slot.slot, slot.index), (None, 0));
    let plain = flow_slot(doc(&workspace, board), a, V2::ZERO, &[]);
    assert!(plain.is_none());
}

#[test]
fn only_a_frame_with_auto_layout_is_a_drop_target_and_never_one_that_is_moving() {
    let (workspace, board, frame, [a, ..]) = row_of_three();
    let doc = doc(&workspace, board);
    assert_eq!(flow_frame_at(doc, v2(0.0, 0.0), &[a]), Some(frame));
    assert_eq!(flow_frame_at(doc, v2(0.0, 0.0), &[frame]), None);
    assert_eq!(flow_frame_at(doc, v2(900.0, 900.0), &[a]), None);
}

fn order(workspace: &Workspace, board: BoardId, frame: Id) -> Vec<Id> {
    flow_children(doc(workspace, board), frame)
}

fn apply_steps(workspace: &mut Workspace, board: BoardId, steps: Vec<(Id, LayerSlot)>) {
    for (item, slot) in steps {
        let moved = crate::design_tree::DesignMove { board, items: vec![item], parent: None, index: None, slot: Some(slot) };
        let moved = Command::Design(crate::design_tree::DesignCommand::Move(moved));
        run(workspace, moved);
    }
}

#[test]
fn one_step_moves_a_child_along_the_flow_and_the_layout_follows() {
    let (mut workspace, board, frame, [a, b, c]) = row_of_three();
    let steps = flow_steps(doc(&workspace, board), frame, &[b], FlowStep::Earlier);
    assert_eq!(steps, vec![(b, LayerSlot::Behind(a))]);
    apply_steps(&mut workspace, board, steps);
    assert_eq!(order(&workspace, board, frame), vec![b, a, c]);
    let doc = doc(&workspace, board);
    assert!(doc.item(b).unwrap().transform.pos.x < doc.item(a).unwrap().transform.pos.x);
    assert!(flow_steps(doc, frame, &[b], FlowStep::Earlier).is_empty(), "first stays first");
}

#[test]
fn a_selected_block_moves_together_and_stops_at_the_end() {
    let (mut workspace, board, frame, [a, b, c]) = row_of_three();
    let steps = flow_steps(doc(&workspace, board), frame, &[a, b], FlowStep::Later);
    apply_steps(&mut workspace, board, steps);
    assert_eq!(order(&workspace, board, frame), vec![c, a, b]);
    assert!(flow_steps(doc(&workspace, board), frame, &[a, b], FlowStep::Later).is_empty());
}

#[test]
fn first_and_last_send_the_selection_to_the_ends_keeping_its_order() {
    let (mut workspace, board, frame, [a, b, c]) = row_of_three();
    let last = flow_steps(doc(&workspace, board), frame, &[a, b], FlowStep::Last);
    apply_steps(&mut workspace, board, last);
    assert_eq!(order(&workspace, board, frame), vec![c, a, b]);
    let first = flow_steps(doc(&workspace, board), frame, &[a, b], FlowStep::First);
    apply_steps(&mut workspace, board, first);
    assert_eq!(order(&workspace, board, frame), vec![a, b, c]);
    assert!(flow_steps(doc(&workspace, board), frame, &[a, b], FlowStep::First).is_empty());
}

#[test]
fn a_child_that_ignores_auto_layout_is_not_part_of_the_flow() {
    let (mut workspace, board, frame, [a, b, c]) = row_of_three();
    let absolute = LayoutChild { board, item: b, is_absolute: Some(true), ..Default::default() };
    run(&mut workspace, Command::Layout(LayoutCommand::Child(absolute)));
    assert_eq!(order(&workspace, board, frame), vec![a, c]);
    assert!(flow_steps(doc(&workspace, board), frame, &[b], FlowStep::Later).is_empty());
}

#[test]
fn duplicating_a_child_of_a_flow_puts_the_copy_right_after_it_with_its_sizing() {
    let (mut workspace, board, frame, [a, b, c]) = row_of_three();
    let fill = LayoutChild { board, item: a, width: Some(Sizing::Fill), ..Default::default() };
    run(&mut workspace, Command::Layout(LayoutCommand::Child(fill)));
    let duplicate = ItemsDuplicate { board, items: vec![a], offset: None };
    let copy = run(&mut workspace, Command::ItemsDuplicate(duplicate)).items[0];
    assert_eq!(order(&workspace, board, frame), vec![a, copy, b, c]);
    let ItemKind::Frame(data) = &doc(&workspace, board).item(frame).unwrap().kind else { panic!("a frame") };
    assert_eq!(data.children[&copy].width, Sizing::Fill);
}

#[test]
fn duplicating_two_children_puts_each_copy_after_its_own_original() {
    let (mut workspace, board, frame, [a, b, c]) = row_of_three();
    let duplicate = ItemsDuplicate { board, items: vec![a, c], offset: None };
    let copies = run(&mut workspace, Command::ItemsDuplicate(duplicate)).items;
    assert_eq!(order(&workspace, board, frame), vec![a, copies[0], b, c, copies[1]]);
}

#[test]
fn layout_set_turns_baseline_alignment_on_and_off_and_space_evenly_spreads_the_children() {
    let (mut workspace, board, frame, [a, b, c]) = row_of_three();
    let fixed = Some(FrameSizing::Fixed);
    let set = LayoutSet {
        distribution: Some(Distribution::SpaceEvenly),
        is_baseline_aligned: Some(true),
        width: fixed,
        height: fixed,
        ..layout_set(board, frame)
    };
    run(&mut workspace, Command::Layout(LayoutCommand::Set(set)));
    let wider = command::ItemTransform { board, item: frame, size: Some(v2(700.0, 100.0)), ..Default::default() };
    run(&mut workspace, Command::ItemTransform(wider));
    let doc_now = doc(&workspace, board);
    let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &doc_now.item(frame).unwrap().kind else { panic!() };
    assert!(layout.is_baseline_aligned);
    let edges = |id: Id| doc_now.item(id).unwrap().transform.aabb();
    let before_a = edges(a).min.x - edges(frame).min.x;
    let between_a_and_b = edges(b).min.x - edges(a).max.x;
    let between_b_and_c = edges(c).min.x - edges(b).max.x;
    let after_c = edges(frame).max.x - edges(c).max.x;
    for room in [before_a, between_a_and_b, between_b_and_c, after_c] {
        assert!((room - 100.0).abs() < 0.01, "{before_a} {between_a_and_b} {between_b_and_c} {after_c}");
    }
}

mod design_apply {
    use super::*;
    use crate::design_tree::{DesignApply, DesignCommand, DesignRead, ReadField, read};
    use serde_json::json;

    fn apply(workspace: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Outcome {
        let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
        run(workspace, Command::Design(DesignCommand::Apply(apply)))
    }

    #[test]
    fn a_row_with_align_baseline_puts_a_big_and_a_small_text_on_one_baseline_and_reads_back_as_baseline() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "price", "layout": "horizontal",
            "align": "baseline", "justify": "space_evenly", "width": 400, "height": 100, "gap": 8, "children": [
                { "type": "text", "key": "amount", "text": "$49", "font_size": 40 },
                { "type": "text", "key": "unit", "text": "per month", "font_size": 14 } ]}}]);
        let names = apply(&mut workspace, board, ops).names;
        let doc = doc(&workspace, board);
        let baseline_of = |key: &str| {
            let item = doc.item(names[key]).unwrap();
            let setting = crate::design_tree::text::setting(item).unwrap();
            item.transform.aabb().min.y + crate::text_metrics::first_baseline(&setting)
        };
        assert!((baseline_of("amount") - baseline_of("unit")).abs() < 0.01);
        let request = DesignRead { board, fields: vec![ReadField::Layout], ..Default::default() };
        let tree = read(doc, &request).unwrap();
        let layout = tree.nodes[0].layout.as_ref().unwrap();
        assert_eq!((layout.align.as_str(), layout.justify.as_str()), ("baseline", "space_evenly"));
        let unit = doc.item(names["unit"]).unwrap().transform.aabb();
        let amount = doc.item(names["amount"]).unwrap().transform.aabb();
        assert!(unit.min.y > amount.min.y, "the small text sits lower than the big one's top");
    }

    #[test]
    fn a_later_align_start_turns_baseline_off() {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Design");
        let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "row", "layout": "horizontal",
            "align": "baseline" }}]);
        let row = apply(&mut workspace, board, ops).names["row"];
        apply(&mut workspace, board, json!([{ "op": "update", "node": row, "align": "end" }]));
        let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &doc(&workspace, board).item(row).unwrap().kind else {
            panic!("a frame with auto layout")
        };
        assert!(!layout.is_baseline_aligned);
        assert_eq!(layout.align_y, Place::End);
    }
}
