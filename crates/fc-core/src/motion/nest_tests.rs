//! Nested compositions (MO8.12.1, MO3.6): MOA6's rules. A composition nested in another plays at its own time
//! inside its bar, hides outside it, sequences, trims and stretches like a layer, and can't go inside itself.

use super::evaluate::frame_at;
use super::pose_cache::PosedBoard;
use super::read::{self, TimelineRead};
use super::tests::{doc, motion, stamp};
use crate::command::{self, Command};
use crate::design_tree::{DesignApply, DesignCommand, find};
use crate::model::{Document, Id};
use crate::workspace::{BoardId, Workspace};
use serde_json::{Value, json};

/// Three 400 × 200 scenes side by side, each a frame with a title, and an empty Film frame below them.
pub(super) fn scenes() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Trailer");
    let scene = |name: &str, x: f32| {
        json!({ "op": "insert", "node": { "type": "frame", "name": name, "x": x, "y": 0, "width": 400, "height": 200,
            "fill": "#1C1917", "children": [{ "type": "text", "name": "Title", "x": 40, "y": 80, "text": name }] } })
    };
    let ops = json!([scene("Intro", 0.0), scene("Screen", 500.0), scene("Outro", 1000.0),
        { "op": "insert", "node": { "type": "frame", "name": "Film", "x": 0, "y": 400, "width": 400, "height": 200,
          "fill": "#000000" } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    // Each scene fades its title in over its first half.
    let animate = |name: &str, duration_ms: f32| {
        json!([{ "op": "composition_create", "frame": name, "duration_ms": duration_ms, "fps": 30 },
            { "op": "keys_set", "nodes": [format!("{name}/Title")], "property": "opacity", "keys": [
                { "time_ms": 0, "value": 0 }, { "time_ms": duration_ms * 0.5, "value": 1 }] }])
    };
    for (name, duration_ms) in [("Intro", 1000.0), ("Screen", 2000.0), ("Outro", 1000.0)] {
        motion(&mut ws, board, animate(name, duration_ms)).unwrap();
    }
    (ws, board)
}

/// The film: the three scenes nested, one after another, the length fitted to them.
pub(super) fn film() -> Value {
    json!([
        { "op": "composition_create", "frame": "Film", "fps": 30 },
        { "op": "composition_nest", "nested": ["Intro", "Screen", "Outro"] },
        { "op": "layers_sequence", "nodes": ["Intro", "Screen", "Outro"] },
        { "op": "composition_update", "fit_to_content": true }
    ])
}

pub(super) fn id(doc: &Document, path: &str) -> Id {
    let found = find::by_path(doc, path, None);
    assert_eq!(found.len(), 1, "{path}: {found:?}");
    found[0]
}

/// The opacity of a node in the film at `time_ms`, and whether it is hidden.
pub(super) fn shown(doc: &Document, film: Id, node: Id, time_ms: f32) -> (f32, bool) {
    let posed = frame_at(doc, film, time_ms).unwrap();
    let item = posed.item(node).unwrap();
    (item.transform.opacity, item.is_hidden)
}

#[test]
fn nested_scenes_in_sequence_play_each_at_its_own_time_and_hide_outside_their_bars() {
    let (mut ws, board) = scenes();
    let outcome = motion(&mut ws, board, film()).unwrap();
    let doc = doc(&ws, board);
    let film = id(doc, "Film");
    let composition = doc.timeline.composition(film).unwrap();
    assert_eq!(composition.duration_ms, 4000.0, "fitted to 1000 + 2000 + 1000 ms");
    let screen_title = id(doc, "Film/Screen/Title");
    let outro_title = id(doc, "Film/Outro/Title");
    assert_eq!(outcome.names.get("Screen"), Some(&id(doc, "Film/Screen")), "the outcome names the instances");
    // The Screen starts at 1000 ms and fades its title in over its first second: halfway at 1500 ms.
    assert_eq!(shown(doc, film, screen_title, 1500.0), (0.5, false));
    assert_eq!(shown(doc, film, screen_title, 2000.0), (1.0, false));
    // Before its bar and after it, the scene is hidden with what is inside it.
    assert!(shown(doc, film, screen_title, 500.0).1);
    assert!(shown(doc, film, screen_title, 3500.0).1);
    assert_eq!(shown(doc, film, outro_title, 3250.0), (0.5, false));
    let scene = |name: &str| doc.item(id(doc, &format!("Film/{name}"))).unwrap().transform.pos;
    assert_eq!(scene("Intro"), doc.item(film).unwrap().transform.pos, "centred in the film, out of any layout");
}

#[test]
fn a_posed_board_of_a_film_equals_frame_at_at_every_instant() {
    let (mut ws, board) = scenes();
    motion(&mut ws, board, film()).unwrap();
    let doc = doc(&ws, board);
    let film = id(doc, "Film");
    let composition = doc.timeline.composition(film).unwrap().clone();
    let mut posed = PosedBoard::default();
    for time_ms in [0.0, 1500.0, 3250.0, 500.0, 4000.0, 2999.0] {
        posed.pose_at(doc, 1, &composition, time_ms);
        assert_eq!(posed.doc.items, frame_at(doc, film, time_ms).unwrap().items, "at {time_ms} ms");
    }
}

#[test]
fn a_scene_keeps_its_name_as_a_composition_and_its_keys_change_every_place_it_is_nested() {
    let (mut ws, board) = scenes();
    motion(&mut ws, board, film()).unwrap();
    // "Intro" is now the scene and its instance in the film; as a composition it is the scene.
    let slower = json!([{ "op": "keys_scale", "composition": "Intro", "nodes": ["Title"], "factor": 2 }]);
    motion(&mut ws, board, slower).unwrap();
    let doc = doc(&ws, board);
    let film = id(doc, "Film");
    let title = id(doc, "Film/Intro/Title");
    assert_eq!(shown(doc, film, title, 500.0).0, 0.5, "the film plays the scene's new keys");
}

#[test]
fn timeline_read_shows_each_nested_scene_with_its_bar() {
    let (mut ws, board) = scenes();
    motion(&mut ws, board, film()).unwrap();
    let doc = doc(&ws, board);
    let film = Some(crate::design_tree::NodeRef::Key("Film".into()));
    let read = TimelineRead { board, composition: film, ..Default::default() };
    let view = read::timeline(doc, &read).unwrap();
    let instances = &view.compositions[0].instances;
    let names: Vec<&str> = instances.iter().map(|play| play.name.as_str()).collect();
    assert_eq!(names, ["Intro", "Screen", "Outro"]);
    let plays: Vec<[f32; 2]> = instances.iter().map(|play| [play.start_ms, play.end_ms]).collect();
    assert_eq!(plays, [[0.0, 1000.0], [1000.0, 3000.0], [3000.0, 4000.0]]);
    let bars: Vec<[Option<f32>; 2]> = instances.iter().map(|play| [play.in_ms, play.out_ms]).collect();
    assert_eq!(bars, [[Some(0.0), Some(1000.0)], [Some(1000.0), Some(3000.0)], [Some(3000.0), Some(4000.0)]]);
}

#[test]
fn a_nested_bar_trims_without_moving_its_content_and_stretches_with_its_end() {
    let (mut ws, board) = scenes();
    motion(&mut ws, board, film()).unwrap();
    let trim = json!([{ "op": "layer_timing_update", "composition": "Film", "nodes": ["Screen"], "in_ms": 1500 }]);
    motion(&mut ws, board, trim).unwrap();
    let film = id(doc(&ws, board), "Film");
    let screen_title = id(doc(&ws, board), "Film/Screen/Title");
    assert!(shown(doc(&ws, board), film, screen_title, 1250.0).1, "trimmed away");
    assert_eq!(shown(doc(&ws, board), film, screen_title, 1500.0), (0.5, false), "the content didn't move");
    let stretch = json!([{ "op": "layer_timing_update", "composition": "Film", "nodes": ["Screen"],
        "component_duration_ms": 4000 }]);
    motion(&mut ws, board, stretch).unwrap();
    let layer = doc(&ws, board).timeline.composition(film).unwrap().layer(id(doc(&ws, board), "Film/Screen")).unwrap();
    assert_eq!(layer.out_ms, Some(5000.0), "the bar ends where the stretched scene ends");
    assert_eq!(shown(doc(&ws, board), film, screen_title, 2000.0), (0.5, false), "twice as slow");
}

#[test]
fn a_composition_cant_be_nested_in_itself_or_in_one_it_holds() {
    let (mut ws, board) = scenes();
    motion(&mut ws, board, film()).unwrap();
    let into_itself = json!([{ "op": "composition_nest", "composition": "Film", "nested": ["Film"] }]);
    assert!(motion(&mut ws, board, into_itself).unwrap_err().contains("inside itself"));
    let around = json!([{ "op": "composition_nest", "composition": "Intro", "nested": ["Film"] }]);
    let error = motion(&mut ws, board, around).unwrap_err();
    assert!(error.contains("holds composition"), "{error}");
    let still = json!([{ "op": "composition_nest", "composition": "Film", "nested": ["Missing"] }]);
    assert!(motion(&mut ws, board, still).is_err());
    let doc = doc(&ws, board);
    let intro_instances = doc.items.iter().filter(|item| item.name == "Film").count();
    assert_eq!(intro_instances, 1, "a refused nest leaves no instance behind");
}

#[test]
fn a_frame_without_a_composition_is_refused_with_what_to_do() {
    let (mut ws, board) = scenes();
    let ops = json!([{ "op": "composition_nest", "composition": "Intro", "nested": ["Film"] }]);
    let error = motion(&mut ws, board, ops).unwrap_err();
    assert!(error.contains("composition_create"), "{error}");
    let empty = json!([{ "op": "composition_create", "frame": "Film" },
        { "op": "composition_update", "fit_to_content": true }]);
    assert!(motion(&mut ws, board, empty).unwrap_err().contains("nothing to fit"));
}

#[test]
fn an_instance_inside_a_nested_scene_plays_at_the_scenes_time() {
    let (mut ws, board) = scenes();
    // A badge component that fades in over 200 ms, placed in the Screen and started 400 ms into it.
    let ops = json!([
        { "op": "insert", "node": { "type": "component", "key": "badge", "name": "Badge", "x": 0, "y": 800,
          "width": 40, "height": 40, "fill": "#F97316" } },
        { "op": "insert", "parent": "Screen", "node": { "type": "instance", "key": "new", "name": "New",
          "component": "@badge", "x": 300, "y": 20 } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    let badge = json!([
        { "op": "composition_create", "frame": "Badge", "duration_ms": 200 },
        { "op": "keys_set", "nodes": ["Badge"], "property": "opacity", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 200, "value": 1 }] },
        { "op": "layer_timing_update", "composition": "Screen", "nodes": ["New"], "shift_ms": 400 }]);
    motion(&mut ws, board, badge).unwrap();
    motion(&mut ws, board, film()).unwrap();
    let doc = doc(&ws, board);
    let film = id(doc, "Film");
    let nested_badge = id(doc, "Film/Screen/New");
    // The Screen starts at 1000 ms in the film, the badge 400 ms into the Screen: halfway at 1500 ms.
    assert_eq!(shown(doc, film, nested_badge, 1400.0).0, 0.0);
    assert_eq!(shown(doc, film, nested_badge, 1500.0).0, 0.5);
    assert_eq!(shown(doc, film, nested_badge, 1600.0).0, 1.0);
}
