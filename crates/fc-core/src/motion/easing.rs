//! How a value travels between two keys (spec MO11).
//!
//! Each segment is shaped by the **out side** of its first key and the **in side** of its second, as in After
//! Effects (MO11.1). A side is linear, hold (the value jumps at the next key) or a bezier handle. The two handles
//! are CSS's `cubic-bezier(x1, y1, x2, y2)`: the out side is `(x1, y1)`, the in side `(x2, y2)`, and a linear side
//! is the corner it starts from (`(0, 0)` out, `(1, 1)` in), so two linear sides are exactly linear.
//!
//! Agents and the simple panel name a whole segment with an [`Easing`]: a CSS preset (`ease_out` slows down as it
//! arrives) or a curve; [`Easing::sides`] turns it into the two sides and [`Easing::of_sides`] names them back.
//! After Effects names sides the other way round ("Easy Ease In" is the in side of a key, which CSS calls
//! `ease_out` on the segment); the panel can show both.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most a curve's `y` handle may overshoot either way (10 × the change between the keys).
const MAX_OVERSHOOT: f32 = 10.0;
/// Halvings when solving a curve for its time: 2⁻³⁰ is far below a pixel.
const SOLVE_STEPS: usize = 30;

/// One side of a segment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    #[default]
    Linear,
    /// The value stays until the next key.
    Hold,
    /// A bezier handle `[x, y]` in the segment's unit square (time across, value up).
    Bezier([f32; 2]),
}

impl Interpolation {
    pub fn is_linear(&self) -> bool {
        *self == Interpolation::Linear
    }
}

/// A segment's easing: a preset name or a CSS curve `[x1, y1, x2, y2]` (x in 0–1, y may overshoot).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum Easing {
    Preset(EasingPreset),
    Curve([f32; 4]),
}

/// The presets (spec MO11.2): CSS's, plus a hold and one overshoot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EasingPreset {
    Linear,
    /// CSS `ease`: quick start, long soft landing.
    Ease,
    /// Starts slowly, ends fast (exits).
    EaseIn,
    /// Starts fast, slows down as it arrives (entrances).
    EaseOut,
    /// Slow at both ends.
    EaseInOut,
    /// Arrives a little past the value and settles back.
    EaseOutBack,
    /// Jumps to the next key's value when it comes.
    Hold,
}

impl EasingPreset {
    const ALL: [EasingPreset; 7] = [
        EasingPreset::Linear,
        EasingPreset::Ease,
        EasingPreset::EaseIn,
        EasingPreset::EaseOut,
        EasingPreset::EaseInOut,
        EasingPreset::EaseOutBack,
        EasingPreset::Hold,
    ];

    /// The CSS curve; `None` for hold.
    // ponytail: ease_out_back is easings.net's `easeOutBack`; the named system set of MO11.2.1 comes later.
    fn curve(self) -> Option<[f32; 4]> {
        Some(match self {
            EasingPreset::Linear => [0.0, 0.0, 1.0, 1.0],
            EasingPreset::Ease => [0.25, 0.1, 0.25, 1.0],
            EasingPreset::EaseIn => [0.42, 0.0, 1.0, 1.0],
            EasingPreset::EaseOut => [0.0, 0.0, 0.58, 1.0],
            EasingPreset::EaseInOut => [0.42, 0.0, 0.58, 1.0],
            EasingPreset::EaseOutBack => [0.34, 1.56, 0.64, 1.0],
            EasingPreset::Hold => return None,
        })
    }
}

impl Easing {
    pub const LINEAR: Easing = Easing::Preset(EasingPreset::Linear);

    /// The out side of the segment's first key and the in side of its second, or why the curve is refused.
    pub fn sides(self) -> Result<(Interpolation, Interpolation), String> {
        let curve = match self {
            Easing::Preset(preset) => match preset.curve() {
                Some(curve) => curve,
                None => return Ok((Interpolation::Hold, Interpolation::Linear)),
            },
            Easing::Curve(curve) => curve,
        };
        let [x1, y1, x2, y2] = curve;
        if !curve.iter().all(|value| value.is_finite()) {
            return Err("an easing curve takes four numbers".into());
        }
        if !(0.0..=1.0).contains(&x1) || !(0.0..=1.0).contains(&x2) {
            return Err(format!("an easing curve's x1 and x2 go from 0 to 1 (CSS cubic-bezier), not {x1} and {x2}"));
        }
        if y1.abs() > MAX_OVERSHOOT || (y2 - 1.0).abs() > MAX_OVERSHOOT {
            return Err(format!("an easing curve's y1 and y2 overshoot at most {MAX_OVERSHOOT}"));
        }
        let out = if [x1, y1] == [0.0, 0.0] { Interpolation::Linear } else { Interpolation::Bezier([x1, y1]) };
        let into = if [x2, y2] == [1.0, 1.0] { Interpolation::Linear } else { Interpolation::Bezier([x2, y2]) };
        Ok((out, into))
    }

    /// The easing two sides make: a preset when one matches, else the curve.
    pub fn of_sides(out: Interpolation, into: Interpolation) -> Easing {
        if out == Interpolation::Hold || into == Interpolation::Hold {
            return Easing::Preset(EasingPreset::Hold);
        }
        let [x1, y1] = handle(out, [0.0, 0.0]);
        let [x2, y2] = handle(into, [1.0, 1.0]);
        let curve = [x1, y1, x2, y2];
        let preset = EasingPreset::ALL.into_iter().find(|preset| preset.curve() == Some(curve));
        match preset {
            Some(preset) => Easing::Preset(preset),
            None => Easing::Curve(curve),
        }
    }
}

fn handle(side: Interpolation, linear: [f32; 2]) -> [f32; 2] {
    match side {
        Interpolation::Bezier(point) => point,
        Interpolation::Linear | Interpolation::Hold => linear,
    }
}

/// How far (0 = the first key's value, 1 = the second's; beyond when the curve overshoots) a segment is at
/// `fraction` of its time.
pub fn progress(out: Interpolation, into: Interpolation, fraction: f32) -> f32 {
    let fraction = fraction.clamp(0.0, 1.0);
    if out == Interpolation::Hold || into == Interpolation::Hold {
        return if fraction >= 1.0 { 1.0 } else { 0.0 };
    }
    let [x1, y1] = handle(out, [0.0, 0.0]);
    let [x2, y2] = handle(into, [1.0, 1.0]);
    if [x1, y1, x2, y2] == [0.0, 0.0, 1.0, 1.0] {
        return fraction;
    }
    let curve_time = solve_time(x1, x2, fraction);
    bezier(y1, y2, curve_time)
}

/// One coordinate of the curve from 0 to 1 with handles `a` and `b`, at curve time `t`.
fn bezier(a: f32, b: f32, t: f32) -> f32 {
    let rest = 1.0 - t;
    3.0 * rest * rest * t * a + 3.0 * rest * t * t * b + t * t * t
}

/// The curve time whose x is `x`. With both x handles in 0–1 the x of the curve only grows, so halving finds it.
fn solve_time(x1: f32, x2: f32, x: f32) -> f32 {
    let mut low = 0.0;
    let mut high = 1.0;
    for _ in 0..SOLVE_STEPS {
        let middle = (low + high) * 0.5;
        if bezier(x1, x2, middle) < x {
            low = middle;
        } else {
            high = middle;
        }
    }
    (low + high) * 0.5
}
