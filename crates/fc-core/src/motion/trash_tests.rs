//! Deleting a composition (MO1.5): it goes to the project trash with its layers, keys, markers and settings, and
//! restore puts it back with the same id at its place in the frame's list; with its frame gone restore is refused.
//! Deleting the frame takes its compositions along, and restoring the frame brings them back.

use super::tests::{doc, motion, stamp};
use crate::command::{self, Command, ItemsDelete};
use crate::design_tree::{DesignApply, DesignCommand, find};
use crate::journal::{Journal, TransactionKey};
use crate::model::Id;
use crate::trash::{self, RestoreTarget, TrashCommand, TrashEmpty, TrashKind, TrashListArgs, TrashRestore};
use crate::workspace::{BoardId, Workspace};
use serde_json::json;

/// A button frame with Intro, Hover (keyed, with a marker, queued for render) and Outro.
fn button_with_three() -> (Workspace, BoardId, Id) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Buttons");
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "name": "Button", "x": 0, "y": 0, "width": 240,
        "height": 64, "children": [{ "type": "text", "name": "Label", "text": "Trick or treat" }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    let ops = json!([
        { "op": "composition_create", "frame": "Button", "name": "Intro", "duration_ms": 600 },
        { "op": "composition_create", "frame": "Button", "name": "Hover", "duration_ms": 200, "fps": 24 },
        { "op": "keys_set", "nodes": ["Button/Label"], "property": "scale", "keys": [
            { "time_ms": 0, "value": 1 }, { "time_ms": 200, "value": 1.1 }] },
        { "op": "marker_add", "time_ms": 100, "name": "Peak" },
        { "op": "render_queue_add" },
        { "op": "composition_create", "frame": "Button", "name": "Outro", "duration_ms": 400 },
    ]);
    motion(&mut ws, board, ops).unwrap();
    let frame = find::by_path(&doc(&ws, board).clone(), "Button", None)[0];
    (ws, board, frame)
}

fn names(ws: &Workspace, board: BoardId) -> Vec<String> {
    doc(ws, board).timeline.compositions.iter().map(|composition| composition.name.clone()).collect()
}

fn restore(ws: &mut Workspace) -> Result<(), String> {
    let entries = vec![ws.trash.last().unwrap().id];
    let command = Command::Trash(TrashCommand::Restore(TrashRestore { entries }));
    command::apply(ws, &command, &stamp()).map(|_| ()).map_err(|error| error.0)
}

fn queued_is_missing(ws: &Workspace, board: BoardId) -> bool {
    let timeline = &doc(ws, board).timeline;
    timeline.composition_by_id(timeline.render_queue[0].composition).is_none()
}

#[test]
fn a_deleted_composition_goes_to_the_trash_and_restore_gives_it_back_identical() {
    let (mut ws, board, _) = button_with_three();
    let hover = doc(&ws, board).timeline.compositions[1].clone();
    motion(&mut ws, board, json!([{ "op": "composition_delete", "composition": "Hover" }])).unwrap();
    assert_eq!(names(&ws, board), ["Intro", "Outro"]);
    assert!(queued_is_missing(&ws, board), "the queue item shows Composition missing");
    let rows = trash::list(&ws, &TrashListArgs::default());
    assert_eq!(rows[0].kind, TrashKind::Composition);
    assert_eq!(rows[0].label, "Composition “Hover” of “Button”");
    assert_eq!(rows[0].restores_to, RestoreTarget::OriginalPlace);

    restore(&mut ws).unwrap();
    assert!(ws.trash.is_empty());
    assert_eq!(names(&ws, board), ["Intro", "Hover", "Outro"], "back at its place");
    assert_eq!(doc(&ws, board).timeline.compositions[1], hover, "same id, layers, keys, markers and settings");
    assert!(!queued_is_missing(&ws, board), "the queue item renders again");
}

#[test]
fn restoring_a_composition_whose_frame_is_gone_is_refused() {
    let (mut ws, board, frame) = button_with_three();
    motion(&mut ws, board, json!([{ "op": "composition_delete", "composition": "Hover" }])).unwrap();
    let hover_entry = ws.trash[0].id;
    command::apply(&mut ws, &Command::ItemsDelete(ItemsDelete { board, items: vec![frame] }), &stamp()).unwrap();
    let rows = trash::list(&ws, &TrashListArgs::default());
    let hover_row = rows.iter().find(|row| row.entry == hover_entry).unwrap();
    assert_eq!(hover_row.restores_to, RestoreTarget::NeedsFrame);
    let command = Command::Trash(TrashCommand::Restore(TrashRestore { entries: vec![hover_entry] }));
    let error = command::apply(&mut ws, &command, &stamp()).unwrap_err().0;
    assert!(error.contains("frame “Button”") && error.contains("restore the frame first"), "{error}");
    assert_eq!(ws.trash.len(), 2, "nothing changed");
}

#[test]
fn deleting_the_frame_trashes_its_compositions_and_restoring_it_brings_them_back() {
    let (mut ws, board, frame) = button_with_three();
    let before = doc(&ws, board).timeline.compositions.clone();
    command::apply(&mut ws, &Command::ItemsDelete(ItemsDelete { board, items: vec![frame] }), &stamp()).unwrap();
    assert!(doc(&ws, board).timeline.compositions.is_empty());
    restore(&mut ws).unwrap();
    assert_eq!(doc(&ws, board).timeline.compositions, before);
}

#[test]
fn emptying_the_trash_drops_a_deleted_composition_for_good() {
    let (mut ws, board, _) = button_with_three();
    motion(&mut ws, board, json!([{ "op": "composition_delete", "composition": "Hover" }])).unwrap();
    let empty = Command::Trash(TrashCommand::Empty(TrashEmpty { project: None, deleted_by: None }));
    command::apply(&mut ws, &empty, &stamp()).unwrap();
    assert!(ws.trash.is_empty());
    assert_eq!(names(&ws, board), ["Intro", "Outro"]);
    assert!(queued_is_missing(&ws, board));
}

#[test]
fn a_composition_named_again_on_its_frame_is_refused_until_renamed() {
    let (mut ws, board, _) = button_with_three();
    motion(&mut ws, board, json!([{ "op": "composition_delete", "composition": "Hover" }])).unwrap();
    motion(&mut ws, board, json!([{ "op": "composition_create", "frame": "Button", "name": "Hover" }])).unwrap();
    let error = restore(&mut ws).unwrap_err();
    assert!(error.contains("already has a composition named “Hover”"), "{error}");
}

#[test]
fn undoing_a_composition_delete_takes_it_back_out_of_the_trash() {
    let (mut ws, board, _) = button_with_three();
    let before = doc(&ws, board).timeline.compositions.clone();
    let mut journal = Journal::new(&ws);
    let delete = serde_json::from_value(json!({ "board": board, "ops": [
        { "op": "composition_delete", "composition": "Hover" }] })).unwrap();
    let command = Command::Motion(crate::motion::MotionCommand::Apply(delete));
    journal.apply(&mut ws, &command, &stamp(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    assert_eq!(ws.trash.len(), 1);
    journal.undo(&mut ws);
    assert!(ws.trash.is_empty());
    assert_eq!(doc(&ws, board).timeline.compositions, before);
}
