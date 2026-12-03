//! MCP tests of `items_create` as an agent uses it to build a board in one call (DR16.5.2, DR16.5.8, DR17): walls with
//! their cards, a mind map laid out as a tree, pictures already in the project, and the entries that come from the web
//! (here only what is refused before any request, since a test makes none). Each call goes over JSON-RPC to an offline
//! server, and the board is read back from the saved project.

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::{Value, json};

/// A 1x1 RGBA PNG as base64.
const PNG_1X1_BASE64: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg==";

fn ids(list: &Value) -> Vec<u64> {
    list.as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect()
}

fn note(text: &str) -> Value {
    json!({ "kind": { "Note": { "text": text } } })
}

#[test]
fn one_call_builds_a_board_from_an_idea_with_walls_notes_a_todo_and_a_layout() {
    let mut session = Session::new();
    let board = session.project();
    let mut items = vec![note("Assumptions: 1920s, no electric light.")];
    for (key, title) in [("look", "Look"), ("sound", "Sound"), ("plan", "Plan")] {
        items.push(json!({ "key": key, "kind": { "Wall": { "title": title } } }));
        for card in ["first", "second"] {
            let mut entry = note(&format!("{title}: {card}"));
            entry["wall"] = json!(key);
            items.push(entry);
        }
    }
    let todo =
        json!({ "Todo": { "title": "Before the shoot", "tasks": [{ "text": "Candles" }, { "text": "Fog machine" }] } });
    items.push(json!({ "kind": todo, "wall": "plan" }));
    // Four free items (the assumptions note and the three walls), in one row; the cards stay in their walls.
    let layout = json!({ "shape": "grid", "columns": 4, "gap": 32 });
    let created = session.ok(
        "items_create",
        json!({ "board": board, "items": items, "layout": layout }),
    );
    assert_eq!(ids(&created["items"]).len(), 11, "{created}");
    assert_eq!(created.get("skipped"), None, "{created}");

    let wall = |key: &str| created["names"][key].as_u64().unwrap();
    let wall_x = |key: &str| session.item(board, wall(key)).transform.pos.x;
    assert!(
        wall_x("look") < wall_x("sound") && wall_x("sound") < wall_x("plan"),
        "the three walls in one row"
    );
    assert_eq!(session.item_count(board), 11);
    let todo_card = session.item(board, *ids(&created["items"]).last().unwrap());
    assert_eq!(todo_card.parent, Some(wall("plan")), "the to-do is in its wall");
    let ItemKind::Todo(list) = todo_card.kind else {
        panic!("not a to-do")
    };
    assert_eq!(list.tasks.len(), 2);

    session.ok("history_undo", json!({}));
    assert_eq!(session.item_count(board), 0, "the whole board was one undo step");
}

#[test]
fn one_call_makes_a_mind_map_and_lays_it_out_as_a_tree() {
    let mut session = Session::new();
    let board = session.project();
    let mut items = vec![json!({ "key": "centre", "kind": { "Note": { "text": "Lighthouse" } } })];
    let mut links = Vec::new();
    for (branch, children) in [("mood", ["fog", "salt"]), ("sound", ["bell", "waves"])] {
        items.push(json!({ "key": branch, "kind": { "Note": { "text": branch } } }));
        links.push(json!({ "from": "centre", "to": branch }));
        for child in children {
            items.push(json!({ "key": child, "kind": { "Note": { "text": child } } }));
            links.push(json!({ "from": branch, "to": child, "label": "has" }));
        }
    }
    let layout = json!({ "shape": "tree", "center": "centre" });
    let created = session.ok(
        "items_create",
        json!({ "board": board, "items": items, "links": links, "layout": layout }),
    );
    assert_eq!(ids(&created["links"]).len(), 6, "{created}");
    let at = |key: &str| {
        session
            .item(board, created["names"][key].as_u64().unwrap())
            .transform
            .pos
    };
    assert!(
        at("mood").x > at("centre").x && at("mood").x == at("sound").x,
        "branches in a column right of the centre"
    );
    assert!(
        at("fog").x > at("mood").x && at("fog").x == at("bell").x,
        "leaves one column further"
    );
    assert!(
        at("fog").y < at("salt").y && at("bell").y < at("waves").y,
        "children keep the order of the call"
    );
    assert!(at("mood").y < at("sound").y);
}

#[test]
fn a_flow_chart_is_made_with_labelled_arrows_in_one_call() {
    let mut session = Session::new();
    let board = session.project();
    let steps = ["Brief", "Scout", "Shoot", "Cut"];
    let items: Vec<Value> = steps
        .iter()
        .map(|step| json!({ "key": step, "kind": { "Note": { "text": step } } }))
        .collect();
    let links = json!([
        { "from": "Brief", "to": "Scout", "label": "then" },
        { "from": "Scout", "to": "Shoot", "label": "then" },
        { "from": "Shoot", "to": "Cut", "label": "then" },
    ]);
    let created = session.ok(
        "items_create",
        json!({ "board": board, "items": items, "links": links, "layout": { "shape": "flow" } }),
    );
    let y = |key: &str| {
        session
            .item(board, created["names"][key].as_u64().unwrap())
            .transform
            .pos
            .y
    };
    assert!(
        y("Brief") < y("Scout") && y("Scout") < y("Shoot") && y("Shoot") < y("Cut"),
        "{created}"
    );
}

#[test]
fn a_picture_already_in_the_project_is_sized_from_its_file_and_a_missing_one_is_skipped() {
    let mut session = Session::new();
    let board = session.project();
    let import = json!({ "board": board, "files": [{ "base64": PNG_1X1_BASE64, "name": "dot.png" }] });
    let card = ids(&session.ok("media_import", import)["items"])[0];
    let ItemKind::Media { asset, .. } = session.item(board, card).kind else {
        panic!("not a picture")
    };
    let items = json!([
        { "key": "dot", "kind": { "Media": { "asset": asset, "media": "Image" } }, "caption": "A dot" },
        { "kind": { "Media": { "asset": "0123456789abcdef.png", "media": "Image" } } },
    ]);
    let created = session.ok("items_create", json!({ "board": board, "items": items }));
    let dot = session.item(board, created["names"]["dot"].as_u64().unwrap());
    assert_eq!(
        (dot.transform.size.x, dot.transform.size.y),
        (280.0, 280.0),
        "square, like its file"
    );
    assert_eq!(dot.caption, "A dot");
    assert_eq!(created["skipped"][0]["index"], 1);
    assert!(
        created["skipped"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("not in this project"),
        "{created}"
    );
}

#[test]
fn what_must_not_be_fetched_is_skipped_with_its_reason_before_any_request() {
    let mut session = Session::new();
    let board = session.project();
    let items = json!([
        note("kept"),
        { "kind": { "FromUrl": { "url": "http://127.0.0.1:9/fog.png" } } },
        { "kind": { "FromUrl": { "url": "ftp://example.com/fog.png" } } },
        { "kind": { "FromUrl": { "url": "http://127.0.0.1:9/page" } } },
        { "kind": { "FromImageBank": { "image": "../../etc/passwd" } } },
        { "kind": { "FromImageBank": { "image": "" } } },
    ]);
    let created = session.ok("items_create", json!({ "board": board, "items": items }));
    assert_eq!(ids(&created["items"]).len(), 1, "only the note is made: {created}");
    let skipped = created["skipped"].as_array().unwrap();
    let indexes: Vec<u64> = skipped.iter().map(|part| part["index"].as_u64().unwrap()).collect();
    assert_eq!(indexes, vec![1, 2, 3, 4, 5], "counted in the call's own list");
    let reason = |at: usize| skipped[at]["reason"].as_str().unwrap().to_owned();
    assert!(
        reason(0).contains("on this computer or the local network"),
        "{}",
        reason(0)
    );
    assert!(reason(1).contains("not an http or https URL"), "{}", reason(1));
    assert!(
        reason(2).contains("on this computer or the local network"),
        "{}",
        reason(2)
    );
    assert!(
        reason(3).contains("not an image bank id") && reason(4).contains("not an image bank id"),
        "{skipped:?}"
    );
    assert_eq!(session.item_count(board), 1, "no half-made card is left behind");
}

#[test]
fn a_wrong_kind_in_an_entry_says_what_is_wrong_with_it() {
    let mut session = Session::new();
    let board = session.project();
    let wrong_note = session.fail(
        "items_create",
        json!({ "board": board, "items": [{ "kind": { "Note": { "txt": "x" } } }] }),
    );
    assert!(wrong_note.contains("missing field `text`"), "{wrong_note}");
    let wrong_web = session.fail(
        "items_create",
        json!({ "board": board, "items": [{ "kind": { "FromUrl": {} } }] }),
    );
    assert!(wrong_web.contains("missing field `url`"), "{wrong_web}");
    let no_kind = session.fail("items_create", json!({ "board": board, "items": [{ "key": "a" }] }));
    assert!(no_kind.contains("missing field `kind`"), "{no_kind}");
    assert_eq!(session.item_count(board), 0);
}

#[test]
fn too_many_items_in_one_call_are_refused_with_the_limit() {
    let mut session = Session::new();
    let board = session.project();
    let items: Vec<Value> = (0..501).map(|number| note(&number.to_string())).collect();
    let error = session.fail("items_create", json!({ "board": board, "items": items }));
    assert!(error.contains("at most 500 items"), "{error}");
    assert_eq!(session.item_count(board), 0);
}

#[test]
fn the_tool_lists_the_web_entries_the_layout_and_what_an_agent_needs_to_use_them() {
    let mut session = Session::new();
    let listed = session.rpc("tools/list", json!({}));
    let tools = listed["result"]["tools"].as_array().unwrap();
    let tool = tools
        .iter()
        .find(|tool| tool["name"] == "items_create")
        .expect("items_create is listed");
    let schema = tool["inputSchema"].to_string();
    for word in [
        "FromImageBank",
        "FromUrl",
        "layout",
        "caption",
        "origin",
        "masonry",
        "tree",
        "near",
        "wall",
        "key",
    ] {
        assert!(schema.contains(word), "the input schema doesn't mention `{word}`");
    }
    let description = tool["description"].as_str().unwrap();
    for word in ["mood board", "mind map", "undo step", "skipped", "40"] {
        assert!(
            description.contains(word),
            "the description doesn't mention `{word}`: {description}"
        );
    }
}

#[test]
fn item_transform_moves_one_coordinate_and_leaves_the_other_where_it_is() {
    let mut session = Session::new();
    let board = session.project();
    let card = session.ok(
        "item_create",
        json!({ "board": board, "kind": { "Note": { "text": "x" } }, "pos": { "x": 10.0, "y": 20.0 } }),
    )["items"][0]
        .as_u64()
        .unwrap();
    session.ok("item_transform", json!({ "board": board, "item": card, "x": 99.0 }));
    assert_eq!(session.item(board, card).transform.pos, fc_core::v2(99.0, 20.0));
    session.ok("item_transform", json!({ "board": board, "item": card, "y": -5.0 }));
    assert_eq!(session.item(board, card).transform.pos, fc_core::v2(99.0, -5.0));
    let listed = session.rpc("tools/list", json!({}));
    let tool = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|tool| tool["name"] == "item_transform")
        .unwrap()
        .clone();
    assert!(
        tool["inputSchema"]["properties"].get("x").is_some() && tool["inputSchema"]["properties"].get("y").is_some()
    );
}

#[test]
fn a_position_that_is_not_a_finite_number_is_a_tool_error() {
    let mut session = Session::new();
    let board = session.project();
    // JSON has no infinity, but a number too big for a float arrives as one.
    let error = session.fail(
        "item_create",
        json!({ "board": board, "kind": "Ellipse", "pos": { "x": 1e60, "y": 0.0 } }),
    );
    assert!(
        error.contains("pos must be finite") || error.contains("invalid arguments"),
        "{error}"
    );
    assert_eq!(session.item_count(board), 0);
}
