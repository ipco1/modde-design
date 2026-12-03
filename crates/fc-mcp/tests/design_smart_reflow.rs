mod common;

use common::Session;
use fc_core::v2;
use serde_json::json;

#[test]
fn smart_reflow_uses_one_tool_for_reorder_and_atomic_edits() {
    let mut session = Session::new();
    let parent = session.project();
    let board = session.ok("board_create", json!({
        "parent": parent, "name": "Design", "kind": "Design",
    }))["boards"][0].as_u64().unwrap();
    let nodes = session.ok("design_apply", json!({ "board": board, "ops": [
        { "op": "insert", "node": { "type": "rect", "key": "a", "width": 40, "height": 40 } },
        { "op": "insert", "node": { "type": "rect", "key": "b", "x": 56, "width": 40, "height": 40 } },
        { "op": "insert", "node": { "type": "rect", "key": "locked", "x": 112, "width": 40, "height": 40 } },
        { "op": "insert", "node": { "type": "ellipse", "key": "other", "x": 240, "width": 40, "height": 40 } }
    ] }))["names"].clone();
    let [a, b, locked, other] = ["a", "b", "locked", "other"].map(|key| nodes[key].as_u64().unwrap());
    session.ok("items_lock", json!({ "board": board, "items": [locked], "is_locked": true }));
    let unrelated = session.item(board, other);
    let locked_before = session.item(board, locked);
    let arrange = |items: &[u64], edit| json!({ "board": board, "items": items, "edit": edit });
    let before_b = session.item(board, b);
    assert!(session.fail("arrange_tidy", arrange(&[a, b, locked], json!({
        "op": "duplicate", "item": a,
    }))).contains("locked"));
    assert_eq!(session.item(board, b), before_b);
    assert_eq!(session.item_count(board), 4);
    session.ok("arrange_tidy", json!({
        "board": board, "items": [a, b], "reorder": { "item": b, "before": a },
    }));
    let result = session.ok("arrange_tidy", arrange(&[a, b], json!({ "op": "duplicate", "item": b })));
    let copy = result["items"][0].as_u64().unwrap();
    session.ok("arrange_tidy", arrange(&[a, b, copy], json!({ "op": "resize", "item": copy, "width": 64 })));
    assert_eq!(session.item(board, a).transform.aabb().min, v2(136.0, 0.0));
    session.ok("history_checkpoint", json!({}));
    session.ok("arrange_tidy", arrange(&[a, b, copy], json!({ "op": "delete", "item": b })));
    let smart = session.ok("arrange_smart_read", json!({ "board": board, "items": [a, copy] }));
    assert_eq!(smart["flow"], json!({ "kind": "row" }));
    assert_eq!(smart["smart"], json!({ "order": [copy, a], "gap": 16.0 }));
    assert_eq!(session.item(board, a).transform.aabb().min, v2(80.0, 0.0));
    assert_eq!(session.item(board, other), unrelated);
    assert_eq!(session.item(board, locked), locked_before);
    session.ok("history_undo", json!({}));
    assert_eq!(session.item(board, a).transform.aabb().min, v2(136.0, 0.0));
    assert_eq!(session.item(board, b).transform.aabb().min, v2(0.0, 0.0));

    // The command's own tool applies the same edit as `arrange_tidy` with `edit`.
    session.ok("arrange_smart_reflow", arrange(&[a, b, copy], json!({ "op": "resize", "item": copy, "width": 40 })));
    assert_eq!(session.item(board, a).transform.aabb().min, v2(112.0, 0.0));
}
