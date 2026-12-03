//! Headless checks of the radius handles on the canvas (C2.1) and of the panel and canvas drawing a layer with a
//! radius per corner and a border per side (C2.2, D5.3).

use super::canvas_tests::Harness;
use eframe::egui::Modifiers;
use fc_core::command::ItemCreate;
use fc_core::corners::{CornerRadii, CornerRadiiUpdate};
use fc_core::design_tree::apply::UpdateOp;
use fc_core::design_tree::spec::ColorValue;
use fc_core::design_tree::{DesignApply, DesignCommand, DesignOp, NodeProps, NodeRef};
use fc_core::paint::SideWidthsUpdate;
use fc_core::{Command, Id, ItemKind, MediaKind, v2};

fn rectangle(harness: &mut Harness) -> Id {
    let shape = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(100.0, 60.0));
    harness.app.sel.set(shape);
    harness.frame(vec![]);
    shape
}

fn update(harness: &mut Harness, item: Id, props: NodeProps) {
    let ops = vec![DesignOp::Update(UpdateOp { node: NodeRef::Id(item), props })];
    let apply = DesignApply { board: harness.app.current, ops };
    harness.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap();
    harness.frame(vec![]);
}

/// The radius handle of the top left corner of the 100 × 60 rectangle at the origin when it is square: 14 points in
/// from the corner along both axes.
const TOP_LEFT_HANDLE: fc_core::V2 = fc_core::V2 { x: -36.0, y: -16.0 };

#[test]
fn dragging_a_radius_handle_inward_rounds_all_four_corners_by_the_distance() {
    let mut harness = Harness::new("radius-handle");
    let shape = rectangle(&mut harness);
    harness.drag(TOP_LEFT_HANDLE, v2(-26.0, -6.0));
    let item = harness.app.doc.item(shape).unwrap();
    assert_eq!(item.kind, ItemKind::Rect { radius: 10.0 });
    assert_eq!(item.corners, None);
    assert_eq!(item.transform.size, v2(100.0, 60.0), "the layer was not resized or moved");
}

#[test]
fn alt_dragging_a_radius_handle_rounds_only_that_corner() {
    let mut harness = Harness::new("radius-handle-alt");
    let shape = rectangle(&mut harness);
    harness.drag_with(TOP_LEFT_HANDLE, v2(-26.0, -6.0), Modifiers::ALT);
    let item = harness.app.doc.item(shape).unwrap();
    let rounded = CornerRadii { top_left: 10.0, top_right: 0.0, bottom_right: 0.0, bottom_left: 0.0 };
    assert_eq!(item.corners, Some(rounded));
}

#[test]
fn a_radius_handle_stops_at_half_the_shorter_side_and_does_not_go_below_zero() {
    let mut harness = Harness::new("radius-handle-limits");
    let shape = rectangle(&mut harness);
    harness.drag(TOP_LEFT_HANDLE, v2(20.0, 20.0));
    assert_eq!(harness.app.doc.item(shape).unwrap().kind, ItemKind::Rect { radius: 30.0 });
    // The handle now sits where the arc starts: 30 in from the corner.
    harness.drag(v2(-20.0, 0.0), v2(-60.0, -40.0));
    assert_eq!(harness.app.doc.item(shape).unwrap().kind, ItemKind::Rect { radius: 0.0 });
}

#[test]
fn a_tiny_layer_shows_no_radius_handles() {
    let mut harness = Harness::new("radius-handle-hidden");
    let tiny = harness.create(ItemKind::Rect { radius: 0.0 }, v2(300.0, 0.0), v2(40.0, 40.0));
    harness.app.sel.set(tiny);
    harness.frame(vec![]);
    harness.drag(v2(284.0, -16.0), v2(294.0, -6.0));
    assert_eq!(harness.app.doc.item(tiny).unwrap().kind, ItemKind::Rect { radius: 0.0 }, "40 points is too small");
}

#[test]
fn an_image_takes_a_radius_from_its_handle() {
    let mut harness = Harness::new("radius-handle-image");
    let kind = ItemKind::Media { asset: "a.png".into(), media: MediaKind::Image };
    let create = ItemCreate {
        board: harness.app.current,
        kind,
        pos: Some(v2(0.0, 0.0)),
        size: Some(v2(100.0, 60.0)),
        name: None,
        wall: None,
        index: None,
    };
    let image = harness.app.dispatch(Command::ItemCreate(create)).unwrap().items[0];
    harness.app.sel.set(image);
    harness.frame(vec![]);
    harness.drag(TOP_LEFT_HANDLE, v2(-26.0, -6.0));
    assert_eq!(harness.app.doc.item(image).unwrap().corners, Some(CornerRadii::uniform(10.0)));
}

#[test]
fn a_layer_with_four_corners_and_a_bottom_border_draws_on_the_canvas_and_keeps_both() {
    let mut harness = Harness::new("corners-draw");
    let shape = rectangle(&mut harness);
    let corners = CornerRadiiUpdate { top_left: Some(12.0), bottom_right: Some(20.0), ..Default::default() };
    update(&mut harness, shape, NodeProps { corner_radii: Some(corners), ..Default::default() });
    let sides = SideWidthsUpdate { bottom: Some(3.0), ..Default::default() };
    let black = ColorValue::Text("#000000".into());
    update(&mut harness, shape, NodeProps { stroke: Some(black), ..Default::default() });
    update(&mut harness, shape, NodeProps { stroke_widths: Some(sides), ..Default::default() });
    for _ in 0..3 {
        harness.frame(vec![]);
    }
    let item = harness.app.doc.item(shape).unwrap();
    assert!(item.corners.is_some());
    assert_eq!(item.paint.as_ref().and_then(|paint| paint.stroke.sides).map(|sides| sides.bottom), Some(3.0));
}
