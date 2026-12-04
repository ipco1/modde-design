//! Tests of the layout function and of the auto layout commands applied to a board.

use super::*;
use crate::kinds::frame::{self, Frame};
use crate::layout_guides::{GuideKind, LayoutGuide};
use crate::math::{Aabb, V2, v2};
use crate::model::ItemKind;
use crate::workspace::BoardId;
use crate::command::Outcome;
use crate::model::Id;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, ItemCreate, ItemTransform, ItemPos, ItemsMove};
use crate::workspace::Workspace;

fn child(width: f32, height: f32) -> FlowChild {
    FlowChild { size: v2(width, height), layout: ChildLayout::default(), baseline: None }
}

fn row(gap: f32, padding: f32) -> AutoLayout {
    AutoLayout { gap, padding: Padding::uniform(padding), ..AutoLayout::default() }
}

fn mins(arranged: &Arranged) -> Vec<V2> {
    arranged.boxes.iter().map(|placed| placed.map_or(V2::ZERO, |placed| placed.min)).collect()
}

#[test]
fn a_hugging_row_wraps_its_children_with_gap_and_padding() {
    let arranged = arrange(v2(10.0, 10.0), &row(10.0, 16.0), &[child(100.0, 50.0), child(60.0, 80.0)]);
    assert_eq!(arranged.frame_size, v2(202.0, 112.0));
    assert_eq!(mins(&arranged), vec![v2(16.0, 16.0), v2(126.0, 16.0)]);
}

#[test]
fn a_child_that_fills_across_a_hugging_row_takes_the_rows_height_and_doesnt_set_it() {
    let mut hairline = child(1.0, 100.0);
    hairline.layout.height = Sizing::Fill;
    let arranged = arrange(v2(10.0, 10.0), &row(0.0, 0.0), &[child(80.0, 40.0), hairline]);
    assert_eq!(arranged.frame_size, v2(81.0, 40.0));
    let line = arranged.boxes[1].unwrap();
    assert_eq!(line.max.y - line.min.y, 40.0);
}

#[test]
fn a_fixed_column_aligns_its_children_in_the_alignment_box() {
    let layout = AutoLayout {
        direction: Direction::Vertical,
        align_x: Place::Center,
        align_y: Place::End,
        width: FrameSizing::Fixed,
        height: FrameSizing::Fixed,
        ..row(0.0, 0.0)
    };
    let arranged = arrange(v2(200.0, 300.0), &layout, &[child(100.0, 50.0), child(50.0, 50.0)]);
    assert_eq!(arranged.frame_size, v2(200.0, 300.0));
    assert_eq!(mins(&arranged), vec![v2(50.0, 200.0), v2(75.0, 250.0)]);
}

#[test]
fn fill_children_share_the_room_left_and_respect_their_maximum() {
    let layout = AutoLayout { width: FrameSizing::Fixed, ..row(10.0, 0.0) };
    let mut filled = child(10.0, 20.0);
    filled.layout.width = Sizing::Fill;
    let mut capped = filled;
    capped.layout.max_width = Some(50.0);
    let arranged = arrange(v2(320.0, 20.0), &layout, &[child(100.0, 20.0), filled, capped]);
    let widths: Vec<f32> = arranged.boxes.iter().map(|placed| placed.unwrap().max.x - placed.unwrap().min.x).collect();
    assert_eq!(widths, vec![100.0, 100.0, 50.0]);
}

#[test]
fn a_wrapping_layout_starts_a_new_row_when_the_width_runs_out() {
    let layout = AutoLayout { direction: Direction::Wrap, width: FrameSizing::Fixed, line_gap: 5.0, ..row(10.0, 0.0) };
    let children = [child(100.0, 40.0), child(100.0, 30.0), child(100.0, 20.0)];
    let arranged = arrange(v2(250.0, 10.0), &layout, &children);
    assert_eq!(mins(&arranged), vec![v2(0.0, 0.0), v2(110.0, 0.0), v2(0.0, 45.0)]);
    assert_eq!(arranged.frame_size, v2(250.0, 65.0));
}

#[test]
fn space_between_spreads_children_to_the_padding() {
    let layout = AutoLayout { distribution: Distribution::SpaceBetween, width: FrameSizing::Fixed, ..row(10.0, 10.0) };
    let arranged = arrange(v2(320.0, 10.0), &layout, &[child(50.0, 10.0), child(50.0, 10.0), child(50.0, 10.0)]);
    assert_eq!(mins(&arranged).iter().map(|min| min.x).collect::<Vec<_>>(), vec![10.0, 135.0, 260.0]);
}

#[test]
fn an_absolute_child_is_left_out_of_the_flow() {
    let mut free = child(500.0, 500.0);
    free.layout.is_absolute = true;
    let arranged = arrange(v2(10.0, 10.0), &row(0.0, 0.0), &[free, child(20.0, 20.0)]);
    assert_eq!(arranged.boxes[0], None);
    assert_eq!(arranged.frame_size, v2(20.0, 20.0));
}

#[test]
fn constraints_keep_the_distances_they_name() {
    let old = (0.0, 100.0);
    let new = (0.0, 200.0);
    assert_eq!(constrain(Constraint::Start, old, new, 10.0, 30.0), (10.0, 30.0));
    assert_eq!(constrain(Constraint::End, old, new, 70.0, 90.0), (170.0, 190.0));
    assert_eq!(constrain(Constraint::Both, old, new, 10.0, 90.0), (10.0, 190.0));
    assert_eq!(constrain(Constraint::Center, old, new, 40.0, 60.0), (90.0, 110.0));
    assert_eq!(constrain(Constraint::Scale, old, new, 10.0, 30.0), (20.0, 60.0));
}

// ------------------------------------------------------------------ commands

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

fn rect() -> ItemKind {
    ItemKind::Rect { radius: 0.0 }
}

/// A 400 × 300 frame at the origin (corner at -200, -150) with two rects drawn over it.
fn frame_with_two_rects() -> (Workspace, BoardId, Id, Id, Id) {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Design");
    let frame = create(&mut workspace, board, ItemKind::Frame(Frame::default()), V2::ZERO, v2(400.0, 300.0));
    let first = create(&mut workspace, board, rect(), v2(-100.0, 0.0), v2(100.0, 50.0));
    let second = create(&mut workspace, board, rect(), v2(100.0, 0.0), v2(60.0, 80.0));
    (workspace, board, frame, first, second)
}

fn bounds(workspace: &Workspace, board: BoardId, item: Id) -> Aabb {
    workspace.board(board).unwrap().doc.item(item).unwrap().transform.aabb()
}

fn layout_set(board: BoardId, frame: Id) -> LayoutSet {
    LayoutSet { board, item: frame, ..Default::default() }
}

#[test]
fn layout_set_lays_out_the_frames_content_and_hugs_it_from_its_corner() {
    let (mut workspace, board, frame, first, second) = frame_with_two_rects();
    run(&mut workspace, Command::Layout(LayoutCommand::Set(layout_set(board, frame))));
    assert_eq!(bounds(&workspace, board, frame), Aabb { min: v2(-200.0, -150.0), max: v2(8.0, -38.0) });
    assert_eq!(bounds(&workspace, board, first).min, v2(-184.0, -134.0));
    assert_eq!(bounds(&workspace, board, second).min, v2(-68.0, -134.0));
}

#[test]
fn a_member_pushed_past_a_fixed_frame_stays_in_it_and_one_moved_out_leaves() {
    let (mut workspace, board, frame, first, second) = frame_with_two_rects();
    let set = LayoutSet { width: Some(FrameSizing::Fixed), gap: Some(500.0), ..layout_set(board, frame) };
    run(&mut workspace, Command::Layout(LayoutCommand::Set(set)));
    assert!(bounds(&workspace, board, second).min.x > 200.0);
    let doc = &workspace.board(board).unwrap().doc;
    assert_eq!(frame::parents(doc).get(&second), Some(&frame));
    let moves = vec![ItemPos { item: first, pos: v2(-900.0, 0.0) }];
    run(&mut workspace, Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false }));
    assert_eq!(bounds(&workspace, board, first).min.x, -950.0);
    assert_eq!(bounds(&workspace, board, second).min.x, -184.0);
}

#[test]
fn layout_wrap_puts_a_selection_in_a_hugging_frame_in_the_order_it_is_spread() {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Design");
    let right = create(&mut workspace, board, rect(), v2(200.0, 0.0), v2(100.0, 100.0));
    let left = create(&mut workspace, board, rect(), v2(0.0, 0.0), v2(100.0, 100.0));
    let wrap = LayoutWrap { board, items: vec![right, left], direction: None };
    let frame = run(&mut workspace, Command::Layout(LayoutCommand::Wrap(wrap))).items[0];
    let doc = &workspace.board(board).unwrap().doc;
    let order: Vec<Id> = doc.items.iter().map(|item| item.id).collect();
    assert_eq!(order, vec![frame, left, right]);
    assert_eq!(bounds(&workspace, board, frame), Aabb { min: v2(-50.0, -50.0), max: v2(250.0, 50.0) });
    assert_eq!(bounds(&workspace, board, right).min.x, 150.0);
}

#[test]
fn nested_auto_layout_hugs_inside_out() {
    let (mut workspace, board, outer, first, _) = frame_with_two_rects();
    let wrap = LayoutWrap { board, items: vec![first], direction: Some(Direction::Vertical) };
    let inner = run(&mut workspace, Command::Layout(LayoutCommand::Wrap(wrap))).items[0];
    run(&mut workspace, Command::Layout(LayoutCommand::Set(layout_set(board, outer))));
    let doc = &workspace.board(board).unwrap().doc;
    assert_eq!(frame::parents(doc).get(&inner), Some(&outer));
    assert_eq!(bounds(&workspace, board, inner).min, v2(-184.0, -134.0));
    assert_eq!(bounds(&workspace, board, first).min, v2(-184.0, -134.0));
    let resize = LayoutChild { board, item: first, width: Some(Sizing::Fixed), ..Default::default() };
    run(&mut workspace, Command::Layout(LayoutCommand::Child(resize)));
    assert_eq!(bounds(&workspace, board, outer).max.x, 8.0);
}

#[test]
fn layout_child_fill_stretches_a_child_across_a_fixed_frame() {
    let (mut workspace, board, frame, first, _) = frame_with_two_rects();
    let fixed = Some(FrameSizing::Fixed);
    let set = LayoutSet { width: fixed, height: fixed, ..layout_set(board, frame) };
    run(&mut workspace, Command::Layout(LayoutCommand::Set(set)));
    let fill = Some(Sizing::Fill);
    let fill = LayoutChild { board, item: first, width: fill, height: fill, ..Default::default() };
    run(&mut workspace, Command::Layout(LayoutCommand::Child(fill)));
    let filled = bounds(&workspace, board, first);
    assert_eq!(filled.max - filled.min, v2(400.0 - 32.0 - 16.0 - 60.0, 300.0 - 32.0));
}

#[test]
fn a_child_pinned_right_follows_the_right_edge_of_a_resized_frame() {
    let (mut workspace, board, frame, _, second) = frame_with_two_rects();
    let pin = LayoutChild { board, item: second, horizontal: Some(Constraint::End), ..Default::default() };
    run(&mut workspace, Command::Layout(LayoutCommand::Child(pin)));
    let size = Some(v2(500.0, 300.0));
    let resize = ItemTransform { board, item: frame, pos: Some(v2(50.0, 0.0)), size, ..Default::default() };
    run(&mut workspace, Command::ItemTransform(resize));
    assert_eq!(bounds(&workspace, board, second).min.x, 170.0);
}

#[test]
fn resizing_a_hugging_frame_makes_the_axes_it_changed_fixed() {
    let (mut workspace, board, frame, ..) = frame_with_two_rects();
    run(&mut workspace, Command::Layout(LayoutCommand::Set(layout_set(board, frame))));
    let hugged = bounds(&workspace, board, frame);
    let width = hugged.max.x - hugged.min.x;
    let height = hugged.max.y - hugged.min.y;
    // An edge handle changes the width only: the height keeps hugging.
    let wider = ItemTransform { board, item: frame, size: Some(v2(width + 100.0, height)), ..Default::default() };
    run(&mut workspace, Command::ItemTransform(wider));
    let doc = &workspace.board(board).unwrap().doc;
    let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &doc.item(frame).unwrap().kind else { panic!() };
    assert_eq!((layout.width, layout.height), (FrameSizing::Fixed, FrameSizing::Hug));
    assert_eq!(doc.item(frame).unwrap().transform.size, v2(width + 100.0, height));
    // A corner handle changes both.
    let bigger = ItemTransform { board, item: frame, size: Some(v2(width + 100.0, height + 40.0)), ..Default::default() };
    run(&mut workspace, Command::ItemTransform(bigger));
    let doc = &workspace.board(board).unwrap().doc;
    let ItemKind::Frame(Frame { layout: Some(layout), .. }) = &doc.item(frame).unwrap().kind else { panic!() };
    assert_eq!((layout.width, layout.height), (FrameSizing::Fixed, FrameSizing::Fixed));
    assert_eq!(doc.item(frame).unwrap().transform.size, v2(width + 100.0, height + 40.0));
}

/// Turns `items` around `center` as one `design_apply` (what the rotate handle sends).
fn rotate_nodes(workspace: &mut Workspace, board: BoardId, items: &[Id], center: V2, angle: f32) {
    use crate::design_tree::transform::RotateOp;
    use crate::design_tree::{DesignApply, DesignCommand, DesignOp, NodeRef};
    let nodes = items.iter().map(|id| NodeRef::Id(*id)).collect();
    let ops = vec![DesignOp::Rotate(RotateOp { nodes, center, angle })];
    run(workspace, Command::Design(DesignCommand::Apply(DesignApply { board, ops })));
}

#[test]
fn a_turned_auto_layout_frame_keeps_its_children_in_its_own_axes() {
    let (mut workspace, board, frame, first, second) = frame_with_two_rects();
    run(&mut workspace, Command::Layout(LayoutCommand::Set(layout_set(board, frame))));
    let doc = |workspace: &Workspace| workspace.board(board).unwrap().doc.clone();
    let before = doc(&workspace);
    let frame_before = before.item(frame).unwrap().transform;
    // Where each child sits in the frame's own axes, from the frame's centre.
    let local = |doc: &crate::model::Document, id: Id| {
        doc.item(frame).unwrap().transform.world_to_local(doc.item(id).unwrap().transform.pos)
    };
    let (first_local, second_local) = (local(&before, first), local(&before, second));

    let angle = 0.5;
    rotate_nodes(&mut workspace, board, &[frame], frame_before.pos, angle);
    let turned = doc(&workspace);
    let frame_turned = turned.item(frame).unwrap().transform;
    assert_eq!(frame_turned.size, frame_before.size, "the frame hugs the same content");
    assert!((frame_turned.rotation - angle).abs() < 1e-5);
    for (child, expected) in [(first, first_local), (second, second_local)] {
        let item = turned.item(child).unwrap();
        assert!((item.transform.rotation - angle).abs() < 1e-5, "the child turns with the frame");
        assert!((local(&turned, child) - expected).length() < 1e-2, "{child}: {:?} vs {expected:?}", local(&turned, child));
    }

    // Another edit lays the content out again, still in the turned frame's axes.
    let wider_gap = LayoutSet { gap: Some(40.0), ..layout_set(board, frame) };
    run(&mut workspace, Command::Layout(LayoutCommand::Set(wider_gap)));
    let spread = doc(&workspace);
    let gap_in_frame = local(&spread, second) - local(&spread, first);
    // The tops line up in the frame's axes (the rects are 50 and 80 high), and the second sits further right.
    assert!((gap_in_frame.y - (40.0 - 25.0)).abs() < 1e-2, "{gap_in_frame:?}");
    assert!(gap_in_frame.x > 100.0, "{gap_in_frame:?}");
    assert!((spread.item(second).unwrap().transform.rotation - angle).abs() < 1e-5);
}

#[test]
fn bad_layout_values_and_other_kinds_are_refused() {
    let (mut workspace, board, frame, first, _) = frame_with_two_rects();
    let bad_gap = LayoutSet { gap: Some(f32::INFINITY), ..layout_set(board, frame) };
    assert!(command::apply(&mut workspace, &Command::Layout(LayoutCommand::Set(bad_gap)), &stamp()).is_err());
    let not_a_frame = layout_set(board, first);
    assert!(command::apply(&mut workspace, &Command::Layout(LayoutCommand::Set(not_a_frame)), &stamp()).is_err());
    let bad_limit = LayoutChild { board, item: first, min_width: Some(-3.0), ..Default::default() };
    assert!(command::apply(&mut workspace, &Command::Layout(LayoutCommand::Child(bad_limit)), &stamp()).is_err());
    let outside = create(&mut workspace, board, rect(), v2(2000.0, 0.0), v2(10.0, 10.0));
    let loose = LayoutChild { board, item: outside, width: Some(Sizing::Fill), ..Default::default() };
    assert!(command::apply(&mut workspace, &Command::Layout(LayoutCommand::Child(loose)), &stamp()).is_err());
    let empty = LayoutWrap { board, items: vec![], direction: None };
    assert!(command::apply(&mut workspace, &Command::Layout(LayoutCommand::Wrap(empty)), &stamp()).is_err());
}

#[test]
fn layout_remove_keeps_the_children_where_they_are() {
    let (mut workspace, board, frame, first, _) = frame_with_two_rects();
    run(&mut workspace, Command::Layout(LayoutCommand::Set(layout_set(board, frame))));
    let placed = bounds(&workspace, board, first);
    run(&mut workspace, Command::Layout(LayoutCommand::Remove(LayoutRemove { board, item: frame })));
    assert_eq!(bounds(&workspace, board, first), placed);
    let ItemKind::Frame(data) = &workspace.board(board).unwrap().doc.item(frame).unwrap().kind else { panic!() };
    assert!(data.layout.is_none());
}

#[test]
fn a_hidden_child_takes_no_room_in_the_flow() {
    let (mut workspace, board, frame, first, second) = frame_with_two_rects();
    let hide = crate::layers::LayerHide { board, items: vec![first], is_hidden: true };
    run(&mut workspace, Command::Layer(crate::layers::LayerCommand::Hide(hide)));
    run(&mut workspace, Command::Layout(LayoutCommand::Set(layout_set(board, frame))));
    assert_eq!(bounds(&workspace, board, second).min, v2(-184.0, -134.0));
}

// ------------------------------------------------------------------ constraints bound to a layout guide band

/// A frame with a guide of four stretching columns, and a 40 × 20 rect centred in the third column.
fn frame_with_a_rect_in_its_third_column() -> (Workspace, BoardId, Id, Id) {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Design");
    let frame = create(&mut workspace, board, ItemKind::Frame(Frame::default()), V2::ZERO, v2(400.0, 300.0));
    // The frame's corner is (-200, -150), so its third column (200–300 from the corner) is centred at x = 50.
    let child = create(&mut workspace, board, rect(), v2(50.0, 0.0), v2(40.0, 20.0));
    set_guides(&mut workspace, board, frame, vec![columns_guide(4), rows_guide(2)]);
    (workspace, board, frame, child)
}

fn columns_guide(count: u16) -> LayoutGuide {
    LayoutGuide { count, gutter: 0.0, ..LayoutGuide::default() }
}

fn rows_guide(count: u16) -> LayoutGuide {
    LayoutGuide { kind: GuideKind::Rows, count, gutter: 0.0, ..LayoutGuide::default() }
}

fn set_guides(workspace: &mut Workspace, board: BoardId, frame: Id, guides: Vec<LayoutGuide>) {
    let doc = &mut workspace.board_mut(board).unwrap().doc;
    let ItemKind::Frame(data) = &mut doc.item_mut(frame).unwrap().kind else { panic!("not a frame") };
    data.guides = guides;
}

fn bind_horizontal(workspace: &mut Workspace, board: BoardId, child: Id, track: u16) {
    let reference = ConstraintReference::Track { guide: 0, track };
    let bind = LayoutChild {
        board,
        item: child,
        horizontal: Some(Constraint::Center),
        horizontal_reference: Some(reference),
        ..Default::default()
    };
    run(workspace, Command::Layout(LayoutCommand::Child(bind)));
}

/// Widens the frame to 800 keeping its left edge.
fn widen(workspace: &mut Workspace, board: BoardId, frame: Id) {
    let resize = ItemTransform {
        board,
        item: frame,
        pos: Some(v2(200.0, 0.0)),
        size: Some(v2(800.0, 300.0)),
        ..Default::default()
    };
    run(workspace, Command::ItemTransform(resize));
}

#[test]
fn a_child_bound_to_a_column_stays_centred_in_that_column_when_the_frame_is_resized() {
    let (mut workspace, board, frame, child) = frame_with_a_rect_in_its_third_column();
    bind_horizontal(&mut workspace, board, child, 2);
    widen(&mut workspace, board, frame);
    // The third column now spans 400–600 from the corner (x = 200–400), so its centre is x = 300.
    assert_eq!(bounds(&workspace, board, child).min.x + 20.0, 300.0);
}

#[test]
fn the_same_child_bound_to_the_frame_follows_the_frames_centre_instead() {
    let (mut workspace, board, frame, child) = frame_with_a_rect_in_its_third_column();
    let centre = LayoutChild { board, item: child, horizontal: Some(Constraint::Center), ..Default::default() };
    run(&mut workspace, Command::Layout(LayoutCommand::Child(centre)));
    widen(&mut workspace, board, frame);
    assert_eq!(bounds(&workspace, board, child).min.x + 20.0, 250.0);
}

#[test]
fn a_child_bound_to_a_row_follows_that_row_vertically() {
    let (mut workspace, board, frame, child) = frame_with_a_rect_in_its_third_column();
    // Rows of 150 each: the child sits in the middle of the first (corner y -150, so y = -75).
    let place = ItemTransform { board, item: child, pos: Some(v2(50.0, -75.0)), ..Default::default() };
    run(&mut workspace, Command::ItemTransform(place));
    let reference = Some(ConstraintReference::Track { guide: 1, track: 0 });
    let bind = LayoutChild {
        board,
        item: child,
        vertical: Some(Constraint::Scale),
        vertical_reference: reference,
        ..Default::default()
    };
    run(&mut workspace, Command::Layout(LayoutCommand::Child(bind)));
    let size = Some(v2(400.0, 600.0));
    let taller = ItemTransform { board, item: frame, pos: Some(v2(0.0, 150.0)), size, ..Default::default() };
    run(&mut workspace, Command::ItemTransform(taller));
    // The first row is now 300 high, so the child doubles in height and sits in its middle (y = 0).
    let moved = bounds(&workspace, board, child);
    assert_eq!((moved.max.y - moved.min.y, (moved.min.y + moved.max.y) * 0.5), (40.0, 0.0));
}

#[test]
fn a_binding_to_a_band_that_is_gone_falls_back_to_the_frame() {
    let (mut workspace, board, frame, child) = frame_with_a_rect_in_its_third_column();
    bind_horizontal(&mut workspace, board, child, 2);
    set_guides(&mut workspace, board, frame, Vec::new());
    widen(&mut workspace, board, frame);
    assert_eq!(bounds(&workspace, board, child).min.x + 20.0, 250.0);
}

#[test]
fn a_reference_to_no_such_band_is_refused_and_changes_nothing() {
    let (mut workspace, board, frame, child) = frame_with_a_rect_in_its_third_column();
    let band = |guide, track| Some(ConstraintReference::Track { guide, track });
    let bad = [
        LayoutChild { horizontal_reference: band(0, 4), ..Default::default() },
        LayoutChild { horizontal_reference: band(3, 0), ..Default::default() },
        // A rows guide can't hold a horizontal constraint, nor a columns guide a vertical one.
        LayoutChild { horizontal_reference: band(1, 0), ..Default::default() },
        LayoutChild { vertical_reference: band(0, 0), ..Default::default() },
    ];
    for update in bad {
        let update = LayoutChild { board, item: child, horizontal: Some(Constraint::End), ..update };
        assert!(command::apply(&mut workspace, &Command::Layout(LayoutCommand::Child(update)), &stamp()).is_err());
    }
    let doc = &workspace.board(board).unwrap().doc;
    let ItemKind::Frame(data) = &doc.item(frame).unwrap().kind else { panic!("not a frame") };
    assert_eq!(data.children.get(&child).copied().unwrap_or_default().constraints, Constraints::default());
}

#[test]
fn a_binding_is_saved_and_a_file_without_one_loads_unbound() {
    let bound = Constraints {
        horizontal: Constraint::Center,
        horizontal_reference: ConstraintReference::Track { guide: 1, track: 3 },
        ..Constraints::default()
    };
    let json = serde_json::to_string(&bound).unwrap();
    assert_eq!(serde_json::from_str::<Constraints>(&json).unwrap(), bound);
    let old: Constraints = serde_json::from_str(r#"{"horizontal":"end","vertical":"both"}"#).unwrap();
    assert_eq!(old.horizontal_reference, ConstraintReference::Frame);
    let saved = serde_json::to_string(&Constraints::default()).unwrap();
    assert!(!saved.contains("reference"), "an unbound constraint saves what it saved before: {saved}");
}
