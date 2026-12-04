//! Morph, trim path, gradient stops (MO17), property links (MO19.1) and saved styles (MO15.3, MO15.4), through
//! `motion_apply` and the posed board.

use super::evaluate::frame_at;
use super::looks::{self, corner};
use super::pose_cache::PosedBoard;
use super::tests::{doc, motion, stamp};
use crate::design_tree::{DesignApply, DesignCommand};
use crate::model::{Id, Item, ItemKind, PathPoint};
use crate::workspace::{BoardId, Workspace};
use crate::{Command, command};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// A 400 × 300 stage with an ellipse `dot`, a stroked rectangle `box` with a linear red → blue gradient, and two
/// rectangles `a` and `b`, in a composition of 1000 ms.
fn stage() -> (Workspace, BoardId, BTreeMap<String, Id>) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Looks");
    let gradient = json!([{ "kind": { "type": "linear", "angle_degrees": 0, "stops": [
        { "at": 0, "color": [255, 0, 0, 255] }, { "at": 1, "color": [0, 0, 255, 255] }] } }]);
    let ops = json!([{ "op": "insert", "node": { "type": "frame", "key": "stage", "name": "Stage", "width": 400,
        "height": 300, "fill": "#FFFFFF", "children": [
        { "type": "ellipse", "key": "dot", "x": 50, "y": 50, "width": 100, "height": 100, "stroke": "#000000",
          "stroke_width": 4 },
        { "type": "rect", "key": "box", "x": 200, "y": 50, "width": 100, "height": 100, "fills": gradient },
        { "type": "rect", "key": "a", "x": 10, "y": 200, "width": 40, "height": 40, "fill": "#2563EB" },
        { "type": "rect", "key": "b", "x": 100, "y": 200, "width": 40, "height": 40, "fill": "#2563EB" }] } }]);
    let apply: DesignApply = serde_json::from_value(json!({ "board": board, "ops": ops })).unwrap();
    let outcome = command::apply(&mut ws, &Command::Design(DesignCommand::Apply(apply)), &stamp()).unwrap();
    let names = outcome.names;
    let created = json!([{ "op": "composition_create", "frame": "@stage", "duration_ms": 1000, "fps": 30 }]);
    motion(&mut ws, board, created).unwrap();
    (ws, board, names)
}

fn path_length(item: &Item) -> f32 {
    let ItemKind::Path { points, closed } = &item.kind else { panic!("not a path: {:?}", item.kind) };
    Item::path_outline(points, *closed).windows(2).map(|pair| (pair[1] - pair[0]).length()).sum()
}

fn square(half: f32) -> Vec<PathPoint> {
    vec![corner(-half, -half), corner(half, -half), corner(half, half), corner(-half, half)]
}

#[test]
fn trim_end_draws_an_ellipses_stroke_progressively_and_keeps_its_fill() {
    let (mut ws, board, names) = stage();
    let keys = json!([{ "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 100 }]);
    let ops = json!([{ "op": "keys_set", "nodes": ["@dot"], "property": "trim_end", "keys": keys }]);
    motion(&mut ws, board, ops).unwrap();
    let full = {
        let rest = doc(&ws, board).item(names["dot"]).unwrap();
        let (points, closed) = looks::shape_of(rest).unwrap();
        let outline = Item::path_outline(&points, closed);
        outline.windows(2).map(|pair| (pair[1] - pair[0]).length()).sum::<f32>() + (outline[0] - outline[outline.len() - 1]).length()
    };
    // The dot has the default fill, so the trim cuts only its stroke (QA 0.1.5b H3): the outline stays whole and
    // closed, and half of it is drawn.
    let half = frame_at(doc(&ws, board), names["stage"], 500.0).unwrap();
    let posed = half.item(names["dot"]).unwrap();
    let kept = dashes_of(posed)[0];
    assert!((kept - full * 0.5).abs() < full * 0.01, "half the outline is drawn: {kept} of {full}");
    let ItemKind::Path { points, closed: true } = &posed.kind else { panic!("not a closed path: {:?}", posed.kind) };
    let outline = Item::path_outline(points, true);
    let lap = outline.windows(2).map(|pair| (pair[1] - pair[0]).length()).sum::<f32>() + (outline[0] - outline[outline.len() - 1]).length();
    assert!((lap - full).abs() < full * 0.01, "the outline stays whole: {lap} of {full}");
    let none = frame_at(doc(&ws, board), names["stage"], 0.0).unwrap();
    let nothing = none.item(names["dot"]).unwrap();
    assert!(!nothing.is_hidden && nothing.style.stroke_width == 0.0, "an empty trim leaves the fill and no stroke");
    let all = frame_at(doc(&ws, board), names["stage"], 1000.0).unwrap();
    assert_eq!(all.item(names["dot"]).unwrap().kind, ItemKind::Ellipse, "an untrimmed shape is the design");
    assert_eq!(doc(&ws, board).item(names["dot"]).unwrap().kind, ItemKind::Ellipse, "the design is untouched");
}

#[test]
fn trim_offset_slides_the_stretch_and_wraps_round_a_closed_outline() {
    let square = square(50.0);
    let quarter = looks::trim(&square, true, 0.0, 25.0, 0.0).unwrap();
    assert_eq!((quarter[0].p, quarter.last().unwrap().p), (corner(-50.0, -50.0).p, corner(50.0, -50.0).p));
    // Slid by 90 %: 90 % → 115 % of the way round, so the end of the last side and the start of the first.
    let wrapped = looks::trim(&square, true, 0.0, 25.0, 90.0).unwrap();
    let length: f32 = wrapped.windows(2).map(|pair| (pair[1].p - pair[0].p).length()).sum();
    assert!((length - 100.0).abs() < 0.01, "a quarter of 400: {length}");
    assert!(wrapped.len() >= 3, "the wrap keeps the corner it passes");
    // An open outline is clamped, not wrapped.
    let open = looks::trim(&square, false, 0.0, 100.0, 50.0).unwrap();
    let length: f32 = open.windows(2).map(|pair| (pair[1].p - pair[0].p).length()).sum();
    assert!((length - 150.0).abs() < 0.01, "the open path is 300 long; half of it is left: {length}");
    assert!(looks::trim(&square, true, 30.0, 30.0, 0.0).is_none());
    assert_eq!(looks::trim(&square, true, 0.0, 100.0, 40.0).unwrap(), square, "the whole outline stays whole");
}

#[test]
fn shape_keys_morph_point_by_point_and_resample_when_the_counts_differ() {
    let (mut ws, board, names) = stage();
    let point = |x: f32, y: f32| json!({ "x": x, "y": y });
    let small: Vec<Value> = [(-25.0, -25.0), (25.0, -25.0), (25.0, 25.0), (-25.0, 25.0)].map(|(x, y)| point(x, y)).into();
    let ops = json!([
        { "op": "shape_key_set", "node": "@box", "time_ms": 0 },
        { "op": "shape_key_set", "node": "@box", "time_ms": 1000, "points": small }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let posed = frame_at(doc(&ws, board), names["stage"], 500.0).unwrap();
    let ItemKind::Path { points, closed } = &posed.item(names["box"]).unwrap().kind else { panic!("a path") };
    assert!(closed);
    let mut sorted: Vec<f32> = points.iter().map(|point| point.p.x.abs().round()).collect();
    sorted.dedup();
    assert_eq!(sorted, vec![38.0], "halfway between 50 and 25: {points:?}");
    // A triangle against a square: both are cut into 64 corner points.
    let triangle = [(-30.0, 20.0), (30.0, 20.0), (0.0, -40.0)].map(|(x, y)| point(x, y)).to_vec();
    let ops = json!([{ "op": "shape_key_set", "node": "@box", "time_ms": 1000, "points": triangle }]);
    motion(&mut ws, board, ops).unwrap();
    let posed = frame_at(doc(&ws, board), names["stage"], 500.0).unwrap();
    let ItemKind::Path { points, .. } = &posed.item(names["box"]).unwrap().kind else { panic!("a path") };
    assert_eq!(points.len(), looks::RESAMPLE_POINTS);
    let ends = frame_at(doc(&ws, board), names["stage"], 0.0).unwrap();
    let ItemKind::Path { points, .. } = &ends.item(names["box"]).unwrap().kind else { panic!("a path") };
    assert_eq!(points.len(), 4, "on a key the shape is the key's, not resampled");
    let read = motion(&mut ws, board, json!([{ "op": "shape_keys_remove", "node": "@box" }]));
    assert!(read.is_ok());
    assert!(matches!(doc(&ws, board).item(names["box"]).unwrap().kind, ItemKind::Rect { .. }));
    let again = frame_at(doc(&ws, board), names["stage"], 500.0).unwrap();
    assert!(matches!(again.item(names["box"]).unwrap().kind, ItemKind::Rect { .. }), "no keys, the design shape");
}

#[test]
fn a_shape_key_needs_an_outline() {
    let (mut ws, board, _) = stage();
    let refused = motion(&mut ws, board, json!([{ "op": "shape_key_set", "node": "@stage", "time_ms": 0 }]));
    assert!(refused.unwrap_err().contains("no outline"));
    let one = json!([{ "op": "shape_key_set", "node": "@dot", "time_ms": 0, "points": [{ "x": 0, "y": 0 }] }]);
    assert!(motion(&mut ws, board, one).unwrap_err().contains("2 to"));
}

#[test]
fn gradient_stops_angle_and_image_scale_animate() {
    let (mut ws, board, names) = stage();
    let ops = json!([
        { "op": "stops_key_set", "node": "@box", "time_ms": 0 },
        { "op": "stops_key_set", "node": "@box", "time_ms": 1000,
          "stops": [{ "at": 0.0, "color": "#00FF00" }, { "at": 0.5, "color": "#FFFFFF" }, { "at": 1.0, "color": "#000000" }] },
        { "op": "keys_set", "nodes": ["@box"], "property": "gradient_angle",
          "keys": [{ "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 90 }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let posed = frame_at(doc(&ws, board), names["stage"], 500.0).unwrap();
    let paint = posed.item(names["box"]).unwrap().paint.as_ref().unwrap();
    let crate::paint::FillKind::Linear { angle_degrees, stops } = &paint.fills[0].kind else { panic!("linear") };
    assert!((angle_degrees - 45.0).abs() < 0.01, "the angle is added to the design's 0: {angle_degrees}");
    assert!(stops.len() >= 3, "stops of different counts mix at every position: {stops:?}");
    let first = stops.first().unwrap();
    assert_eq!((first.at, first.color.0), (0.0, [128, 128, 0, 255]), "red and green halfway");
    let design = doc(&ws, board).item(names["box"]).unwrap().paint.as_ref().unwrap();
    assert_eq!(design.fills[0].kind.stops().unwrap().len(), 2, "the design is untouched");
    let no_gradient = motion(&mut ws, board, json!([{ "op": "stops_key_set", "node": "@a", "time_ms": 0 }]));
    assert!(no_gradient.unwrap_err().contains("no gradient"));
}

#[test]
fn a_property_follows_another_layers_with_a_multiplier_and_an_offset() {
    let (mut ws, board, names) = stage();
    let ops = json!([
        { "op": "keys_set", "nodes": ["@a"], "property": "scale",
          "keys": [{ "time_ms": 0, "value": 1 }, { "time_ms": 1000, "value": 2 }] },
        { "op": "link_set", "node": "@b", "property": "opacity", "source": "@a", "source_property": "scale_x",
          "multiplier": 0.5 }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let opacity = |ws: &Workspace, time_ms: f32| {
        frame_at(doc(ws, board), names["stage"], time_ms).unwrap().item(names["b"]).unwrap().transform.opacity
    };
    assert!((opacity(&ws, 0.0) - 0.5).abs() < 1e-5);
    assert!((opacity(&ws, 1000.0) - 1.0).abs() < 1e-5);
    assert!((opacity(&ws, 500.0) - 0.75).abs() < 1e-5);
    // The viewer's posed board draws the same.
    let composition = doc(&ws, board).timeline.composition(names["stage"]).unwrap();
    let mut posed = PosedBoard::default();
    posed.pose_at(doc(&ws, board), 1, composition, 500.0);
    assert!((posed.doc.item(names["b"]).unwrap().transform.opacity - 0.75).abs() < 1e-5);
}

#[test]
fn a_link_refuses_loops_keys_and_unlinks_into_a_key() {
    let (mut ws, board, names) = stage();
    let link = |node: &str, source: &str| {
        json!({ "op": "link_set", "node": node, "property": "opacity", "source": source, "source_property": "opacity" })
    };
    motion(&mut ws, board, json!([link("@b", "@a")])).unwrap();
    let looped = motion(&mut ws, board, json!([link("@a", "@b")])).unwrap_err();
    assert!(looped.contains("chase each other"), "{looped}");
    let own = motion(&mut ws, board, json!([link("@a", "@a")])).unwrap_err();
    assert!(own.contains("chase each other"), "{own}");
    let keys = json!([{ "time_ms": 0, "value": 1 }]);
    let keyed = motion(&mut ws, board, json!([{ "op": "keys_set", "nodes": ["@b"], "property": "opacity", "keys": keys }]));
    assert!(keyed.unwrap_err().contains("takes no keys"));
    let colour = json!([{ "op": "link_set", "node": "@b", "property": "fill", "source": "@a", "source_property": "opacity" }]);
    assert!(motion(&mut ws, board, colour).unwrap_err().contains("colours"));
    // Unlinking leaves the linked value (a's opacity, 1 as designed through b's ×1 + 0) as a key at the time.
    motion(&mut ws, board, json!([{ "op": "link_remove", "node": "@b", "property": "opacity", "time_ms": 200 }])).unwrap();
    let composition = doc(&ws, board).timeline.composition(names["stage"]).unwrap();
    let layer = composition.layer(names["b"]).unwrap();
    assert!(layer.links.is_empty());
    assert_eq!(layer.track(super::composition::Property::Opacity).unwrap().keys.len(), 1);
    assert!(motion(&mut ws, board, json!([{ "op": "link_remove", "node": "@b", "property": "opacity" }])).is_err());
}

#[test]
fn a_saved_style_applies_linked_follows_its_changes_and_detaches() {
    let (mut ws, board, names) = stage();
    let rise = json!([{ "time_ms": 0, "value": 0 }, { "time_ms": 400, "value": 1 }]);
    let ops = json!([
        { "op": "keys_set", "nodes": ["@a"], "property": "opacity", "keys": rise },
        { "op": "saved_style_save", "node": "@a", "name": "Pop" },
        { "op": "saved_style_apply", "nodes": ["@b"], "name": "pop", "start_ms": 100, "linked": true },
        { "op": "saved_style_apply", "nodes": ["@dot"], "name": "Pop", "start_ms": 200 }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let keys_of = |ws: &Workspace, node: &str| -> Vec<(f32, f32)> {
        let composition = doc(ws, board).timeline.composition(names["stage"]).unwrap();
        let track = composition.layer(names[node]).unwrap().track(super::composition::Property::Opacity).unwrap();
        track.keys.iter().map(|key| (key.time_ms, if let super::composition::KeyValue::Number(n) = key.value { n } else { 0.0 })).collect()
    };
    assert_eq!(keys_of(&ws, "b"), vec![(100.0, 0.0), (500.0, 1.0)]);
    assert_eq!(doc(&ws, board).timeline.saved_styles.len(), 1);
    let dup = motion(&mut ws, board, json!([{ "op": "saved_style_save", "node": "@a", "name": "POP" }]));
    assert!(dup.unwrap_err().contains("replace"));
    // The style changes: a's keys are now a slower fade to half.
    let slow = json!([{ "time_ms": 0, "value": 0 }, { "time_ms": 800, "value": 0.5 }]);
    let ops = json!([
        { "op": "keys_set", "nodes": ["@a"], "property": "opacity", "keys": slow },
        { "op": "keys_remove", "nodes": ["@a"], "property": "opacity", "start_ms": 400, "end_ms": 400 },
        { "op": "saved_style_save", "node": "@a", "name": "Pop", "replace": true }
    ]);
    motion(&mut ws, board, ops).unwrap();
    assert_eq!(keys_of(&ws, "b"), vec![(100.0, 0.0), (900.0, 0.5)], "the linked layer follows the new style");
    assert_eq!(keys_of(&ws, "dot"), vec![(200.0, 0.0), (600.0, 1.0)], "a detached layer keeps its keys");
    // Detached from now on.
    motion(&mut ws, board, json!([{ "op": "saved_style_detach", "nodes": ["@b"] }])).unwrap();
    let fast = json!([{ "time_ms": 0, "value": 0 }, { "time_ms": 100, "value": 1 }]);
    let ops = json!([
        { "op": "keys_set", "nodes": ["@a"], "property": "opacity", "keys": fast },
        { "op": "keys_remove", "nodes": ["@a"], "property": "opacity", "start_ms": 800, "end_ms": 800 },
        { "op": "saved_style_save", "node": "@a", "name": "Pop", "replace": true }
    ]);
    motion(&mut ws, board, ops).unwrap();
    assert_eq!(keys_of(&ws, "b"), vec![(100.0, 0.0), (900.0, 0.5)]);
    motion(&mut ws, board, json!([{ "op": "saved_style_delete", "name": "Pop" }])).unwrap();
    assert!(doc(&ws, board).timeline.saved_styles.is_empty());
    assert!(motion(&mut ws, board, json!([{ "op": "saved_style_delete", "name": "Pop" }])).is_err());
}

#[test]
fn what_the_viewer_poses_is_what_the_export_renders() {
    let (mut ws, board, names) = stage();
    let ops = json!([
        { "op": "keys_set", "nodes": ["@dot"], "property": "trim_end",
          "keys": [{ "time_ms": 0, "value": 10 }, { "time_ms": 1000, "value": 90 }] },
        { "op": "shape_key_set", "node": "@box", "time_ms": 0 },
        { "op": "shape_key_set", "node": "@box", "time_ms": 1000,
          "points": [{ "x": -20, "y": -20 }, { "x": 20, "y": -20 }, { "x": 0, "y": 30 }] },
        { "op": "stops_key_set", "node": "@box", "time_ms": 0 },
        { "op": "stops_key_set", "node": "@box", "time_ms": 1000,
          "stops": [{ "at": 0, "color": "#FFFFFF" }, { "at": 1, "color": "#000000" }] }
    ]);
    motion(&mut ws, board, ops).unwrap();
    let base = doc(&ws, board);
    let composition = base.timeline.composition(names["stage"]).unwrap();
    let mut posed = PosedBoard::default();
    for time_ms in [0.0, 250.0, 700.0, 1000.0, 300.0] {
        let by_plan = posed.pose_at(base, 1, composition, time_ms).clone();
        let exported = frame_at(base, names["stage"], time_ms).unwrap();
        assert_eq!(posed.doc.items, exported.items, "at {time_ms} ms");
        assert!(!by_plan.looks.is_empty());
    }
}

// ------------------------------------------------------------------ trim keeps the fill (QA 0.1.5b, H3)

/// A 100 × 50 rectangle with an orange fill and a 4-unit black stroke.
fn filled_box() -> Item {
    use crate::math::v2;
    use crate::model::{Rgba, Transform};
    let mut item = Item::new(1, "Box".into(), ItemKind::Rect { radius: 0.0 }, Transform::new(v2(0.0, 0.0), v2(100.0, 50.0)));
    item.style.fill = Rgba::rgb(255, 128, 32);
    item.style.stroke = Rgba::rgb(0, 0, 0);
    item.style.stroke_width = 4.0;
    item
}

fn dashes_of(item: &Item) -> Vec<f32> {
    item.paint.as_ref().map(|paint| paint.stroke.dashes.clone()).unwrap_or_default()
}

#[test]
fn a_trimmed_filled_rectangle_keeps_its_whole_fill_and_cuts_only_the_stroke() {
    let mut item = filled_box();
    let fill = item.style.fill;
    looks::apply_trim(&mut item, 0.0, 50.0, 0.0);
    let ItemKind::Path { points, closed } = &item.kind else { panic!("not a path: {:?}", item.kind) };
    assert!(*closed, "the outline stays closed, so the fill stays whole");
    assert_eq!(Item::path_outline(points, true).len(), 4, "the whole rectangle, no corner lost: {points:?}");
    assert_eq!(item.style.fill, fill, "the fill is untouched");
    assert!(!item.is_hidden);
    assert_eq!(item.style.stroke_width, 4.0, "the stroke is still there");
    let dashes = dashes_of(&item);
    assert_eq!(dashes.len(), 2, "{dashes:?}");
    assert!((dashes[0] - 150.0).abs() < 0.01, "half of the 300 perimeter is drawn: {dashes:?}");
    assert!((dashes[0] + dashes[1] - 300.0).abs() < 0.01, "the pattern is one lap: {dashes:?}");
}

#[test]
fn the_trimmed_outline_starts_where_the_stretch_starts_and_keeps_where_the_stroke_sat() {
    let mut item = filled_box();
    looks::apply_trim(&mut item, 25.0, 75.0, 0.0);
    let ItemKind::Path { points, .. } = &item.kind else { panic!("not a path") };
    // Starting a quarter of the way round the 100 × 50 rectangle (75 along its top, from its top-left corner) is
    // a point on the top edge.
    let start = points[0].p;
    assert!((start.y + 25.0).abs() < 0.01 && (start.x - 25.0).abs() < 0.01, "{start:?}");
    assert_eq!(
        item.paint.as_ref().and_then(|paint| paint.stroke.align),
        Some(crate::paint::StrokeAlign::Inside),
        "a rectangle's stroke is inside; as a path it would sit on the line"
    );
    let dashes = dashes_of(&item);
    assert!((dashes[0] - 150.0).abs() < 0.01, "{dashes:?}");
}

#[test]
fn a_trim_that_wraps_round_the_start_is_one_dash_of_a_closed_outline() {
    let mut item = filled_box();
    looks::apply_trim(&mut item, 0.0, 25.0, 90.0);
    assert!(matches!(item.kind, ItemKind::Path { closed: true, .. }));
    let dashes = dashes_of(&item);
    assert!((dashes[0] - 75.0).abs() < 0.01 && (dashes[0] + dashes[1] - 300.0).abs() < 0.01, "{dashes:?}");
}

#[test]
fn a_filled_shape_trimmed_to_nothing_loses_its_stroke_and_keeps_its_fill() {
    let mut item = filled_box();
    looks::apply_trim(&mut item, 30.0, 30.0, 0.0);
    assert!(!item.is_hidden, "the fill still shows");
    assert_eq!(item.style.stroke_width, 0.0);
    assert_eq!(item.kind, ItemKind::Rect { radius: 0.0 }, "the shape is the design's");
}

#[test]
fn a_shape_without_a_fill_is_still_cut_to_an_open_path() {
    let mut item = filled_box();
    item.style.fill = crate::model::Rgba::TRANSPARENT;
    looks::apply_trim(&mut item, 0.0, 50.0, 0.0);
    let ItemKind::Path { closed, .. } = &item.kind else { panic!("not a path") };
    assert!(!*closed);
    assert!((path_length(&item) - 150.0).abs() < 0.01);
    assert!(dashes_of(&item).is_empty());
    let mut nothing = filled_box();
    nothing.style.fill = crate::model::Rgba::TRANSPARENT;
    looks::apply_trim(&mut nothing, 30.0, 30.0, 0.0);
    assert!(nothing.is_hidden, "with no fill an empty trim hides the node, as before");
}

#[test]
fn trim_as_dashes_keeps_the_outline_and_the_untrimmed_pattern_is_empty() {
    let square = square(50.0);
    let whole = looks::trim_as_dashes(&square, true, 0.0, 100.0, 40.0).unwrap();
    assert_eq!((whole.points.as_slice(), whole.dashes.is_empty()), (square.as_slice(), true));
    assert!(looks::trim_as_dashes(&square, true, 30.0, 30.0, 0.0).is_none());
    // An open outline can't be turned, so its pattern opens with an empty dash.
    let open = looks::trim_as_dashes(&square, false, 50.0, 100.0, 0.0).unwrap();
    assert_eq!(open.points, square);
    assert!((open.dashes[1] - 150.0).abs() < 0.01 && open.dashes[0] == 0.0, "{:?}", open.dashes);
}

#[test]
fn a_frame_render_of_a_trimmed_filled_shape_draws_the_whole_fill_and_a_dashed_stroke() {
    let (mut ws, board, names) = stage();
    let keys = json!([{ "time_ms": 0, "value": 0 }, { "time_ms": 1000, "value": 100 }]);
    let ops = json!([{ "op": "keys_set", "nodes": ["@dot"], "property": "trim_end", "keys": keys }]);
    motion(&mut ws, board, ops).unwrap();
    let posed = frame_at(doc(&ws, board), names["stage"], 500.0).unwrap();
    let exported = crate::export::svg::export_framed(&posed, &[names["stage"]], &|_| None, Default::default()).unwrap();
    assert!(exported.svg.contains("stroke-dasharray"), "the stroke is cut: {}", exported.svg);
    assert!(exported.svg.contains(r##"Z" fill="#d9d9d9""##), "the whole closed outline is filled: {}", exported.svg);
    assert!(exported.svg.contains(r#"stroke-dasharray="157."#), "half of the lap is drawn: {}", exported.svg);
}
