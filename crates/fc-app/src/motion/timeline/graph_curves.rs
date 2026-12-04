//! Which curves the graph editor shows (MO12.4), their colours (MO12.1) and the value range that frames them
//! (MO12.5). Position has a curve for each axis because `x` and `y` are tracks of their own; a colour track has no
//! curve.

use crate::app::FrankApp;
use crate::motion::edit::{self, KeyRef};
use crate::motion::timeline::rows;
use eframe::egui::Color32;
use fc_core::Id;
use fc_core::motion::composition::{Composition, KeyValue, Property, PropertyTrack};

/// Most curves the graph draws at once: 24 curves × 160 samples is under 4 000 track samples a frame, and more
/// would be a tangle nobody can read.
pub const MAX_CURVES: usize = 24;

/// One property of one layer, drawn as a curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CurveId {
    pub node: Id,
    pub property: Property,
}

/// Which curves the graph offers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    /// The properties of the selected keys, else those of the selected layers.
    #[default]
    Selected,
    /// Every animated property of the selected layers (every layer when none is selected).
    Animated,
}

/// The numeric properties with keys that `scope` offers, in layer order (at most [`MAX_CURVES`]).
pub fn candidates(app: &FrankApp, composition: &Composition, scope: Scope) -> Vec<CurveId> {
    let is_animated_number = |node: Id, property: Property| {
        !property.takes_color() && edit::is_animated(composition, node, property)
    };
    let mut found: Vec<CurveId> = Vec::new();
    let selected_keys = &app.motion_ui.timeline.selected_keys;
    if scope == Scope::Selected {
        for key in selected_keys.iter().filter(|key| is_animated_number(key.node, key.property)) {
            push_unique(&mut found, CurveId { node: key.node, property: key.property });
        }
    }
    if found.is_empty() {
        let selected = edit::selected_nodes(app);
        let nodes: Vec<Id> = if selected.is_empty() {
            composition.layers.iter().map(|layer| layer.node).collect()
        } else {
            selected
        };
        for node in nodes {
            for property in rows::animated_properties(composition.layer(node)) {
                if is_animated_number(node, property) {
                    push_unique(&mut found, CurveId { node, property });
                }
            }
        }
    }
    found.truncate(MAX_CURVES);
    found
}

fn push_unique(found: &mut Vec<CurveId>, curve: CurveId) {
    if !found.contains(&curve) {
        found.push(curve);
    }
}

/// The colour of a property's curve: After Effects' red and green for the two axes of a position, and one hue for
/// each other property so several curves tell apart.
// ponytail: the kit has no axis colours; these are Radix's mid steps, readable on both themes. The owner may want
// them in `theme.rs` once the pen has a graph editor frame with colours.
pub fn color(property: Property) -> Color32 {
    match property {
        Property::X => Color32::from_rgb(0xE5, 0x48, 0x4D),
        Property::Y => Color32::from_rgb(0x30, 0xA4, 0x6C),
        Property::Scale => Color32::from_rgb(0x3E, 0x63, 0xDD),
        Property::Rotation => Color32::from_rgb(0x8E, 0x4E, 0xC6),
        Property::Opacity => Color32::from_rgb(0x12, 0xA5, 0x94),
        Property::Width => Color32::from_rgb(0xF7, 0x6B, 0x15),
        Property::Height => Color32::from_rgb(0xAB, 0x64, 0x00),
        Property::Radius => Color32::from_rgb(0xD6, 0x40, 0x9F),
        Property::Blur => Color32::from_rgb(0x7D, 0x8B, 0x99),
        // ponytail: the anchor and the per-axis scale take hues of their own, picked by the lead on the same steps.
        Property::AnchorX => Color32::from_rgb(0x00, 0xA2, 0xC7),
        Property::AnchorY => Color32::from_rgb(0x7C, 0xB3, 0x42),
        Property::ScaleX => Color32::from_rgb(0x5B, 0x5B, 0xD6),
        Property::ScaleY => Color32::from_rgb(0x00, 0x77, 0xFF),
        Property::Fill => Color32::from_rgb(0x7D, 0x8B, 0x99),
        // ponytail: trim, gradient and image curves reuse hues of their neighbours until the lead picks their own.
        Property::TrimStart | Property::TrimEnd | Property::TrimOffset => Color32::from_rgb(0x12, 0xA5, 0x94),
        Property::GradientAngle | Property::ImageScale => Color32::from_rgb(0x7D, 0x8B, 0x99),
        Property::Visibility => Color32::from_rgb(0xC2, 0x9A, 0x00),
        // ponytail: stroke curves reuse the hues of opacity and width until the lead picks their own.
        Property::StrokeColor => Color32::from_rgb(0x7D, 0x8B, 0x99),
        Property::StrokeOpacity => Color32::from_rgb(0x12, 0xA5, 0x94),
        Property::StrokeWidth => Color32::from_rgb(0xF7, 0x6B, 0x15),
    }
}

/// A key's number, if it has one.
pub fn number(value: KeyValue) -> Option<f32> {
    match value {
        KeyValue::Number(number) => Some(number),
        KeyValue::Color(_) => None,
    }
}

/// The lowest and highest value of `curves` between two composition times, with a margin: the keys' values and
/// what the curves pass through in between (an overshoot goes past its keys).
pub fn value_range(composition: &Composition, curves: &[CurveId], from_ms: f32, to_ms: f32) -> (f32, f32) {
    const SAMPLES: usize = 48;
    const MARGIN: f32 = 0.1;
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for curve in curves {
        let Some(layer) = composition.layer(curve.node) else { continue };
        let Some(track) = layer.track(curve.property) else { continue };
        for step in 0..=SAMPLES {
            let time_ms = from_ms + (to_ms - from_ms) * step as f32 / SAMPLES as f32;
            if let Some(value) = track.sample(time_ms - layer.offset_ms).and_then(number) {
                low = low.min(value);
                high = high.max(value);
            }
        }
        for key in track.keys.iter().filter_map(|key| number(key.value)) {
            low = low.min(key);
            high = high.max(key);
        }
    }
    padded(low, high, MARGIN)
}

/// The range of the selected keys' values and the handles' ends, with a margin (fit selection).
pub fn selection_range(composition: &Composition, keys: &[KeyRef]) -> Option<(f32, f32)> {
    const MARGIN: f32 = 0.25;
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for key in keys {
        let layer = composition.layer(key.node)?;
        let track = layer.track(key.property)?;
        let Some(value) = track.sample(key.time_ms - layer.offset_ms).and_then(number) else { continue };
        low = low.min(value);
        high = high.max(value);
    }
    (low <= high).then(|| padded(low, high, MARGIN))
}

/// `low` to `high` widened by `margin` of their span, and never narrower than a sliver.
fn padded(low: f32, high: f32, margin: f32) -> (f32, f32) {
    const MIN_SPAN: f32 = 1e-3;
    if low > high {
        return (-1.0, 1.0);
    }
    let span = (high - low).max(MIN_SPAN);
    let pad = span * margin + if high - low < MIN_SPAN { 0.5 } else { 0.0 };
    (low - pad, high + pad)
}

/// The first and last key of `curves` in composition time, for fitting the time axis.
pub fn time_span(composition: &Composition, curves: &[CurveId]) -> Option<(f32, f32)> {
    let mut times = curves.iter().filter_map(|curve| {
        let layer = composition.layer(curve.node)?;
        let track = layer.track(curve.property)?;
        let first = track.keys.first()?.time_ms + layer.offset_ms;
        let last = track.keys.last()?.time_ms + layer.offset_ms;
        Some((first, last))
    });
    let first = times.next()?;
    Some(times.fold(first, |(low, high), (first, last)| (low.min(first), high.max(last))))
}

/// Half the span (milliseconds, layer time) a speed is measured across.
const SPEED_STEP_MS: f32 = 2.0;

/// How fast `track` changes at layer time `time_ms`, in units per second: the slope of the value over a few
/// milliseconds. A jump (a hold, a step) reads as a spike; [`speed_range`] ignores its height.
pub fn speed_at(track: &PropertyTrack, time_ms: f32) -> f32 {
    let value = |at: f32| track.sample(at).and_then(number).unwrap_or(0.0);
    (value(time_ms + SPEED_STEP_MS) - value(time_ms - SPEED_STEP_MS)) / (2.0 * SPEED_STEP_MS) * 1_000.0
}

/// The lowest and highest speed of `curves` between two composition times, always taking in 0, with a margin.
// ponytail: a hold or steps jumps in a few milliseconds, which is a speed of thousands; each curve is capped at ten
// times its fastest segment's average speed so the graph stays readable. A closed-form speed per segment would
// not need the cap.
pub fn speed_range(composition: &Composition, curves: &[CurveId], from_ms: f32, to_ms: f32) -> (f32, f32) {
    const SAMPLES: usize = 96;
    const MARGIN: f32 = 0.1;
    const CAP_FACTOR: f32 = 10.0;
    let mut low = 0.0_f32;
    let mut high = 0.0_f32;
    for curve in curves {
        let Some(layer) = composition.layer(curve.node) else { continue };
        let Some(track) = layer.track(curve.property) else { continue };
        let fastest = track
            .keys
            .windows(2)
            .filter_map(|pair| {
                let (start, end) = (number(pair[0].value)?, number(pair[1].value)?);
                let seconds = (pair[1].time_ms - pair[0].time_ms) / 1_000.0;
                (seconds > 1e-6).then(|| ((end - start) / seconds).abs())
            })
            .fold(1.0_f32, f32::max);
        let cap = fastest * CAP_FACTOR;
        let mut note = |time_ms: f32| {
            let speed = speed_at(track, time_ms - layer.offset_ms).clamp(-cap, cap);
            low = low.min(speed);
            high = high.max(speed);
        };
        for step in 0..=SAMPLES {
            note(from_ms + (to_ms - from_ms) * step as f32 / SAMPLES as f32);
        }
        for key in &track.keys {
            note(key.time_ms + layer.offset_ms);
        }
    }
    padded(low, high.max(low + 1.0), MARGIN)
}
