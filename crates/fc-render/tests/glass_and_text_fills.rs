//! Two paint features SVG has no direct form for, as `design_render` draws them (the SVG export drawn by resvg):
//! a background blur (frosted glass over what is behind it) and a gradient fill on text.

use fc_core::author::{Author, Stamp};
use fc_core::command::{self, Command};
use fc_core::design_tree::{DesignApply, DesignCommand};
use fc_core::workspace::Workspace;
use fc_core::{Document, Id};
use resvg::tiny_skia::Pixmap;
use serde_json::json;

fn build(nodes: serde_json::Value) -> (Document, std::collections::BTreeMap<String, Id>) {
    let stamp = Stamp { by: Author::User, at_ms: 0 };
    let mut ws = Workspace::default();
    let board = ws.add_project("Paint");
    let ops = json!([{ "op": "insert", "node": nodes }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp).unwrap();
    (ws.board(board).unwrap().doc.clone(), outcome.names)
}

fn render(doc: &Document, id: Id, width: u32, height: u32) -> Pixmap {
    let svg = fc_core::export::svg::export(doc, &[id], &|_| None).unwrap();
    fc_render::raster::pixels(&svg.svg, svg.size, width, height).unwrap()
}

fn rgb(pixmap: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let pixel = pixmap.pixel(x, y).unwrap().demultiply();
    [pixel.red(), pixel.green(), pixel.blue()]
}

#[test]
fn a_frosted_shape_blurs_what_is_behind_it_and_leaves_the_rest_sharp() {
    // Red on the left half, blue on the right, a frosted 120 × 60 box over the middle with a 16 radius blur.
    let (doc, names) = build(json!({ "type": "frame", "key": "page", "width": 200, "height": 100, "children": [
        { "type": "rect", "x": 0, "y": 0, "width": 100, "height": 100, "fill": "#FF0000" },
        { "type": "rect", "x": 100, "y": 0, "width": 100, "height": 100, "fill": "#0000FF" },
        { "type": "rect", "key": "glass", "x": 40, "y": 20, "width": 120, "height": 60, "fill": [255, 255, 255, 0],
          "effects": [{ "kind": { "type": "background_blur", "radius": 16 } }] }
    ] }));
    let picture = render(&doc, names["page"], 200, 100);
    let at_edge_inside = rgb(&picture, 100, 50);
    let at_edge_outside = rgb(&picture, 100, 10);
    assert!(at_edge_inside[0] > 80 && at_edge_inside[2] > 80, "red and blue mix under the glass: {at_edge_inside:?}");
    assert_eq!(at_edge_outside[0].max(at_edge_outside[2]), 255, "above the glass the edge is sharp");
    assert!(at_edge_outside[0] == 0 || at_edge_outside[2] == 0, "not mixed: {at_edge_outside:?}");
    let far_inside = rgb(&picture, 60, 50);
    assert!(far_inside[0] > 230 && far_inside[2] < 25, "far from the edge the glass is still red: {far_inside:?}");
    let corner = rgb(&picture, 41, 21);
    assert!(corner[0] > 200, "the blur doesn't fade in from nothing at the glass's edge: {corner:?}");
    let outside_glass_edge = rgb(&picture, 100, 85);
    assert!(outside_glass_edge[0] == 0 || outside_glass_edge[2] == 0, "below the glass: {outside_glass_edge:?}");
}

#[test]
fn a_gradient_fill_on_text_colours_the_glyphs_along_the_gradient() {
    let fill = json!([{ "kind": { "type": "linear", "angle_degrees": 0, "stops": [
        { "at": 0.0, "color": [255, 0, 0, 255] }, { "at": 1.0, "color": [0, 0, 255, 255] }] } }]);
    let (doc, names) = build(json!({ "type": "frame", "key": "page", "width": 400, "height": 120,
        "fill": "#FFFFFF", "children": [
        { "type": "text", "key": "title", "text": "MMMMMMMM", "x": 20, "y": 10, "font_size": 48,
          "font_weight": 900, "color": "#000000", "fills": fill }] }));
    let picture = render(&doc, names["page"], 400, 120);
    // Glyph pixels are the ones that aren't the white page; average the left and right fifths of them.
    let mut sums = [[0u32; 3]; 2];
    let mut counts = [0u32; 2];
    for y in 0..picture.height() {
        for x in 0..picture.width() {
            let [red, green, blue] = rgb(&picture, x, y);
            let is_ink = u32::from(red) + u32::from(green) + u32::from(blue) < 600;
            let side = match x {
                0..80 => 0,
                320.. => 1,
                _ => continue,
            };
            if is_ink {
                counts[side] += 1;
                for (sum, channel) in sums[side].iter_mut().zip([red, green, blue]) {
                    *sum += u32::from(channel);
                }
            }
        }
    }
    assert!(counts[0] > 100 && counts[1] > 100, "glyphs on both sides: {counts:?}");
    let left = sums[0].map(|sum| sum / counts[0]);
    let right = sums[1].map(|sum| sum / counts[1]);
    assert!(left[0] > left[2] + 60, "the start of the text is red: {left:?}");
    assert!(right[2] > right[0] + 60, "the end of the text is blue: {right:?}");
}

#[test]
fn an_angular_fill_on_text_is_clipped_to_the_glyphs() {
    let fill = json!([{ "kind": { "type": "angular", "angle_degrees": -90, "stops": [
        { "at": 0.0, "color": [255, 0, 0, 255] }, { "at": 1.0, "color": [0, 0, 255, 255] }] } }]);
    let (doc, names) = build(json!({ "type": "frame", "key": "page", "width": 400, "height": 120,
        "fill": "#FFFFFF", "children": [
        { "type": "text", "text": "MMMMMMMM", "x": 20, "y": 10, "font_size": 48, "font_weight": 900,
          "color": "#FFFFFF", "fills": fill }] }));
    let picture = render(&doc, names["page"], 400, 120);
    let mut is_coloured = 0;
    let mut is_blank_in_gap = true;
    for y in 0..picture.height() {
        for x in 0..picture.width() {
            let [red, green, blue] = rgb(&picture, x, y);
            if u32::from(red) + u32::from(green) + u32::from(blue) < 600 {
                is_coloured += 1;
            }
            if y == 2 && (red, green, blue) != (255, 255, 255) {
                is_blank_in_gap = false;
            }
        }
    }
    assert!(is_coloured > 500, "the glyphs take the gradient: {is_coloured}");
    assert!(is_blank_in_gap, "above the text the page stays white: only the glyphs are painted");
}
