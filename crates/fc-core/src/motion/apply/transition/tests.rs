//! The rules of `variant_transition`: keys come from the variants' own values, each variant goes to its own
//! targets, the last frame of each step is that variant, bound fills stay bound, and what can't animate is said.

use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::math::V2;
use crate::model::{Document, Id};
use crate::motion::evaluate::frame_at;
use crate::motion::read::{self, TimelineRead};
use crate::motion::{MotionApply, MotionCommand};
use crate::variables::{VariablesCommand, VariablesSet};
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

fn button(kind: &str, state: &str, fill: &str, padding: Value) -> Value {
    json!({ "type": "component", "variant": { "type": kind, "state": state }, "layout": "horizontal", "gap": 6,
        "padding": padding, "radius": 8, "fill": fill, "children": [
            { "type": "frame", "key": "icon", "name": "Icon", "width": 16, "height": 16, "fill": "$on-ink" },
            { "type": "text", "key": "label", "text": "Button", "color": "$on-ink" }] })
}

/// A `Button` set (primary and secondary × default, hover, pressed; pressed sits 2 px lower inside) and a bar with
/// an instance of the primary default.
fn system() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("System");
    let set: VariablesSet = serde_json::from_value(json!({ "board": board, "variables": [
        { "name": "ink", "value": "#0C0A09" }, { "name": "ink-hover", "value": "#3F3B37" },
        { "name": "ink-pressed", "value": "#262626" }, { "name": "on-ink", "value": "#FAFAF9" },
        { "name": "surface", "value": "#FFFFFF" }, { "name": "muted", "value": "#F4F4F2" },
        { "name": "border", "value": "#E7E5E4" }] }))
    .unwrap();
    command::apply(&mut ws, &Command::Variables(VariablesCommand::Set(set)), &stamp()).unwrap();
    let rest = json!([8, 12]);
    let pressed = json!([10, 12, 6, 12]);
    let ops = json!([
        { "op": "insert", "node": { "type": "component_set", "key": "button", "name": "Button", "children": [
            button("primary", "default", "$ink", rest.clone()), button("primary", "hover", "$ink-hover", rest.clone()),
            button("primary", "pressed", "$ink-pressed", pressed.clone()),
            button("secondary", "default", "$surface", rest.clone()), button("secondary", "hover", "$muted", rest),
            button("secondary", "pressed", "$border", pressed)] } },
        { "op": "insert", "node": { "type": "frame", "key": "bar", "name": "Bar", "y": 300, "width": 400,
          "height": 60, "layout": "horizontal", "padding": 12, "fill": "#FFFFFF", "children": [
            { "type": "instance", "key": "new", "component": "@button" }] } }
    ]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    (ws, board, outcome.names)
}

fn motion(ws: &mut Workspace, board: BoardId, ops: Value) -> Result<Outcome, String> {
    let apply: MotionApply = serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    command::apply(ws, &Command::Motion(MotionCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

fn press() -> Value {
    json!([{ "op": "variant_transition", "component": "Button", "from": { "state": "default" }, "steps": [
        { "to": { "state": "hover" }, "duration_ms": 150 },
        { "to": { "state": "pressed" }, "duration_ms": 100, "easing": "ease_in_out" }] }])
}

fn doc(ws: &Workspace, board: BoardId) -> &Document {
    &ws.board(board).unwrap().doc
}

/// The main whose variant is `type`, `state`.
fn variant(doc: &Document, kind: &str, state: &str) -> Id {
    let name = format!("state={state}, type={kind}");
    doc.items.iter().find(|item| item.name == name).map(|item| item.id).unwrap()
}

/// What a frame looks like from its top-left corner: each node's centre from the corner, size and fill, in tree
/// order.
fn look(doc: &Document, root: Id) -> Vec<(String, V2, V2, crate::model::Rgba)> {
    let tree = crate::components::Tree::of(doc);
    let root_item = doc.item(root).unwrap();
    let corner = root_item.transform.pos - root_item.transform.size * 0.5;
    std::iter::once(root)
        .chain(tree.descendants(root))
        .map(|id| {
            let item = doc.item(id).unwrap();
            // The root's name is the variant's own; what matters is how it looks.
            let name = if id == root { String::new() } else { crate::components::key_of(item).to_owned() };
            (name, item.transform.pos - corner, item.transform.size, item.style.fill)
        })
        .collect()
}

#[test]
fn each_default_variant_goes_to_its_own_hover_and_pressed_and_lands_on_them() {
    let (mut ws, board, _) = system();
    let outcome = motion(&mut ws, board, press()).unwrap();
    let doc = doc(&ws, board);
    for kind in ["primary", "secondary"] {
        let start = variant(doc, kind, "default");
        let composition = doc.timeline.composition(start).unwrap();
        assert_eq!(composition.name, "default → hover → pressed");
        assert_eq!(composition.duration_ms, 250.0);
        let at_hover = frame_at(doc, start, 150.0).unwrap();
        assert_eq!(look(&at_hover, start), look(doc, variant(doc, kind, "hover")), "{kind} at 150 ms is its hover");
        let at_pressed = frame_at(doc, start, 250.0).unwrap();
        assert_eq!(look(&at_pressed, start), look(doc, variant(doc, kind, "pressed")), "{kind} at 250 ms is pressed");
    }
    assert_eq!(outcome.notes, Vec::<String>::new(), "fill and positions are all that differ");
}

#[test]
fn the_keys_are_relative_and_bound_fills_stay_bound() {
    let (mut ws, board, _) = system();
    motion(&mut ws, board, press()).unwrap();
    let doc = doc(&ws, board);
    let start = variant(doc, "primary", "default");
    let read = TimelineRead { board, composition: Some(crate::design_tree::NodeRef::Id(start)), ..Default::default() };
    let view = read::timeline(doc, &read).unwrap();
    let layers = &view.compositions[0].layers;
    let fill = serde_json::to_value(&layers[0].tracks[0].keys).unwrap();
    let expected = json!([{ "time_ms": 0.0, "value": "$ink", "easing": "ease_out" },
        { "time_ms": 150.0, "value": "$ink-hover", "easing": "ease_in_out" },
        { "time_ms": 250.0, "value": "$ink-pressed" }]);
    assert_eq!(fill, expected);
    // The padding moves the icon and the label 2 px down; the root doesn't move, so they key it themselves.
    let moved: Vec<(&str, Vec<f32>)> = layers[1..]
        .iter()
        .map(|layer| {
            let track = layer.tracks.iter().find(|track| track.property == crate::motion::Property::Y).unwrap();
            let number = |key: &crate::motion::apply::KeyInput| serde_json::to_value(&key.value).unwrap().as_f64();
            let values = track.keys.iter().map(|key| number(key).unwrap() as f32);
            (layer.name.as_str(), values.collect())
        })
        .collect();
    assert_eq!(moved, [("Icon", vec![0.0, 0.0, 2.0]), ("Button", vec![0.0, 0.0, 2.0])]);
}

#[test]
fn an_instance_plays_the_transition_and_shows_the_hover_fill() {
    let (mut ws, board, names) = system();
    motion(&mut ws, board, press()).unwrap();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@bar", "duration_ms": 300 }])).unwrap();
    let posed = frame_at(doc(&ws, board), names["bar"], 150.0).unwrap();
    assert_eq!(crate::design_tree::hex(posed.item(names["new"]).unwrap().style.fill), "#3F3B37");
}

#[test]
fn a_delay_holds_the_variant_before_the_step() {
    let (mut ws, board, _) = system();
    let ops = json!([{ "op": "variant_transition", "component": "Button",
        "from": { "state": "default", "type": "primary" },
        "steps": [{ "to": { "state": "hover" }, "duration_ms": 100 },
                  { "to": { "state": "pressed" }, "duration_ms": 100, "delay_ms": 200 }] }]);
    motion(&mut ws, board, ops).unwrap();
    let doc = doc(&ws, board);
    let start = variant(doc, "primary", "default");
    assert_eq!(doc.timeline.composition(start).unwrap().duration_ms, 400.0);
    let waiting = frame_at(doc, start, 250.0).unwrap();
    assert_eq!(look(&waiting, start), look(doc, variant(doc, "primary", "hover")), "still the hover during the delay");
    assert!(doc.timeline.composition(variant(doc, "secondary", "default")).is_none(), "`from` picked one variant");
}

#[test]
fn what_no_property_animates_is_noted_and_stays() {
    let (mut ws, board, _) = system();
    let hover = variant(doc(&ws, board), "primary", "hover");
    let edit = json!([{ "op": "update", "node": hover, "stroke": "#FF0000" }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": edit })).unwrap();
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    let ops = json!([{ "op": "variant_transition", "component": "Button",
        "from": { "state": "default", "type": "primary" },
        "steps": [{ "to": { "state": "hover" } }] }]);
    let outcome = motion(&mut ws, board, ops).unwrap();
    assert_eq!(outcome.notes.len(), 1, "{:?}", outcome.notes);
    assert!(outcome.notes[0].contains("stroke differs"), "{}", outcome.notes[0]);
    let start = variant(doc(&ws, board), "primary", "default");
    assert_eq!(doc(&ws, board).timeline.composition(start).unwrap().duration_ms, 300.0, "the default step length");
}

#[test]
fn a_variant_the_set_lacks_is_refused_with_the_variants_it_has() {
    let (mut ws, board, _) = system();
    let ops = json!([{ "op": "variant_transition", "component": "Button", "from": { "state": "default" },
        "steps": [{ "to": { "state": "disabled" } }] }]);
    let error = motion(&mut ws, board, ops).unwrap_err();
    assert!(error.contains("no variant state=disabled, type=primary"), "{error}");
    assert!(error.contains("state=hover, type=secondary"), "{error}");
    assert!(doc(&ws, board).timeline.compositions.is_empty(), "nothing changed");
}

#[test]
fn a_step_to_the_variant_it_is_in_is_refused() {
    let (mut ws, board, _) = system();
    let ops = json!([{ "op": "variant_transition", "component": "Button", "from": { "state": "hover" },
        "steps": [{ "to": { "state": "hover" } }] }]);
    let error = motion(&mut ws, board, ops).unwrap_err();
    assert!(error.contains("already in"), "{error}");
}

#[test]
fn a_main_s_composition_names_the_start_without_component() {
    let (mut ws, board, _) = system();
    let start = variant(doc(&ws, board), "secondary", "default");
    let ops = json!([{ "op": "composition_create", "frame": start, "name": "Press", "duration_ms": 1000 },
        { "op": "variant_transition", "steps": [{ "to": { "state": "pressed" }, "duration_ms": 120 }] }]);
    motion(&mut ws, board, ops).unwrap();
    let doc = doc(&ws, board);
    let composition = doc.timeline.composition(start).unwrap();
    let kept = (composition.name.as_str(), composition.duration_ms);
    assert_eq!(kept, ("Press", 1000.0), "an existing one keeps its length");
    let posed = frame_at(doc, start, 120.0).unwrap();
    assert_eq!(look(&posed, start), look(doc, variant(doc, "secondary", "pressed")));
}

#[test]
fn a_transition_named_by_its_composition_goes_into_a_mains_second_composition() {
    let (mut ws, board, _) = system();
    let start = variant(doc(&ws, board), "primary", "default");
    let ops = json!([
        { "op": "composition_create", "frame": start, "name": "Idle", "duration_ms": 500 },
        { "op": "composition_create", "frame": start, "name": "Press", "duration_ms": 1000 },
        { "op": "variant_transition", "composition": "Idle", "steps": [{ "to": { "state": "hover" } }] },
        { "op": "variant_transition", "composition": "Press", "steps": [
            { "to": { "state": "pressed" }, "duration_ms": 120 }] }]);
    motion(&mut ws, board, ops).unwrap();
    let doc = doc(&ws, board);
    let press = doc.timeline.compositions.iter().find(|composition| composition.name == "Press").unwrap();
    assert_ne!(press.id(), start, "Press is the frame's second composition");
    let posed = frame_at(doc, press.id(), 120.0).unwrap();
    assert_eq!(look(&posed, start), look(doc, variant(doc, "primary", "pressed")), "Press lands on pressed");
    let idle = doc.timeline.composition(start).unwrap();
    assert_eq!(idle.name, "Idle", "the default stays the default");
    let at_end = frame_at(doc, start, 300.0).unwrap();
    assert_eq!(look(&at_end, start), look(doc, variant(doc, "primary", "hover")), "Idle went to hover, not pressed");
}

#[test]
fn a_named_transition_on_a_component_finds_or_adds_the_composition_of_that_name() {
    let (mut ws, board, _) = system();
    let start = variant(doc(&ws, board), "primary", "default");
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": start, "name": "Idle" }])).unwrap();
    let ops = json!([{ "op": "variant_transition", "component": "Button", "from": { "state": "default" },
        "name": "Hover in", "steps": [{ "to": { "state": "hover" }, "duration_ms": 150 }] }]);
    motion(&mut ws, board, ops.clone()).unwrap();
    motion(&mut ws, board, ops).unwrap();
    let doc = doc(&ws, board);
    let names: Vec<&str> = doc.timeline.compositions_of(start).map(|composition| composition.name.as_str()).collect();
    assert_eq!(names, ["Idle", "Hover in"], "a second composition, found again by its name the second time");
    assert!(doc.timeline.composition(start).unwrap().layers.is_empty(), "the default Idle keeps no keys");
    let secondary = variant(doc, "secondary", "default");
    let names: Vec<&str> = doc.timeline.compositions_of(secondary).map(|composition| composition.name.as_str()).collect();
    assert_eq!(names, ["Hover in"], "a main without a composition gets one of that name");
}
