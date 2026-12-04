//! Every Motion edit the screen makes, as the `Command::Motion` it sends (MCP parity: each operation is also the
//! `motion_apply` tool of the same name). The viewer, the properties panel, the timeline and the shortcuts call
//! these functions; none of them changes the board another way.
//!
//! Key values are relative to the design (`fc_core::motion::composition`): the panel shows design + key, and an
//! edit writes the difference. Where a property is not animated and recording is off, a change edits the design
//! instead, as in After Effects without the stopwatch (position, rotation and opacity, with `items_move` and
//! `item_transform`) and the size (Design's resize); scale, anchor, radius and fill have no plain design edit here
//! and always write a key.

pub mod keys;
pub mod layers;
pub mod looks;
pub mod markers;
pub mod styles;

use crate::app::FrankApp;
use eframe::egui;
use fc_core::command::{Command, ItemPos, ItemTransform, ItemsMove};
use fc_core::design_tree::NodeRef;
use fc_core::design_tree::spec::ColorValue;
use fc_core::motion::apply::{
    CompositionDelete, CompositionDuplicate, CompositionNest,
    CompositionUpdate, KeyInput, KeyPick, KeysInterpolationSet, KeysMove, KeysPaste, KeysRemove, KeysScale, KeysSet,
    LayerTimingUpdate, MAX_SCALE_FACTOR, MotionPathSet, PathPointInput, RenderQueueAdd, ScaleAnchor, TimeGridSet,
    ValueInput,
};
use fc_core::motion::composition::{Composition, DimensionPair, KeyValue, MAX_SCALE, Property, SAME_INSTANT_MS};
use fc_core::motion::easing::{Easing, EasingPreset, Interpolation};
use fc_core::motion::read::KeysCopy;
use fc_core::motion::{MotionApply, MotionCommand, MotionOp};
use fc_core::{Id, ItemKind, Rgba};

/// Half the window a key pick takes around a key's time, in ms (keys are never closer than `SAME_INSTANT_MS`).
const PICK_SLACK_MS: f32 = 0.5;
/// After Effects' Easy Ease handles: 33.33 % influence, speed 0.
const EASY_EASE_OUT: Interpolation = Interpolation::Bezier([1.0 / 3.0, 0.0]);
const EASY_EASE_IN: Interpolation = Interpolation::Bezier([2.0 / 3.0, 1.0]);

/// A move shorter than this moves nothing (float noise of a drag that came back to where it started).
const MIN_MOVE_MS: f32 = 0.001;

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
    let is_done = app.dispatch(command).is_ok();
    // An edit keeps the composition's provisional tab (MO7.1.1).
    if is_done && app.motion_ui.provisional_tab == app.motion_ui.active {
        app.motion_ui.provisional_tab = None;
    }
    is_done
}

/// The active composition as a reference (its id).
pub(super) fn active(app: &FrankApp) -> Option<NodeRef> {
    app.motion_ui.active.map(node)
}

/// `composition_create` on `frame` ("Animate", the mode switcher, Ctrl+N).
pub fn create_composition(app: &mut FrankApp, frame: Id) -> bool {
    let create = super::new_composition::create_op(frame, None, crate::prefs::new_composition_defaults());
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
    // A linked property shows what it follows (MO19.1).
    if composition.layer(node).is_some_and(|layer| layer.is_linked(property)) {
        return KeyValue::Number(fc_core::motion::links::value_at(composition, node, property, time_ms));
    }
    let sampled = composition.layer(node).and_then(|layer| {
        let track = layer.track(property)?;
        track.sample(time_ms - layer.offset_ms)
    });
    if let Some(value) = sampled {
        return value;
    }
    match property.identity() {
        Some(identity) => KeyValue::Number(identity),
        None => KeyValue::Color(app.doc.item(node).map_or(Rgba::TRANSPARENT, |item| design_color(item, property))),
    }
}

/// The colour the design gives a colour property: the fill, or the first stroke's colour (hidden or not).
fn design_color(item: &fc_core::Item, property: Property) -> Rgba {
    if property == Property::StrokeColor {
        return fc_core::paint::stroke_rows(item).next().map_or(item.style.stroke, |stroke| stroke.color);
    }
    item.style.fill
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

/// A key at one instant on `nodes`. A number outside the range the property takes is brought into it: every drag
/// and typed value of the screens ends here, and the core's refusal of a bad value is for the tools.
fn keys_set(app: &FrankApp, nodes: Vec<Id>, property: Property, time_ms: f32, value: KeyValue) -> MotionOp {
    let value = match value {
        KeyValue::Number(number) => KeyValue::Number(property.clamp(number)),
        KeyValue::Color(_) => value,
    };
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

fn pick(composition: &CompositionRef, key: &KeyRef) -> KeyPick {
    KeyPick {
        composition: Some(node(composition.0)),
        nodes: vec![node(key.node)],
        property: Some(key.property),
        start_ms: Some(key.time_ms - PICK_SLACK_MS),
        end_ms: Some(key.time_ms + PICK_SLACK_MS),
    }
}

/// The pick of one key of composition `composition` (`Composition::id`; the timing menu and section in
/// `timing.rs`).
pub(super) fn key_pick(composition: Id, key: &KeyRef) -> KeyPick {
    pick(&CompositionRef(composition), key)
}

/// The active composition (`Composition::id`), for picks.
struct CompositionRef(Id);

/// The ◆ of a property (MO6.3): a key at the playhead goes, else one is set with the value shown now.
pub fn toggle_key(app: &mut FrankApp, node_id: Id, property: Property) {
    toggle_keys(app, node_id, &[property]);
}

/// The ◆ of a unified pair or of one property, as one command: when every one of `properties` has a key at the
/// playhead they all go, else each one that lacks a key gets one with the value it shows now (MO9.4).
pub fn toggle_keys(app: &mut FrankApp, node_id: Id, properties: &[Property]) {
    let Some(composition) = super::composition(app) else { return };
    let time_ms = app.motion_ui.playhead_ms;
    let is_keyed_everywhere = properties.iter().all(|property| has_key_at(composition, node_id, *property, time_ms));
    let frame = CompositionRef(composition.id());
    let mut ops = Vec::with_capacity(properties.len());
    for &property in properties {
        if is_keyed_everywhere {
            let remove = KeysRemove { pick: pick(&frame, &KeyRef { node: node_id, property, time_ms }), ..Default::default() };
            ops.push(MotionOp::KeysRemove(remove));
        } else if !has_key_at(composition, node_id, property, time_ms) {
            let value = current_value(app, composition, node_id, property, time_ms);
            ops.push(keys_set(app, vec![node_id], property, snap(composition, time_ms), value));
        }
    }
    run(app, ops);
}

/// Alt+Shift+P / S / R / T (MO2.3.2): toggles the key of `properties` at the playhead on every selected node.
pub fn toggle_selected_keys(app: &mut FrankApp, properties: &[Property]) {
    for node_id in selected_nodes(app) {
        toggle_keys(app, node_id, properties);
    }
}

/// The selected nodes inside the active composition's frame (not the frame itself).
pub fn selected_nodes(app: &FrankApp) -> Vec<Id> {
    let Some(frame) = super::active_frame(app) else { return Vec::new() };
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

/// [`set_value`] for one axis of a unified pair (Position, Scale X/Y, Anchor Point; MO9.4): while the pair is
/// animated (or recording) the other axis gets a key at the same instant, with the value it shows, so the pair keeps
/// one key at an instant. A pair at rest takes the design edit or a key on the one axis, as `set_value`.
pub fn set_pair_value(app: &mut FrankApp, node_id: Id, edited: Property, change: Change) {
    let Some(composition) = super::composition(app) else { return };
    let Some(pair) = DimensionPair::of(edited) else { return set_value(app, node_id, edited, change) };
    let [horizontal, vertical] = pair.properties();
    let other = if edited == horizontal { vertical } else { horizontal };
    let time_ms = snap(composition, app.motion_ui.playhead_ms);
    let is_pair_keyed = is_animated(composition, node_id, edited) || is_animated(composition, node_id, other);
    if change.design_step.is_some() && !app.motion_ui.is_recording && !is_pair_keyed {
        return set_value(app, node_id, edited, change);
    }
    let mut ops = vec![keys_set(app, vec![node_id], edited, time_ms, change.key)];
    if !has_key_at(composition, node_id, other, time_ms) {
        let value = current_value(app, composition, node_id, other, time_ms);
        ops.push(keys_set(app, vec![node_id], other, time_ms, value));
    }
    run(app, ops);
}

/// A typed Scale X or Y on a linked Scale (one row in the timeline): both axes get a key at the playhead, the other
/// one multiplied by the same factor so the ratio holds (as Figma's linked W and H). `number` is the edited axis'
/// new scale factor. When the edited axis was 0 there is no ratio, so both take `number`. One undo step.
pub fn set_proportional_scale(app: &mut FrankApp, node_id: Id, edited: Property, number: f32) {
    let Some(composition) = super::composition(app) else { return };
    let Some(pair) = DimensionPair::of(edited).filter(|pair| *pair == DimensionPair::Scale) else { return };
    let [horizontal, vertical] = pair.properties();
    let other = if edited == horizontal { vertical } else { horizontal };
    let time_ms = snap(composition, app.motion_ui.playhead_ms);
    let number_at = |property| match current_value(app, composition, node_id, property, time_ms) {
        KeyValue::Number(value) => value,
        KeyValue::Color(_) => 1.0,
    };
    let before = number_at(edited);
    let other_before = number_at(other);
    let other_number = if before > 0.0 { other_before * number / before } else { number };
    let other_number = other_number.clamp(0.0, MAX_SCALE);
    let ops = vec![
        keys_set(app, vec![node_id], edited, time_ms, KeyValue::Number(number)),
        keys_set(app, vec![node_id], other, time_ms, KeyValue::Number(other_number)),
    ];
    run(app, ops);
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
            let mut transform = ItemTransform { board: app.current, item: node_id, ..Default::default() };
            if property == Property::Rotation {
                transform.rotation = Some(item.transform.rotation + number.to_radians());
            } else {
                transform.opacity = Some((item.transform.opacity * number).clamp(0.0, 1.0));
            }
            app.dispatch(Command::ItemTransform(transform)).is_ok()
        }
        Property::Width | Property::Height => super::handles::design_resize_by(app, node_id, property, number),
        Property::Scale
        | Property::Radius
        | Property::Fill
        | Property::Blur
        | Property::AnchorX
        | Property::AnchorY
        | Property::ScaleX
        | Property::ScaleY
        | Property::TrimStart
        | Property::TrimEnd
        | Property::TrimOffset
        | Property::GradientAngle
        | Property::ImageScale
        | Property::Visibility
        | Property::StrokeColor
        | Property::StrokeOpacity
        | Property::StrokeWidth => false,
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

/// `time_ms` on the composition's time grid (MO13.4): every frame, every few frames, or as it is when it is off.
pub fn snap(composition: &Composition, time_ms: f32) -> f32 {
    composition.grid_snap(time_ms)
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
    move_keys_by(app, keys, by_ms)
}

/// Moves keys in time by exactly `by_ms` (a drag, which has put it on the grid or a snap target already, and a typed
/// time). Same order and result as [`move_keys`], without rounding.
pub fn move_keys_by(app: &mut FrankApp, keys: &[KeyRef], by_ms: f32) -> Vec<KeyRef> {
    let Some(composition) = super::composition(app) else { return keys.to_vec() };
    if by_ms.abs() < MIN_MOVE_MS || keys.is_empty() {
        return keys.to_vec();
    }
    let frame = CompositionRef(composition.id());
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
    let Some(frame) = app.motion_ui.active.map(CompositionRef) else { return keys.to_vec() };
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
    let new_span_ms = composition.grid_snap(grab_ms + delta_ms) - anchor_ms;
    (new_span_ms / span_ms).clamp(1.0 / MAX_SCALE_FACTOR, MAX_SCALE_FACTOR)
}

/// Deletes keys (Delete, MO10.7). A property left with no keys keeps the value of the last key deleted, so the
/// keys go in time order.
pub fn delete_keys(app: &mut FrankApp, keys: &[KeyRef]) {
    let Some(frame) = app.motion_ui.active.map(CompositionRef) else { return };
    let mut ordered = keys.to_vec();
    ordered.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
    let ops = ordered
        .iter()
        .map(|key| MotionOp::KeysRemove(KeysRemove { pick: pick(&frame, key), ..Default::default() }))
        .collect();
    run(app, ops);
}

/// Sets the easing of keys (the key's menu, F9 and its family).
pub fn set_easing(app: &mut FrankApp, keys: &[KeyRef], choice: EasingChoice) {
    let Some(frame) = app.motion_ui.active.map(CompositionRef) else { return };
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

/// `motion_path_draw`: the Motion pen's points (world, with their composition times and handles) as `node`'s
/// position keys, replacing its old ones (MO2.3.4).
pub fn draw_path(app: &mut FrankApp, node_id: Id, points: Vec<fc_core::motion::apply::DrawnPoint>) -> bool {
    let draw = fc_core::motion::apply::MotionPathDraw {
        composition: active(app),
        nodes: vec![node(node_id)],
        points,
        ..Default::default()
    };
    run(app, vec![MotionOp::MotionPathDraw(draw)])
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
    let Some(first) = keys.first() else {
        // No keys selected: Ctrl+C copies the selected layers for Ctrl+Alt+V (MO8.11).
        layers::copy_layers(app);
        return;
    };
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
    paste_keys_in_order(app, false);
}

/// Ctrl+Shift+V: the same, with the keys played backwards in time (`keys_paste` `reversed`, MO10.6.3).
pub fn paste_keys_reversed(app: &mut FrankApp) {
    paste_keys_in_order(app, true);
}

fn paste_keys_in_order(app: &mut FrankApp, reversed: bool) {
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
        reversed,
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
    let playhead_ms = app.motion_ui.playhead_ms;
    layers_to_time(app, end, playhead_ms);
}

/// Alt+Home and Alt+End: moves each selected layer so it starts at the composition's start, or ends at its end.
pub fn layers_to_composition_edge(app: &mut FrankApp, end: LayerEnd) {
    let Some(composition) = super::composition(app) else { return };
    let time_ms = if end == LayerEnd::In { 0.0 } else { composition.duration_ms };
    layers_to_time(app, end, time_ms);
}

/// Moves each selected layer so its in point (or out point) is at `playhead_ms`.
fn layers_to_time(app: &mut FrankApp, end: LayerEnd, playhead_ms: f32) {
    let Some(composition) = super::composition(app) else { return };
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

/// `composition_nest`: puts composition `nested` (`Composition::id`; a frame's id nests its default) into the open
/// one, its bar starting at `start_ms` (the browser's "Nest in …" menu at the playhead, or a drag from the browser
/// dropped on the timeline, MO3.6). The new nested bar is selected. `false` if it was refused (a cycle, no open
/// composition); the reason goes to the toast.
pub fn nest_composition(app: &mut FrankApp, nested: Id, start_ms: f32) -> bool {
    let Some(host) = app.motion_ui.active else { return false };
    let nest = CompositionNest {
        composition: Some(node(host)),
        nested: vec![node(nested)],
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

// ------------------------------------------------------------------ several compositions per frame (MO1.3)

/// The browser's "New composition" on a frame (Ctrl+N on a frame that has one): `composition_create` with the
/// frame's name and the next free number ("Button 2"), opened in a tab. Returns its id.
pub fn add_composition(app: &mut FrankApp, frame: Id) -> Option<Id> {
    let frame_name = app.doc.item(frame)?.name.clone();
    let taken: Vec<&str> = app.doc.timeline.compositions_of(frame).map(|composition| composition.name.as_str()).collect();
    let name = (2..).map(|number| format!("{frame_name} {number}")).find(|name| !taken.contains(&name.as_str()))?;
    let create =
        super::new_composition::create_op(frame, Some(name.clone()), crate::prefs::new_composition_defaults());
    if !run(app, vec![MotionOp::CompositionCreate(create)]) {
        return None;
    }
    let made = app.doc.timeline.compositions_of(frame).find(|composition| composition.name == name)?.id();
    super::open_tab(app, made);
    Some(made)
}

/// Renames composition `composition` (the browser's Rename, F2 on its row). `false` if refused (a name its frame
/// has already); the reason goes to the toast.
pub fn rename_composition(app: &mut FrankApp, composition: Id, name: &str) -> bool {
    let update = CompositionUpdate {
        composition: Some(node(composition)),
        name: Some(name.to_owned()),
        ..Default::default()
    };
    run(app, vec![MotionOp::CompositionUpdate(update)])
}

/// Duplicate on a composition's row (MO1.3.1): a copy with its keys and settings, opened in a tab.
pub fn duplicate_composition(app: &mut FrankApp, composition: Id) {
    let before: Vec<Id> = app.doc.timeline.compositions.iter().map(Composition::id).collect();
    let duplicate = CompositionDuplicate { composition: Some(node(composition)), ..Default::default() };
    if !run(app, vec![MotionOp::CompositionDuplicate(duplicate)]) {
        return;
    }
    let made = app.doc.timeline.compositions.iter().map(Composition::id).find(|id| !before.contains(id));
    if let Some(made) = made {
        super::open_tab(app, made);
    }
}

/// "Set as default" on a composition's row (MO1.3.2). The old default gets an id of its own, so the tabs that
/// showed it by its frame's id follow it.
pub fn make_default(app: &mut FrankApp, composition: Id) {
    let Some(target) = app.doc.timeline.composition_by_id(composition) else { return };
    let frame = target.frame;
    let old_default = app.doc.timeline.composition(frame).map(|old| old.name.clone());
    let update = CompositionUpdate { composition: Some(node(composition)), is_default: true, ..Default::default() };
    if !run(app, vec![MotionOp::CompositionUpdate(update)]) {
        return;
    }
    let Some(old_default) = old_default else { return };
    let Some(moved) = app.doc.timeline.compositions_of(frame).find(|old| old.name == old_default).map(Composition::id)
    else {
        return;
    };
    let motion = &mut app.motion_ui;
    for tab in motion.tabs.iter_mut().chain(motion.active.iter_mut()).chain(motion.provisional_tab.iter_mut()) {
        if *tab == frame && moved != frame {
            *tab = moved;
        }
    }
}

/// Delete on a composition's row: the composition with its keys; the frame stays as designed.
pub fn delete_composition(app: &mut FrankApp, composition: Id) {
    let delete = CompositionDelete { composition: node(composition) };
    run(app, vec![MotionOp::CompositionDelete(delete)]);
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
            crate::motion::curve_editor::show(ui, &mut custom.curve);
            ui.horizontal(|ui| {
                if crate::widgets::button(ui, crate::widgets::ButtonKind::Primary, crate::widgets::ButtonSize::Medium, None, "Apply")
                    .clicked()
                {
                    apply = true;
                }
                // MO11.3.1: the curve as CSS, for a stylesheet.
                if crate::widgets::button(ui, crate::widgets::ButtonKind::Secondary, crate::widgets::ButtonSize::Medium, None, "Copy CSS")
                    .clicked()
                {
                    let [x1, y1, x2, y2] = custom.curve;
                    let css = format!("cubic-bezier({x1:.2}, {y1:.2}, {x2:.2}, {y2:.2})");
                    ctx.copy_text(css.clone());
                    crate::toast::push(ctx, crate::toast::Toast::success(format!("Copied {css}")));
                }
            });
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

/// A layer switch the screen changes (the row's Orient switch, its Matte and Parent & Link cells, the properties
/// panel's Layer section), each one `layer_update`.
#[derive(Clone, Debug, PartialEq)]
pub enum LayerSwitch {
    Orient(bool),
    /// The layer's motion blur switch (MO8.3.2).
    MotionBlur(bool),
    /// `None` removes the matte.
    Matte(Option<fc_core::motion::apply::MatteInput>),
    /// `None` unlinks.
    Parent(Option<Id>),
    /// The pairs the layer shows as an X row and a Y row (MO9.4); the others are one row.
    SeparatedDimensions(Vec<DimensionPair>),
    /// Preserve transparency (MO8.8): the layer is drawn only where the layers below it are.
    PreserveTransparency(bool),
}

/// `layer_update` of `switch` on `nodes` in the open composition; `false` if it was refused (a loop: the reason goes
/// to the status toast).
pub fn update_layers(app: &mut FrankApp, nodes: &[Id], switch: LayerSwitch) -> bool {
    use fc_core::motion::apply::LayerUpdate;
    if nodes.is_empty() {
        return false;
    }
    let mut update = LayerUpdate {
        composition: active(app),
        nodes: nodes.iter().copied().map(node).collect(),
        ..Default::default()
    };
    match switch {
        LayerSwitch::Orient(is_on) => update.orient_along_path = Some(is_on),
        LayerSwitch::MotionBlur(is_on) => update.has_motion_blur = Some(is_on),
        LayerSwitch::Matte(matte) => update.matte = Some(matte),
        LayerSwitch::Parent(parent) => update.parent = Some(parent.map(node)),
        LayerSwitch::SeparatedDimensions(pairs) => update.separated_dimensions = Some(pairs),
        LayerSwitch::PreserveTransparency(is_on) => update.preserve_transparency = Some(is_on),
    }
    app.motion_ui.timeline.whip_refusal = None;
    run(app, vec![MotionOp::LayerUpdate(update)])
}

/// `time_grid_set` on the active composition (the footer's grid menu, MO13.4).
pub fn set_time_grid(app: &mut FrankApp, grid: fc_core::motion::snap::TimeGrid) {
    let set = TimeGridSet { composition: active(app), grid };
    run(app, vec![MotionOp::TimeGridSet(set)]);
}

/// Moves `keys` so the earliest of them is at `time_ms` (typing a key's time in the Keyframe section, MO10.4.1).
/// Exact: the grid doesn't round a typed time. Returns the keys where they ended up.
pub fn move_keys_to(app: &mut FrankApp, keys: &[KeyRef], time_ms: f32) -> Vec<KeyRef> {
    let earliest_ms = keys.iter().map(|key| key.time_ms).fold(f32::INFINITY, f32::min);
    if !earliest_ms.is_finite() {
        return keys.to_vec();
    }
    move_keys_by(app, keys, time_ms - earliest_ms)
}

/// Stretches a layer's bar by one end (Alt+drag a bar's end, Ctrl+Shift+`,` and Ctrl+Alt+`,`; MO8.4.3): the end goes
/// to `time_ms`, the other stays, and the layer's keys scale with the bar around the fixed end. It is a `keys_scale`
/// and a `layer_timing_update` in one call, one undo step. An instance that plays its main's animation has no keys
/// of its own: its animation gets the new length (and start). Returns whether it was applied; a stretch to less
/// than a frame, or to the other side of the fixed end, is refused.
pub fn stretch_layer_end(app: &mut FrankApp, node_id: Id, end: LayerEnd, time_ms: f32) -> bool {
    let Some(composition) = super::composition(app) else { return false };
    let layer = composition.layer(node_id);
    let (start_ms, finish_ms) = super::timeline::rows::bar_span(layer, composition.duration_ms);
    let (fixed_ms, moving_ms) = match end {
        LayerEnd::In => (finish_ms, start_ms),
        LayerEnd::Out => (start_ms, finish_ms),
    };
    let new_span_ms = (time_ms - fixed_ms) * (moving_ms - fixed_ms).signum();
    if (moving_ms - fixed_ms).abs() < SAME_INSTANT_MS || new_span_ms < composition.frame_ms() {
        app.status = "A layer can't be stretched to less than a frame".into();
        return false;
    }
    let factor = ((time_ms - fixed_ms) / (moving_ms - fixed_ms)).clamp(1.0 / MAX_SCALE_FACTOR, MAX_SCALE_FACTOR);
    let nodes = vec![node(node_id)];
    let timing = |update: LayerTimingUpdate| MotionOp::LayerTimingUpdate(LayerTimingUpdate {
        composition: active(app),
        nodes: nodes.clone(),
        ..update
    });
    let mut ops = Vec::new();
    if let Some(inherited) = super::component::inherited(&app.doc, composition, node_id) {
        let end_ms = inherited.start_ms + inherited.duration_ms;
        match end {
            LayerEnd::Out => {
                let duration = Some(Some(time_ms - inherited.start_ms));
                ops.push(timing(LayerTimingUpdate { component_duration_ms: duration, ..Default::default() }));
            }
            LayerEnd::In => {
                ops.push(timing(LayerTimingUpdate { shift_ms: Some(time_ms - inherited.start_ms), ..Default::default() }));
                let duration = Some(Some(end_ms - time_ms));
                ops.push(timing(LayerTimingUpdate { component_duration_ms: duration, ..Default::default() }));
            }
        }
        return run(app, ops);
    }
    if layer.is_some_and(|layer| layer.key_count() > 0) {
        let pick = KeyPick { composition: active(app), nodes: nodes.clone(), ..Default::default() };
        let anchor = Some(ScaleAnchor::At(fixed_ms));
        ops.push(MotionOp::KeysScale(KeysScale { pick, factor: Some(factor), duration_ms: None, anchor }));
    }
    let point = Some(Some(time_ms));
    let ends = match end {
        LayerEnd::In => LayerTimingUpdate { in_ms: point, ..Default::default() },
        LayerEnd::Out => LayerTimingUpdate { out_ms: point, ..Default::default() },
    };
    ops.push(timing(ends));
    run(app, ops)
}

/// Where a layer row dragged onto another lands (MO8.1): in front of it or behind it among its siblings, or inside
/// it when it is a frame or a group. The same drop zones as Design's layers panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerDrop {
    InFront,
    Behind,
    Inside,
}

/// Drops layers on `target`'s row: Design's `design_move` (the same command the layers panel sends), so the stacking
/// order and nesting are Design's own. The layers keep their order among themselves; a layer can't go into itself
/// or into what it holds. Returns whether it moved.
pub fn move_layers(app: &mut FrankApp, dragged: &[Id], target: Id, drop: LayerDrop) -> bool {
    let Some(target_item) = app.doc.item(target) else { return false };
    let mut chain = vec![target];
    let mut current = target_item;
    while let Some(parent) = fc_core::design_tree::tree_parent(current).and_then(|parent| app.doc.item(parent)) {
        chain.push(parent.id);
        current = parent;
    }
    if dragged.is_empty() || dragged.iter().any(|id| chain.contains(id)) {
        return false;
    }
    let mut items = dragged.to_vec();
    items.sort_by_key(|id| app.doc.items.iter().position(|item| item.id == *id).unwrap_or(usize::MAX));
    let sibling_parent = fc_core::design_tree::tree_parent(target_item);
    let (parent, slot) = match drop {
        LayerDrop::Inside => (Some(target), None),
        LayerDrop::InFront => (sibling_parent, Some(fc_core::layers::LayerSlot::InFrontOf(target))),
        LayerDrop::Behind => (sibling_parent, Some(fc_core::layers::LayerSlot::Behind(target))),
    };
    let design_move = fc_core::design_tree::DesignMove { board: app.current, items, parent, index: None, slot };
    app.dispatch(Command::Design(fc_core::design_tree::DesignCommand::Move(design_move))).is_ok()
}
