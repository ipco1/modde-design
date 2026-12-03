//! The render queue after an item is added (MO22, MO23): per-item settings, the checkbox, output modules, reorder
//! and duplicate, and what a composition's output hands to the items it queues.

use super::markers::RenderRange;
use super::output::{ExportFormat, FitMode, FixedSize, Overwrite, Quality};
use super::read::{self, TimelineRead};
use super::tests::{doc, motion, screen};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

fn queued() -> (Workspace, BoardId) {
    let (mut ws, board, _) = screen();
    motion(&mut ws, board, json!([
        { "op": "composition_create", "frame": "@screen", "duration_ms": 2400, "fps": 30 },
        { "op": "animate", "nodes": ["@sidebar"], "style": "fade_in", "duration_ms": 600 }
    ]))
    .unwrap();
    (ws, board)
}

fn queue(ws: &Workspace, board: BoardId) -> &[super::output::RenderItem] {
    &doc(ws, board).timeline.render_queue
}

fn ids(ws: &Workspace, board: BoardId) -> Vec<u64> {
    queue(ws, board).iter().map(|item| item.id).collect()
}

fn add_three(ws: &mut Workspace, board: BoardId) {
    motion(ws, board, json!([
        { "op": "render_queue_add" }, { "op": "render_queue_add" }, { "op": "render_queue_add" }
    ]))
    .unwrap();
}

#[test]
fn a_new_item_is_checked_and_has_no_overrides() {
    let (mut ws, board) = queued();
    motion(&mut ws, board, json!([{ "op": "render_queue_add" }])).unwrap();
    let item = &queue(&ws, board)[0];
    assert!(item.enabled);
    assert_eq!((item.fps, item.quality, item.fixed_size, item.overwrite), (None, Quality::Best, None, Overwrite::Ask));
    assert!(item.extra_formats.is_empty() && item.folder.is_none() && item.name.is_none());
}

#[test]
fn an_item_keeps_its_own_checkbox_fps_quality_and_fixed_size() {
    let (mut ws, board) = queued();
    motion(&mut ws, board, json!([
        { "op": "render_queue_add", "fps": 24, "quality": "draft", "enabled": false,
          "fixed_size": { "width": 1080, "height": 1080, "mode": "crop" } }
    ]))
    .unwrap();
    let item = queue(&ws, board)[0].clone();
    assert_eq!((item.enabled, item.fps, item.quality), (false, Some(24.0), Quality::Draft));
    assert_eq!(item.fixed_size, Some(FixedSize { width: 1080, height: 1080, mode: FitMode::Crop }));
    motion(&mut ws, board, json!([
        { "op": "render_queue_update", "id": item.id, "enabled": true, "fps": null, "fixed_size": null }
    ]))
    .unwrap();
    let item = &queue(&ws, board)[0];
    assert_eq!((item.enabled, item.fps, item.fixed_size), (true, None, None));
    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    let row = &view.render_queue[0];
    assert_eq!((row.fps, row.fps_is_own), (Some(30.0), false), "the composition's fps shows when there is no own");
}

#[test]
fn settings_outside_what_a_render_accepts_are_refused_and_change_nothing() {
    let (mut ws, board) = queued();
    motion(&mut ws, board, json!([{ "op": "render_queue_add" }])).unwrap();
    let before = queue(&ws, board).to_vec();
    for bad in [
        json!({ "fps": 0 }),
        json!({ "fps": 500 }),
        json!({ "fixed_size": { "width": 0, "height": 10 } }),
        json!({ "fixed_size": { "width": 10, "height": 5000 } }),
        json!({ "folder": "../outside" }),
        json!({ "folder": "/tmp" }),
        json!({ "name": "{nope}" }),
        json!({ "scale": 8 }),
    ] {
        let mut op = json!({ "op": "render_queue_update", "id": 1 });
        op.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
        assert!(motion(&mut ws, board, json!([op])).is_err(), "{bad} should be refused");
    }
    assert_eq!(queue(&ws, board), before.as_slice());
}

#[test]
fn an_item_has_several_output_modules_a_folder_a_name_and_an_overwrite_rule() {
    let (mut ws, board) = queued();
    motion(&mut ws, board, json!([
        { "op": "render_queue_add", "format": "mp4", "extra_formats": ["gif", "mp4", "gif"],
          "folder": "renders\\ads", "name": "{composition}-{size}", "overwrite": "rename" }
    ]))
    .unwrap();
    let item = &queue(&ws, board)[0];
    assert_eq!(item.formats(), vec![ExportFormat::Mp4, ExportFormat::Gif]);
    assert_eq!(item.folder.as_deref(), Some("renders/ads"));
    assert_eq!((item.name.as_deref(), item.overwrite), (Some("{composition}-{size}"), Overwrite::Rename));
    motion(&mut ws, board, json!([{ "op": "render_queue_update", "id": 1, "format": "gif" }])).unwrap();
    assert_eq!(queue(&ws, board)[0].formats(), vec![ExportFormat::Gif], "the first module isn't also an extra one");
    motion(&mut ws, board, json!([{ "op": "render_queue_update", "id": 1, "folder": null, "name": null }])).unwrap();
    let view = read::timeline(doc(&ws, board), &TimelineRead { board, ..Default::default() }).unwrap();
    assert_eq!((view.render_queue[0].folder.as_str(), view.render_queue[0].name.as_deref()), ("renders", None));
}

#[test]
fn items_move_before_another_or_to_the_end() {
    let (mut ws, board) = queued();
    add_three(&mut ws, board);
    motion(&mut ws, board, json!([{ "op": "render_queue_move", "id": 3, "before": 1 }])).unwrap();
    assert_eq!(ids(&ws, board), vec![3, 1, 2]);
    motion(&mut ws, board, json!([{ "op": "render_queue_move", "id": 3 }])).unwrap();
    assert_eq!(ids(&ws, board), vec![1, 2, 3]);
    motion(&mut ws, board, json!([{ "op": "render_queue_move", "id": 1, "before": 3 }])).unwrap();
    assert_eq!(ids(&ws, board), vec![2, 1, 3], "moving down puts it right before the target");
    let error = motion(&mut ws, board, json!([{ "op": "render_queue_move", "id": 9 }])).unwrap_err();
    assert!(error.contains("does not exist"), "{error}");
    assert!(motion(&mut ws, board, json!([{ "op": "render_queue_move", "id": 1, "before": 9 }])).is_err());
}

#[test]
fn a_duplicate_has_the_same_settings_sits_after_its_original_and_is_checked() {
    let (mut ws, board) = queued();
    add_three(&mut ws, board);
    motion(&mut ws, board, json!([
        { "op": "render_queue_update", "id": 2, "format": "gif", "fps": 12, "enabled": false, "name": "loop" }
    ]))
    .unwrap();
    let outcome = motion(&mut ws, board, json!([{ "op": "render_queue_duplicate", "ids": [2] }])).unwrap();
    assert_eq!(outcome.items, vec![4]);
    assert_eq!(ids(&ws, board), vec![1, 2, 4, 3]);
    let (original, copy) = (&queue(&ws, board)[1], &queue(&ws, board)[2]);
    assert!(!original.enabled && copy.enabled);
    assert_eq!((copy.format, copy.fps, copy.name.as_deref()), (ExportFormat::Gif, Some(12.0), Some("loop")));
    assert!(motion(&mut ws, board, json!([{ "op": "render_queue_duplicate", "ids": [] }])).is_err());
}

#[test]
fn a_composition_hands_its_range_and_fixed_size_to_the_items_it_queues() {
    let (mut ws, board) = queued();
    motion(&mut ws, board, json!([
        { "op": "composition_update", "range": { "start_ms": 600, "end_ms": 1800 },
          "fixed_size": { "width": 1080, "height": 1350, "mode": "fit" } },
        { "op": "render_queue_add" },
        { "op": "render_queue_add", "range": "whole" }
    ]))
    .unwrap();
    let range = RenderRange::Custom { start_ms: 600.0, end_ms: 1800.0 };
    assert_eq!(queue(&ws, board)[0].range, range);
    assert_eq!(queue(&ws, board)[0].fixed_size.map(|size| size.height), Some(1350));
    assert_eq!(queue(&ws, board)[1].range, RenderRange::Whole, "a range named in the call wins");
    let view = read::list(doc(&ws, board));
    let output = view.compositions[0].output.as_ref().unwrap();
    assert_eq!((output.range, output.fixed_size.map(|size| size.width)), (range, Some(1080)));
    motion(&mut ws, board, json!([{ "op": "composition_update", "fixed_size": null, "range": "whole" }])).unwrap();
    let output = &doc(&ws, board).timeline.compositions[0].output;
    assert!(output.is_default(), "a composition back to its defaults writes nothing");
}

#[test]
fn a_range_past_the_composition_is_refused_on_the_composition_too() {
    let (mut ws, board) = queued();
    let error = motion(&mut ws, board, json!([
        { "op": "composition_update", "range": { "start_ms": 9000, "end_ms": 9500 } }
    ]))
    .unwrap_err();
    assert!(error.contains("holds no time"), "{error}");
}
