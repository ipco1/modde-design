//! Corner radii per corner and stroke width per side (C2.2, D6.2, D5.3) through `design_apply`, `design_read`,
//! `item_style`, `paint_update`, the SVG export and the file format.

use crate::author::{Author, Stamp};
use crate::command::{self, Command, ItemStyle, Outcome};
use crate::corners::CornerRadii;
use crate::design_tree::{self, DesignApply, DesignCommand, DesignRead, Node, ReadField};
use crate::model::{Id, Item, ItemKind};
use crate::paint::{PaintCommand, PaintUpdate, SideWidths, StrokeStyle};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn apply_ops(ws: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Result<Outcome, String> {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

/// A design board with a 200 × 100 rectangle and a 300 × 200 frame.
fn board_with_shapes() -> (Workspace, BoardId, Id, Id) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let ops = json!([
        { "op": "insert", "node": { "type": "rect", "key": "card", "width": 200, "height": 100, "fill": "#FF8020" } },
        { "op": "insert", "node": { "type": "frame", "key": "page", "x": 400, "width": 300, "height": 200 } }
    ]);
    let names = apply_ops(&mut ws, board, ops).unwrap().names;
    (ws, board, names["card"], names["page"])
}

fn item(ws: &Workspace, board: BoardId, id: Id) -> &Item {
    ws.board(board).unwrap().doc.item(id).unwrap()
}

fn read_node(ws: &Workspace, board: BoardId, id: Id) -> Node {
    let read = DesignRead { board, fields: vec![ReadField::Style], ..Default::default() };
    let tree = design_tree::read(&ws.board(board).unwrap().doc, &read).unwrap();
    tree.nodes.into_iter().find(|node| node.id == id).unwrap()
}

fn export_svg(ws: &Workspace, board: BoardId, id: Id) -> String {
    crate::export::svg::export(&ws.board(board).unwrap().doc, &[id], &|_| None).unwrap().svg
}

#[test]
fn four_different_corners_are_stored_read_back_and_exported_as_a_path() {
    let (mut ws, board, card, _) = board_with_shapes();
    let corners = json!({ "top_left": 12, "top_right": 12, "bottom_right": 0, "bottom_left": 0 });
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": card, "corner_radii": corners }])).unwrap();
    let radii = CornerRadii { top_left: 12.0, top_right: 12.0, bottom_right: 0.0, bottom_left: 0.0 };
    assert_eq!(item(&ws, board, card).corners, Some(radii));
    let style = read_node(&ws, board, card).style.unwrap();
    assert_eq!(style.corner_radii, Some(radii));
    assert_eq!(style.radius, Some(12.0), "the single radius mirrors the largest corner");
    let svg = export_svg(&ws, board, card);
    assert!(svg.contains("<path d=\"M-88 -50"), "{svg}");
    assert_eq!(svg.matches(" A12 12 0 0 1 ").count(), 2, "an arc for each rounded corner: {svg}");
    assert!(!svg.contains(" rx="), "{svg}");
}

#[test]
fn naming_one_corner_keeps_the_others_and_four_equal_corners_become_the_single_radius() {
    let (mut ws, board, card, _) = board_with_shapes();
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": card, "radius": 8 }])).unwrap();
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": card, "corner_radii": { "top_left": 20 } }])).unwrap();
    let radii = CornerRadii { top_left: 20.0, top_right: 8.0, bottom_right: 8.0, bottom_left: 8.0 };
    assert_eq!(item(&ws, board, card).corners, Some(radii));
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": card, "corner_radii": { "top_left": 8 } }])).unwrap();
    assert_eq!(item(&ws, board, card).corners, None);
    assert_eq!(item(&ws, board, card).kind, ItemKind::Rect { radius: 8.0 });
}

#[test]
fn a_single_radius_replaces_four_different_corners() {
    let (mut ws, board, _, page) = board_with_shapes();
    let corners = json!({ "top_left": 4, "bottom_left": 30 });
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": page, "corner_radii": corners }])).unwrap();
    assert!(item(&ws, board, page).corners.is_some());
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": page, "radius": 6 }])).unwrap();
    assert_eq!(item(&ws, board, page).corners, None);
    let ItemKind::Frame(frame) = &item(&ws, board, page).kind else { panic!("a frame") };
    assert_eq!(frame.radius, 6.0);
}

#[test]
fn an_image_takes_a_radius_and_clips_to_it_in_the_export() {
    let (mut ws, board, _, _) = board_with_shapes();
    let doc = &mut ws.board_mut(board).unwrap().doc;
    let kind = ItemKind::Media { asset: "a.png".into(), media: crate::assets::MediaKind::Image };
    let image = doc.add_item(kind, crate::math::v2(0.0, 0.0), crate::math::v2(100.0, 60.0));
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": image, "radius": 10 }])).unwrap();
    assert_eq!(item(&ws, board, image).corners, Some(CornerRadii::uniform(10.0)));
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": image, "corner_radii": { "bottom_left": 0 } }])).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    let svg = crate::export::svg::export(doc, &[image], &|_| Some(vec![0x89, b'P', b'N', b'G'])).unwrap().svg;
    assert!(svg.contains(r#"<clipPath id="fc-corners-"#), "{svg}");
    assert!(svg.contains(r#"clip-path="url(#fc-corners-"#), "{svg}");
}

#[test]
fn bad_corner_radii_are_refused_and_change_nothing() {
    let (mut ws, board, card, _) = board_with_shapes();
    let before = ws.clone();
    let negative = json!([{ "op": "update", "node": card, "corner_radii": { "top_left": -3 } }]);
    assert!(apply_ops(&mut ws, board, negative).is_err());
    let ellipse = json!([{ "op": "insert", "node": { "type": "ellipse", "key": "dot", "corner_radii": { "top_left": 3 } } }]);
    assert!(apply_ops(&mut ws, board, ellipse).is_err());
    assert_eq!(ws, before);
}

#[test]
fn a_file_saved_before_corners_loads_the_same_and_a_square_item_saves_none() {
    let (ws, board, card, _) = board_with_shapes();
    let json = ws.board(board).unwrap().doc.to_json();
    assert!(!json.contains("corners"), "square corners add nothing to the file");
    let reloaded = crate::Document::from_json(&json).unwrap();
    assert_eq!(reloaded.item(card).unwrap().corners, None);
}

#[test]
fn a_bottom_only_border_is_stored_read_back_and_exported_as_a_ring() {
    let (mut ws, board, card, _) = board_with_shapes();
    let border = json!([{ "op": "update", "node": card, "stroke": "#000000", "stroke_widths": { "bottom": 2 } }]);
    apply_ops(&mut ws, board, border).unwrap();
    let sides = SideWidths { top: 0.0, right: 0.0, bottom: 2.0, left: 0.0 };
    assert_eq!(item(&ws, board, card).paint.as_ref().unwrap().stroke.sides, Some(sides));
    assert_eq!(item(&ws, board, card).style.stroke_width, 2.0, "the width mirrors the widest side");
    let style = read_node(&ws, board, card).style.unwrap();
    assert_eq!(style.stroke_widths, Some(sides));
    let svg = export_svg(&ws, board, card);
    assert!(svg.contains(r#"fill-rule="evenodd""#), "{svg}");
    assert!(svg.contains("L100 48"), "the inner edge stops 2 above the bottom: {svg}");
}

#[test]
fn one_stroke_width_replaces_the_width_per_side_from_every_way_in() {
    let (mut ws, board, card, _) = board_with_shapes();
    let set_sides = json!([{ "op": "update", "node": card, "stroke": "#000000", "stroke_widths": { "left": 3 } }]);
    let sides_of = |ws: &Workspace| item(ws, board, card).paint.as_ref().and_then(|paint| paint.stroke.sides);
    apply_ops(&mut ws, board, set_sides.clone()).unwrap();
    assert!(sides_of(&ws).is_some());
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": card, "stroke_width": 2 }])).unwrap();
    assert_eq!(sides_of(&ws), None);
    apply_ops(&mut ws, board, set_sides).unwrap();
    let style = ItemStyle { board, item: card, stroke_width: Some(1.0), ..Default::default() };
    command::apply(&mut ws, &Command::ItemStyle(style), &stamp()).unwrap();
    assert_eq!(sides_of(&ws), None);
    assert_eq!(item(&ws, board, card).paint, None, "nothing else was painted, so no paint is kept");
}

#[test]
fn paint_update_takes_sides_and_follows_the_widest_one_and_refuses_them_on_an_ellipse() {
    let (mut ws, board, card, _) = board_with_shapes();
    let sides = SideWidths { top: 1.0, right: 0.0, bottom: 5.0, left: 0.0 };
    let stroke = StrokeStyle { sides: Some(sides), ..Default::default() };
    let update = PaintUpdate { board, item: card, stroke: Some(stroke.clone()), ..Default::default() };
    command::apply(&mut ws, &Command::Paint(PaintCommand::Update(update)), &stamp()).unwrap();
    assert_eq!(item(&ws, board, card).style.stroke_width, 5.0);
    let ellipse = apply_ops(&mut ws, board, json!([{ "op": "insert", "node": { "type": "ellipse", "key": "dot" } }]))
        .unwrap()
        .names["dot"];
    let update = PaintUpdate { board, item: ellipse, stroke: Some(stroke), ..Default::default() };
    assert!(command::apply(&mut ws, &Command::Paint(PaintCommand::Update(update)), &stamp()).is_err());
}

#[test]
fn bad_stroke_widths_are_refused() {
    let (mut ws, board, card, _) = board_with_shapes();
    let too_wide = json!([{ "op": "update", "node": card, "stroke_widths": { "top": 1000 } }]);
    assert!(apply_ops(&mut ws, board, too_wide).is_err());
    let negative = json!([{ "op": "update", "node": card, "stroke_widths": { "top": -1 } }]);
    assert!(apply_ops(&mut ws, board, negative).is_err());
}

#[test]
fn one_call_edits_layers_of_different_kinds_and_a_layer_that_cannot_take_it_refuses_the_whole_call() {
    let (mut ws, board, card, page) = board_with_shapes();
    let text = apply_ops(&mut ws, board, json!([{ "op": "insert", "node": { "type": "text", "key": "t", "text": "Hi" } }]))
        .unwrap()
        .names["t"];
    let fine = json!([
        { "op": "update", "node": card, "opacity": 0.5, "corner_radii": { "top_left": 5 } },
        { "op": "update", "node": page, "opacity": 0.5, "corner_radii": { "top_left": 5 } },
        { "op": "update", "node": text, "opacity": 0.5, "font_weight": 700 }
    ]);
    apply_ops(&mut ws, board, fine).unwrap();
    for id in [card, page, text] {
        assert_eq!(item(&ws, board, id).transform.opacity, 0.5);
    }
    assert_eq!(item(&ws, board, text).typeface.as_ref().map(|typeface| typeface.weight), Some(700));
    let before = ws.clone();
    let refused = json!([
        { "op": "update", "node": card, "opacity": 1.0 },
        { "op": "update", "node": text, "corner_radii": { "top_left": 5 } }
    ]);
    assert!(apply_ops(&mut ws, board, refused).is_err());
    assert_eq!(ws, before, "the rectangle was not left half edited");
}
