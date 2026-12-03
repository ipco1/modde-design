//! The template and guide tools (`template_*`, `guide_*`), called over MCP with the result checked in the saved
//! workspace. Their rules are tested in fc-core (`templates/tests.rs`, `kinds/guide.rs`).

mod common;

use common::Session;
use fc_core::ItemKind;
use serde_json::json;

fn child(session: &mut Session, parent: u64, name: &str) -> u64 {
    session.ok("board_create", json!({ "parent": parent, "name": name }))["boards"][0].as_u64().unwrap()
}

#[test]
fn template_list_and_read_show_the_system_library() {
    let mut session = Session::new();
    let all = session.ok("template_list", json!({}))["result"].clone();
    let names: Vec<&str> = all.as_array().unwrap().iter().map(|found| found["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"Mood board"), "{names:?}");
    let guides = session.ok("template_list", json!({ "category": "guides" }))["result"].clone();
    assert_eq!(guides[0]["template"], json!({ "system": "three_act_story" }));
    let found = session.ok("template_list", json!({ "search": "storyboard" }))["result"].clone();
    let storyboard = json!({ "system": "storyboard" });
    assert!(found.as_array().unwrap().iter().any(|template| template["template"] == storyboard), "{found}");
    assert!(session.ok("template_list", json!({}))["result"].as_array().unwrap().len() >= 20, "the catalogue grew");

    let read = session.ok("template_read", json!({ "template": { "system": "three_act_story" } }));
    let steps = &read["boards"][0]["guides"][0]["steps"];
    assert_eq!(steps.as_array().unwrap().len(), 5);
    assert!(steps[0]["back"]["why"].as_str().unwrap().len() > 10);
    assert!(session.fail("template_read", json!({ "template": { "user": 999 } })).contains("does not exist"));
}

#[test]
fn template_suggest_offers_templates_from_the_boards_name_and_your_own() {
    let mut session = Session::new();
    let project = session.project();
    let board = child(&mut session, project, "Teaser storyboard");
    let suggested = session.ok("template_suggest", json!({ "board": board }))["result"].clone();
    assert_eq!(suggested[0]["template"], json!({ "system": "storyboard" }), "{suggested}");
    assert!(suggested.as_array().unwrap().len() <= 4);

    let saved = session.ok("template_save", json!({ "board": project, "name": "Lighthouse kit" }));
    let own = saved["templates"][0].as_u64().unwrap();
    let plain = child(&mut session, project, "Untitled");
    let suggested = session.ok("template_suggest", json!({ "board": plain }))["result"].clone();
    assert_eq!(suggested[0]["template"], json!({ "user": own }), "{suggested}");
    assert!(session.fail("template_suggest", json!({ "board": 9999 })).contains("does not exist"));
}

#[test]
fn template_apply_fills_a_board_with_or_without_sample_content() {
    let mut session = Session::new();
    let project = session.project();
    let full = child(&mut session, project, "Full");
    let bare = child(&mut session, project, "Bare");
    let applied = session.ok("template_apply", json!({ "template": { "system": "mood_board" }, "board": full }));
    let without = session.ok(
        "template_apply",
        json!({ "template": { "system": "mood_board" }, "board": bare, "keeps_sample": false }),
    );
    let full_count = applied["items"].as_array().unwrap().len();
    let bare_count = without["items"].as_array().unwrap().len();
    assert_eq!(session.item_count(full), full_count);
    assert!(bare_count < full_count, "{bare_count} < {full_count}");
    assert_eq!(applied["colors"].as_array().unwrap().len(), 4, "the palette joined the project");
}

#[test]
fn a_saved_template_applies_to_a_new_project_with_its_sub_boards_and_can_be_renamed_and_deleted() {
    let mut session = Session::new();
    let project = session.project();
    let cellar = child(&mut session, project, "Cellar");
    session.create(cellar, json!({ "Note": { "text": "jars" } }));
    let save = json!({ "board": project, "name": "Manor kit", "category": "storyboards" });
    let saved = session.ok("template_save", save);
    let template = saved["templates"][0].as_u64().unwrap();
    let mine = session.ok("template_list", json!({ "origin": "user" }))["result"].clone();
    assert_eq!(mine[0]["name"], "Manor kit");
    assert_eq!(mine[0]["boards"], 2);

    let other = session.ok("project_create", json!({ "name": "Lighthouse" }))["boards"][0].as_u64().unwrap();
    let applied = session.ok("template_apply", json!({ "template": { "user": template }, "board": other }));
    let copy = applied["boards"][0].as_u64().unwrap();
    assert_eq!(session.item_count(copy), 1, "the cellar's note came along");
    assert_ne!(copy, cellar);

    session.ok("template_update", json!({ "template": template, "name": "Haunted kit" }));
    let mine = session.ok("template_list", json!({ "origin": "user" }))["result"].clone();
    assert_eq!(mine[0]["name"], "Haunted kit");
    session.ok("template_delete", json!({ "template": template }));
    assert!(session.ok("template_list", json!({ "origin": "user" }))["result"].as_array().unwrap().is_empty());
    assert!(session.fail("template_delete", json!({ "template": template })).contains("does not exist"));
}

#[test]
fn template_suggestions_set_turns_the_suggestions_off() {
    let mut session = Session::new();
    session.project();
    session.ok("template_suggestions_set", json!({ "is_on": false }));
    let ws = fc_core::project::load(session.root()).unwrap().unwrap();
    assert!(!ws.templates.suggests_templates);
}

#[test]
fn guide_tools_create_steps_track_progress_and_flip_them() {
    let mut session = Session::new();
    let project = session.project();
    let steps = json!([
        { "front": { "title": "Hook" }, "back": { "why": "First seconds decide." } },
        { "front": { "title": "Payoff" } }
    ]);
    let created = session.ok("guide_create", json!({ "board": project, "name": "Teaser", "steps": steps }));
    let items: Vec<u64> = created["items"].as_array().unwrap().iter().map(|id| id.as_u64().unwrap()).collect();
    assert_eq!(items.len(), 2);

    session.ok("guide_step_update", json!({ "board": project, "item": items[0], "is_done": true, "content": "Fog." }));
    let added = session.ok("guide_step_add", json!({ "board": project, "item": items[0] }));
    let added = added["items"][0].as_u64().unwrap();
    let read = session.ok("guide_read", json!({ "board": project }));
    let guide = &read["result"][0];
    assert_eq!(guide["name"], "Teaser");
    assert_eq!(guide["progress"], json!({ "done": 1, "total": 3 }));
    assert_eq!(guide["current_step"], 2);
    assert_eq!(guide["steps"][1]["item"], added, "the added step comes right after the first");
    assert_eq!(guide["steps"][0]["front"]["content"], "Fog.");

    let guide_id = guide["guide"].as_u64().unwrap();
    session.ok("guide_flip_all", json!({ "board": project, "guide": guide_id, "is_flipped": true }));
    let ItemKind::GuideStep(step) = session.item(project, items[1]).kind else { panic!("a guide step") };
    assert!(step.is_flipped);
    let error = session.fail("guide_flip_all", json!({ "board": project, "guide": 999, "is_flipped": true }));
    assert!(error.contains("no steps"), "{error}");
}

#[test]
fn guide_steps_can_also_be_created_with_item_create() {
    let mut session = Session::new();
    let project = session.project();
    let step = json!({ "GuideStep": { "guide": 7, "guide_name": "Mine", "number": 1, "front": { "title": "One" } } });
    let item = session.create(project, step);
    let ItemKind::GuideStep(step) = session.item(project, item).kind else { panic!("a guide step") };
    assert_eq!(step.front.title, "One");
}
