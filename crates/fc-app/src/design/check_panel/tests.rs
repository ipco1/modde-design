use super::*;
use crate::design::canvas_tests::Harness;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
use fc_core::design_tree::{DesignApply, DesignCommand};
use fc_core::{Command, Id};
use serde_json::json;
use std::collections::BTreeMap;

/// A white frame with a squeezed text, a rect past the edge, two overlapping rects and a pale text.
fn build_problem_board(harness: &mut Harness) -> BTreeMap<String, Id> {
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
    let apply: DesignApply = serde_json::from_value(json!({ "board": harness.app.current, "ops": ops })).unwrap();
    harness.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap().names
}

fn refreshed(harness: &mut Harness) {
    let ctx = harness.ctx.clone();
    refresh(&mut harness.app, &ctx);
}

#[test]
fn the_list_has_the_problems_design_check_finds_with_contrast_first() {
    let mut harness = Harness::new("check-list");
    let names = build_problem_board(&mut harness);
    refreshed(&mut harness);
    let state = &harness.app.design_ui.check;
    let expected = check::problems(&harness.app.doc, None);
    assert_eq!(state.total, expected.len());
    assert_eq!(state.rows.len(), expected.len());
    assert_eq!(state.rows[0].kind, ProblemKind::LowContrast);
    assert_eq!(state.rows[0].node, names["pale"]);
    assert!(state.rows[0].message.contains("needs 4.5:1"), "{}", state.rows[0].message);
    let kinds: Vec<ProblemKind> = state.rows.iter().map(|row| row.kind).collect();
    for kind in [ProblemKind::TextOverflow, ProblemKind::Clipped, ProblemKind::Overlap] {
        assert!(kinds.contains(&kind), "{kinds:?}");
    }
    assert!(kinds.windows(2).all(|pair| rank(pair[0]) <= rank(pair[1])), "sorted by kind: {kinds:?}");
    assert_eq!(state.count(harness.app.current, harness.app.doc_revision), Some(expected.len()));
}

#[test]
fn the_list_follows_the_board_and_the_selection_scope_lists_only_the_selected_layers() {
    let mut harness = Harness::new("check-scope");
    let names = build_problem_board(&mut harness);
    refreshed(&mut harness);
    let page_total = harness.app.design_ui.check.total;
    harness.app.design_ui.check.scope = CheckScope::Selection;
    harness.app.sel.set(names["pale"]);
    refreshed(&mut harness);
    let rows = &harness.app.design_ui.check.rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].node, names["pale"]);
    assert!(page_total > 1);
    // Fixing the colour changes the board: the list is worked out again.
    harness.app.design_ui.check.scope = CheckScope::Page;
    let fix: DesignApply = serde_json::from_value(
        json!({ "board": harness.app.current, "ops": [{ "op": "update", "node": names["pale"], "color": "#000000" }] }),
    )
    .unwrap();
    harness.app.dispatch(Command::Design(DesignCommand::Apply(fix))).unwrap();
    assert_eq!(harness.app.design_ui.check.count(harness.app.current, harness.app.doc_revision), None, "stale");
    refreshed(&mut harness);
    assert_eq!(harness.app.design_ui.check.total, page_total - 1);
}

#[test]
fn a_font_that_is_not_here_is_reported_once_its_worker_has_looked() {
    let mut harness = Harness::new("check-fonts");
    let ops = json!([{ "op": "insert", "node": { "type": "text", "key": "label", "text": "Hi",
        "font_family": "Nonexistent Family Xyz" } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": harness.app.current, "ops": ops })).unwrap();
    let label = harness.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap().names["label"];
    refreshed(&mut harness);
    let handle = harness.app.design_ui.check.fonts.take().expect("a worker looks for the family first");
    assert!(harness.app.design_ui.check.key.is_none(), "no list until the worker is done");
    handle.join().unwrap();
    refreshed(&mut harness);
    let rows = &harness.app.design_ui.check.rows;
    assert!(rows.iter().any(|row| row.node == label && row.kind == ProblemKind::MissingFont), "{rows:?}");
    assert!(harness.app.design_ui.check.fonts.is_none(), "the family is not looked up again");
}

#[test]
fn families_already_tried_are_not_handed_to_a_worker_again_and_a_run_is_capped() {
    let mut wanted = Wanted::new();
    for number in 0..MAX_FAMILIES_PER_RUN + 8 {
        fc_fonts::usage::want(&mut wanted, &format!("Family {number}"), Style::upright(400));
    }
    let tried: HashSet<String> = ["family 0".to_owned()].into();
    let jobs = untried_jobs(&tried, wanted, &[]);
    assert_eq!(jobs.len(), MAX_FAMILIES_PER_RUN);
    assert!(jobs.iter().all(|job| job.family != "Family 0"));
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
}

#[test]
fn a_click_on_a_row_selects_its_layer() {
    let mut harness = Harness::new("check-click");
    let names = build_problem_board(&mut harness);
    let ctx = egui::Context::default();
    let frame = |harness: &mut Harness, events: Vec<Event>| {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(240.0, 600.0));
        let mut output = ctx.run_ui(RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ui| {
            show(&mut harness.app, ui);
        });
        output.textures_delta.clear(); // no renderer in tests
    };
    frame(&mut harness, Vec::new());
    frame(&mut harness, Vec::new());
    assert!(harness.app.sel.items.is_empty());
    // Under the scope bar the first row is the low contrast one: press down the rows until the selection changes.
    let mut y = 60.0;
    while harness.app.sel.items.is_empty() && y < 400.0 {
        let pos = Pos2::new(120.0, y);
        frame(&mut harness, vec![Event::PointerMoved(pos)]);
        frame(&mut harness, vec![press(pos, true)]);
        frame(&mut harness, vec![press(pos, false)]);
        y += 8.0;
    }
    assert_eq!(harness.app.sel.items, vec![names["pale"]]);
}
