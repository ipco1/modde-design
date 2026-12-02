//! Several compositions per frame (MO1.3) and precompose (MO8.12.2): MOA8's rules. A frame holds named
//! compositions with their own layers; its first is its default; a composition is named by its name, its frame or
//! both; duplicating copies keys; precomposed nodes move into a frame of their own with their tracks, and every
//! composition of the frame they left plays as before.

use super::composition::{Composition, KeyValue};
use super::evaluate::frame_at;
use super::read::{self, TimelineRead};
use super::tests::{doc, motion, stamp};
use crate::command::{self, Command};
use crate::components;
use crate::design_tree::{DesignApply, DesignCommand, find};
use crate::model::{Document, Id};
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};

/// A 240 × 64 button: an icon square and a label in a centred row, laid out by auto layout.
fn button() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Button");
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "name": "Button", "x": 0, "y": 0, "width": 240,
        "height": 64, "fill": "#2563EB", "layout": "horizontal", "align": "center", "justify": "center", "gap": 10,
        "children": [
            { "type": "rect", "name": "Icon", "width": 24, "height": 24, "fill": "#FFFFFF" },
            { "type": "text", "name": "Label", "text": "Trick or treat", "font_size": 20, "color": "#FFFFFF" }
        ] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    (ws, board)
}

/// Intro (the icon and label rise in), Hover (the label grows) and Outro (both fade out), on the same frame.
fn three_animations() -> Value {
    json!([
        { "op": "composition_create", "frame": "Button", "name": "Intro", "duration_ms": 600 },
        { "op": "animate", "nodes": ["Button/*"], "style": ["fade_in", "slide_in"], "distance": 12,
          "duration_ms": 400, "stagger_ms": 100 },
        { "op": "composition_create", "frame": "Button", "name": "Hover", "duration_ms": 200 },
        { "op": "keys_set", "nodes": ["Button/Label"], "property": "scale", "keys": [
            { "time_ms": 0, "value": 1 }, { "time_ms": 200, "value": 1.1 }] },
        { "op": "composition_create", "frame": "Button", "name": "Outro", "duration_ms": 400 },
        { "op": "animate", "nodes": ["Button/*"], "style": "fade_out", "duration_ms": 300 }
    ])
}

fn id(doc: &Document, path: &str) -> Id {
    let found = find::by_path(doc, path, None);
    assert_eq!(found.len(), 1, "{path}: {found:?}");
    found[0]
}

fn named<'a>(doc: &'a Document, name: &str) -> &'a Composition {
    doc.timeline.compositions.iter().find(|composition| composition.name == name).unwrap()
}

/// Each drawn node's place, size, opacity and visibility at `time_ms` in `composition`, with a node inside an
/// instance reported as the main's node it mirrors, so a frame before and after precompose can be compared.
fn look(doc: &Document, composition: Id, time_ms: f32) -> Vec<(Id, [i32; 4], i32, bool)> {
    let posed = frame_at(doc, composition, time_ms).unwrap();
    let frame = doc.timeline.composition_by_id(composition).unwrap().frame;
    let mut drawn: Vec<_> = crate::design_tree::subtree(&posed, frame)
        .into_iter()
        .filter_map(|node| posed.item(node))
        .filter(|item| !matches!(item.kind, crate::model::ItemKind::Frame(_)) || item.id == frame)
        .map(|item| {
            let source = match components::role(item) {
                Some(components::ComponentRole::Part(part)) => part.source,
                _ => item.id,
            };
            let bounds = item.transform.aabb();
            let corners = [bounds.min.x, bounds.min.y, bounds.max.x, bounds.max.y].map(|value| (value * 10.0).round() as i32);
            (source, corners, (item.transform.opacity * 100.0).round() as i32, item.is_hidden)
        })
        .collect();
    drawn.sort_by_key(|entry| entry.0);
    drawn
}

#[test]
fn a_frame_holds_several_named_compositions_each_with_its_own_keys() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    let doc = doc(&ws, board);
    let frame = id(doc, "Button");
    let names: Vec<&str> = doc.timeline.compositions_of(frame).map(|composition| composition.name.as_str()).collect();
    assert_eq!(names, ["Intro", "Hover", "Outro"]);
    let label = id(doc, "Button/Label");
    let posed = |name: &str, time_ms: f32| {
        let posed = frame_at(doc, named(doc, name).id(), time_ms).unwrap();
        posed.item(label).unwrap().transform
    };
    assert!((posed("Hover", 200.0).scale - 1.1).abs() < 0.001, "Hover grows the label");
    assert!((posed("Intro", 600.0).scale - 1.0).abs() < 0.001, "Intro doesn't");
    let opacity = |name: &str, time_ms: f32| posed(name, time_ms).opacity;
    assert_eq!(opacity("Outro", 400.0), 0.0, "Outro fades it out");
    assert_eq!(opacity("Hover", 200.0), 1.0);
    // The first is the default and is known by its frame's id; the others have ids of their own, never an item's.
    assert_eq!(doc.timeline.composition(frame).unwrap().name, "Intro");
    assert_eq!(named(doc, "Intro").id(), frame);
    let hover = named(doc, "Hover").id();
    assert!(hover != frame && doc.item(hover).is_none());
    assert!(doc.next_id > hover, "the board's id counter moved past it");
}

#[test]
fn another_composition_on_a_frame_needs_a_new_name() {
    let (mut ws, board) = button();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "Button", "name": "Intro" }])).unwrap();
    let unnamed = motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "Button" }])).unwrap_err();
    assert!(unnamed.contains("give a new `name`"), "{unnamed}");
    let taken = motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "Button", "name": "Intro" }]));
    assert!(taken.unwrap_err().contains("already has a composition named `Intro`"));
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "Button", "name": "Hover" }])).unwrap();
    let renamed = motion(&mut ws, board, json!([{ "op": "composition_update", "composition": "Hover", "name": "Intro" }]));
    assert!(renamed.unwrap_err().contains("already has a composition named"));
}

#[test]
fn a_composition_is_named_by_its_name_its_frame_or_both() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    let length = |ws: &Workspace, reference: Value| {
        let read: TimelineRead = serde_json::from_value(json!({ "board": board, "composition": reference })).unwrap();
        read::timeline(doc(ws, board), &read).map(|view| view.compositions[0].duration_ms)
    };
    assert_eq!(length(&ws, json!("Hover")), Ok(200.0));
    assert_eq!(length(&ws, json!("Button")), Ok(600.0), "a frame means its default");
    assert_eq!(length(&ws, json!("Button/Outro")), Ok(400.0));
    let hover = named(doc(&ws, board), "Hover").id();
    assert_eq!(length(&ws, json!(hover)), Ok(200.0), "its own id");
    let missing = length(&ws, json!("Button/Press")).unwrap_err();
    assert!(missing.contains("its compositions: Intro, Hover, Outro"), "{missing}");
    // A second frame with a Hover makes the bare name ambiguous; the frame tells them apart.
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "name": "Chip", "x": 400, "y": 0, "width": 80,
        "height": 32 } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "Chip", "name": "Hover", "duration_ms": 150 }]))
        .unwrap();
    let ambiguous = length(&ws, json!("Hover")).unwrap_err();
    assert!(ambiguous.contains("Button/Hover, Chip/Hover"), "{ambiguous}");
    assert_eq!(length(&ws, json!("Chip/Hover")), Ok(150.0));
}

#[test]
fn an_operation_without_a_composition_needs_one_when_a_frame_has_several() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    let error = motion(&mut ws, board, json!([{ "op": "composition_update", "duration_ms": 900 }])).unwrap_err();
    assert!(error.contains("say which in `composition`"), "{error}");
}

#[test]
fn making_another_composition_the_default_keeps_what_named_the_old_one() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    motion(&mut ws, board, json!([{ "op": "render_queue_add", "composition": "Intro" }])).unwrap();
    motion(&mut ws, board, json!([{ "op": "composition_update", "composition": "Hover", "is_default": true }])).unwrap();
    let doc = doc(&ws, board);
    let frame = id(doc, "Button");
    let names: Vec<&str> = doc.timeline.compositions_of(frame).map(|composition| composition.name.as_str()).collect();
    assert_eq!(names, ["Hover", "Intro", "Outro"], "the default comes first");
    assert_eq!(doc.timeline.composition_by_id(frame).unwrap().name, "Hover", "the frame's id names its default");
    let intro = named(doc, "Intro");
    assert!(intro.id.is_some() && intro.id() != frame, "the old default got an id of its own");
    let queued = doc.timeline.render_queue[0].composition;
    assert_eq!(doc.timeline.composition_by_id(queued).unwrap().name, "Intro", "the queue item stays on it");
    let list = read::list(doc);
    let defaults: Vec<(&str, bool)> = list.compositions.iter().map(|view| (view.name.as_str(), view.is_default)).collect();
    assert_eq!(defaults, [("Hover", true), ("Intro", false), ("Outro", false)]);
}

#[test]
fn duplicating_a_composition_copies_its_keys_and_settings_under_a_new_name() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    motion(&mut ws, board, json!([{ "op": "composition_duplicate", "composition": "Intro" },
        { "op": "composition_duplicate", "composition": "Intro" }])).unwrap();
    let doc = doc(&ws, board);
    let frame = id(doc, "Button");
    let names: Vec<&str> = doc.timeline.compositions_of(frame).map(|composition| composition.name.as_str()).collect();
    assert_eq!(names, ["Intro", "Intro copy 2", "Intro copy", "Hover", "Outro"], "each copy right after the source");
    let copy = named(doc, "Intro copy");
    let intro = named(doc, "Intro");
    assert_eq!(copy.layers, intro.layers);
    assert_eq!((copy.duration_ms, copy.fps, copy.repeat), (intro.duration_ms, intro.fps, intro.repeat));
    assert_ne!(copy.id(), named(doc, "Intro copy 2").id());
}

#[test]
fn a_file_with_one_composition_per_frame_reads_and_writes_as_before() {
    let old = json!({ "frame": 7, "name": "Screen", "duration_ms": 2000.0, "fps": 60.0,
        "layers": [{ "node": 9, "tracks": [] }] });
    let composition: Composition = serde_json::from_value(old.clone()).unwrap();
    assert_eq!((composition.id, composition.id()), (None, 7));
    assert_eq!(composition.layers[0].main_composition, None);
    let written = serde_json::to_value(&composition).unwrap();
    assert!(written.get("id").is_none() && written["layers"][0].get("main_composition").is_none(), "{written}");
}

#[test]
fn precompose_moves_the_nodes_into_their_own_frame_and_every_composition_looks_the_same() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    let instants = [("Intro", [0.0, 150.0, 600.0]), ("Hover", [0.0, 100.0, 200.0]), ("Outro", [0.0, 200.0, 400.0])];
    let (icon, label) = (id(doc(&ws, board), "Button/Icon"), id(doc(&ws, board), "Button/Label"));
    let mut before = Vec::new();
    for (name, times) in instants {
        for time_ms in times {
            let looked = look(doc(&ws, board), named(doc(&ws, board), name).id(), time_ms);
            let moved: Vec<_> = looked.into_iter().filter(|entry| entry.0 == icon || entry.0 == label).collect();
            assert_eq!(moved.len(), 2);
            before.push((name, time_ms, moved));
        }
    }
    let outcome = motion(&mut ws, board, json!([
        { "op": "layers_precompose", "composition": "Button", "nodes": ["Button/Icon", "Button/Label"],
          "name": "Content" }])).unwrap();
    let doc = doc(&ws, board);
    let content = super::target::frame(doc, &crate::design_tree::NodeRef::Key("Content".into())).unwrap();
    let instance = id(doc, "Button/Content");
    assert_eq!(outcome.names.get("Content"), Some(&instance), "the outcome names the instance");
    assert!(doc.item(content).is_some_and(components::is_main));
    assert_eq!(doc.item(label).unwrap().frame, Some(content), "the label itself moved, with its id");
    // The new frame has one composition per composition of the button, with the same names and lengths.
    let nested: Vec<(&str, f32)> =
        doc.timeline.compositions_of(content).map(|composition| (composition.name.as_str(), composition.duration_ms)).collect();
    assert_eq!(nested, [("Intro", 600.0), ("Hover", 200.0), ("Outro", 400.0)]);
    let button = id(doc, "Button");
    assert!(doc.timeline.compositions_of(button).all(|composition| composition.layers.iter().all(|layer| layer.node == instance)));
    for (name, time_ms, looked) in &before {
        let host = target_composition(doc, &format!("Button/{name}"));
        let after = look(doc, host, *time_ms);
        let after: Vec<_> = after.into_iter().filter(|entry| entry.0 == icon || entry.0 == label).collect();
        assert_eq!(&after, looked, "Button/{name} at {time_ms} ms");
    }
}

fn target_composition(doc: &Document, name: &str) -> Id {
    let index = super::target::composition(doc, &doc.timeline.compositions, &crate::design_tree::NodeRef::Key(name.to_owned())).unwrap();
    doc.timeline.compositions[index].id()
}

#[test]
fn precompose_refuses_the_frame_itself_and_nodes_from_different_parents() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    let itself = motion(&mut ws, board, json!([{ "op": "layers_precompose", "composition": "Button",
        "nodes": ["Button"] }])).unwrap_err();
    assert!(itself.contains("own frame"), "{itself}");
    let ops = json!([{ "op": "insert", "parent": "Button", "node": { "type": "frame", "name": "Badge", "width": 20,
        "height": 20, "children": [{ "type": "rect", "name": "Dot", "width": 8, "height": 8 }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    let apart = motion(&mut ws, board, json!([{ "op": "layers_precompose", "composition": "Button",
        "nodes": ["Button/Icon", "Button/Badge/Dot"] }])).unwrap_err();
    assert!(apart.contains("sibling"), "{apart}");
    let gap = motion(&mut ws, board, json!([{ "op": "layers_precompose", "composition": "Button",
        "nodes": ["Button/Icon", "Button/Badge"] }])).unwrap_err();
    assert!(gap.contains("next to each other"), "{gap}");
}

#[test]
fn precompose_refusal_answers_before_the_command_as_the_command_would() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    let doc = doc(&ws, board);
    let frame = id(doc, "Button");
    let siblings = [id(doc, "Button/Icon"), id(doc, "Button/Label")];
    assert_eq!(super::apply::precompose_refusal(doc, frame, &siblings), None);
    let itself = super::apply::precompose_refusal(doc, frame, &[frame]).expect("the frame itself is refused");
    assert!(itself.contains("own frame"), "{itself}");
}

#[test]
fn an_instance_plays_the_composition_its_layer_picks_else_the_mains_default() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    motion(&mut ws, board, json!([{ "op": "layers_precompose", "composition": "Button",
        "nodes": ["Button/Icon", "Button/Label"], "name": "Content" }])).unwrap();
    // Button's Hover plays Content's Hover; switch it to Content's Outro and the label fades instead of growing.
    motion(&mut ws, board, json!([{ "op": "layer_timing_update", "composition": "Button/Hover",
        "nodes": ["Button/Content"], "main_composition": "Outro" }])).unwrap();
    let doc_now = doc(&ws, board);
    let hover = target_composition(doc_now, "Button/Hover");
    let label = id(doc_now, "Button/Content/Label");
    let at_end = frame_at(doc_now, hover, 200.0).unwrap();
    assert!(at_end.item(label).unwrap().transform.opacity < 1.0, "Outro fades the mirrored label");
    let read: TimelineRead = serde_json::from_value(json!({ "board": board, "composition": "Button/Hover" })).unwrap();
    let view = read::timeline(doc_now, &read).unwrap();
    assert_eq!(view.compositions[0].instances[0].animation, "Outro");
    let unknown = motion(&mut ws, board, json!([{ "op": "layer_timing_update", "composition": "Button/Hover",
        "nodes": ["Button/Content"], "main_composition": "Press" }])).unwrap_err();
    assert!(unknown.contains("no composition named `Press`"), "{unknown}");
}

#[test]
fn nesting_a_frames_other_composition_plays_that_one() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "name": "Film", "x": 0, "y": 200, "width": 240,
        "height": 64 } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "Film" },
        { "op": "composition_nest", "nested": ["Button/Outro"] }])).unwrap();
    let doc = doc(&ws, board);
    let film = id(doc, "Film");
    let composition = doc.timeline.composition(film).unwrap();
    let nested = id(doc, "Film/Button");
    let layer = composition.layer(nested).unwrap();
    assert_eq!(layer.out_ms, Some(400.0), "the Outro's length");
    let label = id(doc, "Film/Button/Label");
    let posed = frame_at(doc, film, 400.0).unwrap();
    assert_eq!(posed.item(label).unwrap().transform.opacity, 0.0, "the nested button fades out");
    let key = &named(doc, "Outro").layers[0].tracks[0].keys[0];
    assert!(matches!(key.value, KeyValue::Number(_)));
}

#[test]
fn precompose_moves_layer_markers_with_their_layers_and_keeps_the_rest() {
    let (mut ws, board) = button();
    motion(&mut ws, board, three_animations()).unwrap();
    // The label keeps its id when it moves into the new frame.
    let label = id(doc(&ws, board), "Button/Label");
    motion(&mut ws, board, json!([
        { "op": "marker_add", "composition": "Button/Hover", "name": "Grow", "time_ms": 100, "layer": "Button/Label" },
        { "op": "marker_add", "composition": "Button/Hover", "name": "Peak", "time_ms": 150 },
        { "op": "layers_precompose", "composition": "Button", "nodes": ["Button/Icon", "Button/Label"],
          "name": "Content" }
    ]))
    .unwrap();
    let doc = doc(&ws, board);
    let host = doc.timeline.composition_by_id(target_composition(doc, "Button/Hover")).unwrap();
    let names: Vec<&str> = host.markers.iter().map(|marker| marker.name.as_str()).collect();
    assert_eq!(names, ["Peak"], "the composition marker stays on the button's Hover");
    let nested = doc.timeline.composition_by_id(target_composition(doc, "Content/Hover")).unwrap();
    let moved: Vec<(&str, Option<Id>)> = nested.markers.iter().map(|marker| (marker.name.as_str(), marker.layer)).collect();
    assert_eq!(moved, [("Grow", Some(label))], "the label's marker went with its layer");
    assert_eq!(nested.marker_time_ms(&nested.markers[0]), 100.0);
}
