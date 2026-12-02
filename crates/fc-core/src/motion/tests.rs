use super::composition::{KeyValue, Repeat};
use super::output;
use super::easing::{self, Easing, EasingPreset, Interpolation};
use super::evaluate::{frame_at, pose_at};
use super::read::{self, KeysCopy, TimelineRead};
use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, Outcome};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::journal::{Journal, TransactionKey};
use crate::model::Document;
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) fn stamp() -> Stamp {
    Stamp { by: Author::User, at_ms: 0 }
}

/// A board with a 400 × 300 screen: a sidebar and a strip of three cards, laid out by auto layout.
pub(super) fn screen() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Motion");
    let card = |name: &str| json!({ "type": "frame", "name": name, "width": "fill", "height": 60, "fill": "#FFFFFF",
        "children": [{ "type": "text", "text": name, "font_size": 12 }] });
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "screen", "name": "Screen", "width": 400,
        "height": 300, "layout": "horizontal", "fill": "#FAFAF9", "children": [
            { "type": "frame", "key": "sidebar", "name": "Sidebar", "width": 100, "height": "fill", "fill": "#EEEEEE",
              "layout": "vertical", "children": [{ "type": "rect", "key": "logo", "width": 20, "height": 20 }] },
            { "type": "frame", "key": "summary", "name": "Summary", "width": "fill", "layout": "horizontal",
              "gap": 8, "padding": 8, "fill": "none", "children": [card("One"), card("Two"), card("Three")] }
        ]}}]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    (ws, board, outcome.names)
}

pub(super) fn motion(ws: &mut Workspace, board: BoardId, ops: Value) -> Result<Outcome, String> {
    let apply: MotionApply = serde_json::from_value(json!({ "board": board, "ops": ops })).map_err(|e| e.to_string())?;
    command::apply(ws, &Command::Motion(MotionCommand::Apply(apply)), &stamp()).map_err(|error| error.0)
}

pub(super) fn doc(ws: &Workspace, board: BoardId) -> &Document {
    &ws.board(board).unwrap().doc
}

/// The opening of MOA1 on the small screen: sidebar slides in from the left, cards rise in one after another.
fn entrance() -> Value {
    json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 2000, "fps": 30 },
        { "op": "animate", "nodes": ["@sidebar"], "style": ["fade_in", "slide_in"], "side": "left",
          "distance": 24, "duration_ms": 500 },
        { "op": "animate", "nodes": ["Summary/*"], "style": ["fade_in", "slide_in"], "distance": 12,
          "start_ms": 300, "duration_ms": 500, "stagger_ms": 100 }
    ])
}

#[test]
fn composition_create_makes_a_top_level_frame_a_composition_with_the_frames_name() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": names["screen"], "fps": 30 }])).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    assert_eq!(composition.name, "Screen");
    assert_eq!((composition.duration_ms, composition.fps), (2_000.0, 30.0));
    assert_eq!(composition.frame_count(), 60);
    assert_eq!(composition.repeat, Repeat::Loop);
}

#[test]
fn only_top_level_frames_become_compositions_and_only_once() {
    let (mut ws, board, names) = screen();
    let nested = motion(&mut ws, board, json!([{ "op": "composition_create", "frame": names["sidebar"] }]));
    assert!(nested.unwrap_err().contains("not a top-level frame"));
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "Screen" }])).unwrap();
    let again = motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "Screen" }]));
    assert!(again.unwrap_err().contains("already has a composition"));
}

#[test]
fn a_failing_operation_changes_nothing_and_its_error_names_it() {
    let (mut ws, board, _) = screen();
    let before = doc(&ws, board).timeline.clone();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "opacity", "keys": [{ "time_ms": 0, "value": 2 }] }
    ]);
    let error = motion(&mut ws, board, ops).unwrap_err();
    assert!(error.starts_with("op 2 (keys_set): opacity keys go from 0 to 1"), "{error}");
    assert_eq!(doc(&ws, board).timeline, before);
}

#[test]
fn a_style_with_a_stagger_starts_each_next_node_later() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    let layers = &view.compositions[0].layers;
    let starts: Vec<(String, f32, f32)> =
        layers.iter().map(|layer| (layer.name.clone(), layer.start_ms, layer.end_ms)).collect();
    assert_eq!(starts, [
        ("Sidebar".into(), 0.0, 500.0),
        ("One".into(), 300.0, 800.0),
        ("Two".into(), 400.0, 900.0),
        ("Three".into(), 500.0, 1_000.0)
    ]);
    let sidebar = &layers[0];
    assert_eq!(sidebar.node, names["sidebar"]);
    let x = sidebar.tracks.iter().find(|track| track.property == Property::X).unwrap();
    assert_eq!(x.keys[0].easing, Some(Easing::Preset(EasingPreset::EaseOut).into()));
    assert_eq!(x.keys[0].value, apply::ValueInput::Number(-24.0));
}

#[test]
fn at_the_end_of_an_entrance_the_frame_is_the_static_design() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    let board_doc = doc(&ws, board);
    let composition = board_doc.timeline.composition(names["screen"]).unwrap();
    assert!(pose_at(board_doc, composition, 2_000.0).is_at_rest());
    let posed = frame_at(board_doc, names["screen"], 2_000.0).unwrap();
    assert_eq!(posed.items, board_doc.items);
    assert!(!pose_at(board_doc, composition, 0.0).is_at_rest());
}

#[test]
fn a_node_offset_moves_what_is_inside_it_and_its_fade_stays_on_the_node() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    let board_doc = doc(&ws, board);
    let at_start = frame_at(board_doc, names["screen"], 0.0).unwrap();
    let position = |doc: &Document, id: Id| doc.item(id).unwrap().transform.pos;
    let opacity = |doc: &Document, id: Id| doc.item(id).unwrap().transform.opacity;
    assert_eq!(position(&at_start, names["sidebar"]).x, position(board_doc, names["sidebar"]).x - 24.0);
    assert_eq!(position(&at_start, names["logo"]).x, position(board_doc, names["logo"]).x - 24.0);
    assert_eq!(opacity(&at_start, names["sidebar"]), 0.0);
    assert_eq!(opacity(&at_start, names["logo"]), 1.0, "the export fades children with their frame");
    let halfway = frame_at(board_doc, names["screen"], 250.0).unwrap();
    let moved = position(&halfway, names["sidebar"]).x - position(board_doc, names["sidebar"]).x;
    assert!(moved > -12.0 && moved < 0.0, "ease_out is past halfway at half the time: {moved}");
}

#[test]
fn easing_presets_shape_the_segment_and_come_back_by_name() {
    let (out, into) = Easing::Preset(EasingPreset::EaseOut).sides().unwrap();
    assert!(easing::progress(out, into, 0.5) > 0.6);
    let (out, into) = Easing::Preset(EasingPreset::EaseIn).sides().unwrap();
    assert!(easing::progress(out, into, 0.5) < 0.4);
    assert_eq!(easing::progress(Interpolation::Linear, Interpolation::Linear, 0.25), 0.25);
    assert_eq!(easing::progress(Interpolation::Hold, Interpolation::Linear, 0.99), 0.0);
    for preset in [EasingPreset::Linear, EasingPreset::EaseInOut, EasingPreset::EaseOutBack, EasingPreset::Hold] {
        let (out, into) = Easing::Preset(preset).sides().unwrap();
        assert_eq!(Easing::of_sides(out, into), Easing::Preset(preset));
    }
    let curve = Easing::Curve([0.2, 0.7, 0.3, 1.0]);
    let (out, into) = curve.sides().unwrap();
    assert_eq!(Easing::of_sides(out, into), curve);
    assert!(Easing::Curve([1.5, 0.0, 0.5, 1.0]).sides().is_err());
}

#[test]
fn an_overshooting_easing_passes_the_value_and_settles() {
    let (out, into) = Easing::Preset(EasingPreset::EaseOutBack).sides().unwrap();
    let peak = (1..20).map(|step| easing::progress(out, into, step as f32 / 20.0)).fold(0.0, f32::max);
    assert!(peak > 1.05, "{peak}");
    assert_eq!(easing::progress(out, into, 1.0), 1.0);
}

#[test]
fn keys_move_shifts_keys_and_keys_remove_takes_the_animation_away() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    motion(&mut ws, board, json!([{ "op": "keys_move", "nodes": ["Summary/*"], "by_ms": 200 }])).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap().clone();
    let starts: Vec<f32> = composition.layers.iter().map(|layer| layer.start_ms()).collect();
    assert_eq!(starts, [0.0, 500.0, 600.0, 700.0]);
    motion(&mut ws, board, json!([{ "op": "keys_remove", "nodes": ["@sidebar"] }])).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    assert!(composition.layer(names["sidebar"]).is_none());
    let nothing = motion(&mut ws, board, json!([{ "op": "keys_remove", "nodes": ["@sidebar"] }]));
    assert!(nothing.unwrap_err().contains("no keys"));
}

/// Each layer's (start, end) in composition time.
fn spans(ws: &Workspace, board: BoardId, frame: Id) -> Vec<(f32, f32)> {
    let composition = doc(ws, board).timeline.composition(frame).unwrap();
    composition.layers.iter().map(|layer| (layer.start_ms(), layer.end_ms(composition.duration_ms))).collect()
}

#[test]
fn keys_scale_stretches_a_selection_around_its_first_key_by_default() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    motion(&mut ws, board, json!([{ "op": "keys_scale", "nodes": ["Summary/*"], "factor": 1.5 }])).unwrap();
    let spans = spans(&ws, board, names["screen"]);
    assert_eq!(spans, [(0.0, 500.0), (300.0, 1050.0), (450.0, 1200.0), (600.0, 1350.0)], "the sidebar stays");
}

#[test]
fn keys_scale_each_layer_keeps_every_start_and_duration_ms_sets_the_span() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    let each = json!([{ "op": "keys_scale", "nodes": ["Summary/*"], "factor": 2, "anchor": "each_layer" }]);
    motion(&mut ws, board, each).unwrap();
    assert_eq!(spans(&ws, board, names["screen"])[1..], [(300.0, 1300.0), (400.0, 1400.0), (500.0, 1500.0)]);
    let span = json!([{ "op": "keys_scale", "nodes": ["@sidebar"], "duration_ms": 250, "anchor": 100 }]);
    motion(&mut ws, board, span).unwrap();
    assert_eq!(spans(&ws, board, names["screen"])[0], (50.0, 300.0), "0 and 500 ms halved around 100 ms");
}

#[test]
fn keys_scale_refuses_bad_factors_and_keys_at_one_instant() {
    let (mut ws, board, _) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    for factor in [json!(0), json!(-1), json!(1000)] {
        let error = motion(&mut ws, board, json!([{ "op": "keys_scale", "nodes": ["@sidebar"], "factor": factor }]));
        assert!(error.unwrap_err().contains("stretch"));
    }
    let both = json!([{ "op": "keys_scale", "nodes": ["@sidebar"], "factor": 2, "duration_ms": 100 }]);
    assert!(motion(&mut ws, board, both).unwrap_err().contains("not both"));
    let one_instant = json!([{ "op": "keys_scale", "nodes": ["@sidebar"], "start_ms": 0, "end_ms": 0,
        "duration_ms": 100 }]);
    assert!(motion(&mut ws, board, one_instant).unwrap_err().contains("one instant"));
}

#[test]
fn composition_update_extend_ms_adds_a_hold_without_moving_keys() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    motion(&mut ws, board, json!([{ "op": "composition_update", "extend_ms": 500 }])).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    assert_eq!(composition.duration_ms, 2_500.0);
    assert_eq!(spans(&ws, board, names["screen"])[0], (0.0, 500.0));
    let both = json!([{ "op": "composition_update", "extend_ms": 500, "duration_ms": 100 }]);
    assert!(motion(&mut ws, board, both).unwrap_err().contains("not both"));
    let too_short = json!([{ "op": "composition_update", "extend_ms": -2500 }]);
    assert!(motion(&mut ws, board, too_short).is_err());
}

#[test]
fn composition_settings_hold_background_speed_and_poster_frame() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    let settings = json!([{ "op": "composition_update", "background": "#101820", "speed": -0.5, "poster_ms": 1500 }]);
    motion(&mut ws, board, settings).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    assert_eq!(composition.background, Some(crate::model::Rgba([0x10, 0x18, 0x20, 0xFF])));
    assert_eq!((composition.speed, composition.poster_ms), (-0.5, 1_500.0));
    let read = crate::motion::read::TimelineRead { board, composition: None, ..Default::default() };
    let view = &crate::motion::read::timeline(doc(&ws, board), &read).unwrap().compositions[0];
    assert_eq!((view.speed, view.poster_ms), (Some(-0.5), Some(1_500.0)));
    motion(&mut ws, board, json!([{ "op": "composition_update", "background": null }])).unwrap();
    assert_eq!(doc(&ws, board).timeline.composition(names["screen"]).unwrap().background, None, "transparent");
    for bad in [json!({ "speed": 0 }), json!({ "speed": 5 }), json!({ "speed": 0.05 }), json!({ "poster_ms": 2500 }),
        json!({ "poster_ms": -1 })]
    {
        let mut op = bad.clone();
        op["op"] = json!("composition_update");
        assert!(motion(&mut ws, board, json!([op])).is_err(), "{bad} is refused");
    }
}

#[test]
fn a_shorter_composition_clamps_its_poster_frame_and_old_files_play_in_real_time() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    motion(&mut ws, board, json!([{ "op": "composition_update", "poster_ms": 1800 }])).unwrap();
    motion(&mut ws, board, json!([{ "op": "composition_update", "duration_ms": 1000 }])).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    assert_eq!(composition.poster_time(), 1_000.0);
    let old: crate::motion::composition::Composition =
        serde_json::from_value(json!({ "frame": 1, "name": "Old", "duration_ms": 2000, "fps": 30 })).unwrap();
    assert_eq!((old.speed, old.poster_ms), (1.0, 0.0));
    let saved = serde_json::to_value(&old).unwrap();
    assert!(saved.get("speed").is_none() && saved.get("poster_ms").is_none(), "defaults are not written");
}

#[test]
fn layers_stagger_and_sequence_shift_whole_layers() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "animate", "nodes": ["Summary/*"], "style": "fade_in", "duration_ms": 300 },
        { "op": "layers_stagger", "nodes": ["Summary/*"], "interval_ms": 150, "start_ms": 100 }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let starts = |ws: &Workspace| -> Vec<(f32, f32)> {
        let composition = doc(ws, board).timeline.composition(names["screen"]).unwrap();
        composition.layers.iter().map(|layer| (layer.start_ms(), layer.end_ms(composition.duration_ms))).collect()
    };
    assert_eq!(starts(&ws), [(100.0, 400.0), (250.0, 550.0), (400.0, 700.0)]);
    motion(&mut ws, board, json!([{ "op": "layers_sequence", "nodes": ["Summary/*"], "overlap_ms": 50 }])).unwrap();
    assert_eq!(starts(&ws), [(100.0, 400.0), (350.0, 650.0), (600.0, 900.0)]);
}

#[test]
fn easing_and_quantize_change_the_picked_keys() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "fps": 10 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "rotation",
          "keys": [{ "time_ms": 33, "value": -10 }, { "time_ms": 480, "value": 0 }] },
        { "op": "keys_interpolation_set", "nodes": ["@sidebar"], "property": "rotation", "end_ms": 100,
          "easing": "ease_in_out" },
        { "op": "keys_quantize" }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    let track = composition.layer(names["sidebar"]).unwrap().track(Property::Rotation).unwrap();
    let times: Vec<f32> = track.keys.iter().map(|key| key.time_ms).collect();
    assert_eq!(times, [0.0, 500.0]);
    let easing = Easing::of_sides(track.keys[0].ease_out, track.keys[1].ease_in);
    assert_eq!(easing, Easing::Preset(EasingPreset::EaseInOut));
}

#[test]
fn copied_keys_paste_onto_another_node_relative_to_its_design() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    let copy = KeysCopy {
        board,
        composition: None,
        node: crate::design_tree::NodeRef::Key("@sidebar".into()),
        properties: None,
        start_ms: None,
        end_ms: None,
    };
    let copied = read::copy(doc(&ws, board), &copy).unwrap();
    assert_eq!(copied.tracks.len(), 2);
    let paste = json!([{ "op": "keys_paste", "nodes": ["@logo"], "at_ms": 1000,
                         "tracks": serde_json::to_value(&copied.tracks).unwrap() }]);
    motion(&mut ws, board, paste).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    let logo = composition.layer(names["logo"]).unwrap();
    assert_eq!(logo.key_span(), Some((1_000.0, 1_500.0)));
    assert_eq!(logo.track(Property::X).unwrap().keys[0].value, KeyValue::Number(-24.0));
}

#[test]
fn layer_in_and_out_points_hide_the_node_outside_them() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "layer_timing_update", "nodes": ["@logo"], "in_ms": 500, "out_ms": 1500 }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let is_hidden = |time_ms: f32| {
        let posed = frame_at(doc(&ws, board), names["screen"], time_ms).unwrap();
        posed.item(names["logo"]).unwrap().is_hidden
    };
    assert_eq!([is_hidden(0.0), is_hidden(500.0), is_hidden(1_499.0), is_hidden(1_500.0)], [true, false, false, true]);
    let backwards = json!([{ "op": "layer_timing_update", "nodes": ["@logo"], "out_ms": 100 }]);
    assert!(motion(&mut ws, board, backwards).unwrap_err().contains("before it comes in"));
}

#[test]
fn fill_keys_take_colours_and_mix_between_them() {
    let (mut ws, board, names) = screen();
    let ops = json!([
        { "op": "composition_create", "frame": "@screen" },
        { "op": "keys_set", "nodes": ["@logo"], "property": "fill",
          "keys": [{ "time_ms": 0, "value": "#000000" }, { "time_ms": 1000, "value": "#FF0000" }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let halfway = frame_at(doc(&ws, board), names["screen"], 500.0).unwrap();
    assert_eq!(halfway.item(names["logo"]).unwrap().style.fill.0, [128, 0, 0, 255]);
    let number = json!([{ "op": "keys_set", "nodes": ["@logo"], "property": "fill",
                          "keys": [{ "time_ms": 0, "value": 1 }] }]);
    assert!(motion(&mut ws, board, number).unwrap_err().contains("fill keys take a colour"));
}

#[test]
fn hostile_times_and_unknown_nodes_are_refused() {
    let (mut ws, board, _) = screen();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@screen" }])).unwrap();
    let far = json!([{ "op": "keys_set", "nodes": ["@logo"], "property": "x",
                       "keys": [{ "time_ms": 1e12, "value": 0 }] }]);
    assert!(motion(&mut ws, board, far).unwrap_err().contains("milliseconds"));
    let unknown = json!([{ "op": "animate", "nodes": ["Nope/*"], "style": "fade_in" }]);
    assert!(motion(&mut ws, board, unknown).unwrap_err().contains("no node inside frame"));
    let long = json!([{ "op": "composition_update", "duration_ms": -5 }]);
    assert!(motion(&mut ws, board, long).unwrap_err().contains("duration_ms"));
    let fps = json!([{ "op": "composition_update", "fps": 10_000 }]);
    assert!(motion(&mut ws, board, fps).unwrap_err().contains("fps"));
    assert!(motion(&mut ws, board, json!([])).unwrap_err().contains("at least one operation"));
}

#[test]
fn one_call_is_one_undo_step() {
    let (mut ws, board, names) = screen();
    let mut journal = Journal::new(&ws);
    let apply: MotionApply = serde_json::from_value(json!({ "board": board, "ops": entrance() })).unwrap();
    let key = TransactionKey::AgentTurn { turn: 1 };
    journal.apply(&mut ws, &Command::Motion(MotionCommand::Apply(apply)), &stamp(), key).unwrap();
    assert!(doc(&ws, board).timeline.composition(names["screen"]).is_some());
    journal.end_turn(&ws);
    assert!(journal.undo(&mut ws));
    assert!(doc(&ws, board).timeline.compositions.is_empty());
}

#[test]
fn compositions_survive_save_and_load_and_old_files_load_without_them() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    let saved = doc(&ws, board).to_json();
    let loaded = Document::from_json(&saved).unwrap();
    assert_eq!(loaded.timeline, doc(&ws, board).timeline);
    let mut old: Value = serde_json::from_str(&saved).unwrap();
    old["timeline"].as_object_mut().unwrap().remove("compositions");
    let old = Document::from_json(&old.to_string()).unwrap();
    assert!(old.timeline.compositions.is_empty());
    assert!(loaded.timeline.composition(names["screen"]).is_some());
    assert!(!Document::default().to_json().contains("compositions"), "a board without Motion saves as before");
}

#[test]
fn deleting_a_node_drops_its_layer_and_deleting_the_frame_its_composition() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    let delete = |ws: &mut Workspace, id: Id| {
        let delete = crate::command::ItemsDelete { board, items: vec![id] };
        command::apply(ws, &Command::ItemsDelete(delete), &stamp()).unwrap();
    };
    delete(&mut ws, names["sidebar"]);
    let composition = doc(&ws, board).timeline.composition(names["screen"]).unwrap();
    assert!(composition.layer(names["sidebar"]).is_none());
    assert_eq!(composition.layers.len(), 3);
    delete(&mut ws, names["screen"]);
    assert!(doc(&ws, board).timeline.compositions.is_empty());
}

#[test]
fn playback_time_follows_the_repeat_mode() {
    let mut composition = Composition::new(1, "Loop".into());
    composition.duration_ms = 1_000.0;
    assert_eq!(composition.time_at(2_500.0), 500.0);
    composition.repeat = Repeat::Once;
    assert_eq!(composition.time_at(2_500.0), 1_000.0);
    composition.repeat = Repeat::PingPong;
    assert_eq!(composition.time_at(1_250.0), 750.0);
    assert_eq!(composition.time_at(-3.0), 0.0);
}

#[test]
fn a_framed_export_keeps_the_frame_box_when_content_slides_out() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, entrance()).unwrap();
    let posed = frame_at(doc(&ws, board), names["screen"], 0.0).unwrap();
    let frame = posed.item(names["screen"]).unwrap().transform.aabb();
    let framing = crate::export::svg::Framing {
        area: Some(frame),
        background: Some(crate::model::Rgba::rgb(0, 0, 0)),
        ..Default::default()
    };
    let export = crate::export::svg::export_framed(&posed, &[names["screen"]], &|_| None, framing).unwrap();
    assert_eq!((export.size.x, export.size.y), (400.0, 300.0));
    assert!(export.svg.contains(r##"fill="#000000""##));
}

#[test]
fn render_queue_add_copies_the_output_settings_and_returns_the_new_item() {
    let (mut ws, board, names) = screen();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@screen" },
        { "op": "composition_update", "format": "gif", "scale": 0.5 }])).unwrap();
    let outcome = motion(&mut ws, board, json!([{ "op": "render_queue_add" },
        { "op": "render_queue_add", "format": "mp4", "scale": 2 }])).unwrap();
    assert_eq!(outcome.items, vec![1, 2]);
    let queue = &doc(&ws, board).timeline.render_queue;
    assert_eq!(queue.len(), 2, "the same composition twice: a GIF and an MP4");
    assert_eq!((queue[0].format, queue[0].scale), (output::ExportFormat::Gif, 0.5));
    assert_eq!((queue[1].format, queue[1].scale, queue[1].composition), (output::ExportFormat::Mp4, 2.0, names["screen"]));
    motion(&mut ws, board, json!([{ "op": "render_queue_remove", "ids": [1] }])).unwrap();
    assert_eq!(doc(&ws, board).timeline.render_queue.len(), 1);
    let missing = motion(&mut ws, board, json!([{ "op": "render_queue_remove", "ids": [7] }]));
    assert!(missing.unwrap_err().contains("does not exist"));
}

#[test]
fn a_render_queue_id_the_caller_picks_is_refused_when_taken_and_bad_scales_are_refused() {
    let (mut ws, board, _) = screen();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@screen" },
        { "op": "render_queue_add", "id": 5 }])).unwrap();
    let again = motion(&mut ws, board, json!([{ "op": "render_queue_add", "id": 5 }]));
    assert!(again.unwrap_err().contains("already exists"));
    let huge = motion(&mut ws, board, json!([{ "op": "composition_update", "scale": 40 }]));
    assert!(huge.unwrap_err().contains("scale"));
}

#[test]
fn send_to_draft_places_the_card_on_the_draft_board_above_the_design_space() {
    let mut ws = Workspace::default();
    let project = ws.add_project("Cards");
    let create = command::BoardCreate {
        parent: project,
        name: "Design".into(),
        kind: crate::workspace::BoardKind::Design,
        at: Some(crate::math::v2(0.0, 0.0)),
        wall: None,
        index: None,
    };
    let space = command::apply(&mut ws, &Command::BoardCreate(create), &stamp()).unwrap().boards[0];
    let frame = crate::kinds::frame::FrameCreate { board: space, preset: Some("Desktop".into()), ..Default::default() };
    let frame = command::apply(&mut ws, &Command::FrameCreate(frame), &stamp()).unwrap().items[0];
    let target = crate::kinds::frame_preview::draft_board_above(&ws, space).unwrap();
    assert_eq!(target, project);
    let design = &ws.board(space).unwrap().doc;
    let draft = &ws.board(project).unwrap().doc;
    let placement = crate::kinds::frame_preview::placement(design, space, frame, draft).unwrap();
    assert!(!placement.is_animated);
    assert!((placement.size.x - crate::kinds::frame_preview::CARD_WIDTH).abs() < 0.01);
    let space_card = ws.board(project).unwrap().doc.items.iter().find(|item| matches!(item.kind,
        crate::model::ItemKind::BoardRef { board } if board == space)).unwrap().transform.aabb();
    assert!(placement.pos.y - placement.size.y * 0.5 > space_card.max.y, "below the space's card");
    let missing = crate::kinds::frame_preview::placement(design, space, 9_999, draft);
    assert!(missing.unwrap_err().0.contains("not on board"));
    assert!(crate::kinds::frame_preview::draft_board_above(&ws, project).is_err(), "a project has nothing above");
}
