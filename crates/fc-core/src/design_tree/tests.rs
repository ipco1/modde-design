use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::variables::{VariableSpec, VariableValue, VariablesCommand, VariablesSet};
use crate::workspace::Workspace;
use serde_json::json;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn design_board() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Design");
    (ws, board)
}

fn apply_ops(ws: &mut Workspace, board: BoardId, ops: serde_json::Value) -> Result<Outcome, String> {
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    command::apply(ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

fn node(tree: &DesignTree, id: Id) -> &Node {
    tree.nodes.iter().find(|node| node.id == id).unwrap()
}

fn tree(ws: &Workspace, board: BoardId) -> DesignTree {
    read(&ws.board(board).unwrap().doc, &DesignRead { board, ..Default::default() }).unwrap()
}

#[test]
fn insert_builds_a_laid_out_subtree_with_relative_positions_and_names() {
    let (mut ws, board) = design_board();
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "screen", "name": "Screen", "x": 100, "y": 50,
          "width": 400, "height": 300, "layout": "vertical", "gap": 8, "padding": [16, 24], "children": [
            { "type": "text", "key": "title", "text": "Customers", "font_size": 24, "font_weight": 600 },
            { "type": "rect", "key": "bar", "width": "fill", "height": 4, "fill": "#0070D6" },
            { "type": "frame", "key": "row", "layout": "horizontal", "gap": 4, "children": [
                { "type": "icon", "icon": "users" },
                { "type": "text", "text": "12 customers" }
            ]}
        ]}}
    ]);
    let outcome = apply_ops(&mut ws, board, ops).unwrap();
    let names = &outcome.names;
    assert_eq!(names.len(), 4);
    let tree = tree(&ws, board);
    let screen = node(&tree, names["screen"]);
    assert_eq!((screen.x, screen.y, screen.width, screen.height), (100.0, 50.0, 400.0, 300.0));
    assert_eq!(screen.children.len(), 3);
    let title = node(&tree, names["title"]);
    assert_eq!(title.parent, Some(names["screen"]));
    assert_eq!((title.x, title.y), (24.0, 16.0));
    assert!(title.width > 80.0 && title.height > 20.0, "measured {}×{}", title.width, title.height);
    let bar = node(&tree, names["bar"]);
    assert_eq!(bar.width, 352.0);
    assert_eq!(bar.y, 16.0 + title.height + 8.0);
    let row = node(&tree, names["row"]);
    assert_eq!(row.sizing.as_ref().and_then(|sizing| sizing.width.clone()).as_deref(), Some("hug"));
    assert!(row.width > 20.0 + 4.0);
}

#[test]
fn a_failing_op_changes_nothing_and_names_itself() {
    let (mut ws, board) = design_board();
    let before = ws.clone();
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "a", "width": 100, "height": 100 } },
        { "op": "insert", "parent": "@a", "node": { "type": "icon", "icon": "clok" } }
    ]);
    let error = apply_ops(&mut ws, board, ops).unwrap_err();
    assert!(error.starts_with("op 1 (insert icon"), "{error}");
    assert!(error.contains("clock"), "{error}");
    assert_eq!(ws, before);
}

#[test]
fn fixed_width_text_wraps_and_fill_text_rewraps_at_the_width_the_layout_gives() {
    let (mut ws, board) = design_board();
    let words = "Sales went up this week thanks to the autumn campaign and repeat customers";
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "card", "width": 200, "layout": "vertical",
          "padding": 10, "children": [
            { "type": "text", "key": "fixed", "text": words, "width": 180 },
            { "type": "text", "key": "fill", "text": words, "width": "fill" }
        ]}}
    ]);
    let outcome = apply_ops(&mut ws, board, ops).unwrap();
    let tree = tree(&ws, board);
    let fixed = node(&tree, outcome.names["fixed"]);
    let fill = node(&tree, outcome.names["fill"]);
    assert_eq!(fixed.width, 180.0);
    assert!(fixed.height > 40.0, "wrapped to several lines: {}", fixed.height);
    assert_eq!(fill.width, 180.0);
    assert_eq!(fill.height, fixed.height);
    let card = node(&tree, outcome.names["card"]);
    assert_eq!(card.height, 10.0 + fixed.height + fill.height + 10.0);
}

#[test]
fn move_copy_delete_and_replace_keep_the_tree_explicit() {
    let (mut ws, board) = design_board();
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "left", "x": 0, "y": 0, "width": 200, "height": 200 } },
        { "op": "insert", "node": { "type": "frame", "key": "right", "x": 400, "y": 0, "width": 200, "height": 200 } },
        { "op": "insert", "parent": "@left", "node": { "type": "rect", "key": "box", "x": 10, "y": 10, "width": 20, "height": 20 } },
        { "op": "copy", "node": "@box", "key": "copy", "x": 50 },
        { "op": "move", "node": "@box", "parent": "@right" }
    ]);
    let outcome = apply_ops(&mut ws, board, ops).unwrap();
    let names = outcome.names.clone();
    let doc = &ws.board(board).unwrap().doc;
    let moved = doc.item(names["box"]).unwrap();
    assert_eq!(moved.frame, Some(names["right"]));
    // It kept its place on the board: 10 from the left frame is -390 from the right one.
    assert_eq!(relative_box(doc, moved).0, v2(-390.0, 10.0));
    let copy = doc.item(names["copy"]).unwrap();
    assert_eq!(copy.frame, Some(names["left"]));
    assert_eq!(relative_box(doc, copy).0, v2(50.0, 10.0));
    let ops = json!([
        { "op": "replace", "node": names["copy"], "with": { "type": "ellipse", "key": "dot", "width": 8, "height": 8 } },
        { "op": "delete", "node": names["right"] }
    ]);
    let outcome = apply_ops(&mut ws, board, ops).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    assert!(doc.item(names["right"]).is_none() && doc.item(names["box"]).is_none());
    assert_eq!(doc.item(outcome.names["dot"]).unwrap().frame, Some(names["left"]));
    let moving_into_itself = json!([{ "op": "move", "node": names["left"], "parent": outcome.names["dot"] }]);
    assert!(apply_ops(&mut ws, board, moving_into_itself).is_err());
}

#[test]
fn colours_bound_to_variables_follow_the_frames_mode() {
    let (mut ws, board) = design_board();
    let surface = VariableSpec {
        name: "surface".into(),
        value: None,
        values: [("light", "#FFFFFF"), ("dark", "#18181B")]
            .into_iter()
            .map(|(mode, color)| (mode.to_owned(), VariableValue::Text(color.into())))
            .collect(),
        ..VariableSpec::default()
    };
    let set = VariablesSet { board, variables: vec![surface], ..VariablesSet::default() };
    command::apply(&mut ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).unwrap();
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "dark", "mode": "dark", "width": 100, "height": 100,
          "fill": "$surface", "children": [{ "type": "rect", "key": "card", "fill": "$surface" }] } }
    ]);
    let outcome = apply_ops(&mut ws, board, ops).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(doc.item(outcome.names["card"]).unwrap().style.fill, Rgba::rgb(0x18, 0x18, 0x1B));
    let unknown = json!([{ "op": "update", "node": outcome.names["card"], "fill": "$nope" }]);
    assert!(apply_ops(&mut ws, board, unknown).unwrap_err().contains("no variable `$nope`"));
}

#[test]
fn check_reports_overflow_clipping_overlap_and_low_contrast() {
    let (mut ws, board) = design_board();
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "frame", "width": 200, "height": 100, "fill": "#FFFFFF",
          "children": [
            { "type": "text", "key": "squeezed", "text": "Far too much text for this box", "width": 60, "height": 16 },
            { "type": "rect", "key": "past", "x": 180, "y": 10, "width": 40, "height": 20 },
            { "type": "rect", "key": "a", "x": 10, "y": 60, "width": 40, "height": 20 },
            { "type": "rect", "key": "b", "x": 30, "y": 70, "width": 40, "height": 20 },
            { "type": "text", "key": "pale", "x": 120, "y": 60, "text": "Pale", "color": "#D4D4D8" }
        ]}}
    ]);
    let outcome = apply_ops(&mut ws, board, ops).unwrap();
    let problems = check::problems(&ws.board(board).unwrap().doc, None);
    let kinds_of = |key: &str| -> Vec<ProblemKind> {
        problems.iter().filter(|problem| problem.node == outcome.names[key]).map(|problem| problem.kind).collect()
    };
    assert!(kinds_of("squeezed").contains(&ProblemKind::TextOverflow), "{problems:?}");
    assert!(kinds_of("past").contains(&ProblemKind::Clipped));
    assert!(kinds_of("b").contains(&ProblemKind::Overlap));
    assert!(kinds_of("pale").contains(&ProblemKind::LowContrast));
}

#[test]
fn read_filters_by_ids_depth_and_fields() {
    let (mut ws, board) = design_board();
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "root", "width": 100, "height": 100, "children": [
            { "type": "frame", "key": "inner", "width": 50, "height": 50, "children": [{ "type": "ellipse" }] }
        ]}}
    ]);
    let outcome = apply_ops(&mut ws, board, ops).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    let shallow = DesignRead { board, depth: Some(1), fields: vec![ReadField::Style], ..Default::default() };
    let shallow = read(doc, &shallow).unwrap();
    assert_eq!(shallow.nodes.len(), 2);
    assert!(shallow.nodes[0].style.is_some());
    let inner = DesignRead { board, ids: Some(vec![outcome.names["inner"]]), ..Default::default() };
    assert_eq!(read(doc, &inner).unwrap().nodes.len(), 2);
}

#[test]
fn design_move_with_a_slot_puts_the_items_next_to_a_sibling_in_its_parent_in_order() {
    let (mut ws, board) = design_board();
    let ops = json!([
        { "op": "insert", "node": { "type": "frame", "key": "frame", "width": 300, "height": 300, "children": [
            { "type": "rect", "key": "back" }, { "type": "rect", "key": "front" }
        ]}},
        { "op": "insert", "node": { "type": "ellipse", "key": "one", "x": 500, "y": 0 } },
        { "op": "insert", "node": { "type": "ellipse", "key": "two", "x": 600, "y": 0 } }
    ]);
    let names = apply_ops(&mut ws, board, ops).unwrap().names;
    let slot = crate::layers::LayerSlot::InFrontOf(names["back"]);
    let items = vec![names["one"], names["two"]];
    let moved = DesignMove { board, items, parent: None, index: None, slot: Some(slot) };
    command::apply(&mut ws, &Command::Design(DesignCommand::Move(moved)), &stamp()).unwrap();
    let tree = tree(&ws, board);
    let frame = node(&tree, names["frame"]);
    assert_eq!(frame.children, vec![names["back"], names["one"], names["two"], names["front"]]);
}
#[test]
fn design_section_and_slice_keep_editor_chrome_out_of_svg() {
    let mut workspace = crate::Workspace::default();
    let board = workspace.add_project("Design regions");
    let apply = serde_json::from_value(serde_json::json!({"board": board, "ops": [
        {"op": "insert", "node": {
            "type": "section", "key": "section", "x": 0, "y": 0, "width": 200, "height": 200,
            "children": [{"type": "frame", "key": "frame", "x": 10, "y": 20, "width": 25, "height": 30}]
        }},
        {"op": "insert", "node": {"type": "slice", "key": "slice", "x": 20, "y": 30, "width": 30, "height": 20}}
    ]})).unwrap();
    let stamp = crate::Stamp::now(crate::Author::User);
    let command = crate::Command::Design(crate::design_tree::DesignCommand::Apply(apply));
    let result = crate::command::apply(&mut workspace, &command, &stamp).unwrap();
    let doc = &workspace.board(board).unwrap().doc;
    let artboard = doc.item(result.names["frame"]).unwrap();
    assert_eq!(artboard.frame, Some(result.names["section"]));
    assert!(crate::kinds::frame::is_top_artboard(doc, artboard));
    let crop = crate::export::svg::export(doc, &[result.names["slice"]], &|_| None).unwrap();
    assert_eq!(crop.size, crate::v2(30.0, 20.0));
    assert!(crop.svg.contains(r#"viewBox="20 30 30 20""#));
    assert!(!crop.svg.contains(r#"width="200""#));
}

/// Makes `item` the board's cover frame, as the frame's context menu does.
fn set_cover(ws: &mut Workspace, board: BoardId, item: Id) {
    let update = crate::kinds::frame::FrameUpdate { board, item, is_cover: Some(true), ..Default::default() };
    command::apply(ws, &Command::Frame(crate::kinds::FrameCommand::Update(update)), &stamp()).unwrap();
}

fn is_cover(ws: &Workspace, board: BoardId, item: Id) -> bool {
    let kind = &ws.board(board).unwrap().doc.item(item).unwrap().kind;
    matches!(kind, crate::model::ItemKind::Frame(frame) if frame.is_cover)
}

#[test]
fn copying_the_cover_frame_makes_a_plain_frame_and_the_original_stays_the_cover() {
    let (mut ws, board) = design_board();
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "page", "width": 300, "height": 200 } }]);
    let page = apply_ops(&mut ws, board, ops).unwrap().names["page"];
    set_cover(&mut ws, board, page);
    let copy_ops = json!([{ "op": "copy", "node": page, "key": "again", "x": 400 }]);
    let again = apply_ops(&mut ws, board, copy_ops).unwrap().names["again"];
    assert!(is_cover(&ws, board, page), "the original keeps the mark");
    assert!(!is_cover(&ws, board, again), "the copy is a plain frame");
    assert_eq!(crate::kinds::frame::cover(&ws.board(board).unwrap().doc), Some(page));
}

#[test]
fn an_instance_of_a_cover_component_is_not_a_cover_and_the_main_keeps_its_mark() {
    let (mut ws, board) = design_board();
    let ops = json!([{ "op": "insert", "node": { "type": "component", "key": "main", "width": 300, "height": 200 } }]);
    let main = apply_ops(&mut ws, board, ops).unwrap().names["main"];
    set_cover(&mut ws, board, main);
    let place = json!([{ "op": "insert", "node": { "type": "instance", "key": "placed", "component": main, "x": 400 } }]);
    let placed = apply_ops(&mut ws, board, place).unwrap().names["placed"];
    assert!(is_cover(&ws, board, main), "a component main keeps its own flag");
    assert!(!is_cover(&ws, board, placed), "the instance is a copy of the main");
    assert_eq!(crate::kinds::frame::cover(&ws.board(board).unwrap().doc), Some(main));
}