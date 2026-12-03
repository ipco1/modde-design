//! Markers, the work area and render ranges (MOA13): `marker_add`, `marker_update`, `marker_delete`,
//! `work_area_set`, `render_queue_add` / `render_queue_update` with a range, and what they read and render.

use super::composition::Repeat;
use super::markers::{MarkerColor, RenderRange, TimeSpan, frame_times};
use super::read::{self, TimelineRead};
use super::tests::{doc, motion, screen};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

/// The small screen as a 2400 ms composition at 30 fps, with the toast's intro on the sidebar.
fn composition() -> (Workspace, BoardId) {
    let (mut ws, board, _) = screen();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 2400, "fps": 30 },
        { "op": "animate", "nodes": ["@sidebar"], "style": "fade_in", "duration_ms": 600 }
    ]))
    .unwrap();
    (ws, board)
}

fn first(ws: &Workspace, board: BoardId) -> &super::Composition {
    &doc(ws, board).timeline.compositions[0]
}

/// The intro's end and the loop's end, by name.
fn two_markers(ws: &mut Workspace, board: BoardId) {
    motion(ws, board, json!([
        { "op": "marker_add", "name": "Intro end", "time_ms": 600 },
        { "op": "marker_add", "name": "Loop end", "time_ms": 1800, "color": "purple", "note": "back to the intro end" }
    ]))
    .unwrap();
}

#[test]
fn marker_add_puts_named_markers_on_the_ruler_and_returns_their_ids() {
    let (mut ws, board) = composition();
    let outcome = motion(&mut ws, board, json!([
        { "op": "marker_add", "name": "Intro end", "time_ms": 600 },
        { "op": "marker_add", "name": "Loop end", "time_ms": 1800, "color": "purple" }
    ]))
    .unwrap();
    assert_eq!(outcome.parts, vec![1, 2]);
    let markers = &first(&ws, board).markers;
    assert_eq!(markers.len(), 2);
    assert_eq!((markers[0].name.as_str(), markers[0].time_ms, markers[0].layer), ("Intro end", 600.0, None));
    assert_eq!(markers[1].color, MarkerColor::Purple);
}

#[test]
fn a_layer_marker_moves_with_its_layer_bar() {
    let (mut ws, board) = composition();
    let add = json!([{ "op": "marker_add", "name": "Beat", "time_ms": 300, "layer": "@sidebar" }]);
    motion(&mut ws, board, add).unwrap();
    motion(&mut ws, board, json!([{ "op": "layer_timing_update", "nodes": ["@sidebar"], "shift_ms": 200 }])).unwrap();
    let composition = first(&ws, board);
    let marker = &composition.markers[0];
    assert!(marker.layer.is_some());
    assert_eq!(composition.marker_time_ms(marker), 500.0);
    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    assert_eq!(view.compositions[0].markers[0].time_ms, 500.0);
    assert_eq!(view.compositions[0].markers[0].layer_path.as_deref(), Some("Screen/Sidebar"));
}

#[test]
fn marker_update_and_delete_find_a_marker_by_name() {
    let (mut ws, board) = composition();
    two_markers(&mut ws, board);
    motion(&mut ws, board, json!([
        { "op": "marker_update", "marker": "Loop end", "time_ms": 2000, "duration_ms": 0.4, "name": "Outro start" }
    ]))
    .unwrap();
    let marker = &first(&ws, board).markers[1];
    assert_eq!((marker.name.as_str(), marker.time_ms, marker.duration_ms), ("Outro start", 2000.0, 0.0));
    motion(&mut ws, board, json!([{ "op": "marker_delete", "markers": ["Intro end"] }])).unwrap();
    assert_eq!(first(&ws, board).markers.len(), 1);
}

#[test]
fn a_name_used_twice_is_refused_as_a_reference_and_the_id_works() {
    let (mut ws, board) = composition();
    motion(&mut ws, board, json!([
        { "op": "marker_add", "name": "Beat", "time_ms": 100 },
        { "op": "marker_add", "name": "Beat", "time_ms": 200 }
    ]))
    .unwrap();
    let error = motion(&mut ws, board, json!([{ "op": "marker_delete", "markers": ["Beat"] }])).unwrap_err();
    assert!(error.contains("several markers"), "{error}");
    motion(&mut ws, board, json!([{ "op": "marker_delete", "markers": [2] }])).unwrap();
    assert_eq!(first(&ws, board).markers.len(), 1);
}

#[test]
fn bad_marker_input_is_refused_and_changes_nothing() {
    let (mut ws, board) = composition();
    let before = first(&ws, board).clone();
    for ops in [
        json!([{ "op": "marker_add", "time_ms": f32::MAX }]),
        json!([{ "op": "marker_add", "time_ms": 10, "duration_ms": -1 }]),
        json!([{ "op": "marker_add", "time_ms": 10, "name": "x".repeat(300) }]),
        json!([{ "op": "marker_add", "time_ms": 10, "layer": "Summary/*" }]),
        json!([{ "op": "marker_add", "time_ms": 10 }, { "op": "marker_add", "time_ms": 20, "id": 1 }]),
        json!([{ "op": "marker_update", "marker": "Nope", "time_ms": 10 }]),
    ] {
        assert!(motion(&mut ws, board, ops.clone()).is_err(), "{ops}");
        assert_eq!(first(&ws, board), &before);
    }
}

#[test]
fn work_area_set_between_two_markers_and_b_n_at_the_playhead() {
    let (mut ws, board) = composition();
    two_markers(&mut ws, board);
    motion(&mut ws, board, json!([{ "op": "work_area_set", "from_marker": "Intro end", "to_marker": "Loop end" }]))
        .unwrap();
    assert_eq!(first(&ws, board).work_area, Some(TimeSpan { start_ms: 600.0, end_ms: 1800.0 }));
    // N before the start: the start goes to 0 (After Effects).
    motion(&mut ws, board, json!([{ "op": "work_area_set", "end_ms": 300 }])).unwrap();
    assert_eq!(first(&ws, board).work_area, Some(TimeSpan { start_ms: 0.0, end_ms: 300.0 }));
    // B past the end: the end goes to the composition's end.
    motion(&mut ws, board, json!([{ "op": "work_area_set", "start_ms": 1000 }])).unwrap();
    assert_eq!(first(&ws, board).work_area, Some(TimeSpan { start_ms: 1000.0, end_ms: 2400.0 }));
    motion(&mut ws, board, json!([{ "op": "work_area_set", "clear": true }])).unwrap();
    assert_eq!(first(&ws, board).work_area, None);
}

#[test]
fn work_area_set_takes_a_span_marker_and_refuses_an_instant() {
    let (mut ws, board) = composition();
    motion(&mut ws, board, json!([
        { "op": "marker_add", "name": "Loop", "time_ms": 600, "duration_ms": 1200 },
        { "op": "marker_add", "name": "Beat", "time_ms": 900 },
        { "op": "work_area_set", "marker": "Loop" }
    ]))
    .unwrap();
    assert_eq!(first(&ws, board).work_area, Some(TimeSpan { start_ms: 600.0, end_ms: 1800.0 }));
    assert!(motion(&mut ws, board, json!([{ "op": "work_area_set", "marker": "Beat" }])).is_err());
    assert!(motion(&mut ws, board, json!([{ "op": "work_area_set", "start_ms": 500, "end_ms": 500 }])).is_err());
}

#[test]
fn the_work_area_is_read_inside_a_shortened_composition() {
    let (mut ws, board) = composition();
    motion(&mut ws, board, json!([
        { "op": "work_area_set", "start_ms": 600, "end_ms": 1800 },
        { "op": "composition_update", "duration_ms": 1200 }
    ]))
    .unwrap();
    assert_eq!(first(&ws, board).play_span(), TimeSpan { start_ms: 600.0, end_ms: 1200.0 });
}

#[test]
fn playback_loops_inside_the_work_area() {
    let span = TimeSpan { start_ms: 600.0, end_ms: 1800.0 };
    assert_eq!(span.time_at(Repeat::Loop, 0.0), 600.0);
    assert_eq!(span.time_at(Repeat::Loop, 1300.0), 700.0);
    assert_eq!(span.time_at(Repeat::Once, 5000.0), 1800.0);
    assert_eq!(span.time_at(Repeat::PingPong, 1300.0), 1700.0);
}

#[test]
fn a_render_between_two_markers_draws_exactly_the_frames_between_them() {
    let (mut ws, board) = composition();
    two_markers(&mut ws, board);
    let outcome = motion(&mut ws, board, json!([
        { "op": "render_queue_add", "format": "gif", "range": { "from_marker": "Intro end", "to_marker": "Loop end" } }
    ]))
    .unwrap();
    let composition = first(&ws, board);
    let item = doc(&ws, board).timeline.render_queue[0].clone();
    assert_eq!(outcome.items, vec![item.id]);
    assert_eq!(item.range, RenderRange::Markers { from: 1, to: 2 });
    let span = item.range.span(composition).unwrap();
    let times = frame_times(composition, span, composition.fps);
    assert_eq!(times.len(), 36, "1.2 s at 30 fps");
    assert_eq!(times[0], 600.0);
    assert!(times.last().is_some_and(|last| (*last - 1766.667).abs() < 0.01));
}

#[test]
fn a_range_follows_its_markers_and_reports_a_deleted_one() {
    let (mut ws, board) = composition();
    two_markers(&mut ws, board);
    motion(&mut ws, board, json!([
        { "op": "render_queue_add", "range": { "from_marker": "Intro end", "to_marker": "Loop end" } },
        { "op": "marker_update", "marker": "Loop end", "time_ms": 2100 }
    ]))
    .unwrap();
    let item = doc(&ws, board).timeline.render_queue[0].clone();
    assert_eq!(item.range.span(first(&ws, board)).unwrap(), TimeSpan { start_ms: 600.0, end_ms: 2100.0 });
    motion(&mut ws, board, json!([{ "op": "marker_delete", "markers": ["Loop end"] }])).unwrap();
    let error = item.range.span(first(&ws, board)).unwrap_err();
    assert!(error.contains("marker 2"), "{error}");
    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    assert!(view.render_queue[0].error.is_some());
}

#[test]
fn render_queue_update_changes_the_range_and_refuses_a_missing_work_area() {
    let (mut ws, board) = composition();
    let queued = motion(&mut ws, board, json!([{ "op": "render_queue_add" }])).unwrap().items[0];
    let error = motion(&mut ws, board, json!([{ "op": "render_queue_update", "id": queued, "range": "work_area" }]))
        .unwrap_err();
    assert!(error.contains("no work area"), "{error}");
    motion(&mut ws, board, json!([
        { "op": "work_area_set", "start_ms": 600, "end_ms": 1800 },
        { "op": "render_queue_update", "id": queued, "range": "work_area", "format": "lottie" }
    ]))
    .unwrap();
    let item = doc(&ws, board).timeline.render_queue[0].clone();
    assert_eq!((item.range, item.format), (RenderRange::WorkArea, super::output::ExportFormat::Lottie));
    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    let row = &view.render_queue[0];
    assert_eq!((row.start_ms, row.end_ms, row.frames), (Some(600.0), Some(1800.0), Some(36)));
}

#[test]
fn the_whole_composition_renders_as_before() {
    let (ws, board) = composition();
    let composition = first(&ws, board);
    let whole = RenderRange::Whole.span(composition).unwrap();
    assert_eq!(frame_times(composition, whole, 30.0).len(), 72);
}

#[test]
fn markers_and_the_work_area_survive_a_save_and_old_files_have_none() {
    let (mut ws, board) = composition();
    two_markers(&mut ws, board);
    motion(&mut ws, board, json!([{ "op": "work_area_set", "from_marker": 1, "to_marker": 2 }])).unwrap();
    let saved = serde_json::to_value(first(&ws, board)).unwrap();
    let loaded: super::Composition = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(&loaded, first(&ws, board));
    let mut old = saved;
    old.as_object_mut().unwrap().remove("markers");
    old.as_object_mut().unwrap().remove("work_area");
    let loaded: super::Composition = serde_json::from_value(old).unwrap();
    assert!(loaded.markers.is_empty() && loaded.work_area.is_none());
}

#[test]
fn deleting_a_node_drops_its_layer_markers() {
    let (mut ws, board) = composition();
    motion(&mut ws, board, json!([
        { "op": "marker_add", "name": "Beat", "time_ms": 300, "layer": "@sidebar" },
        { "op": "marker_add", "name": "Intro end", "time_ms": 600 }
    ]))
    .unwrap();
    let sidebar = first(&ws, board).markers[0].layer.unwrap();
    ws.board_mut(board).unwrap().doc.timeline.forget(&[sidebar]);
    let names: Vec<&str> = first(&ws, board).markers.iter().map(|marker| marker.name.as_str()).collect();
    assert_eq!(names, vec!["Intro end"]);
}

/// The screen's default composition plus a second one, *Hover* (1000 ms at 30 fps), which the call ends on.
fn with_hover(ws: &mut Workspace, board: BoardId) {
    motion(ws, board, json!([
        { "op": "composition_create", "frame": "@screen", "name": "Hover", "duration_ms": 1000, "fps": 30 },
        { "op": "animate", "nodes": ["@logo"], "style": "fade_in", "duration_ms": 300 }
    ]))
    .unwrap();
}

fn hover(ws: &Workspace, board: BoardId) -> &super::Composition {
    doc(ws, board).timeline.compositions.iter().find(|composition| composition.name == "Hover").unwrap()
}

#[test]
fn markers_and_the_work_area_go_to_the_composition_named_not_to_the_frames_default() {
    let (mut ws, board) = composition();
    with_hover(&mut ws, board);
    motion(&mut ws, board, json!([
        { "op": "marker_add", "composition": "Screen/Hover", "name": "Peak", "time_ms": 200 },
        { "op": "marker_add", "composition": "Hover", "name": "Settle", "time_ms": 700, "layer": "@logo" },
        { "op": "marker_update", "composition": "Hover", "marker": "Peak", "color": "blue" },
        { "op": "work_area_set", "composition": "Hover", "from_marker": "Peak", "to_marker": "Settle" }
    ]))
    .unwrap();
    let hover = hover(&ws, board);
    let names: Vec<&str> = hover.markers.iter().map(|marker| marker.name.as_str()).collect();
    assert_eq!(names, vec!["Peak", "Settle"]);
    assert_eq!(hover.markers[0].color, MarkerColor::Blue);
    assert_eq!(hover.work_area, Some(TimeSpan { start_ms: 200.0, end_ms: 700.0 }));
    let default = first(&ws, board);
    assert!(default.markers.is_empty() && default.work_area.is_none(), "the frame's default is untouched");
    let error = motion(&mut ws, board, json!([{ "op": "marker_delete", "composition": "Screen", "markers": ["Peak"] }]))
        .unwrap_err();
    assert!(error.contains("Peak"), "the frame's name means its default, which has no Peak: {error}");
    motion(&mut ws, board, json!([{ "op": "marker_delete", "composition": "Hover", "markers": ["Peak"] }])).unwrap();
    assert_eq!(hover_markers(&ws, board), vec!["Settle"]);
}

fn hover_markers(ws: &Workspace, board: BoardId) -> Vec<String> {
    hover(ws, board).markers.iter().map(|marker| marker.name.clone()).collect()
}

#[test]
fn a_render_range_on_a_second_composition_resolves_against_that_composition() {
    let (mut ws, board) = composition();
    with_hover(&mut ws, board);
    motion(&mut ws, board, json!([
        { "op": "marker_add", "composition": "Hover", "name": "Peak", "time_ms": 200 },
        { "op": "marker_add", "composition": "Hover", "name": "Settle", "time_ms": 700 },
        { "op": "render_queue_add", "composition": "Hover", "format": "gif",
          "range": { "from_marker": "Peak", "to_marker": "Settle" } }
    ]))
    .unwrap();
    let item = doc(&ws, board).timeline.render_queue[0].clone();
    let hover_id = hover(&ws, board).id();
    assert_ne!(hover_id, first(&ws, board).id());
    assert_eq!(item.composition, hover_id, "the queue item names Hover by its own id");
    // Only Hover has a work area: an update that looked the item up by its frame would find the default and
    // refuse it.
    motion(&mut ws, board, json!([
        { "op": "work_area_set", "composition": "Hover", "start_ms": 100, "end_ms": 400 },
        { "op": "render_queue_update", "id": item.id, "range": "work_area" }
    ]))
    .unwrap();
    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    let row = &view.render_queue[0];
    assert_eq!((row.composition, row.error.as_deref()), (hover_id, None));
    assert_eq!((row.start_ms, row.end_ms, row.frames), (Some(100.0), Some(400.0), Some(9)), "0.3 s at 30 fps");
}
