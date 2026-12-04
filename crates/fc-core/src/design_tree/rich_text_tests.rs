//! A text with spans in their own size and weight: written with `rich_text`, laid out, read back and refused when
//! it can't be (E12.1, E3.3).

use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::workspace::Workspace;
use serde_json::json;

fn apply_ops(ws: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Result<Outcome, String> {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    let stamp = Stamp { by: Author::User, at_ms: 0 };
    command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp).map_err(|error| error.0)
}

fn text_node(ws: &Workspace, board: BoardId, id: Id) -> Node {
    let request = DesignRead { board, fields: vec![ReadField::Text], ..Default::default() };
    let tree = read(&ws.board(board).unwrap().doc, &request).unwrap();
    tree.nodes.into_iter().find(|node| node.id == id).unwrap()
}

fn insert(ws: &mut Workspace, board: BoardId, props: serde_json::Value) -> Id {
    let mut node = json!({ "type": "text", "key": "label", "font_size": 20, "font_weight": 400 });
    node.as_object_mut().unwrap().extend(props.as_object().unwrap().clone());
    let key = node["key"].as_str().unwrap().to_owned();
    apply_ops(ws, board, json!([{ "op": "insert", "node": node }])).unwrap().names[&key]
}

#[test]
fn a_heading_with_one_bigger_bolder_word_is_taller_and_reads_back_as_the_same_source() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let plain = insert(&mut ws, board, json!({ "key": "plain", "text": "Spring sale starts today" }));
    let source = "Spring [sale]{size=48 weight=800} starts today";
    let rich = insert(&mut ws, board, json!({ "key": "rich", "rich_text": source }));
    let (plain, rich) = (text_node(&ws, board, plain), text_node(&ws, board, rich));
    assert!(rich.height > plain.height * 1.8, "{} vs {}", rich.height, plain.height);
    assert!(rich.width > plain.width, "{} vs {}", rich.width, plain.width);
    let text = rich.text.unwrap();
    assert_eq!(text.text, "Spring sale starts today");
    assert_eq!(text.rich_text.as_deref(), Some(source));
    assert_eq!(plain.text.unwrap().rich_text, None, "plain words carry no markup");
}

#[test]
fn rewriting_with_what_was_read_changes_nothing() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let id = insert(&mut ws, board, json!({ "rich_text": "a **b** [c]{size=30} [d](https://x.y)" }));
    let first = text_node(&ws, board, id);
    let markup = first.text.clone().unwrap().rich_text.unwrap();
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": id, "rich_text": markup }])).unwrap();
    let second = text_node(&ws, board, id);
    assert_eq!(first.text, second.text);
    assert_eq!((first.width, first.height), (second.width, second.height));
}

#[test]
fn plain_text_replaces_the_markup_and_both_at_once_is_refused() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let id = insert(&mut ws, board, json!({ "rich_text": "[big]{size=40}" }));
    apply_ops(&mut ws, board, json!([{ "op": "update", "node": id, "text": "plain *words*" }])).unwrap();
    let text = text_node(&ws, board, id).text.unwrap();
    assert_eq!((text.text.as_str(), text.rich_text), ("plain *words*", None));
    let both = json!([{ "op": "update", "node": id, "text": "a", "rich_text": "b" }]);
    let error = apply_ops(&mut ws, board, both).unwrap_err();
    assert!(error.contains("not both"), "{error}");
}

#[test]
fn a_layer_named_after_its_words_follows_the_rich_text() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    let id = insert(&mut ws, board, json!({ "rich_text": "Hello [world]{size=30}" }));
    let name = ws.board(board).unwrap().doc.item(id).unwrap().name.clone();
    assert_eq!(name, "Hello world");
}

#[test]
fn a_word_in_another_family_or_with_letter_spacing_makes_the_label_wider_and_reads_back() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    // Narrow letters: a monospace face gives each one the width of an "m".
    let plain = insert(&mut ws, board, json!({ "key": "plain", "text": "iiiiiiii" }));
    let mono_source = "[iiiiiiii]{family=\"Geist Mono\"}";
    let mono = insert(&mut ws, board, json!({ "key": "mono", "rich_text": mono_source }));
    let spaced_source = "[iiiiiiii]{spacing=50}";
    let spaced = insert(&mut ws, board, json!({ "key": "spaced", "rich_text": spaced_source }));
    let (plain, mono, spaced) =
        (text_node(&ws, board, plain), text_node(&ws, board, mono), text_node(&ws, board, spaced));
    assert!(mono.width > plain.width * 1.5, "{} vs {}", mono.width, plain.width);
    assert!(spaced.width > plain.width * 1.5, "{} vs {}", spaced.width, plain.width);
    assert_eq!(mono.text.unwrap().rich_text.as_deref(), Some(mono_source));
    assert_eq!(spaced.text.unwrap().rich_text.as_deref(), Some(spaced_source));
}
