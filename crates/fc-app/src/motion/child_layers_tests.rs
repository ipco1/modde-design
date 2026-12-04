//! The timeline's layer tree: a layer opens into its property groups whether or not it has keys and wherever it sits
//! (inside an auto layout, in a group, a pen path), and a key made on its rows animates it.

use super::tests::Harness;
use super::timeline::rows::{self, ROW_HEIGHT, Row};
use super::timeline::{self, columns::NAME_X, groups::PropertyGroup};
use eframe::egui::{self, Modifiers, PointerButton, Pos2, pos2};
use fc_core::command::PathCreate;
use fc_core::design_tree::{DesignApply, DesignCommand};
use fc_core::motion::composition::Property;
use fc_core::motion::{MotionApply, MotionCommand};
use fc_core::{Command, Id, PathPoint, V2, v2};
use serde_json::json;

/// The header's height: the first row starts this far under the time area's top.
const HEADER: f32 = 32.0;
/// A layer row's indent per tree level, and the chevron's offset inside the name column.
const INDENT: f32 = 16.0;
const CARET_OFFSET: f32 = 6.0;
/// The diamond column's x in a row of the layer list.
const DIAMOND_X: f32 = 48.0;

/// A card whose "Auto layout" frame holds two rectangles and a pen path, with no keys anywhere.
fn card_with_auto_layout(name: &str) -> (Harness, Id, Id) {
    let children = json!([
        { "type": "frame", "key": "flow", "name": "Auto layout", "x": 20, "y": 20, "width": 300, "height": 120,
          "layout": "horizontal", "gap": 8, "padding": 8, "fill": "#F4F4F5", "children": [
            { "type": "rect", "key": "first", "name": "Rectangle 1", "width": 60, "height": 40, "fill": "#2563EB" },
            { "type": "rect", "key": "second", "name": "Rectangle 2", "width": 60, "height": 40, "fill": "#E0533D" }
        ]}
    ]);
    let mut harness = Harness::with_children(name, children);
    let flow = harness.id("flow");
    let origin = harness.app.doc.item(flow).unwrap().transform.pos;
    let points = vec![PathPoint { p: origin, handle: V2::ZERO }, PathPoint { p: origin + v2(40.0, 30.0), handle: V2::ZERO }];
    let create = PathCreate { board: harness.space, points, closed: false, name: Some("Path 1".into()) };
    let path = harness.app.dispatch(Command::PathCreate(create)).unwrap().items[0];
    let card = harness.id("card");
    let into = json!([{ "op": "move", "node": path, "parent": card }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": harness.space, "ops": into })).unwrap();
    harness.app.dispatch(Command::Design(DesignCommand::Apply(apply))).unwrap();
    harness.app.commit_history();
    harness.frame(vec![]);
    harness.frame(vec![]);
    let second = harness.id("second");
    (harness, second, path)
}

fn rows_of(harness: &mut Harness) -> Vec<Row> {
    let composition = harness.composition().clone();
    rows::current_rows(&mut harness.app, &composition)
}

fn row_index(harness: &mut Harness, matches: impl Fn(&Row) -> bool) -> usize {
    rows_of(harness).iter().position(matches).expect("the row is listed")
}

fn row_y(harness: &Harness, index: usize) -> f32 {
    harness.app.motion_ui.timeline.area.0.top() + HEADER + (index as f32 + 0.5) * ROW_HEIGHT
}

/// A point `dx` right of the layer list's left edge, on row `index`.
fn list_point(harness: &Harness, dx: f32, index: usize) -> Pos2 {
    pos2(harness.app.motion_ui.timeline.area.0.left() - timeline::LIST_WIDTH + dx, row_y(harness, index))
}

fn click(harness: &mut Harness, at: Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.frame(vec![button(true)]);
    harness.frame(vec![button(false)]);
    harness.app.commit_history();
}

/// Clicks the chevron of `node`'s row, which sits `depth` levels in.
fn click_caret(harness: &mut Harness, node: Id, depth: usize) {
    let index = row_index(harness, |row| matches!(row, Row::Layer { node: n, .. } if *n == node));
    let caret = list_point(harness, NAME_X + depth as f32 * INDENT + CARET_OFFSET, index);
    click(harness, caret);
}

fn groups_of(harness: &mut Harness, node: Id) -> Vec<PropertyGroup> {
    rows_of(harness)
        .iter()
        .filter_map(|row| match row {
            Row::Group { node: n, group, .. } if *n == node => Some(*group),
            _ => None,
        })
        .collect()
}

#[test]
fn a_child_of_an_auto_layout_opens_into_its_property_groups_with_no_keys_at_all() {
    let (mut harness, second, _) = card_with_auto_layout("child-groups");
    assert!(harness.composition().layer(second).is_none(), "nothing animates the child yet");
    // The search keeps the child and the frame around it in the list, so the child's row is on screen.
    harness.app.motion_ui.timeline.search = "Rectangle 2".to_owned();
    harness.frame(vec![]);
    assert!(rows_of(&mut harness).iter().any(|row| matches!(row, Row::Layer { node, depth: 1, .. } if *node == second)));
    assert!(groups_of(&mut harness, second).is_empty(), "closed: no groups");

    click_caret(&mut harness, second, 1);
    assert_eq!(groups_of(&mut harness, second), PropertyGroup::ALL.to_vec(), "the same groups as a top-level layer");
}

#[test]
fn a_pen_path_opens_into_its_property_groups_with_no_keys_at_all() {
    let (mut harness, _, path) = card_with_auto_layout("path-groups");
    assert!(harness.composition().layer(path).is_none(), "a path drawn at 0 s has no layer yet");
    click_caret(&mut harness, path, 0);
    assert_eq!(groups_of(&mut harness, path), PropertyGroup::ALL.to_vec());
    assert!(groups_of(&mut harness, path).contains(&PropertyGroup::Path), "the trim path group is there");
}

#[test]
fn a_key_made_on_a_childs_position_row_animates_it_and_the_viewer_draws_the_offset() {
    let (mut harness, second, _) = card_with_auto_layout("child-key");
    harness.app.motion_ui.timeline.search = "Rectangle 2".to_owned();
    harness.frame(vec![]);
    click_caret(&mut harness, second, 1);
    harness.app.motion_ui.timeline.groups.insert((second, PropertyGroup::Transform), true);
    harness.frame(vec![]);
    let position = row_index(&mut harness, |row| {
        matches!(row, Row::Property { node, property: Property::X, .. } if *node == second)
    });
    let diamond = list_point(&harness, DIAMOND_X, position);
    click(&mut harness, diamond);
    let layer = harness.composition().layer(second).expect("the key made the layer");
    assert_eq!(layer.track(Property::X).map(|track| track.keys.len()), Some(1));

    // The child moves 40 px right by 1 s: the posed board shows it 40 px from where the layout put it.
    let rest = harness.app.doc.item(second).unwrap().transform.pos;
    let ops = json!([{ "op": "keys_set", "nodes": [second], "property": "x", "keys": [
        { "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 40 }] }]);
    let apply: MotionApply = serde_json::from_value(json!({ "board": harness.space, "ops": ops })).unwrap();
    harness.app.dispatch(Command::Motion(MotionCommand::Apply(apply))).unwrap();
    harness.app.commit_history();
    super::seek(&mut harness.app, 1_000.0);
    harness.frame(vec![]);
    harness.frame(vec![]);
    let posed = harness.app.motion_ui.posed.doc.item(second).unwrap().transform.pos;
    assert_eq!(posed, rest + v2(40.0, 0.0));
}
