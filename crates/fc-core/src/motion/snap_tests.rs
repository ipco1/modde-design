//! The time grid (MO13.4, `time_grid_set`) and the snap targets (MO13.3).

use super::Composition;
use super::read::{self, TimelineRead};
use super::snap::{SnapSource, SnapTargets, TimeGrid};
use super::tests::{doc, motion, screen};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

/// A 1000 ms composition at 10 fps (a frame is 100 ms) with a fade on the sidebar and a marker at 700 ms.
fn composition() -> (Workspace, BoardId) {
    let (mut ws, board, _) = screen();
    motion(
        &mut ws,
        board,
        json!([
            { "op": "composition_create", "frame": "@screen", "duration_ms": 1000, "fps": 10 },
            { "op": "animate", "nodes": ["@sidebar"], "style": "fade_in", "duration_ms": 400 },
            { "op": "marker_add", "name": "Beat", "time_ms": 700 }
        ]),
    )
    .unwrap();
    (ws, board)
}

fn first(ws: &Workspace, board: BoardId) -> &Composition {
    &doc(ws, board).timeline.compositions[0]
}

#[test]
fn a_new_composition_snaps_to_every_frame() {
    let (ws, board) = composition();
    let composition = first(&ws, board);
    assert_eq!(composition.time_grid, TimeGrid::Frames(1));
    assert_eq!(composition.grid_snap(149.0), 100.0);
    assert_eq!(composition.grid_snap(151.0), 200.0);
    assert_eq!(composition.grid_step_ms(), Some(100.0));
}

#[test]
fn a_grid_of_five_frames_snaps_to_multiples_of_five_frames() {
    let (mut ws, board) = composition();
    motion(&mut ws, board, json!([{ "op": "time_grid_set", "grid": { "frames": 5 } }])).unwrap();
    let composition = first(&ws, board);
    assert_eq!(composition.grid_snap(240.0), 0.0);
    assert_eq!(composition.grid_snap(260.0), 500.0);
    assert_eq!(composition.grid_snap_delta(480.0), 500.0, "a move is whole steps");
    assert_eq!(composition.snap(260.0), 300.0, "`snap` stays the frame grid");
}

#[test]
fn with_the_grid_off_a_time_stays_where_it_is() {
    let (mut ws, board) = composition();
    motion(&mut ws, board, json!([{ "op": "time_grid_set", "grid": "off" }])).unwrap();
    let composition = first(&ws, board);
    assert_eq!(composition.grid_snap(123.4), 123.4);
    assert_eq!(composition.grid_step_ms(), None);
}

#[test]
fn a_grid_step_outside_one_to_the_limit_is_refused_and_nothing_changes() {
    let (mut ws, board) = composition();
    for step in [0, 241] {
        let error = motion(&mut ws, board, json!([{ "op": "time_grid_set", "grid": { "frames": step } }])).unwrap_err();
        assert!(error.contains("grid step is 1 to 240"), "{error}");
    }
    assert_eq!(first(&ws, board).time_grid, TimeGrid::Frames(1));
}

#[test]
fn the_grid_is_read_back_only_when_it_is_not_the_default_and_survives_a_save() {
    let (mut ws, board) = composition();
    let list = |ws: &Workspace| read::list(doc(ws, board)).compositions[0].time_grid;
    assert_eq!(list(&ws), None);
    motion(&mut ws, board, json!([{ "op": "time_grid_set", "grid": "off" }])).unwrap();
    assert_eq!(list(&ws), Some(TimeGrid::Off));
    let saved = serde_json::to_string(first(&ws, board)).unwrap();
    let loaded: Composition = serde_json::from_str(&saved).unwrap();
    assert_eq!(loaded.time_grid, TimeGrid::Off);
    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    assert_eq!(view.compositions[0].time_grid, Some(TimeGrid::Off));
}

#[test]
fn targets_are_the_playhead_keys_layer_ends_markers_and_the_work_area_ends() {
    let (mut ws, board) = composition();
    motion(&mut ws, board, json!([{ "op": "work_area_set", "start_ms": 200, "end_ms": 900 }])).unwrap();
    let composition = first(&ws, board);
    let targets = SnapTargets::collect(composition, 550.0, |_, _| true);
    for wanted in [0.0, 200.0, 400.0, 550.0, 700.0, 900.0, 1000.0] {
        assert_eq!(targets.nearest(wanted + 3.0, 5.0), Some(wanted), "{wanted}");
    }
    assert_eq!(targets.nearest(460.0, 20.0), None, "nothing within 20 ms of 460");
    assert_eq!(targets.snap(460.0, 20.0), 460.0);
}

#[test]
fn the_nearest_target_wins_between_two() {
    let (ws, board) = composition();
    let targets = SnapTargets::collect(first(&ws, board), 500.0, |_, _| true);
    assert_eq!(targets.nearest(596.0, 200.0), Some(500.0), "500 is 96 away, 700 is 104 away");
}

#[test]
fn what_moves_with_the_drag_is_left_out_of_the_targets() {
    let (ws, board) = composition();
    let composition = first(&ws, board);
    let node = composition.layers[0].node;
    let without_own_keys =
        |source: SnapSource, _| !matches!(source, SnapSource::Key { node: key_node, .. } if key_node == node);
    let targets = SnapTargets::collect(composition, 0.0, without_own_keys);
    assert_eq!(targets.nearest(400.0, 5.0), None, "the fade's last key is gone");
    let without_playhead = SnapTargets::collect(composition, 550.0, |source, _| source != SnapSource::Playhead);
    assert_eq!(without_playhead.nearest(550.0, 5.0), None);
}

#[test]
fn a_move_is_adjusted_so_the_closest_moving_thing_lands_on_a_target() {
    let (ws, board) = composition();
    let targets = SnapTargets::collect(first(&ws, board), 0.0, |_, _| true);
    // Keys at 100 and 300 move by 395: the second lands at 695, 5 ms from the marker at 700.
    assert_eq!(targets.snap_move([100.0, 300.0].into_iter(), 395.0, 8.0), Some(400.0));
    assert_eq!(targets.snap_move([100.0, 300.0].into_iter(), 250.0, 8.0), None, "nothing near");
}
