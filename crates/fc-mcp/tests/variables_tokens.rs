//! Tokens in and out over MCP: `variables_import_css` (the reverse of `variables_css`), `variables_duplicate`, and the
//! web UI kit template. The rules are tested in fc-core (`variables/css_import_tests.rs`, `templates/system/web_kit.rs`).

mod common;

use common::Session;
use serde_json::json;

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let space = session.ok("board_create", json!({ "parent": project, "name": "App", "kind": "Design" }));
    space["boards"][0].as_u64().unwrap()
}

const TOKENS_CSS: &str = ":root { --surface: #fff; --gap: 16px; --font: \"Inter\", sans-serif; --fast: 200ms; \
                          --link: var(--surface); --junk: ; }\n\
                          [data-theme=\"dark\"] { --surface: #18181B }\n\
                          .card { --ignored: 1px }";

#[test]
fn variables_import_css_reads_a_tokens_file_and_says_what_it_left_out() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let outcome = session.ok("variables_import_css", json!({ "board": space, "css": TOKENS_CSS }));
    let notes = outcome["notes"].as_array().unwrap();
    assert!(notes[0].as_str().unwrap().starts_with("imported 5 variables"), "{outcome}");
    assert!(notes.iter().any(|note| note.as_str().unwrap().contains("--junk")), "{outcome}");
    let read = session.ok("variables_read", json!({ "board": space }));
    let variables = &read["variables"];
    assert_eq!(variables["surface"]["kind"], "color");
    assert_eq!(variables["surface"]["values"]["light"], "#FFFFFF");
    assert_eq!(variables["surface"]["values"]["dark"], "#18181B");
    assert_eq!(variables["gap"]["values"]["light"], 16.0);
    assert_eq!(variables["font"]["kind"], "string");
    assert_eq!(variables["fast"]["kind"], "duration");
    assert_eq!(variables["link"]["values"]["light"], "$surface");
    assert!(variables.get("ignored").is_none());
}

#[test]
fn what_variables_css_writes_variables_import_css_reads_back() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    session.ok("variables_import_css", json!({ "board": space, "css": TOKENS_CSS }));
    let first = session.ok("variables_read", json!({ "board": space }))["variables"].clone();
    let css = session.ok("variables_css", json!({ "board": space }))["css"].as_str().unwrap().to_owned();
    let other = design_space(&mut session);
    session.ok("variables_import_css", json!({ "board": other, "css": css }));
    let second = session.ok("variables_read", json!({ "board": other }))["variables"].clone();
    for (name, variable) in first.as_object().unwrap() {
        assert_eq!(second[name]["kind"], variable["kind"], "{name}");
        assert_eq!(second[name]["values"]["light"], variable["values"]["light"], "{name}");
    }
}

#[test]
fn variables_import_css_refuses_hostile_text_and_a_text_without_tokens() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let unclosed = session.fail("variables_import_css", json!({ "board": space, "css": ":root { --a: 1px" }));
    assert!(unclosed.contains("never closed"), "{unclosed}");
    let none = session.fail("variables_import_css", json!({ "board": space, "css": "body { color: red }" }));
    assert!(none.contains("no variables to import"), "{none}");
    let big = format!(":root {{ --a: {} }}", "x".repeat(300_000));
    assert!(session.fail("variables_import_css", json!({ "board": space, "css": big })).contains("KB"));
    let read = session.ok("variables_read", json!({ "board": space }));
    assert!(read["variables"].as_object().unwrap().is_empty(), "a refused import changes nothing");
}

#[test]
fn variables_duplicate_copies_with_every_mode_and_names_the_copy() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    session.ok("variables_import_css", json!({ "board": space, "css": TOKENS_CSS }));
    let copied = session.ok("variables_duplicate", json!({ "board": space, "names": ["surface"] }));
    assert_eq!(copied["notes"][0], "`surface` copied as `surface-copy`");
    let named = session.ok("variables_duplicate", json!({ "board": space, "names": ["$gap"], "to": "gap-wide" }));
    assert_eq!(named["notes"][0], "`gap` copied as `gap-wide`");
    let variables = session.ok("variables_read", json!({ "board": space }))["variables"].clone();
    assert_eq!(variables["surface-copy"]["values"], variables["surface"]["values"]);
    assert_eq!(variables["gap-wide"]["values"]["light"], 16.0);
    let missing = session.fail("variables_duplicate", json!({ "board": space, "names": ["nope"] }));
    assert!(missing.contains("no variable `$nope`"), "{missing}");
}

#[test]
fn the_web_kit_template_adds_components_variables_and_text_styles_to_a_design_space() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let found = session.ok("template_list", json!({ "search": "web ui kit" }))["result"].clone();
    assert_eq!(found[0]["template"], json!({ "system": "web_kit" }), "{found}");
    session.ok("template_apply", json!({ "template": { "system": "web_kit" }, "board": space }));
    let read = session.ok("variables_read", json!({ "board": space }));
    assert!(read["variables"]["color/primary"].is_object(), "{read}");
    assert!(read["text_styles"].as_array().unwrap().iter().any(|style| style["name"] == "heading/lg"));
    let tree = session.ok("design_read", json!({ "board": space, "depth": 1 }));
    let names: Vec<&str> = tree["nodes"].as_array().unwrap().iter().filter_map(|node| node["name"].as_str()).collect();
    assert!(names.contains(&"Web UI kit"), "{names:?}");
}
