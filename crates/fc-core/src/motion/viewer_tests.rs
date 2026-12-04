//! The viewer's view aids (MO4.3.1, MO4.4, MO4.5, MO2.5) and the Motion pen's `motion_path_draw` (MO2.3.4).

use super::composition::{KeyValue, Property};
use super::tests::{doc, motion, screen};
use super::viewer_view::{
    AUTO_MAX_SIDE_PX, MotionViewerSet, OnionSkin, PreviewResolution, ViewerAids, ghost_opacity, onion_ghosts,
};
use serde_json::json;

fn on(before: u8, after: u8, step_frames: u32) -> OnionSkin {
    OnionSkin { is_on: true, before, after, step_frames, ..OnionSkin::default() }
}

#[test]
fn a_fixed_resolution_applies_while_playing_and_a_paused_viewer_redraws_full() {
    use PreviewResolution::*;
    let scales = |resolution: PreviewResolution, is_playing, full_when_paused| {
        resolution.scale(is_playing, full_when_paused, 1_000.0)
    };
    assert_eq!([Full, Half, Third, Quarter].map(|resolution| scales(resolution, true, true)), [1.0, 0.5, 1.0 / 3.0, 0.25]);
    assert_eq!(scales(Half, false, true), 1.0, "paused: full");
    assert_eq!(scales(Half, false, false), 0.5, "unless the viewer is told to keep it");
    assert_eq!(scales(Auto, false, false), 1.0, "auto is always full while paused");
}

#[test]
fn auto_picks_the_first_resolution_that_fits_the_screen_while_playing() {
    let auto = |side: f32| PreviewResolution::Auto.scale(true, true, side);
    assert_eq!(auto(AUTO_MAX_SIDE_PX), 1.0);
    assert_eq!(auto(AUTO_MAX_SIDE_PX * 2.0), 0.5);
    assert_eq!(auto(AUTO_MAX_SIDE_PX * 3.0), 1.0 / 3.0);
    assert_eq!(auto(AUTO_MAX_SIDE_PX * 9.0), 0.25, "never smaller than a quarter");
}

#[test]
fn the_onion_skin_shows_the_instants_around_the_playhead_that_are_inside_the_composition() {
    // 10 fps: a frame is 100 ms.
    let ghosts = onion_ghosts(&on(2, 2, 1), 100.0, 10.0, 1_000.0);
    let seen: Vec<(f32, u8, bool)> = ghosts.iter().map(|ghost| (ghost.time_ms, ghost.steps, ghost.is_before)).collect();
    assert_eq!(seen, [(0.0, 1, true), (300.0, 2, false), (200.0, 1, false)], "the farthest first; 2 before is cut");
    let spaced = onion_ghosts(&on(1, 1, 5), 500.0, 10.0, 1_000.0);
    assert_eq!(spaced.iter().map(|ghost| ghost.time_ms).collect::<Vec<_>>(), [0.0, 1_000.0], "5 frames apart");
    assert!(onion_ghosts(&OnionSkin { is_on: false, ..on(2, 2, 1) }, 500.0, 10.0, 1_000.0).is_empty());
    assert!(ghost_opacity(1, 3) > ghost_opacity(2, 3) && ghost_opacity(2, 3) > ghost_opacity(3, 3));
    assert!(ghost_opacity(3, 3) > 0.0 && ghost_opacity(4, 3) == 0.0);
}

#[test]
fn view_set_changes_only_what_it_names_and_refuses_bad_values_whole() {
    let mut aids = ViewerAids::default();
    let set: MotionViewerSet = serde_json::from_value(json!({
        "preview_resolution": "third", "safe_areas": true, "grid_size": 32, "onion_skin": true, "onion_before": 3,
        "outside_color": "#112233" }))
    .unwrap();
    aids.apply(&set).unwrap();
    assert_eq!(aids.preview_resolution, PreviewResolution::Third);
    assert!(aids.safe_areas && aids.onion.is_on && !aids.grid && aids.show_paths, "the rest stays");
    assert_eq!((aids.grid_size, aids.onion.before, aids.onion.after), (32.0, 3, 2));
    assert_eq!(aids.outside_color.as_deref(), Some("#112233"));
    aids.apply(&serde_json::from_value(json!({ "outside_color": null })).unwrap()).unwrap();
    assert_eq!(aids.outside_color, None, "null goes back to the theme's");

    let before = aids.clone();
    for bad in [
        json!({ "safe_areas": false, "grid_size": 0 }),
        json!({ "grid": true, "onion_before": 6 }),
        json!({ "grid": true, "onion_step_frames": 0 }),
        json!({ "grid": true, "onion_after_color": "not a colour" }),
    ] {
        let set: MotionViewerSet = serde_json::from_value(bad).unwrap();
        assert!(aids.apply(&set).is_err());
        assert_eq!(aids, before, "a refused change changes nothing");
    }
}

fn path_of(ws: &crate::workspace::Workspace, board: crate::workspace::BoardId, node: crate::Id, property: Property) -> Vec<(f32, f32)> {
    let layer = doc(ws, board).timeline.compositions[0].layer(node).unwrap();
    let track = layer.track(property).unwrap();
    track
        .keys
        .iter()
        .map(|key| match key.value {
            KeyValue::Number(number) => (key.time_ms, number),
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn the_pen_writes_position_keys_that_put_the_node_on_the_clicked_points() {
    let (mut ws, board, names) = screen();
    let sidebar = names["sidebar"];
    let design = doc(&ws, board).item(sidebar).unwrap().transform.pos;
    let ops = json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 3000 },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "x", "keys": [{ "time_ms": 0, "value": 99 }] },
        { "op": "keys_set", "nodes": ["@sidebar"], "property": "opacity", "keys": [
            { "time_ms": 0, "value": 0 }, { "time_ms": 500, "value": 1 }] },
        { "op": "motion_path_draw", "nodes": ["@sidebar"], "start_ms": 200, "step_ms": 400, "points": [
            { "x": design.x + 10.0, "y": design.y + 20.0 },
            { "x": design.x + 110.0, "y": design.y - 20.0, "path_in": [-30, 0], "path_out": [30, 0] },
            { "x": design.x, "y": design.y, "time_ms": 1500 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let x = path_of(&ws, board, sidebar, Property::X);
    let y = path_of(&ws, board, sidebar, Property::Y);
    assert_eq!(x, [(200.0, 10.0), (600.0, 110.0), (1500.0, 0.0)], "the old x key is replaced; offsets from the design");
    assert_eq!(y, [(200.0, 20.0), (600.0, -20.0), (1500.0, 0.0)]);
    let layer = doc(&ws, board).timeline.compositions[0].layer(sidebar).unwrap();
    assert_eq!(layer.track(Property::Opacity).unwrap().keys.len(), 2, "other properties stay");
    let middle = &layer.track(Property::X).unwrap().keys[1];
    assert_eq!((middle.path_in, middle.path_out), (Some(-30.0), Some(30.0)));
    let first = &layer.track(Property::X).unwrap().keys[0];
    assert_eq!(first.path_in, None, "the first point has nothing before it to bend towards");
}

#[test]
fn the_pen_refuses_a_path_it_cannot_draw_and_changes_nothing() {
    let (mut ws, board, _names) = screen();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "@screen" }])).unwrap();
    let draw = |points: serde_json::Value| json!([{ "op": "motion_path_draw", "nodes": ["@sidebar"], "points": points }]);
    let one = motion(&mut ws, board, draw(json!([{ "x": 0, "y": 0 }]))).unwrap_err();
    assert!(one.contains("at least two points"), "{one}");
    let backwards = draw(json!([{ "x": 0, "y": 0, "time_ms": 500 }, { "x": 5, "y": 5, "time_ms": 100 }]));
    assert!(motion(&mut ws, board, backwards).unwrap_err().contains("not after the point before"));
    let huge = draw(json!([{ "x": 0, "y": 0 }, { "x": 1e9, "y": 0 }]));
    assert!(motion(&mut ws, board, huge).is_err());
    assert!(doc(&ws, board).timeline.compositions[0].layers.is_empty(), "no layer was left behind");
}
