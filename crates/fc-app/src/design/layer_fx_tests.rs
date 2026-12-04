//! Blend modes and layer blur on the Design canvas (D9.2, D9.5, D7.4): a blended or blurred layer gets a picture from
//! the worker, and the picture is placed where the layer is.

use super::canvas_tests::Harness;
use crate::media::glass::layers::{LayerFrame, LayerRequest};
use fc_core::export::svg::layer;
use fc_core::paint::{BlendMode, Effect, EffectKind, PaintCommand, PaintUpdate};
use fc_core::{BoardId, Command, Id, Item, ItemKind, Rgba, Transform, v2};
use std::time::Duration;

/// A yellow backdrop with a cyan rectangle over its right half.
fn two_rects(harness: &mut Harness) -> (BoardId, Id) {
    let board = harness.app.current;
    let backdrop = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(300.0, 200.0));
    let top = harness.create(ItemKind::Rect { radius: 0.0 }, v2(60.0, 0.0), v2(100.0, 60.0));
    for (item, fill) in [(backdrop, Rgba::rgb(255, 255, 0)), (top, Rgba::rgb(0, 255, 255))] {
        let style = fc_core::command::ItemStyle { board, item, fill: Some(fill), ..Default::default() };
        harness.app.dispatch(Command::ItemStyle(style)).unwrap();
    }
    (board, top)
}

fn paint(harness: &mut Harness, board: BoardId, item: Id, update: PaintUpdate) {
    let update = PaintUpdate { board, item, ..update };
    harness.app.dispatch(Command::Paint(PaintCommand::Update(update))).unwrap();
}

/// Asks for the layer's picture each frame until the worker has made it.
fn wait_for(harness: &mut Harness, board: BoardId, item: &Item, transform: &Transform) -> LayerFrame {
    for _ in 0..500 {
        harness.frame(vec![]);
        let request = LayerRequest { board, doc: &harness.app.doc, item, transform, opacity: 1.0, display_px: 120.0 };
        let frame = harness.app.media.glasses.layers.frame(&harness.ctx, &request);
        if matches!(frame, LayerFrame::Ready { .. } | LayerFrame::Nothing) {
            return frame;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the worker never made the picture");
}

#[test]
fn a_blended_layer_gets_a_picture_of_its_area_that_is_drawn_only_where_it_was_made() {
    let mut harness = Harness::new("blend-picture");
    let (board, top) = two_rects(&mut harness);
    paint(&mut harness, board, top, PaintUpdate { blend: Some(BlendMode::Multiply), ..Default::default() });
    let item = harness.app.doc.item(top).unwrap().clone();
    let LayerFrame::Ready { corners, opacity, .. } = wait_for(&mut harness, board, &item, &item.transform) else {
        panic!("a picture of the blend");
    };
    let area = layer::blend_area(&item);
    assert_eq!((corners[0], corners[2], opacity), (area.min, area.max, 1.0));
    let mut moved = item.transform;
    moved.pos = moved.pos + v2(10.0, 0.0);
    let request = LayerRequest {
        board,
        doc: &harness.app.doc,
        item: &item,
        transform: &moved,
        opacity: 1.0,
        display_px: 120.0,
    };
    let frame = harness.app.media.glasses.layers.frame(&harness.ctx, &request);
    assert!(matches!(frame, LayerFrame::Loading), "a blend made for another place isn't drawn");
}

#[test]
fn a_blend_with_nothing_behind_it_and_a_normal_layer_have_no_picture() {
    let mut harness = Harness::new("blend-nothing");
    let (board, top) = two_rects(&mut harness);
    let item = harness.app.doc.item(top).unwrap().clone();
    let request = LayerRequest {
        board,
        doc: &harness.app.doc,
        item: &item,
        transform: &item.transform,
        opacity: 1.0,
        display_px: 120.0,
    };
    let frame = harness.app.media.glasses.layers.frame(&harness.ctx, &request);
    assert!(matches!(frame, LayerFrame::Nothing), "a normal layer draws itself");
    let alone = harness.create(ItemKind::Rect { radius: 0.0 }, v2(2_000.0, 2_000.0), v2(40.0, 40.0));
    paint(&mut harness, board, alone, PaintUpdate { blend: Some(BlendMode::Difference), ..Default::default() });
    let lonely = harness.app.doc.item(alone).unwrap().clone();
    let frame = wait_for(&mut harness, board, &lonely, &lonely.transform);
    assert!(matches!(frame, LayerFrame::Nothing), "blended with nothing it draws as it is");
}

#[test]
fn a_blurred_layer_keeps_its_picture_while_it_moves() {
    let mut harness = Harness::new("blur-picture");
    let (board, top) = two_rects(&mut harness);
    let blur = Effect { kind: EffectKind::LayerBlur { radius: 10.0 }, is_visible: true };
    paint(&mut harness, board, top, PaintUpdate { effects: Some(vec![blur]), ..Default::default() });
    let item = harness.app.doc.item(top).unwrap().clone();
    let LayerFrame::Ready { corners, .. } = wait_for(&mut harness, board, &item, &item.transform) else {
        panic!("a picture of the blur");
    };
    let box_corners = item.transform.corners();
    assert!(corners[0].x < box_corners[0].x && corners[0].y < box_corners[0].y, "room for the blur around the box");
    let mut moved = item.transform;
    moved.pos = moved.pos + v2(100.0, 50.0);
    let request = LayerRequest {
        board,
        doc: &harness.app.doc,
        item: &item,
        transform: &moved,
        opacity: 0.5,
        display_px: 120.0,
    };
    let LayerFrame::Ready { corners: shifted, opacity, .. } = harness.app.media.glasses.layers.frame(&harness.ctx, &request)
    else {
        panic!("the same picture, moved");
    };
    assert_eq!(opacity, 0.5);
    assert!((shifted[0].x - corners[0].x - 100.0).abs() < 1e-3 && (shifted[0].y - corners[0].y - 50.0).abs() < 1e-3);
}
