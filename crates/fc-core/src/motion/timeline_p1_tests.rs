//! Timeline and layers, P1: split layer (MO8.4.6), slip (MO8.4.4), preserve transparency (MO8.8), visibility with
//! hold (MO9.1.1) and paste reversed (MO10.6.3).

use super::composition::{KeyValue, Property};
use super::easing::Interpolation;
use super::evaluate::frame_at;
use super::nest_tests::{film, id, scenes, shown};
use super::read::{self, KeysCopy, TimelineRead};
use super::tests::{doc, motion, screen};
use crate::design_tree::NodeRef;
use serde_json::json;

/// The sidebar fades in from 100 ms for 300 ms.
fn sidebar_faded() -> (crate::workspace::Workspace, crate::workspace::BoardId, std::collections::BTreeMap<String, crate::Id>) {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "animate", "nodes": ["@sidebar"], "style": "fade_in", "duration_ms": 300, "start_ms": 100 }
    ]);
    motion(&mut ws, board, ops).unwrap();
    (ws, board, names)
}

#[test]
fn a_split_shares_the_bar_between_the_node_and_a_copy_that_keeps_every_key() {
    let (mut ws, board, names) = sidebar_faded();
    let outcome = motion(&mut ws, board, json!([{ "op": "layers_split", "nodes": ["@sidebar"], "at_ms": 1000 }])).unwrap();
    let copy = outcome.items[0];
    let doc = doc(&ws, board);
    let composition = doc.timeline.composition(names["screen"]).unwrap();
    let original = composition.layer(names["sidebar"]).unwrap();
    let second = composition.layer(copy).unwrap();
    assert_eq!((original.in_ms, original.out_ms), (None, Some(1000.0)));
    assert_eq!((second.in_ms, second.out_ms), (Some(1000.0), None));
    assert_eq!(second.tracks, original.tracks, "the animation goes on across the cut");
    assert_eq!(doc.item(copy).unwrap().name, "Sidebar copy");
    let hidden = |time_ms: f32, node: crate::Id| frame_at(doc, names["screen"], time_ms).unwrap().item(node).unwrap().is_hidden;
    assert!(!hidden(500.0, names["sidebar"]) && hidden(500.0, copy), "before the cut only the original shows");
    assert!(hidden(1500.0, names["sidebar"]) && !hidden(1500.0, copy), "after it only the copy");
    assert!(hidden(1500.0, names["logo"]), "what is inside the original hides with it");
}

#[test]
fn a_split_splits_a_trimmed_bar_and_refuses_a_time_outside_it() {
    let (mut ws, board, names) = sidebar_faded();
    let trim = json!([{ "op": "layer_timing_update", "nodes": ["@sidebar"], "in_ms": 500, "out_ms": 1500 }]);
    motion(&mut ws, board, trim).unwrap();
    let outcome = motion(&mut ws, board, json!([{ "op": "layers_split", "nodes": ["@sidebar"], "at_ms": 1000 }])).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    let second = composition.layer(outcome.items[0]).unwrap();
    assert_eq!((second.in_ms, second.out_ms), (Some(1000.0), Some(1500.0)));
    assert_eq!(composition.layer(names["sidebar"]).unwrap().in_ms, Some(500.0));
    for at_ms in [500.0, 200.0, 1800.0] {
        let split = json!([{ "op": "layers_split", "nodes": ["@sidebar"], "at_ms": at_ms }]);
        assert!(motion(&mut ws, board, split).unwrap_err().contains("split inside"), "{at_ms}");
    }
    let frame = motion(&mut ws, board, json!([{ "op": "layers_split", "nodes": ["@screen"], "at_ms": 100 }]));
    assert!(frame.unwrap_err().contains("composition itself"));
}

#[test]
fn a_slip_moves_a_nested_scene_inside_its_bar_and_refuses_a_plain_layer() {
    let (mut ws, board) = scenes();
    motion(&mut ws, board, film()).unwrap();
    let screen_node = id(doc(&ws, board), "Film/Screen");
    let title = id(doc(&ws, board), "Film/Screen/Title");
    let film_frame = id(doc(&ws, board), "Film");
    assert_eq!(shown(doc(&ws, board), film_frame, title, 2000.0), (1.0, false));
    // The scene's title fades in over its first second, which now starts half a second into the bar.
    motion(&mut ws, board, json!([{ "op": "layer_timing_update", "composition": "Film", "nodes": ["Screen"], "slip_ms": 500 }])).unwrap();
    let doc_after = doc(&ws, board);
    assert_eq!(shown(doc_after, film_frame, title, 2000.0), (0.5, false));
    assert_eq!(shown(doc_after, film_frame, title, 1250.0), (0.0, false), "the content waits inside the bar");
    assert!(shown(doc_after, film_frame, title, 3500.0).1, "the bar stayed where it was");
    let layer = doc_after.timeline.composition(film_frame).unwrap().layer(screen_node).unwrap();
    assert_eq!((layer.in_ms, layer.out_ms), (Some(1000.0), Some(3000.0)));
    motion(&mut ws, board, json!([{ "op": "layer_timing_update", "composition": "Film", "nodes": ["Screen"], "slip_ms": -500 }])).unwrap();
    assert_eq!(shown(doc(&ws, board), film_frame, title, 2000.0), (1.0, false), "slipping back restores it");
    let plain = json!([{ "op": "layer_timing_update", "composition": "Film", "nodes": [title], "slip_ms": 100 }]);
    assert!(motion(&mut ws, board, plain).unwrap_err().contains("not an instance of an animated component"));
}

#[test]
fn a_slip_leaves_the_instances_own_keys_where_they_are() {
    let (mut ws, board) = scenes();
    motion(&mut ws, board, film()).unwrap();
    let keys = json!([{ "op": "keys_set", "composition": "Film", "nodes": ["Screen"], "property": "opacity", "keys": [
        { "time_ms": 1200, "value": 1 }, { "time_ms": 1400, "value": 0.5 }] }]);
    motion(&mut ws, board, keys).unwrap();
    motion(&mut ws, board, json!([{ "op": "layer_timing_update", "composition": "Film", "nodes": ["Screen"], "slip_ms": 300 }])).unwrap();
    let read_keys = TimelineRead {
        board,
        composition: Some(NodeRef::Key("Film".into())),
        nodes: Some(vec![NodeRef::Key("Screen".into())]),
        ..Default::default()
    };
    let view = read::timeline(doc(&ws, board), &read_keys).unwrap();
    let times: Vec<f32> = view.compositions[0].layers[0].tracks[0].keys.iter().map(|key| key.time_ms).collect();
    assert_eq!(times, [1200.0, 1400.0]);
}

#[test]
fn preserve_transparency_is_a_layer_switch_that_timeline_read_shows() {
    let (mut ws, board, names) = sidebar_faded();
    let on = json!([{ "op": "layer_update", "nodes": ["@sidebar"], "preserve_transparency": true }]);
    motion(&mut ws, board, on).unwrap();
    let layer_of = |ws: &crate::workspace::Workspace| {
        doc(ws, board).timeline.composition(names["screen"]).unwrap().layer(names["sidebar"]).unwrap().preserve_transparency
    };
    assert!(layer_of(&ws));
    let read_view = |ws: &crate::workspace::Workspace| {
        let read = TimelineRead { board, ..Default::default() };
        read::timeline(doc(ws, board), &read).unwrap().compositions[0].layers[0].preserve_transparency
    };
    assert!(read_view(&ws));
    motion(&mut ws, board, json!([{ "op": "layer_update", "nodes": ["@sidebar"], "preserve_transparency": false }])).unwrap();
    assert!(!layer_of(&ws) && !read_view(&ws));
}

#[test]
fn visibility_keys_hold_and_hide_the_node_with_what_is_inside_it() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "visibility", "keys": [
            { "time_ms": 0, "value": 1 }, { "time_ms": 500, "value": 0, "easing": "ease_in_out" },
            { "time_ms": 1000, "value": 1 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let doc = doc(&ws, board);
    let hidden = |time_ms: f32, node: crate::Id| frame_at(doc, names["screen"], time_ms).unwrap().item(node).unwrap().is_hidden;
    assert!(!hidden(0.0, names["sidebar"]));
    assert!(!hidden(499.0, names["sidebar"]), "a hold: nothing happens before the next key");
    assert!(hidden(500.0, names["sidebar"]) && hidden(700.0, names["sidebar"]));
    assert!(hidden(700.0, names["logo"]), "the logo inside it hides too");
    assert!(!hidden(1000.0, names["sidebar"]));
    let track = doc.timeline.composition(names["screen"]).unwrap().layer(names["sidebar"]).unwrap();
    let sampled = track.track(Property::Visibility).unwrap().sample(300.0);
    assert_eq!(sampled, Some(KeyValue::Number(1.0)), "even an easing can't make a middle value");
    let bad = json!([{ "op": "keys_set", "nodes": ["@sidebar"], "property": "visibility", "keys": [
        { "time_ms": 0, "value": 2 }] }]);
    assert!(motion(&mut ws, board, bad).unwrap_err().contains("visibility keys go from 0 to 1"));
}

#[test]
fn paste_reversed_mirrors_the_copied_span_and_its_easing() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 4000 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "opacity", "keys": [
            { "time_ms": 0, "value": 0, "easing": "ease_in" }, { "time_ms": 400, "value": 1 },
            { "time_ms": 1000, "value": 0.5 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let copy = KeysCopy { board, composition: None, node: NodeRef::Key("@sidebar".into()), properties: None,
        start_ms: None, end_ms: None };
    let copied = read::copy(doc(&ws, board), &copy).unwrap();
    let paste = json!([{ "op": "keys_paste", "nodes": ["@logo"], "at_ms": 1500, "reversed": true,
        "tracks": serde_json::to_value(&copied.tracks).unwrap() }]);
    motion(&mut ws, board, paste).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    let keys = &composition.layer(names["logo"]).unwrap().track(Property::Opacity).unwrap().keys;
    let pairs: Vec<(f32, KeyValue)> = keys.iter().map(|key| (key.time_ms, key.value)).collect();
    assert_eq!(
        pairs,
        [(1500.0, KeyValue::Number(0.5)), (2100.0, KeyValue::Number(1.0)), (2500.0, KeyValue::Number(0.0))],
        "the last copied key lands first"
    );
    // The segment from 0 to 400 (ease_in) now runs from 2100 to 2500, the other way round.
    assert_eq!(keys[1].ease_out, Interpolation::Linear);
    let Interpolation::Bezier([x, y]) = keys[2].ease_in else { panic!("{:?}", keys[2].ease_in) };
    assert!((x - 0.58).abs() < 1e-4 && (y - 1.0).abs() < 1e-4, "{x} {y}");
}

#[test]
fn preserve_transparency_reaches_the_svg_of_a_render_and_lottie_says_it_leaves_it_out() {
    use super::composition::Composition;
    use super::evaluate;
    use super::output::{self, ExportFormat, NoteTopic};
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "layer_update", "nodes": ["@summary"], "preserve_transparency": true }])).unwrap();
    let board_doc = doc(&ws, board);
    let composition: &Composition = board_doc.timeline.composition(names["screen"]).unwrap();
    let keeps = evaluate::keeps_transparency(board_doc, composition);
    assert_eq!(keeps.into_iter().collect::<Vec<_>>(), [names["summary"]]);
    let posed = evaluate::frame_at(board_doc, names["screen"], 0.0).unwrap();
    let framing = crate::export::svg::Framing {
        area: Some(board_doc.item(names["screen"]).unwrap().transform.aabb()),
        keeps_transparency: evaluate::keeps_transparency(board_doc, composition),
        ..Default::default()
    };
    let svg = crate::export::svg::export_framed(&posed, &[names["screen"]], &|_| None, framing).unwrap().svg;
    assert!(svg.contains("fc-keep-white-"), "the strip is drawn inside a mask of the sidebar behind it");
    let notes = output::compatibility(board_doc, composition, ExportFormat::Lottie);
    assert!(notes.iter().any(|note| note.topic == NoteTopic::PreserveTransparencyLeftOut));
    let video = output::compatibility(board_doc, composition, ExportFormat::Mp4);
    assert!(video.iter().all(|note| note.topic != NoteTopic::PreserveTransparencyLeftOut));
}
