//! Headless tests of the Pen tool in the viewer (G: clicks add points, a path ends with a double-click, Enter, a
//! click on its first point or another tool; Escape drops the points).

use super::tests::Harness;
use super::timeline::rows::Row;
use super::viewer::CreateTool;
use super::{MotionTool, bars};
use eframe::egui::{self, Key, Modifiers, PointerButton, Pos2, vec2};
use fc_core::{Id, ItemKind, V2, v2};

fn button(at: Pos2, is_pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: is_pressed, modifiers: Modifiers::NONE }
}

fn click(harness: &mut Harness, at: Pos2) {
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.frame(vec![button(at, true)]);
    harness.frame(vec![button(at, false)]);
}

/// Two quick clicks in one place: egui reads them as a double-click.
fn double_click(harness: &mut Harness, at: Pos2) {
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    for _ in 0..2 {
        harness.frame(vec![button(at, true)]);
        harness.frame(vec![button(at, false)]);
    }
}

fn tap(harness: &mut Harness, key: Key) {
    harness.press(key, Modifiers::NONE);
}

fn screen_of(harness: &Harness, world: V2) -> Pos2 {
    harness.app.motion_ui.viewer.cam.to_screen(harness.app.motion_ui.viewer.rect.0, world)
}

/// The frame's top-left corner, in world units.
fn frame_corner(harness: &Harness) -> V2 {
    let frame = super::active_frame(&harness.app).expect("a composition is open");
    let transform = harness.app.doc.item(frame).unwrap().transform;
    transform.pos - transform.size * 0.5
}

/// Pen clicks at `offsets` from the frame's top-left corner.
fn start_pen(harness: &mut Harness, offsets: &[V2]) -> Vec<Pos2> {
    harness.frame(vec![]);
    tap(harness, Key::G);
    assert_eq!(harness.app.motion_ui.viewer.create_tool, CreateTool::Pen);
    let corner = frame_corner(harness);
    let points: Vec<Pos2> = offsets.iter().map(|offset| screen_of(harness, corner + *offset)).collect();
    for point in &points {
        assert!(harness.app.motion_ui.viewer.rect.0.contains(*point), "{point:?} is out of the viewer");
        click(harness, *point);
    }
    points
}

fn paths(harness: &Harness) -> Vec<Id> {
    harness
        .app
        .doc
        .items
        .iter()
        .filter(|item| matches!(item.kind, ItemKind::Path { .. }))
        .map(|item| item.id)
        .collect()
}

/// The one path the Pen made: a layer of the composition's frame, selected, stroked, starting at the playhead.
fn assert_is_a_layer(harness: &Harness) -> Id {
    let paths = paths(harness);
    assert_eq!(paths.len(), 1, "the pen made one path");
    let path = paths[0];
    let frame = super::active_frame(&harness.app);
    assert_eq!(super::top_frame_of(&harness.app, path), frame, "the path is a layer of the composition's frame");
    assert_eq!(harness.app.doc.item(path).unwrap().frame, frame);
    assert_eq!(harness.app.sel.items, vec![path], "the new layer is selected");
    let style = &harness.app.doc.item(path).unwrap().style;
    assert!(style.stroke_width > 0.0 && style.stroke.0[3] > 0, "the stroke shows");
    let rows = super::timeline::rows::build(&harness.app.doc, harness.composition(), &harness.app.motion_ui.timeline);
    let has_row = rows.iter().any(|row| matches!(row, Row::Layer { node, .. } if *node == path));
    assert!(has_row, "the timeline has a row for it");
    assert!(!harness.app.motion_ui.viewer.pen_draft.is_started());
    path
}

/// Three points well inside the 400 × 300 frame, as offsets from its top-left corner.
fn triangle() -> [V2; 3] {
    [v2(40.0, 40.0), v2(200.0, 60.0), v2(120.0, 220.0)]
}

#[test]
fn a_double_click_ends_the_pen_path_as_one_layer_of_the_frame_and_one_undo_step() {
    let mut harness = Harness::new("pen-double-click");
    harness.app.commit_history();
    let points = start_pen(&mut harness, &triangle());
    assert_eq!(harness.app.motion_ui.viewer.pen_draft.points().len(), 3, "the points wait for the end");
    double_click(&mut harness, points[2] + vec2(30.0, 10.0));
    harness.frame(vec![]);
    harness.app.commit_history();
    let path = assert_is_a_layer(&harness);
    let ItemKind::Path { points, closed } = &harness.app.doc.item(path).unwrap().kind else { panic!("a path") };
    assert_eq!((points.len(), *closed), (4, false), "the double-click's first click is the last point");
    assert_eq!(harness.app.motion_ui.viewer.create_tool, CreateTool::None);

    harness.app.undo();
    assert!(paths(&harness).is_empty(), "one undo takes the whole path away");
}

#[test]
fn enter_ends_the_pen_path_instead_of_renaming_a_layer() {
    let mut harness = Harness::new("pen-enter");
    let button_layer = harness.id("button");
    harness.app.sel.set(button_layer);
    start_pen(&mut harness, &triangle());
    tap(&mut harness, Key::Enter);
    harness.frame(vec![]);
    assert_is_a_layer(&harness);
    assert!(harness.app.motion_ui.timeline.renaming.is_none(), "Enter did not start a rename");
}

#[test]
fn a_click_on_the_first_point_closes_the_path_and_gives_it_a_fill() {
    let mut harness = Harness::new("pen-close");
    let points = start_pen(&mut harness, &triangle());
    click(&mut harness, points[0]);
    harness.frame(vec![]);
    let path = assert_is_a_layer(&harness);
    let item = harness.app.doc.item(path).unwrap();
    let ItemKind::Path { points, closed } = &item.kind else { panic!("a path") };
    assert_eq!((points.len(), *closed), (3, true));
    assert!(item.style.fill.0[3] > 0, "a closed path is filled");
}

#[test]
fn picking_another_tool_keeps_a_path_of_two_points_or_more_and_the_new_tool() {
    let mut harness = Harness::new("pen-switch");
    start_pen(&mut harness, &triangle()[..2]);
    bars::set_tool(&mut harness.app, MotionTool::Hand);
    harness.frame(vec![]);
    harness.frame(vec![]);
    assert_is_a_layer(&harness);
    assert_eq!(harness.app.motion_ui.tool, MotionTool::Hand, "the tool that was picked stays");
}

#[test]
fn a_single_point_makes_nothing_when_the_tool_changes() {
    let mut harness = Harness::new("pen-one-point");
    start_pen(&mut harness, &triangle()[..1]);
    bars::set_tool(&mut harness.app, MotionTool::Select);
    harness.frame(vec![]);
    harness.frame(vec![]);
    assert!(paths(&harness).is_empty());
    assert!(!harness.app.motion_ui.viewer.pen_draft.is_started());
}

#[test]
fn escape_drops_the_points_and_a_second_escape_leaves_the_tool() {
    let mut harness = Harness::new("pen-escape");
    start_pen(&mut harness, &triangle());
    tap(&mut harness, Key::Escape);
    harness.frame(vec![]);
    assert!(paths(&harness).is_empty(), "Escape makes no path");
    assert!(!harness.app.motion_ui.viewer.pen_draft.is_started());
    assert_eq!(harness.app.motion_ui.viewer.create_tool, CreateTool::Pen, "the first Escape keeps the tool");
    tap(&mut harness, Key::Escape);
    assert_eq!(harness.app.motion_ui.viewer.create_tool, CreateTool::None);
}

#[test]
fn a_path_drawn_beside_the_frame_still_becomes_a_layer_of_the_frame() {
    let mut harness = Harness::new("pen-outside");
    // Both points are right of the 400-wide frame (and below the viewer's toolbar): the path's centre is outside it.
    let outside = [v2(420.0, 150.0), v2(470.0, 250.0)];
    harness.frame(vec![]);
    harness.app.motion_ui.viewer.cam.zoom = 0.5;
    harness.frame(vec![]);
    start_pen(&mut harness, &outside);
    tap(&mut harness, Key::Enter);
    harness.frame(vec![]);
    assert_is_a_layer(&harness);
}

#[test]
fn a_path_left_in_another_composition_is_not_made_in_this_one() {
    let mut harness = Harness::new("pen-other-frame");
    start_pen(&mut harness, &triangle());
    harness.app.motion_ui.viewer.pen_draft.frame = Some(Id::MAX);
    tap(&mut harness, Key::Enter);
    harness.frame(vec![]);
    assert!(paths(&harness).is_empty());
}
