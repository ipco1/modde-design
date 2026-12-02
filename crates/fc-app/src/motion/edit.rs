//! Every Motion edit the screen makes, as the `Command::Motion` it sends (MCP parity: each operation is also the
//! `motion_apply` tool of the same name). The viewer, the properties panel, the timeline and the shortcuts call
//! these functions; none of them changes the board another way.
//!
//! Key values are relative to the design (`fc_core::motion::composition`): the panel shows design + key, and an
//! edit writes the difference. Where a property is not animated and recording is off, a change edits the design
//! instead, as in After Effects without the stopwatch (position, rotation and opacity, with `items_move` and
//! `item_transform`); scale, size, radius and fill have no plain design edit here and always write a key.

use crate::app::FrankApp;
use eframe::egui;
use fc_core::command::{Command, ItemPos, ItemTransform, ItemsMove};
use fc_core::design_tree::NodeRef;
use fc_core::design_tree::spec::ColorValue;
use fc_core::motion::apply::{
    AnimationStyleApply, CompositionCreate, CompositionUpdate, KeyInput, KeyPick, KeysInterpolationSet, KeysLengthSet,
    KeysMove, KeysPaste, KeysRemove, KeysScale, KeysSet, LayerTimingUpdate, LayersStagger, MAX_SCALE_FACTOR,
    RenderQueueAdd, MotionPathSet, PathPointInput, ScaleAnchor, StyleList, ValueInput, CompositionNest,
};
use fc_core::motion::composition::{Composition, KeyValue, Property, SAME_INSTANT_MS};
use fc_core::motion::easing::{Easing, EasingPreset, Interpolation};
use fc_core::motion::timing::EasingValue;
use fc_core::motion::read::KeysCopy;
use fc_core::motion::styles::{AnimationStyle, Side};
use fc_core::motion::{MotionApply, MotionCommand, MotionOp};
use fc_core::{Id, ItemKind, Rgba};

/// Half the window a key pick takes around a key's time, in ms (keys are never closer than `SAME_INSTANT_MS`).
const PICK_SLACK_MS: f32 = 0.5;
/// After Effects' Easy Ease handles: 33.33 % influence, speed 0.
const EASY_EASE_OUT: Interpolation = Interpolation::Bezier([1.0 / 3.0, 0.0]);
const EASY_EASE_IN: Interpolation = Interpolation::Bezier([2.0 / 3.0, 1.0]);
/// The quick animation menu's timing: each style takes this long, starting at the playhead.
const QUICK_DURATION_MS: f32 = 400.0;
/// A stagger from the timeline's menu puts each next layer this much later.
pub const DEFAULT_STAGGER_MS: f32 = 100.0;

/// A key on the timeline, by node, property and composition time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyRef {
    pub node: Id,
    pub property: Property,
    pub time_ms: f32,
}

/// The easing menu of a key (pen X-07) and After Effects' keys for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EasingChoice {
    Linear,
    /// Shift+F9: the value slows down as it arrives at the key.
    EaseIn,
    /// Ctrl+Shift+F9: the value starts slowly as it leaves the key.
    EaseOut,
    /// F9: both.
    EasyEase,
    /// Ctrl+Alt+H: the value holds until the next key.
    Hold,
    /// A CSS curve `[x1, y1, x2, y2]` for the segments that start at the keys.
    Custom([f32; 4]),
    /// A spring over the segments that start at the keys (MO11.4): its preset, `spring` or `spring_bouncy`.
    Spring(EasingPreset),
}

/// The custom curve window (the easing menu's "Custom…").
#[derive(Clone, Debug)]
pub struct CustomEasing {
    pub keys: Vec<KeyRef>,
    pub curve: [f32; 4],
}

fn node(id: Id) -> NodeRef {
    NodeRef::Id(id)
}

/// Sends Motion operations on the open board as one command; `false` if it was refused (the reason goes to the
/// status toast).
pub fn run(app: &mut FrankApp, ops: Vec<MotionOp>) -> bool {
    if ops.is_empty() {
        return false;
    }
    let command = Command::Motion(MotionCommand::Apply(MotionApply { board: app.current, ops }));
    app.dispatch(command).is_ok()
}

/// The active composition's frame as a reference.
fn active(app: &FrankApp) -> Option<NodeRef> {
    app.motion_ui.active.map(node)
}

/// `composition_create` on `frame` ("Animate", the mode switcher, Ctrl+N).
pub fn create_composition(app: &mut FrankApp, frame: Id) -> bool {
    let create = CompositionCreate {
        frame: node(frame),
        name: None,
        duration_ms: None,
        fps: None,
        background: None,
        repeat: None,
    };
    run(app, vec![MotionOp::CompositionCreate(create)])
}

/// `composition_update` on the active composition (the output and composition sections, Ctrl+K).
pub fn update_composition(app: &mut FrankApp, mut update: CompositionUpdate) {
    update.composition = active(app);
    run(app, vec![MotionOp::CompositionUpdate(update)]);
}

/// The value `property` of `node` shows at composition time `time_ms`, relative to the design: its track's value,
/// else the identity (the design fill for `fill`).
pub fn current_value(app: &FrankApp, composition: &Composition, node: Id, property: Property, time_ms: f32) -> KeyValue {
    let sampled = composition.layer(node).and_then(|layer| {
        let track = layer.track(property)?;
        track.sample(time_ms - layer.offset_ms)
    });
    if let Some(value) = sampled {
        return value;
    }
    match property.identity() {
        Some(identity) => KeyValue::Number(identity),
        None => KeyValue::Color(app.doc.item(node).map_or(Rgba::TRANSPARENT, |item| item.style.fill)),
    }
}

/// Whether `node` has keys on `property`.
pub fn is_animated(composition: &Composition, node: Id, property: Property) -> bool {
    composition.layer(node).and_then(|layer| layer.track(property)).is_some_and(|track| !track.keys.is_empty())
}

/// Whether `node` has a key on `property` at composition time `time_ms`.
pub fn has_key_at(composition: &Composition, node: Id, property: Property, time_ms: f32) -> bool {
    let Some(layer) = composition.layer(node) else { return false };
    layer.track(property).is_some_and(|track| track.key_at(time_ms - layer.offset_ms).is_some())
}

fn value_input(value: KeyValue) -> ValueInput {
    match value {
        KeyValue::Number(number) => ValueInput::Number(number),
        KeyValue::Color(color) => ValueInput::Color(ColorValue::Text(fc_core::design_tree::hex(color))),
    }
}

fn keys_set(app: &FrankApp, nodes: Vec<Id>, property: Property, time_ms: f32, value: KeyValue) -> MotionOp {
    MotionOp::KeysSet(KeysSet {
        composition: active(app),
        nodes: nodes.into_iter().map(node).collect(),
        property,
        keys: vec![KeyInput {
            time_ms,
            value: value_input(value),
            easing: None,
            length_ms: None,
            path_in: None,
            path_out: None,
        }],
        stagger_ms: None,
    })
}

fn pick(app: &FrameRef, key: &KeyRef) -> KeyPick {
    KeyPick {
        composition: Some(node(app.0)),
        nodes: vec![node(key.node)],
        property: Some(key.property),
        start_ms: Some(key.time_ms - PICK_SLACK_MS),
        end_ms: Some(key.time_ms + PICK_SLACK_MS),
    }
}

/// The active composition's frame, for picks.
struct FrameRef(Id);

/// The ◆ of a property (MO6.3): a key at the playhead goes, else one is set with the value shown now.
pub fn toggle_key(app: &mut FrankApp, node_id: Id, property: Property) {
    let Some(composition) = super::composition(app) else { return };
    let time_ms = app.motion_ui.playhead_ms;
    if has_key_at(composition, node_id, property, time_ms) {
        let frame = FrameRef(composition.frame);
        let remove = KeysRemove { pick: pick(&frame, &KeyRef { node: node_id, property, time_ms }) };
        run(app, vec![MotionOp::KeysRemove(remove)]);
        return;
    }
    let value = current_value(app, composition, node_id, property, time_ms);
    let op = keys_set(app, vec![node_id], property, snap(composition, time_ms), value);
    run(app, vec![op]);
}

/// Alt+Shift+P / S / R / T (MO2.3.2): toggles the key of `properties` at the playhead on every selected node.
pub fn toggle_selected_keys(app: &mut FrankApp, properties: &[Property]) {
    let nodes = selected_nodes(app);
    for node_id in nodes {
        for &property in properties {
            toggle_key(app, node_id, property);
        }
    }
}

/// The selected nodes inside the active composition's frame (not the frame itself).
pub fn selected_nodes(app: &FrankApp) -> Vec<Id> {
    let Some(frame) = app.motion_ui.active else { return Vec::new() };
    app.sel.items.iter().copied().filter(|id| *id != frame && super::top_frame_of(app, *id) == Some(frame)).collect()
}

/// A change of one property from the viewer or the panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    /// The key it writes: the new value relative to the design.
    pub key: KeyValue,
    /// What a design edit takes instead, when the property isn't animated and recording is off: the step of a
    /// move (X, Y) or a turn (degrees), or the factor of the opacity. `None`: the change is always a key.
    pub design_step: Option<f32>,
}

/// Applies a change at the playhead (MO10.2): a key when recording is on or the property is animated, else the
/// design edit (position, rotation, opacity) or, for properties without one, a key.
pub fn set_value(app: &mut FrankApp, node_id: Id, property: Property, change: Change) {
    let Some(composition) = super::composition(app) else { return };
    let time_ms = snap(composition, app.motion_ui.playhead_ms);
    let writes_key = app.motion_ui.is_recording || is_animated(composition, node_id, property);
    let edited_design = match change.design_step {
        Some(step) if !writes_key => edit_design(app, node_id, property, step),
        Some(_) | None => false,
    };
    if !edited_design {
        let op = keys_set(app, vec![node_id], property, time_ms, change.key);
        run(app, vec![op]);
    }
}

/// The design edit for a change at rest, when the property has one. Returns whether it was one.
fn edit_design(app: &mut FrankApp, node_id: Id, property: Property, number: f32) -> bool {
    let Some(item) = app.doc.item(node_id) else { return false };
    match property {
        Property::X | Property::Y => {
            let delta = if property == Property::X { fc_core::v2(number, 0.0) } else { fc_core::v2(0.0, number) };
            let mut moves = vec![ItemPos { item: node_id, pos: item.transform.pos + delta }];
            for inside in descendants(app, node_id) {
                if let Some(child) = app.doc.item(inside) {
                    moves.push(ItemPos { item: inside, pos: child.transform.pos + delta });
                }
            }
            let board = app.current;
            app.dispatch(Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false })).is_ok()
        }
        Property::Rotation | Property::Opacity => {
            let mut transform = ItemTransform {
                board: app.current,
                item: node_id,
                pos: None,
                size: None,
                rotation: None,
                scale: None,
                opacity: None,
                scale_content: false,
                time: 0.0,
                record: false,
            };
            if property == Property::Rotation {
                transform.rotation = Some(item.transform.rotation + number.to_radians());
            } else {
                transform.opacity = Some((item.transform.opacity * number).clamp(0.0, 1.0));
            }
            app.dispatch(Command::ItemTransform(transform)).is_ok()
        }
        Property::Scale | Property::Width | Property::Height | Property::Radius | Property::Fill => false,
    }
}

/// Everything inside `node` (design tree), for moves that carry the content.
fn descendants(app: &FrankApp, node_id: Id) -> Vec<Id> {
    let mut found = Vec::new();
    let mut frontier = vec![node_id];
    while let Some(parent) = frontier.pop() {
        for item in &app.doc.items {
            if fc_core::design_tree::tree_parent(item) == Some(parent) && !found.contains(&item.id) {
                found.push(item.id);
                frontier.push(item.id);
            }
        }
        if found.len() > app.doc.items.len() {
            break;
        }
    }
    found
}

/// `time_ms` on the composition's frame grid (MO13.4).
pub fn snap(composition: &Composition, time_ms: f32) -> f32 {
    composition.snap(time_ms)
}

/// A move of `delta_ms` rounded to whole frames, computed from the fps so that 30 frames at 60 fps is exactly
/// 500 ms (dividing by the frame length leaves float noise).
pub fn whole_frames(composition: &Composition, delta_ms: f32) -> f32 {
    (delta_ms * composition.fps / 1_000.0).round() * 1_000.0 / composition.fps
}

/// Moves keys in time by `by_ms`, snapped to whole frames (drag, Alt+arrows). Later keys move first when going
/// later (earlier keys first when going earlier), so a key never lands on one that hasn't moved yet.
pub fn move_keys(app: &mut FrankApp, keys: &[KeyRef], by_ms: f32) -> Vec<KeyRef> {
    let Some(composition) = super::composition(app) else { return keys.to_vec() };
    let by_ms = whole_frames(composition, by_ms);
    if by_ms == 0.0 || keys.is_empty() {
        return keys.to_vec();
    }
    let frame = FrameRef(composition.frame);
    let mut ordered = keys.to_vec();
    ordered.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
    if by_ms > 0.0 {
        ordered.reverse();
    }
    let ops = ordered.iter().map(|key| MotionOp::KeysMove(KeysMove { pick: pick(&frame, key), by_ms })).collect();
    if !run(app, ops) {
        return keys.to_vec();
    }
    keys.iter().map(|key| KeyRef { time_ms: key.time_ms + by_ms, ..*key }).collect()
}

/// Stretches keys in time around `anchor_ms` by `factor` (Alt+drag the first or last selected key, MO10.5.1):
/// each key moves away from the anchor by `factor` times its distance. One operation per key, farthest first when
/// stretching (nearest first when squeezing), so a key never lands on a selected one that hasn't moved yet.
/// Returns the keys where they ended up.
pub fn scale_keys(app: &mut FrankApp, keys: &[KeyRef], anchor_ms: f32, factor: f32) -> Vec<KeyRef> {
    let Some(frame) = app.motion_ui.active.map(FrameRef) else { return keys.to_vec() };
    if keys.is_empty() || (factor - 1.0).abs() < f32::EPSILON {
        return keys.to_vec();
    }
    let mut ordered = keys.to_vec();
    ordered.sort_by(|a, b| (a.time_ms - anchor_ms).abs().total_cmp(&(b.time_ms - anchor_ms).abs()));
    if factor > 1.0 {
        ordered.reverse();
    }
    let ops = ordered
        .iter()
        .map(|key| {
            MotionOp::KeysScale(KeysScale {
                pick: pick(&frame, key),
                factor: Some(factor),
                duration_ms: None,
                anchor: Some(ScaleAnchor::At(anchor_ms)),
            })
        })
        .collect();
    if !run(app, ops) {
        return keys.to_vec();
    }
    keys.iter().map(|key| KeyRef { time_ms: anchor_ms + (key.time_ms - anchor_ms) * factor, ..*key }).collect()
}

/// The factor that takes the key grabbed at `grab_ms` to `grab_ms + delta_ms` (on the frame grid) while
/// `anchor_ms` stays put, within what `keys_scale` accepts; 1 when the grabbed key is the anchor.
pub fn scale_factor(composition: &Composition, anchor_ms: f32, grab_ms: f32, delta_ms: f32) -> f32 {
    let span_ms = grab_ms - anchor_ms;
    if span_ms.abs() < SAME_INSTANT_MS {
        return 1.0;
    }
    let new_span_ms = composition.snap(grab_ms + delta_ms) - anchor_ms;
    (new_span_ms / span_ms).clamp(1.0 / MAX_SCALE_FACTOR, MAX_SCALE_FACTOR)
}

/// Deletes keys (Delete, MO10.7).
pub fn delete_keys(app: &mut FrankApp, keys: &[KeyRef]) {
    let Some(frame) = app.motion_ui.active.map(FrameRef) else { return };
    let ops = keys.iter().map(|key| MotionOp::KeysRemove(KeysRemove { pick: pick(&frame, key) })).collect();
    run(app, ops);
}

/// Sets the easing of keys (the key's menu, F9 and its family).
pub fn set_easing(app: &mut FrankApp, keys: &[KeyRef], choice: EasingChoice) {
    let Some(frame) = app.motion_ui.active.map(FrameRef) else { return };
    let ops = keys
        .iter()
        .map(|key| {
            let mut set = KeysInterpolationSet { pick: pick(&frame, key), ..Default::default() };
            match choice {
                EasingChoice::Linear => {
                    set.ease_in = Some(Interpolation::Linear);
                    set.ease_out = Some(Interpolation::Linear);
                }
                EasingChoice::EaseIn => set.ease_in = Some(EASY_EASE_IN),
                EasingChoice::EaseOut => set.ease_out = Some(EASY_EASE_OUT),
                EasingChoice::EasyEase => {
                    set.ease_in = Some(EASY_EASE_IN);
                    set.ease_out = Some(EASY_EASE_OUT);
                }
                EasingChoice::Hold => set.ease_out = Some(Interpolation::Hold),
                EasingChoice::Custom(curve) => set.easing = Some(Easing::Curve(curve).into()),
                EasingChoice::Spring(preset) => set.easing = Some(Easing::Preset(preset).into()),
            }
            MotionOp::KeysInterpolationSet(set)
        })
        .collect();
    run(app, ops);
}

/// The names of the project's variables of `kind` (duration or easing), for the key menu.
pub fn timing_variables(palette: &fc_core::variables::Palette, kind: fc_core::variables::VariableKind) -> Vec<String> {
    palette.variables.values().filter(|variable| variable.kind == kind).map(|variable| variable.name.clone()).collect()
}

/// A duration variable's value in the board's mode, as the menu shows it ("150 ms").
pub fn duration_label(palette: &fc_core::variables::Palette, name: &str) -> String {
    let modes: Vec<&str> = palette.board_mode.iter().map(String::as_str).collect();
    let value = palette.value(name, &modes).and_then(fc_core::variables::number_of);
    value.map(|duration_ms| format!("{duration_ms:.0} ms")).unwrap_or_default()
}

/// The stored keys `keys` point at, in the active composition.
fn stored_keys<'a>(app: &'a FrankApp, keys: &[KeyRef]) -> Vec<&'a fc_core::motion::composition::Key> {
    let Some(composition) = super::composition(app) else { return Vec::new() };
    keys.iter()
        .filter_map(|key| {
            let layer = composition.layer(key.node)?;
            let track = layer.track(key.property)?;
            let index = track.key_at(key.time_ms - layer.offset_ms)?;
            track.keys.get(index)
        })
        .collect()
}

/// The easing variable every one of `keys` follows, if they all follow the same one.
pub fn bound_easing(app: &FrankApp, keys: &[KeyRef]) -> Option<String> {
    let stored = stored_keys(app, keys);
    let first = stored.first()?.easing_variable.clone()?;
    stored.iter().all(|key| key.easing_variable.as_deref() == Some(first.as_str())).then_some(first)
}

/// The duration variable every one of `keys` follows as its length, if they all follow the same one.
pub fn bound_length(app: &FrankApp, keys: &[KeyRef]) -> Option<String> {
    let stored = stored_keys(app, keys);
    let first = stored.first()?.length_variable.clone()?;
    stored.iter().all(|key| key.length_variable.as_deref() == Some(first.as_str())).then_some(first)
}

/// Binds the segments from `keys` to easing variable `name` (the key menu's Saved easings).
pub fn bind_easing(app: &mut FrankApp, keys: &[KeyRef], name: &str) {
    let Some(frame) = app.motion_ui.active.map(FrameRef) else { return };
    let ops = keys
        .iter()
        .map(|key| {
            let easing = Some(EasingValue::Variable(format!("${name}")));
            let set = KeysInterpolationSet { pick: pick(&frame, key), easing, ..Default::default() };
            MotionOp::KeysInterpolationSet(set)
        })
        .collect();
    run(app, ops);
}

/// Binds the segments from `keys` to duration variable `name`, or detaches them with `None` (the key menu's Length).
pub fn bind_length(app: &mut FrankApp, keys: &[KeyRef], name: Option<&str>) {
    let Some(frame) = app.motion_ui.active.map(FrameRef) else { return };
    let length_ms = name.map(|name| format!("${name}"));
    let ops = keys
        .iter()
        .map(|key| MotionOp::KeysLengthSet(KeysLengthSet { pick: pick(&frame, key), length_ms: length_ms.clone() }))
        .collect();
    run(app, ops);
}

/// "Save as easing…": the first key's segment becomes a new easing variable (`easing`, `easing-2`…) and the keys
/// follow it: a `variables_set`, then a `keys_interpolation_set`.
pub fn save_easing(app: &mut FrankApp, keys: &[KeyRef]) {
    let Some(composition) = super::composition(app) else { return };
    let Some(first) = keys.first() else { return };
    let segment = composition.layer(first.node).and_then(|layer| {
        let track = layer.track(first.property)?;
        let index = track.key_at(first.time_ms - layer.offset_ms)?;
        Some((track.keys.get(index)?.ease_out, track.keys.get(index + 1)?.ease_in))
    });
    let Some((out, into)) = segment else {
        app.status = "Pick a key that has a key after it: its segment is the easing to save".into();
        return;
    };
    let text = fc_core::motion::timing::easing_text(Easing::of_sides(out, into));
    let palette = crate::design::variables::palette(app);
    // ponytail: the new easing is named "easing", "easing-2"…; renaming it is the variables window's.
    let name = (1..)
        .map(|number| if number == 1 { "easing".to_owned() } else { format!("easing-{number}") })
        .find(|name| !palette.variables.contains_key(name))
        .expect("an unbounded series");
    let spec = fc_core::variables::VariableSpec {
        name: name.clone(),
        value: Some(fc_core::variables::VariableValue::Text(text)),
        kind: Some(fc_core::variables::VariableKind::Easing),
        ..Default::default()
    };
    let set = fc_core::variables::VariablesSet { board: app.current, variables: vec![spec], ..Default::default() };
    let command = Command::Variables(fc_core::variables::VariablesCommand::Set(set));
    if app.dispatch(command).is_ok() {
        bind_easing(app, keys, &name);
    }
}

/// Which handle of a motion path's point (MO14.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathSide {
    /// Towards the previous point.
    In,
    /// Towards the next point.
    Out,
}

/// `motion_path_set`: gives `node`'s path point at composition time `time_ms` the handle `handle` (`[dx, dy]`
/// pixels from the point) on `side`, or makes the side straight with `None` (the viewer's handle drag and its
/// double-click on a point).
pub fn set_path_handle(app: &mut FrankApp, node: Id, time_ms: f32, side: PathSide, handle: Option<[f32; 2]>) -> bool {
    let mut point = PathPointInput { time_ms, ..Default::default() };
    match side {
        PathSide::In => point.path_in = Some(handle),
        PathSide::Out => point.path_out = Some(handle),
    }
    run_path(app, node, vec![point])
}

/// `motion_path_set`: makes both sides of `node`'s path point at `time_ms` straight (a corner).
pub fn straighten_path_point(app: &mut FrankApp, node: Id, time_ms: f32) -> bool {
    let point = PathPointInput { time_ms, path_in: Some(None), path_out: Some(None) };
    run_path(app, node, vec![point])
}

fn run_path(app: &mut FrankApp, node_id: Id, points: Vec<PathPointInput>) -> bool {
    let path = MotionPathSet { composition: active(app), nodes: vec![node(node_id)], points };
    run(app, vec![MotionOp::MotionPathSet(path)])
}

/// Ctrl+Alt+H: hold, or back to linear when every picked key already holds.
pub fn toggle_hold(app: &mut FrankApp, keys: &[KeyRef]) {
    let Some(composition) = super::composition(app) else { return };
    let holds = |key: &KeyRef| {
        let Some(layer) = composition.layer(key.node) else { return false };
        let Some(track) = layer.track(key.property) else { return false };
        let index = track.key_at(key.time_ms - layer.offset_ms);
        index.is_some_and(|index| track.keys[index].ease_out == Interpolation::Hold)
    };
    let does_every_key_hold = !keys.is_empty() && keys.iter().all(holds);
    let choice = if does_every_key_hold { EasingChoice::Linear } else { EasingChoice::Hold };
    set_easing(app, keys, choice);
}

/// Ctrl+C on keys: copies the selected keys of the first selected node (`keys_copy`, a read).
pub fn copy_keys(app: &mut FrankApp) {
    let keys = app.motion_ui.timeline.selected_keys.clone();
    let Some(first) = keys.first() else { return };
    let start = keys.iter().filter(|key| key.node == first.node).map(|key| key.time_ms).fold(f32::INFINITY, f32::min);
    let end = keys.iter().filter(|key| key.node == first.node).map(|key| key.time_ms).fold(f32::NEG_INFINITY, f32::max);
    let mut properties: Vec<Property> =
        keys.iter().filter(|key| key.node == first.node).map(|key| key.property).collect();
    properties.dedup();
    let copy = KeysCopy {
        board: app.current,
        composition: active(app),
        node: node(first.node),
        properties: Some(properties),
        start_ms: Some(start - PICK_SLACK_MS),
        end_ms: Some(end + PICK_SLACK_MS),
    };
    match fc_core::motion::read::copy(&app.doc, &copy) {
        Ok(copied) => {
            app.motion_ui.key_clipboard = Some(copied);
            app.status = format!("Copied {} keys", keys.len());
        }
        Err(error) => app.status = error,
    }
}

/// Ctrl+V: pastes the copied keys at the playhead on the selected nodes (`keys_paste`).
pub fn paste_keys(app: &mut FrankApp) {
    let Some(copied) = app.motion_ui.key_clipboard.clone() else { return };
    let nodes = selected_nodes(app);
    if nodes.is_empty() {
        app.status = "Select a layer to paste the keys on".into();
        return;
    }
    let paste = KeysPaste {
        composition: active(app),
        nodes: nodes.into_iter().map(node).collect(),
        at_ms: app.motion_ui.playhead_ms,
        tracks: copied.tracks,
        stagger_ms: None,
    };
    run(app, vec![MotionOp::KeysPaste(paste)]);
}

/// Drags a layer bar (MO8.4.1), `[`/`]` and Alt+Page Up/Down: moves layers with their keys.
pub fn shift_layers(app: &mut FrankApp, nodes: &[Id], by_ms: f32) {
    let Some(composition) = super::composition(app) else { return };
    let by_ms = whole_frames(composition, by_ms);
    if by_ms == 0.0 || nodes.is_empty() {
        return;
    }
    let update = LayerTimingUpdate {
        composition: active(app),
        nodes: nodes.iter().copied().map(node).collect(),
        shift_ms: Some(by_ms),
        ..Default::default()
    };
    run(app, vec![MotionOp::LayerTimingUpdate(update)]);
}

/// Which end of a layer bar a trim moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerEnd {
    In,
    Out,
}

/// Trims a layer's in or out point (dragging a bar's end, Alt+`[` / Alt+`]`); `None` goes back to the
/// composition's start or end.
pub fn trim_layers(app: &mut FrankApp, nodes: &[Id], end: LayerEnd, time_ms: Option<f32>) {
    let Some(composition) = super::composition(app) else { return };
    let time_ms = time_ms.map(|time_ms| snap(composition, time_ms));
    let mut update = LayerTimingUpdate {
        composition: active(app),
        nodes: nodes.iter().copied().map(node).collect(),
        ..Default::default()
    };
    match end {
        LayerEnd::In => update.in_ms = Some(time_ms),
        LayerEnd::Out => update.out_ms = Some(time_ms),
    }
    run(app, vec![MotionOp::LayerTimingUpdate(update)]);
}

/// `[` and `]` (MO8.4.5): moves each selected layer so it starts (or ends) at the playhead.
pub fn layers_to_playhead(app: &mut FrankApp, end: LayerEnd) {
    let Some(composition) = super::composition(app) else { return };
    let playhead_ms = app.motion_ui.playhead_ms;
    let duration_ms = composition.duration_ms;
    let shifts: Vec<(Id, f32)> = selected_nodes(app)
        .into_iter()
        .filter_map(|node_id| {
            let layer = composition.layer(node_id)?;
            let at = match end {
                LayerEnd::In => layer.in_ms.unwrap_or_else(|| layer.start_ms()),
                LayerEnd::Out => layer.out_ms.unwrap_or_else(|| layer.end_ms(duration_ms)),
            };
            Some((node_id, playhead_ms - at))
        })
        .collect();
    let ops = shifts
        .into_iter()
        .map(|(node_id, by_ms)| (node_id, whole_frames(composition, by_ms)))
        .filter(|(_, by_ms)| *by_ms != 0.0)
        .map(|(node_id, by_ms)| {
            MotionOp::LayerTimingUpdate(LayerTimingUpdate {
                composition: active(app),
                nodes: vec![node(node_id)],
                shift_ms: Some(by_ms),
                ..Default::default()
            })
        })
        .collect();
    run(app, ops);
}

/// Staggers the selected layers `interval_ms` apart in selection order (MO8.5.2).
pub fn stagger(app: &mut FrankApp, interval_ms: f32) {
    let nodes = selected_nodes(app);
    if nodes.len() < 2 {
        app.status = "Select two layers or more to stagger them".into();
        return;
    }
    let stagger = LayersStagger {
        composition: active(app),
        nodes: nodes.into_iter().map(node).collect(),
        interval_ms,
        start_ms: None,
    };
    run(app, vec![MotionOp::LayersStagger(stagger)]);
}

/// The quick animation menu (MO2.4): a style on the selected layers from the playhead; exits end at the playhead.
pub fn quick_animate(app: &mut FrankApp, styles: &[AnimationStyle], side: Option<Side>) {
    let nodes = selected_nodes(app);
    if nodes.is_empty() {
        app.status = "Select layers in the viewer or the timeline to animate them".into();
        return;
    }
    let playhead_ms = app.motion_ui.playhead_ms;
    let is_exit = styles.iter().all(|style| style.is_exit());
    let start_ms = if is_exit { (playhead_ms - QUICK_DURATION_MS).max(0.0) } else { playhead_ms };
    let apply = AnimationStyleApply {
        composition: active(app),
        nodes: nodes.into_iter().map(node).collect(),
        style: StyleList::Many(styles.to_vec()),
        side,
        start_ms: Some(start_ms),
        duration_ms: Some(QUICK_DURATION_MS.into()),
        ..Default::default()
    };
    run(app, vec![MotionOp::AnimationStyleApply(apply)]);
}

/// Add to queue (Ctrl+M, MO6.1.1): queues the active composition with its output settings. Returns the item.
pub fn queue_add(app: &mut FrankApp) -> Option<u64> {
    let composition = active(app)?;
    let add = RenderQueueAdd { composition: Some(composition), ..Default::default() };
    let command = Command::Motion(MotionCommand::Apply(MotionApply {
        board: app.current,
        ops: vec![MotionOp::RenderQueueAdd(add)],
    }));
    let outcome = app.dispatch(command).ok()?;
    outcome.items.first().copied()
}

/// `composition_nest`: puts the composition on `frame` into the open one, its bar starting at `start_ms` (the
/// browser's "Nest in …" menu at the playhead, or a drag from the browser dropped on the timeline, MO3.6). The new
/// nested bar is selected. `false` if it was refused (a cycle, no open composition); the reason goes to the toast.
pub fn nest_composition(app: &mut FrankApp, frame: Id, start_ms: f32) -> bool {
    let Some(host) = app.motion_ui.active else { return false };
    let nest = CompositionNest {
        composition: Some(node(host)),
        nested: vec![node(frame)],
        start_ms: Some(start_ms.max(0.0)),
    };
    let command = Command::Motion(MotionCommand::Apply(MotionApply {
        board: app.current,
        ops: vec![MotionOp::CompositionNest(nest)],
    }));
    let Ok(outcome) = app.dispatch(command) else { return false };
    if let Some(instance) = outcome.names.values().next() {
        app.sel.set(*instance);
    }
    true
}

/// Send to Draft (MO28): a linked preview card of `frame` on the Draft board above the design space, created with
/// `item_create` like the `frame_send_to_draft` tool. Raises a toast with "Open in Draft".
pub fn send_to_draft(app: &mut FrankApp, ctx: &egui::Context, frame: Id) {
    let space = app.current;
    let found = app.read_workspace(|ws| {
        let target = fc_core::kinds::frame_preview::draft_board_above(ws, space)?;
        let design = &ws.board(space).ok_or_else(|| fc_core::CommandError("the design space is gone".into()))?.doc;
        let draft = &ws.board(target).ok_or_else(|| fc_core::CommandError("the Draft board is gone".into()))?.doc;
        let placement = fc_core::kinds::frame_preview::placement(design, space, frame, draft)?;
        let name = ws.board(target).map(|board| board.name.clone()).unwrap_or_default();
        Ok::<_, fc_core::CommandError>((target, placement, name))
    });
    let (target, placement, target_name) = match found {
        Ok(found) => found,
        Err(error) => {
            app.status = error.0;
            return;
        }
    };
    let name = app.doc.timeline.composition(frame).map(|composition| composition.name.clone());
    let name = name.or_else(|| app.doc.item(frame).map(|item| item.name.clone()));
    let create = fc_core::command::ItemCreate {
        board: target,
        kind: ItemKind::FramePreview(fc_core::kinds::FramePreview { board: space, frame }),
        pos: Some(placement.pos),
        size: Some(placement.size),
        name: name.clone(),
        wall: None,
        index: None,
    };
    if app.dispatch(Command::ItemCreate(create)).is_err() {
        return;
    }
    app.motion_ui.lightbox.sent_to = Some(target);
    let message = format!("“{}” was sent to Draft · {target_name}", name.unwrap_or_default());
    crate::toast::push(ctx, crate::toast::Toast::success(message).with_action("Open in Draft", super::lightbox::OPEN_DRAFT));
}

/// The custom easing window: four numbers of a CSS curve and a preview of it, applied to the keys it was opened on.
pub fn show_custom_easing(app: &mut FrankApp, ctx: &egui::Context) {
    let Some(mut custom) = app.motion_ui.custom_easing.take() else { return };
    let mut is_open = true;
    let mut apply = false;
    egui::Window::new("Custom easing")
        .collapsible(false)
        .resizable(false)
        .open(&mut is_open)
        .frame(crate::widgets::modal_frame())
        .show(ctx, |ui| {
            ui.label("cubic-bezier(x1, y1, x2, y2)");
            ui.horizontal(|ui| {
                for (index, value) in custom.curve.iter_mut().enumerate() {
                    let range = if index % 2 == 0 { 0.0..=1.0 } else { -2.0..=3.0 };
                    ui.add(egui::DragValue::new(value).speed(0.01).range(range).max_decimals(2));
                }
            });
            paint_curve(ui, custom.curve);
            if crate::widgets::button(ui, crate::widgets::ButtonKind::Primary, crate::widgets::ButtonSize::Medium, None, "Apply")
                .clicked()
            {
                apply = true;
            }
        });
    if apply {
        let keys = custom.keys.clone();
        set_easing(app, &keys, EasingChoice::Custom(custom.curve));
        return;
    }
    if is_open {
        app.motion_ui.custom_easing = Some(custom);
    }
}

/// The curve in a small square, as the keyframe section draws it.
fn paint_curve(ui: &mut egui::Ui, curve: [f32; 4]) {
    const SIDE: f32 = 160.0;
    const STEPS: usize = 40;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(SIDE, SIDE), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, crate::theme::RADIUS_MD, crate::theme::bg_input());
    let inner = rect.shrink(16.0);
    let at = |x: f32, y: f32| egui::pos2(inner.left() + x * inner.width(), inner.bottom() - y * inner.height());
    let (out, into) = Easing::Curve(curve).sides().unwrap_or((Interpolation::Linear, Interpolation::Linear));
    let points: Vec<egui::Pos2> = (0..=STEPS)
        .map(|step| {
            let fraction = step as f32 / STEPS as f32;
            at(fraction, fc_core::motion::easing::progress(out, into, fraction))
        })
        .collect();
    painter.add(egui::Shape::line(points, egui::Stroke::new(1.5, crate::theme::accent())));
    let handle = egui::Stroke::new(1.0, crate::theme::text_secondary());
    painter.line_segment([at(0.0, 0.0), at(curve[0], curve[1])], handle);
    painter.line_segment([at(1.0, 1.0), at(curve[2], curve[3])], handle);
}
