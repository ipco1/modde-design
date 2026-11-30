//! Fonts over MCP: `font_search` (project, installed, Google Fonts), `project_font_embed`, and naming a family in
//! `design_apply` (download, copy into the project, report). Tests that download are `#[ignore]`: run them by hand
//! with `cargo test -p fc-mcp --test font_tools -- --ignored`.

mod common;

use common::Session;
use serde_json::{Value, json};

fn design_space(session: &mut Session) -> u64 {
    let project = session.project();
    let created = session.ok("board_create", json!({ "parent": project, "name": "Screens", "kind": "Design" }));
    created["boards"][0].as_u64().unwrap()
}

fn families(found: &Value) -> Vec<(String, String)> {
    let list = found["families"].as_array().cloned().unwrap_or_default();
    list.iter()
        .map(|family| (family["family"].as_str().unwrap().to_owned(), family["section"].as_str().unwrap().to_owned()))
        .collect()
}

#[test]
fn font_search_finds_google_fonts_offline_with_category_and_licence() {
    let mut session = Session::new();
    let found = session.ok("font_search", json!({ "query": "playfair display", "section": "google_fonts" }));
    let playfair = &found["families"][0];
    assert_eq!(playfair["family"], "Playfair Display", "{found}");
    assert_eq!(playfair["category"], "serif");
    assert_eq!(playfair["licence"], "ofl");
    assert!(playfair["styles"].as_array().unwrap().len() >= 12, "{playfair}");
    assert!(found["google_fonts_families"].as_u64().unwrap() >= 1_900);
}

#[test]
fn font_search_lists_the_projects_fonts_first_and_filters_by_category() {
    let mut session = Session::new();
    let board = session.project();
    let source = json!({ "type": "library", "provider": "google_fonts" });
    session.ok("project_font_create", json!({ "project": board, "family": "Lora", "source": source }));
    let found = session.ok("font_search", json!({ "query": "lora", "board": board, "limit": 5 }));
    assert_eq!(families(&found)[0], ("Lora".to_owned(), "project".to_owned()), "{found}");
    assert_eq!(found["families"][0]["on_google_fonts"], true);
    assert_eq!(found["families"][0]["travels_with_project"], false, "no files copied yet");
    let mono = session.ok("font_search", json!({ "category": "mono", "section": "google_fonts", "limit": 50 }));
    let list = mono["families"].as_array().unwrap();
    assert!(!list.is_empty() && list.iter().all(|family| family["category"] == "mono"), "{mono}");
    assert!(session.fail("font_search", json!({ "category": "gothic" })).contains("gothic"));
}

#[test]
fn project_font_embed_refuses_unknown_families_and_boards_and_copies_nothing() {
    let mut session = Session::new();
    let board = session.project();
    let error = session.fail("project_font_embed", json!({ "board": board, "family": "No Such Family 77" }));
    assert!(error.contains("isn't a Google Fonts family"), "{error}");
    session.fail("project_font_embed", json!({ "board": board, "family": "  " }));
    session.fail("project_font_embed", json!({ "board": 999_999, "family": "Lora" }));
    let assets = session.root().join("assets");
    let copied = std::fs::read_dir(&assets).map(|files| files.count()).unwrap_or(0);
    assert_eq!(copied, 0);
}

#[test]
fn naming_a_family_nobody_has_reports_it_missing_and_design_check_says_so() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let node = json!({ "type": "text", "name": "Title", "text": "Hollow Manor", "font_family": "No Such Family 78" });
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "insert", "node": node }] }));
    assert_eq!(applied["fonts"]["missing"][0]["family"], "No Such Family 78", "{applied}");
    let checked = session.ok("design_check", json!({ "board": space }));
    let kinds: Vec<&str> = checked["problems"].as_array().unwrap().iter().filter_map(|p| p["kind"].as_str()).collect();
    assert!(kinds.contains(&"missing_font"), "{checked}");
}

#[test]
fn a_bundled_family_needs_no_font_work() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let node = json!({ "type": "text", "name": "Title", "text": "Hollow Manor", "font_family": "Geist" });
    let applied = session.ok("design_apply", json!({ "board": space, "ops": [{ "op": "insert", "node": node }] }));
    assert!(applied.get("fonts").is_none(), "{applied}");
}

/// The screen of the DA10 scenario, smaller: a Google family and a bundled one.
fn playfair_screen(board: u64) -> Value {
    json!({ "board": board, "ops": [{ "op": "insert", "node": {
        "type": "frame", "name": "Card", "width": 480, "layout": "vertical", "padding": 32, "gap": 12,
        "fill": "#F3EBDD", "children": [
            { "type": "text", "name": "Title", "text": "Night tours", "font_family": "Playfair Display",
              "font_weight": 700, "font_size": 40, "color": "#2B1D3A" },
            { "type": "text", "name": "Body", "text": "Candlelit walks", "font_family": "Playfair Display",
              "font_weight": 400, "font_size": 18, "color": "#2B1D3A" }
        ] } }] })
}

#[test]
#[ignore = "network: downloads Playfair Display from Google Fonts"]
fn a_google_family_named_in_design_apply_travels_with_the_project() {
    let mut session = Session::new();
    let space = design_space(&mut session);
    let applied = session.ok("design_apply", playfair_screen(space));
    let carried = &applied["fonts"]["carried"][0];
    assert_eq!(carried["family"], "Playfair Display", "{applied}");
    let view = session.ok("board_read", json!({ "board": space }));
    let faces = view["project"]["fonts"][0]["faces"].as_array().unwrap().clone();
    assert_eq!(faces.len(), 2, "{view}");
    for face in &faces {
        assert!(session.root().join("assets").join(face["asset"].as_str().unwrap()).is_file());
    }
    let checked = session.ok("design_check", json!({ "board": space }));
    assert_eq!(checked["problem_count"], 0, "{checked}");
    // Naming it again copies nothing new.
    let again = session.ok("design_apply", playfair_screen(space));
    assert!(again.get("fonts").is_none(), "{again}");
}
