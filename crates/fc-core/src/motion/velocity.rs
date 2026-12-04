//! A key's speed and influence (MO12.2, MO12.3), joined or broken handles (MO12.1.2) and the reads of the graph editor.
//!
//! A bezier side is stored as a handle `[x, y]` in the segment's unit square (see [`easing`]). After Effects names the
//! same handle by two numbers: **influence**, how far along the segment's time the handle reaches (`x`, as a
//! percent), and **speed**, the slope of the handle in units per second (`y · change ÷ (x · seconds)`). The graph's
//! speed view draws and drags those two, and the Keyframe Velocity dialog types them; both end as a handle.
//!
//! A side that is linear counts as the straight line (the speed of the whole segment, the default 33.33 %
//! influence); a hold, a spring and steps have no speed. A key's handles are **joined** unless it is marked broken:
//! then editing one side gives the other side the same speed (the curve passes through the key without a corner)
//! and its own influence.

use super::apply::KeyPick;
use super::composition::{Key, KeyValue, Property, PropertyTrack};
use super::easing::{self, Interpolation};
use super::target;
use crate::model::{Document, Id};
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Least influence After Effects takes, in percent.
pub const MIN_INFLUENCE: f32 = 0.1;
/// A linear side's influence when it is read as a line (a third of the segment).
const LINEAR_INFLUENCE: f32 = 100.0 / 3.0;
/// Most a handle's y overshoots when a joined side follows the other one's speed (the same cap a curve has).
const MAX_HANDLE_Y: f32 = 10.0;

/// One side of a key as After Effects' Keyframe Velocity dialog has it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Velocity {
    /// Units per second the value changes at the key (negative: it falls). A position is in pixels.
    pub speed: f32,
    /// How far the handle reaches along the segment's time, 0.1 to 100 percent.
    pub influence: f32,
}

/// Joined or broken handles of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HandleMode {
    /// Editing one side gives the other the same speed.
    Joined,
    /// Each side moves alone (Alt-drag a handle).
    Broken,
}

/// A segment's change in value and its length in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub delta: f32,
    pub seconds: f32,
}

impl Span {
    /// The span between `keys[first]` and the next key; `None` for colour keys, a missing key or no time between.
    pub fn after(keys: &[Key], first: usize) -> Option<Span> {
        let (KeyValue::Number(start), KeyValue::Number(end)) = (keys.get(first)?.value, keys.get(first + 1)?.value) else {
            return None;
        };
        let seconds = (keys[first + 1].time_ms - keys[first].time_ms) / 1_000.0;
        (seconds > 1e-6).then_some(Span { delta: end - start, seconds })
    }
}

/// The speed and influence of a key's out side towards the next key.
pub fn out_velocity(side: Interpolation, span: Span) -> Option<Velocity> {
    match side {
        Interpolation::Linear => Some(Velocity { speed: span.delta / span.seconds, influence: LINEAR_INFLUENCE }),
        Interpolation::Bezier([x, y]) => {
            let x = x.max(MIN_INFLUENCE / 100.0);
            Some(Velocity { speed: y * span.delta / (x * span.seconds), influence: x * 100.0 })
        }
        Interpolation::Hold | Interpolation::Spring(_) | Interpolation::Steps(_) => None,
    }
}

/// The speed and influence of a key's in side from the key before.
pub fn in_velocity(side: Interpolation, span: Span) -> Option<Velocity> {
    match side {
        Interpolation::Linear => Some(Velocity { speed: span.delta / span.seconds, influence: LINEAR_INFLUENCE }),
        Interpolation::Bezier([x, y]) => {
            let reach = (1.0 - x).max(MIN_INFLUENCE / 100.0);
            Some(Velocity { speed: (1.0 - y) * span.delta / (reach * span.seconds), influence: reach * 100.0 })
        }
        Interpolation::Hold | Interpolation::Spring(_) | Interpolation::Steps(_) => None,
    }
}

/// The out side that has `velocity`, or why it is refused.
pub fn out_side(velocity: Velocity, span: Span) -> Result<Interpolation, String> {
    let reach = checked(velocity, span)?;
    Interpolation::Bezier([reach, velocity.speed * reach * span.seconds / span.delta]).check()
}

/// The in side that has `velocity`, or why it is refused.
pub fn in_side(velocity: Velocity, span: Span) -> Result<Interpolation, String> {
    let reach = checked(velocity, span)?;
    Interpolation::Bezier([1.0 - reach, 1.0 - velocity.speed * reach * span.seconds / span.delta]).check()
}

/// The influence as a fraction of the segment, if the velocity can shape a segment with this change.
fn checked(velocity: Velocity, span: Span) -> Result<f32, String> {
    if !velocity.speed.is_finite() || !velocity.influence.is_finite() {
        return Err("a velocity is a speed in units per second and an influence in percent".into());
    }
    if !(MIN_INFLUENCE..=100.0).contains(&velocity.influence) {
        return Err(format!("an influence goes from {MIN_INFLUENCE} to 100 percent, not {}", velocity.influence));
    }
    if span.delta.abs() < 1e-4 {
        return Err("that segment has the same value at both keys, so a speed can't shape it".into());
    }
    Ok(velocity.influence / 100.0)
}

/// What a key edit asks of the key at `index` (the fields of `keys_interpolation_set`).
pub struct SideEdit {
    pub velocity_in: Option<Velocity>,
    pub velocity_out: Option<Velocity>,
    pub handles: Option<HandleMode>,
    /// Whether `ease_in` / `ease_out` were set by hand in the same edit (they lead a joined key's other side).
    pub set_in: bool,
    pub set_out: bool,
}

/// Applies the velocities and the joined or broken mode to the key at `index`: the sides they name get their
/// handles, then, when the key is joined and one of its sides was set, the other side follows its speed.
pub fn apply_to_key(track: &mut PropertyTrack, index: usize, edit: &SideEdit) -> Result<(), String> {
    let out_span = Span::after(&track.keys, index);
    let in_span = index.checked_sub(1).and_then(|before| Span::after(&track.keys, before));
    if let (Some(velocity), Some(span)) = (edit.velocity_out, out_span) {
        track.keys[index].ease_out = out_side(velocity, span)?;
        track.keys[index].easing_variable = None;
    }
    if let (Some(velocity), Some(span)) = (edit.velocity_in, in_span) {
        track.keys[index].ease_in = in_side(velocity, span)?;
        if let Some(before) = index.checked_sub(1) {
            track.keys[before].easing_variable = None;
        }
    }
    if let Some(mode) = edit.handles {
        track.keys[index].is_broken = mode == HandleMode::Broken;
    }
    let led_by_in = (edit.set_in || edit.velocity_in.is_some()) && !(edit.set_out || edit.velocity_out.is_some());
    if edit.handles == Some(HandleMode::Joined) {
        follow(track, index, led_by_in);
    }
    Ok(())
}

/// Gives a joined key's following side the speed of the leading one, keeping its own influence. A side that has no
/// speed (a hold, a spring), a segment with no change or a key at either end of the track leaves it alone.
fn follow(track: &mut PropertyTrack, index: usize, led_by_in: bool) {
    let out_span = Span::after(&track.keys, index);
    let in_span = index.checked_sub(1).and_then(|before| Span::after(&track.keys, before));
    let (Some(out_span), Some(in_span)) = (out_span, in_span) else { return };
    let key = &track.keys[index];
    let (lead, other) = if led_by_in {
        (in_velocity(key.ease_in, in_span), out_velocity(key.ease_out, out_span))
    } else {
        (out_velocity(key.ease_out, out_span), in_velocity(key.ease_in, in_span))
    };
    let (Some(lead), Some(other)) = (lead, other) else { return };
    let follower = Velocity { speed: lead.speed, influence: other.influence };
    if led_by_in {
        if out_span.delta.abs() >= 1e-4 {
            let side = out_side_clamped(follower, out_span);
            track.keys[index].ease_out = side;
            track.keys[index].easing_variable = None;
        }
    } else if in_span.delta.abs() >= 1e-4 {
        let side = in_side_clamped(follower, in_span);
        track.keys[index].ease_in = side;
        if let Some(before) = index.checked_sub(1) {
            track.keys[before].easing_variable = None;
        }
    }
}

fn out_side_clamped(velocity: Velocity, span: Span) -> Interpolation {
    let reach = (velocity.influence / 100.0).clamp(MIN_INFLUENCE / 100.0, 1.0);
    let y = (velocity.speed * reach * span.seconds / span.delta).clamp(-MAX_HANDLE_Y, MAX_HANDLE_Y);
    Interpolation::Bezier([reach, y])
}

fn in_side_clamped(velocity: Velocity, span: Span) -> Interpolation {
    let reach = (velocity.influence / 100.0).clamp(MIN_INFLUENCE / 100.0, 1.0);
    let y = (1.0 - velocity.speed * reach * span.seconds / span.delta).clamp(-MAX_HANDLE_Y, MAX_HANDLE_Y);
    Interpolation::Bezier([1.0 - reach, y])
}

// ------------------------------------------------------------------ read

/// Reads the speed, influence and CSS curve of keys (Motion: the graph editor's speed view and the Keyframe
/// Velocity dialog). Nothing changes. Only number properties have a speed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeysVelocityRead {
    pub board: BoardId,
    #[serde(flatten)]
    pub pick: KeyPick,
}

/// One key as the Keyframe Velocity dialog shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct KeyVelocityView {
    pub node: Id,
    pub property: Property,
    /// Composition time.
    pub time_ms: f32,
    pub value: f32,
    /// The speed and influence arriving at the key; `null` for the first key and for a hold, spring or steps.
    pub velocity_in: Option<Velocity>,
    /// The speed and influence leaving the key; `null` for the last key and for a hold, spring or steps.
    pub velocity_out: Option<Velocity>,
    /// Whether the key's handles are broken (each side moves alone) rather than joined.
    pub is_broken: bool,
    /// The segment to the next key as CSS (`cubic-bezier(0.25, 0.1, 0.25, 1)` or `steps(4, end)`), what "Copy as
    /// CSS" puts on the clipboard; `null` for the last key, a hold and a spring.
    pub css_to_next: Option<String>,
}

/// The keys `read` picks, with their velocities.
pub fn read(doc: &Document, read: &KeysVelocityRead) -> Result<Vec<KeyVelocityView>, String> {
    let pick = &read.pick;
    let compositions = match &pick.composition {
        Some(reference) => vec![&doc.timeline.compositions[target::composition(doc, &doc.timeline.compositions, reference)?]],
        None => doc.timeline.compositions.iter().collect(),
    };
    let mut views = Vec::new();
    for composition in compositions {
        let nodes = target::nodes(doc, composition.frame, &pick.nodes)?;
        for layer in composition.layers.iter().filter(|layer| nodes.contains(&layer.node)) {
            for track in layer.tracks.iter().filter(|track| pick.property.is_none_or(|wanted| track.property == wanted)) {
                for (index, key) in track.keys.iter().enumerate() {
                    let time_ms = key.time_ms + layer.offset_ms;
                    let is_in_range = pick.start_ms.is_none_or(|start| time_ms >= start)
                        && pick.end_ms.is_none_or(|end| time_ms <= end);
                    let KeyValue::Number(value) = key.value else { continue };
                    if !is_in_range {
                        continue;
                    }
                    let after = Span::after(&track.keys, index);
                    let before = index.checked_sub(1).and_then(|before| Span::after(&track.keys, before));
                    views.push(KeyVelocityView {
                        node: layer.node,
                        property: track.property,
                        time_ms,
                        value,
                        velocity_in: before.and_then(|span| in_velocity(key.ease_in, span)),
                        velocity_out: after.and_then(|span| out_velocity(key.ease_out, span)),
                        is_broken: key.is_broken,
                        css_to_next: track.keys.get(index + 1).and_then(|next| easing::css(key.ease_out, next.ease_in)),
                    });
                }
            }
        }
    }
    Ok(views)
}
