//! Key edits beyond moving and easing: remove a property's animation (MO9.5), reverse keys (MO10.5.2) and the
//! graph editor's drags of a key's value and of a segment's bezier handles (MO12.1). Each is one `motion_apply`.

use super::{KeyRef, PICK_SLACK_MS, active, key_pick, keys_set, node, run, whole_frames};
use crate::app::FrankApp;
use fc_core::Id;
use fc_core::motion::MotionOp;
use fc_core::motion::apply::{KeyPick, KeysInterpolationSet, KeysMove, KeysRemove, KeysReverse};
use fc_core::motion::composition::{Composition, KeyValue, Property};
use fc_core::motion::easing::{self, Interpolation};
use fc_core::motion::velocity::{HandleMode, Span, Velocity, in_velocity, out_velocity};

/// "Remove animation" on a layer (`property` empty) or on one property row (MO9.5): all the keys go and each
/// property keeps the value it shows at the playhead, written into the design.
pub fn remove_animation(app: &mut FrankApp, nodes: &[Id], property: Option<Property>) -> bool {
    if nodes.is_empty() {
        return false;
    }
    let pick = KeyPick {
        composition: active(app),
        nodes: nodes.iter().copied().map(node).collect(),
        property,
        start_ms: None,
        end_ms: None,
    };
    let keep_value_at_ms = Some(app.motion_ui.playhead_ms);
    run(app, vec![MotionOp::KeysRemove(KeysRemove { pick, keep_value_at_ms })])
}

/// "Remove animation" on the row of a unified pair (MO9.4): the keys of every one of `properties` go, as one command.
pub fn remove_animations(app: &mut FrankApp, node_id: Id, properties: &[Property]) -> bool {
    let keep_value_at_ms = Some(app.motion_ui.playhead_ms);
    let ops = properties
        .iter()
        .map(|&property| {
            let pick = KeyPick {
                composition: active(app),
                nodes: vec![node(node_id)],
                property: Some(property),
                start_ms: None,
                end_ms: None,
            };
            MotionOp::KeysRemove(KeysRemove { pick, keep_value_at_ms })
        })
        .collect();
    run(app, ops)
}

/// Plays the keys backwards in time around the middle of the selection (`keys_reverse`): one operation for each
/// property of each layer, all around the same instant, so the selection reverses as one.
pub fn reverse_keys(app: &mut FrankApp, keys: &[KeyRef]) -> Vec<KeyRef> {
    let (Some(frame), Some(first), Some(last)) = (
        app.motion_ui.active,
        keys.iter().map(|key| key.time_ms).reduce(f32::min),
        keys.iter().map(|key| key.time_ms).reduce(f32::max),
    ) else {
        return keys.to_vec();
    };
    let around_ms = (first + last) * 0.5;
    let mut tracks: Vec<(Id, Property)> = keys.iter().map(|key| (key.node, key.property)).collect();
    tracks.sort_by_key(|(node_id, property)| (*node_id, *property));
    tracks.dedup();
    let ops = tracks
        .into_iter()
        .map(|(node_id, property)| {
            let times = keys.iter().filter(|key| key.node == node_id && key.property == property).map(|key| key.time_ms);
            let start = times.clone().reduce(f32::min).unwrap_or(first);
            let end = times.reduce(f32::max).unwrap_or(last);
            let mut pick = key_pick(frame, &KeyRef { node: node_id, property, time_ms: start });
            pick.end_ms = Some(end + PICK_SLACK_MS);
            MotionOp::KeysReverse(KeysReverse { pick, around_ms: Some(around_ms) })
        })
        .collect();
    if !run(app, ops) {
        return keys.to_vec();
    }
    keys.iter().map(|key| KeyRef { time_ms: 2.0 * around_ms - key.time_ms, ..*key }).collect()
}

/// A drag in the graph editor: the selected keys move `by_ms` in time (on whole frames) and the keys of the
/// grabbed key's property change value by `by_value`. Values have different units from one property to the next,
/// so the other properties' keys only move in time. One undo step. Returns the keys where they ended up.
pub fn drag_keys(app: &mut FrankApp, keys: &[KeyRef], grabbed: Property, by_ms: f32, by_value: f32) -> Vec<KeyRef> {
    let Some(composition) = super::super::composition(app) else { return keys.to_vec() };
    let by_ms = whole_frames(composition, by_ms);
    if keys.is_empty() || (by_ms == 0.0 && by_value == 0.0) {
        return keys.to_vec();
    }
    let frame = composition.id();
    let mut ordered = keys.to_vec();
    ordered.sort_by(|a, b| a.time_ms.total_cmp(&b.time_ms));
    if by_ms > 0.0 {
        ordered.reverse();
    }
    let mut ops: Vec<MotionOp> = Vec::new();
    if by_ms != 0.0 {
        ops.extend(ordered.iter().map(|key| MotionOp::KeysMove(KeysMove { pick: key_pick(frame, key), by_ms })));
    }
    for key in keys.iter().filter(|key| key.property == grabbed) {
        let Some(old) = number_at(composition, key) else { continue };
        let new = clamped(grabbed, old + by_value);
        ops.push(keys_set(app, vec![key.node], grabbed, key.time_ms + by_ms, KeyValue::Number(new)));
    }
    if !run(app, ops) {
        return keys.to_vec();
    }
    keys.iter().map(|key| KeyRef { time_ms: key.time_ms + by_ms, ..*key }).collect()
}

fn number_at(composition: &Composition, key: &KeyRef) -> Option<f32> {
    let layer = composition.layer(key.node)?;
    let track = layer.track(key.property)?;
    match track.keys.get(track.key_at(key.time_ms - layer.offset_ms)?)?.value {
        KeyValue::Number(number) => Some(number),
        KeyValue::Color(_) => None,
    }
}

/// `value` inside what a key of `property` accepts.
pub fn clamped(property: Property, value: f32) -> f32 {
    match property.limits() {
        Some((min, max)) => value.clamp(min, max),
        None => value,
    }
}

/// Which handle of a segment between two keys (MO12.1.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    /// The first key's out handle, `(x1, y1)`.
    Out,
    /// The second key's in handle, `(x2, y2)`.
    In,
}

/// Puts a bezier handle of the segment from the key at `start_ms` to the one at `end_ms` where the pointer left it
/// (`keys_interpolation_set` `ease_out` on the first key, `ease_in` on the second). A handle on its corner of the
/// unit square (`0, 0` out, `1, 1` in) is a straight side.
pub fn set_handle(
    app: &mut FrankApp, segment: (Id, Property, f32, f32), side: Handle, handle: [f32; 2], mode: HandleMode,
) -> bool {
    let Some(frame) = app.motion_ui.active else { return false };
    let (node_id, property, start_ms, end_ms) = segment;
    let corner = match side {
        Handle::Out => [0.0, 0.0],
        Handle::In => [1.0, 1.0],
    };
    let interpolation = if handle == corner { Interpolation::Linear } else { Interpolation::Bezier(handle) };
    let key = KeyRef { node: node_id, property, time_ms: if side == Handle::Out { start_ms } else { end_ms } };
    // A joined key's other side takes the dragged side's speed (the core does it); a broken one moves alone.
    let mut set = KeysInterpolationSet { pick: key_pick(frame, &key), handles: Some(mode), ..Default::default() };
    match side {
        Handle::Out => set.ease_out = Some(interpolation),
        Handle::In => set.ease_in = Some(interpolation),
    }
    run(app, vec![MotionOp::KeysInterpolationSet(set)])
}

// ------------------------------------------------------------------ velocity (MO12.2, MO12.3), joined handles, CSS

/// A key's speeds and mode as the Keyframe Velocity dialog and the speed graph show them (`motion::velocity`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyVelocity {
    /// `None`: the first key, or a hold, spring or steps side.
    pub velocity_in: Option<Velocity>,
    pub velocity_out: Option<Velocity>,
    pub is_broken: bool,
}

/// The speeds and mode of the key `key` names; `None` for a colour key or a key that isn't there.
pub fn velocity_of(composition: &Composition, key: &KeyRef) -> Option<KeyVelocity> {
    let layer = composition.layer(key.node)?;
    let track = layer.track(key.property)?;
    let index = track.key_at(key.time_ms - layer.offset_ms)?;
    let this = track.keys.get(index)?;
    let KeyValue::Number(_) = this.value else { return None };
    let after = Span::after(&track.keys, index);
    let before = index.checked_sub(1).and_then(|before| Span::after(&track.keys, before));
    Some(KeyVelocity {
        velocity_in: before.and_then(|span| in_velocity(this.ease_in, span)),
        velocity_out: after.and_then(|span| out_velocity(this.ease_out, span)),
        is_broken: this.is_broken,
    })
}

/// Keyframe Velocity (Ctrl+Shift+K) and the speed graph's handles: gives each of `keys` the speed and influence of
/// its sides (`keys_interpolation_set` `velocity_in` / `velocity_out`) and, when `mode` is given, joins or breaks
/// them. One undo step. `false` if it was refused (a flat segment can't take a speed; the reason goes to the toast).
pub fn set_velocity(
    app: &mut FrankApp, keys: &[KeyRef], velocity_in: Option<Velocity>, velocity_out: Option<Velocity>,
    mode: Option<HandleMode>,
) -> bool {
    let Some(frame) = app.motion_ui.active else { return false };
    let ops = keys
        .iter()
        .map(|key| {
            let pick = key_pick(frame, key);
            MotionOp::KeysInterpolationSet(KeysInterpolationSet {
                pick,
                velocity_in,
                velocity_out,
                handles: mode,
                ..Default::default()
            })
        })
        .collect();
    run(app, ops)
}

/// The key menu's "Join handles" / "Break handles": the keys' mode only (joining also makes each key continuous).
pub fn set_handle_mode(app: &mut FrankApp, keys: &[KeyRef], mode: HandleMode) -> bool {
    set_velocity(app, keys, None, None, Some(mode))
}

/// The segment from `key` to the next key as CSS (`cubic-bezier(x1, y1, x2, y2)`, `steps(n, end)`), what "Copy as
/// CSS" copies (MO11.3.1); `None` for the last key, a hold and a spring.
pub fn segment_css(composition: &Composition, key: &KeyRef) -> Option<String> {
    let layer = composition.layer(key.node)?;
    let track = layer.track(key.property)?;
    let index = track.key_at(key.time_ms - layer.offset_ms)?;
    let (this, next) = (track.keys.get(index)?, track.keys.get(index + 1)?);
    easing::css(this.ease_out, next.ease_in)
}

/// "Copy as CSS" on the first of `keys` that has a segment CSS can say: puts it on the clipboard and says so.
pub fn copy_css(app: &mut FrankApp, ctx: &eframe::egui::Context, keys: &[KeyRef]) -> bool {
    let css = super::super::composition(app).and_then(|composition| keys.iter().find_map(|key| segment_css(composition, key)));
    let Some(css) = css else {
        crate::toast::push(ctx, crate::toast::Toast::error("Select a key whose segment is a curve: a hold or a spring has no CSS"));
        return false;
    };
    ctx.copy_text(css.clone());
    crate::toast::push(ctx, crate::toast::Toast::success(format!("Copied {css}")));
    true
}

/// A click on a Visibility row's value (MO9.1.1): a key at the playhead showing (`is_shown`) or hiding the layer.
/// It holds until the next key, so this is the whole edit.
pub fn set_visibility_key(app: &mut FrankApp, node_id: Id, is_shown: bool) -> bool {
    let Some(composition) = super::super::composition(app) else { return false };
    let time_ms = super::snap(composition, app.motion_ui.playhead_ms);
    let value = KeyValue::Number(if is_shown { 1.0 } else { 0.0 });
    let op = keys_set(app, vec![node_id], Property::Visibility, time_ms, value);
    run(app, vec![op])
}
