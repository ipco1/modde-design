//! What the colour picker asks the check: the ratio a text colour would have, and CSS colours in `design_apply`.

use super::check::{self, TextContrast};
use super::{DesignApply, DesignCommand};
use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::model::Rgba;
use crate::workspace::Workspace;
use serde_json::json;

fn run(ops: serde_json::Value) -> (Workspace, crate::BoardId, Result<Outcome, crate::CommandError>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let stamp = Stamp { by: Author::User, at_ms: 0 };
    let result = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp);
    (ws, board, result)
}

fn card_with_text(font_size: u32, fill: &str) -> serde_json::Value {
    json!([{ "op": "insert", "node": { "type": "frame", "key": "card", "width": 200, "height": 100, "fill": fill,
        "children": [{ "type": "text", "key": "label", "text": "Hello", "font_size": font_size }] } }])
}

#[test]
fn a_texts_target_is_the_fill_under_it_and_the_ratio_follows_the_candidate_colour() {
    let (ws, board, result) = run(card_with_text(14, "#FFFFFF"));
    let label = result.unwrap().names["label"];
    let doc = &ws.board(board).unwrap().doc;
    let target = check::text_contrast(doc, label).unwrap();
    assert_eq!(target, TextContrast { background: Rgba::rgb(255, 255, 255), needed: 4.5 });
    assert!((target.ratio(Rgba::rgb(0, 0, 0)) - 21.0).abs() < 0.01);
    assert!(target.is_met_by(Rgba::rgb(0x59, 0x59, 0x59)));
    assert!(!target.is_met_by(Rgba::rgb(0xD4, 0xD4, 0xD8)));
    // A see-through colour is judged as drawn over the background.
    assert!(!target.is_met_by(Rgba([0, 0, 0, 20])));
}

#[test]
fn large_text_needs_only_three_to_one_and_other_layers_have_no_target() {
    let (ws, board, result) = run(card_with_text(32, "#FFFFFF"));
    let names = result.unwrap().names;
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(check::text_contrast(doc, names["label"]).unwrap().needed, 3.0);
    assert_eq!(check::text_contrast(doc, names["card"]), None);
    assert_eq!(check::text_contrast(doc, 9_999), None);
}

#[test]
fn design_apply_reads_rgb_hsl_and_css_names_as_colours() {
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "a", "width": 10, "height": 10,
        "fill": "rgb(255 0 0 / 50%)", "stroke": "hsl(120 100% 50%)", "children": [
        { "type": "text", "key": "t", "text": "x", "color": "tomato" }] } }]);
    let (ws, board, result) = run(ops);
    let names = result.unwrap().names;
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(doc.item(names["a"]).unwrap().style.fill, Rgba([255, 0, 0, 128]));
    assert_eq!(doc.item(names["a"]).unwrap().style.stroke, Rgba::rgb(0, 255, 0));
    assert_eq!(doc.item(names["t"]).unwrap().style.text_color, Rgba::rgb(255, 99, 71));
}

#[test]
fn design_apply_refuses_a_text_that_is_no_colour_and_says_what_it_takes() {
    let ops = json!([{ "op": "insert", "node": { "type": "rect", "width": 10, "height": 10, "fill": "lab(1 2 3)" } }]);
    let error = run(ops).2.unwrap_err();
    assert!(error.0.contains("rgb(), hsl()"), "{error}");
}
