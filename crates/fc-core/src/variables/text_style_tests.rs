//! Text styles made, edited and deleted from the app's Assets tab, and the missing-fonts replacement (E12.2, H1.2,
//! H1.5, H1.7, E7.5). The same commands `variables_set` and `variables_replace_font` run over MCP.

use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command};
use crate::design_tree::{DesignApply, DesignCommand};
use serde_json::json;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn set(ws: &mut Workspace, board: BoardId, set: serde_json::Value) -> Result<(), String> {
    let mut set = set;
    set["board"] = json!(board);
    let set: VariablesSet = serde_json::from_value(set).map_err(|error| error.to_string())?;
    command::apply(ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).map(|_| ()).map_err(|e| e.0)
}

fn design(ws: &mut Workspace, board: BoardId, ops: serde_json::Value) -> std::collections::BTreeMap<String, Id> {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    outcome.names.into_iter().collect()
}

fn replace(ws: &mut Workspace, board: BoardId, from: &str, to: &str) -> Result<(), String> {
    let replace = FontReplace { board, from: from.into(), to: to.into() };
    command::apply(ws, &Command::Variables(VariablesCommand::ReplaceFont(replace)), &stamp())
        .map(|_| ())
        .map_err(|error| error.0)
}

fn text(ws: &Workspace, board: BoardId, id: Id) -> crate::Item {
    ws.board(board).unwrap().doc.item(id).unwrap().clone()
}

fn board() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    (ws, board)
}

#[test]
fn a_style_made_from_a_text_takes_its_font_settings_and_binding_it_makes_the_text_follow_edits() {
    let (mut ws, board) = board();
    let names = design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "text", "key": "title", "text": "Spring sale", "font_size": 28,
          "font_weight": 700, "font_family": "Geist", "line_height": 1.25, "letter_spacing": 0.28 } },
        { "op": "insert", "node": { "type": "text", "key": "other", "text": "Other", "font_size": 12 } }
    ]));
    set(&mut ws, board, json!({ "text_styles": [{ "name": "heading/lg", "from_item": names["title"] }] })).unwrap();
    let style = ws.project_info(board).text_styles.iter().find(|style| style.name == "heading/lg").unwrap().clone();
    assert_eq!(style.font_family.as_deref(), Some("Geist"));
    assert_eq!((style.font_weight, style.font_size), (700, 28.0));
    assert_eq!(style.line_height, Some(1.25));
    assert!((style.letter_spacing.unwrap() - 0.28).abs() < 0.01, "{:?}", style.letter_spacing);
    // Binding another text gives it the style; editing the style reaches both.
    design(&mut ws, board, json!([
        { "op": "update", "node": names["other"], "text_style": "heading/lg" },
        { "op": "update", "node": names["title"], "text_style": "heading/lg" }
    ]));
    assert_eq!(text(&ws, board, names["other"]).typeface.unwrap().weight, 700);
    set(&mut ws, board, json!({ "text_styles": [{ "name": "heading/lg", "font_size": 40, "font_weight": 500 }] }))
        .unwrap();
    for key in ["title", "other"] {
        let item = text(&ws, board, names[key]);
        let crate::ItemKind::Text { font_size, .. } = item.kind else { panic!("a text") };
        assert_eq!((font_size, item.typeface.unwrap().weight), (40.0, 500), "{key}");
    }
}

#[test]
fn a_field_given_beside_from_item_wins_and_a_bad_item_is_refused() {
    let (mut ws, board) = board();
    let names = design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "text", "key": "title", "text": "Hi", "font_size": 28 } },
        { "op": "insert", "node": { "type": "rect", "key": "box", "width": 10, "height": 10 } }
    ]));
    let spec = json!({ "name": "big", "from_item": names["title"], "font_size": 64 });
    set(&mut ws, board, json!({ "text_styles": [spec] })).unwrap();
    assert_eq!(ws.project_info(board).text_styles[0].font_size, 64.0);
    let before = ws.clone();
    let error = set(&mut ws, board, json!({ "text_styles": [{ "name": "x", "from_item": names["box"] }] })).unwrap_err();
    assert!(error.contains("not a text"), "{error}");
    assert_eq!(ws, before);
}

#[test]
fn deleting_a_style_keeps_the_texts_values_and_unbinds_them_so_a_new_style_of_that_name_does_not_take_over() {
    let (mut ws, board) = board();
    set(&mut ws, board, json!({ "text_styles": [{ "name": "body", "font_size": 18, "font_weight": 500 }] })).unwrap();
    let names = design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "text", "key": "a", "text": "A", "text_style": "body" } }
    ]));
    set(&mut ws, board, json!({ "remove_text_styles": ["body"] })).unwrap();
    assert!(ws.project_info(board).text_styles.is_empty());
    let item = text(&ws, board, names["a"]);
    let crate::ItemKind::Text { font_size, .. } = item.kind else { panic!("a text") };
    assert_eq!((font_size, item.typeface.as_ref().unwrap().weight), (18.0, 500), "values stay");
    assert_eq!(item.tokens.and_then(|tokens| tokens.text_style), None, "the binding goes");
    set(&mut ws, board, json!({ "text_styles": [{ "name": "body", "font_size": 30 }] })).unwrap();
    let item = text(&ws, board, names["a"]);
    let crate::ItemKind::Text { font_size, .. } = item.kind else { panic!("a text") };
    assert_eq!(font_size, 18.0, "a new style named body is not applied to it");
}

#[test]
fn replacing_a_font_changes_the_boards_texts_and_the_styles_in_one_command() {
    let (mut ws, board) = board();
    set(&mut ws, board, json!({ "text_styles": [{ "name": "quote", "font_family": "Fraunces", "font_size": 20 }] }))
        .unwrap();
    let names = design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "text", "key": "direct", "text": "One", "font_family": "fraunces" } },
        { "op": "insert", "node": { "type": "text", "key": "styled", "text": "Two", "text_style": "quote" } },
        { "op": "insert", "node": { "type": "text", "key": "untouched", "text": "Three", "font_family": "Geist" } }
    ]));
    replace(&mut ws, board, "Fraunces", "Geist Mono").unwrap();
    let family = |key: &str| text(&ws, board, names[key]).typeface.unwrap().family;
    assert_eq!(family("direct").as_deref(), Some("Geist Mono"));
    assert_eq!(family("styled").as_deref(), Some("Geist Mono"), "bound to the style, which changed");
    assert_eq!(family("untouched").as_deref(), Some("Geist"));
    assert_eq!(ws.project_info(board).text_styles[0].font_family.as_deref(), Some("Geist Mono"));
}

#[test]
fn replacing_a_font_nobody_uses_or_with_itself_is_refused_and_changes_nothing() {
    let (mut ws, board) = board();
    design(&mut ws, board, json!([
        { "op": "insert", "node": { "type": "text", "text": "One", "font_family": "Geist" } }
    ]));
    let before = ws.clone();
    assert!(replace(&mut ws, board, "Fraunces", "Geist").unwrap_err().contains("no text or text style"));
    assert!(replace(&mut ws, board, "Geist", "geist").unwrap_err().contains("same"));
    assert!(replace(&mut ws, board, "Geist", "  ").unwrap_err().contains("family"));
    assert_eq!(ws, before);
}

#[test]
fn a_line_height_of_zero_returns_a_style_to_the_fonts_own_and_weights_have_css_names() {
    let (mut ws, board) = board();
    set(&mut ws, board, json!({ "text_styles": [{ "name": "body", "line_height": 1.6 }] })).unwrap();
    assert_eq!(ws.project_info(board).text_styles[0].line_height, Some(1.6));
    set(&mut ws, board, json!({ "text_styles": [{ "name": "body", "line_height": 0 }] })).unwrap();
    assert_eq!(ws.project_info(board).text_styles[0].line_height, None);
    assert!(set(&mut ws, board, json!({ "text_styles": [{ "name": "body", "line_height": -1 }] })).is_err());
    let names: Vec<&str> = [100, 400, 500, 600, 700, 900].map(crate::typeface::weight_name).into();
    assert_eq!(names, ["Thin", "Regular", "Medium", "Semibold", "Bold", "Black"]);
}
