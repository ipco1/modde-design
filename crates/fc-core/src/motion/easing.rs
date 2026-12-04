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
//!
//! A **spring** (MO11.4) shapes a whole segment, like a hold: it sits on the out side of the segment's first key
//! (on either side it wins over a curve). It is Figma Motion's *time-based* spring: the segment's length (the time
//! between the two keys) is the spring's, and `bounce` (0 = no overshoot, a soft landing; 0.5 = a clear bounce)
//! is its shape, so the value overshoots, swings back and has settled exactly on the next key's value when that
//! key comes. Physics springs (stiffness, damping, mass), whose length comes from the physics, don't fit keys that
//! fix the length; their damping ratio is what `bounce` keeps (`1 − bounce`).

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Most a curve's `y` handle may overshoot either way (10 × the change between the keys).
const MAX_OVERSHOOT: f32 = 10.0;
/// Halvings when solving a curve for its time: 2⁻³⁰ is far below a pixel.
const SOLVE_STEPS: usize = 30;
/// Most bounce a spring takes: at 0.9 it swings about ten times inside its segment; 1 would never settle.
pub const MAX_BOUNCE: f32 = 0.9;
/// `ln(1 / 0.01)`: a spring is timed so its swing has shrunk to 1 % of the change when the segment ends. A smaller
/// share makes the travel itself a snap at the start of the segment, the rest of it a long wobble.
const SPRING_SETTLE_LN: f32 = 4.605_17;
/// The presets' bounces: `spring` lands with one small overshoot, `spring_bouncy` swings about twice.
pub const SPRING_BOUNCE: f32 = 0.3;
pub const SPRING_BOUNCY_BOUNCE: f32 = 0.5;
/// Most steps a `steps()` easing takes (a staircase finer than this is a curve).
pub const MAX_STEPS: u32 = 64;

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
    /// A spring over the whole segment (on the out side of its first key): `{"spring": {"bounce": 0.5}}`.
    Spring(Spring),
    /// A staircase over the whole segment (on the out side of its first key), CSS's `steps(n, start|end)`:
    /// `{"steps": {"count": 4}}` (MO11.5).
    Steps(Steps),
}

/// CSS `steps(count, start|end)`: the value jumps `count` times across the segment. The segment's length is the
/// staircase's; like a hold or a spring it shapes the whole segment.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Steps {
    /// 1 to 64 jumps.
    pub count: u32,
    /// `true`: the first jump happens at the start of the segment (`steps(n, start)`); default `false`: the last
    /// jump happens at its end (`steps(n, end)`).
    #[serde(default)]
    pub start: bool,
}

impl Steps {
    /// The staircase, or why its count is refused.
    pub fn check(self) -> Result<Steps, String> {
        if !(1..=MAX_STEPS).contains(&self.count) {
            return Err(format!("steps take 1 to {MAX_STEPS} jumps, not {}", self.count));
        }
        Ok(self)
    }

    /// CSS's `steps(4, end)`.
    pub fn css(self) -> String {
        format!("steps({}, {})", self.count, if self.start { "start" } else { "end" })
    }

    /// How far (0 to 1) the staircase is at `fraction` of its time.
    fn progress(self, fraction: f32) -> f32 {
        if fraction >= 1.0 {
            return 1.0;
        }
        let count = self.count as f32;
        let jumped = if self.start { (fraction * count).ceil() } else { (fraction * count).floor() };
        (jumped / count).clamp(0.0, 1.0)
    }
}

/// A time-based spring: the segment's length is its length, `bounce` its shape.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Spring {
    /// 0 (no overshoot, a soft landing) to 0.9 (swings about ten times). 0.3 lands with one small overshoot,
    /// 0.5 bounces about twice.
    #[serde(default = "default_bounce")]
    pub bounce: f32,
}

fn default_bounce() -> f32 {
    SPRING_BOUNCE
}

impl Spring {
    /// The spring, or why its bounce is refused.
    pub fn check(self) -> Result<Spring, String> {
        if !self.bounce.is_finite() || !(0.0..=MAX_BOUNCE).contains(&self.bounce) {
            return Err(format!("a spring's bounce goes from 0 to {MAX_BOUNCE}, not {}", self.bounce));
        }
        Ok(self)
    }
}

impl Interpolation {
    pub fn is_linear(&self) -> bool {
        *self == Interpolation::Linear
    }

    /// The side, or why it is refused: a handle's x stays in 0–1 (time only runs forward) and its y within the
    /// overshoot a curve may have; a spring's bounce is checked.
    pub fn check(self) -> Result<Interpolation, String> {
        match self {
            Interpolation::Spring(spring) => {
                spring.check()?;
            }
            Interpolation::Bezier([x, y]) => {
                // One more than a curve's overshoot: an in side's y is measured from 1, an out side's from 0.
                let is_usable = x.is_finite() && y.is_finite() && (0.0..=1.0).contains(&x) && y.abs() <= MAX_OVERSHOOT + 1.0;
                if !is_usable {
                    return Err(format!(
                        "a bezier handle's x goes from 0 to 1 and its y overshoots at most {MAX_OVERSHOOT}, not [{x}, {y}]"
                    ));
                }
            }
            Interpolation::Steps(steps) => {
                steps.check()?;
            }
            Interpolation::Linear | Interpolation::Hold => {}
        }
        Ok(self)
    }
}

/// A segment's easing: a preset name, a CSS curve `[x1, y1, x2, y2]` (x in 0–1, y may overshoot) or a spring
/// `{"spring": {"bounce": 0.5}}` that settles on the next key.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, JsonSchema)]
#[serde(untagged)]
pub enum Easing {
    Preset(EasingPreset),
    Curve([f32; 4]),
    Spring(SpringEasing),
    Steps(StepsEasing),
}

/// `{"steps": {"count": 4}}`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StepsEasing {
    pub steps: Steps,
}

/// `{"spring": {"bounce": 0.5}}`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SpringEasing {
    pub spring: Spring,
}

/// What an easing may be, said when one doesn't parse (serde's own message for an untagged enum names no option).
const EASING_FORMS: &str = "an easing is a name (linear, ease, ease_in, ease_out, ease_in_out, ease_out_back, \
                            spring, spring_bouncy, hold), a CSS curve [x1, y1, x2, y2], or a spring \
                            {\"spring\": {\"bounce\": 0.5}}, or a staircase {\"steps\": {\"count\": 4}}";

impl<'de> Deserialize<'de> for Easing {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Form {
            Preset(EasingPreset),
            Curve([f32; 4]),
            Spring(SpringEasing),
            Steps(StepsEasing),
        }
        let value = serde_json::Value::deserialize(deserializer)?;
        match Form::deserialize(value) {
            Ok(Form::Preset(preset)) => Ok(Easing::Preset(preset)),
            Ok(Form::Curve(curve)) => Ok(Easing::Curve(curve)),
            Ok(Form::Spring(spring)) => Ok(Easing::Spring(spring)),
            Ok(Form::Steps(steps)) => Ok(Easing::Steps(steps)),
            Err(_) => Err(serde::de::Error::custom(EASING_FORMS)),
        }
    }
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
    /// A spring that lands with one small overshoot (bounce 0.3), settled on the next key.
    Spring,
    /// A spring that bounces about twice (bounce 0.5), settled on the next key.
    SpringBouncy,
    /// Jumps to the next key's value when it comes.
    Hold,
}

impl EasingPreset {
    const ALL: [EasingPreset; 9] = [
        EasingPreset::Linear,
        EasingPreset::Ease,
        EasingPreset::EaseIn,
        EasingPreset::EaseOut,
        EasingPreset::EaseInOut,
        EasingPreset::EaseOutBack,
        EasingPreset::Spring,
        EasingPreset::SpringBouncy,
        EasingPreset::Hold,
    ];

    /// The CSS curve; `None` for hold and the springs.
    // ponytail: ease_out_back is easings.net's `easeOutBack`; the named system set of MO11.2.1 comes later.
    fn curve(self) -> Option<[f32; 4]> {
        Some(match self {
            EasingPreset::Linear => [0.0, 0.0, 1.0, 1.0],
            EasingPreset::Ease => [0.25, 0.1, 0.25, 1.0],
            EasingPreset::EaseIn => [0.42, 0.0, 1.0, 1.0],
            EasingPreset::EaseOut => [0.0, 0.0, 0.58, 1.0],
            EasingPreset::EaseInOut => [0.42, 0.0, 0.58, 1.0],
            EasingPreset::EaseOutBack => [0.34, 1.56, 0.64, 1.0],
            EasingPreset::Spring | EasingPreset::SpringBouncy | EasingPreset::Hold => return None,
        })
    }

    /// The spring of a spring preset.
    fn spring(self) -> Option<Spring> {
        match self {
            EasingPreset::Spring => Some(Spring { bounce: SPRING_BOUNCE }),
            EasingPreset::SpringBouncy => Some(Spring { bounce: SPRING_BOUNCY_BOUNCE }),
            EasingPreset::Linear
            | EasingPreset::Ease
            | EasingPreset::EaseIn
            | EasingPreset::EaseOut
            | EasingPreset::EaseInOut
            | EasingPreset::EaseOutBack
            | EasingPreset::Hold => None,
        }
    }
}

impl Easing {
    pub const LINEAR: Easing = Easing::Preset(EasingPreset::Linear);

    /// The out side of the segment's first key and the in side of its second, or why the curve is refused.
    pub fn sides(self) -> Result<(Interpolation, Interpolation), String> {
        let curve = match self {
            Easing::Preset(preset) => match (preset.curve(), preset.spring()) {
                (Some(curve), _) => curve,
                (None, Some(spring)) => return Ok((Interpolation::Spring(spring), Interpolation::Linear)),
                (None, None) => return Ok((Interpolation::Hold, Interpolation::Linear)),
            },
            Easing::Curve(curve) => curve,
            Easing::Spring(SpringEasing { spring }) => {
                return Ok((Interpolation::Spring(spring.check()?), Interpolation::Linear));
            }
            Easing::Steps(StepsEasing { steps }) => {
                return Ok((Interpolation::Steps(steps.check()?), Interpolation::Linear));
            }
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
        if let Some(steps) = steps_of(out, into) {
            return Easing::Steps(StepsEasing { steps });
        }
        if let Some(spring) = spring_of(out, into) {
            let preset = EasingPreset::ALL.into_iter().find(|preset| preset.spring() == Some(spring));
            return match preset {
                Some(preset) => Easing::Preset(preset),
                None => Easing::Spring(SpringEasing { spring }),
            };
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
        Interpolation::Linear | Interpolation::Hold | Interpolation::Spring(_) | Interpolation::Steps(_) => linear,
    }
}

/// The staircase that shapes a segment: its out side's, else its in side's.
fn steps_of(out: Interpolation, into: Interpolation) -> Option<Steps> {
    match (out, into) {
        (Interpolation::Steps(steps), _) | (_, Interpolation::Steps(steps)) => Some(steps),
        _ => None,
    }
}

/// The segment as CSS's `cubic-bezier(x1, y1, x2, y2)` or `steps(n, end)` (Motion: "Copy as CSS", MO11.3.1); `None`
/// for a hold and a spring, which CSS has no easing function for.
pub fn css(out: Interpolation, into: Interpolation) -> Option<String> {
    if out == Interpolation::Hold || into == Interpolation::Hold || spring_of(out, into).is_some() {
        return None;
    }
    if let Some(steps) = steps_of(out, into) {
        return Some(steps.css());
    }
    let [x1, y1] = handle(out, [0.0, 0.0]);
    let [x2, y2] = handle(into, [1.0, 1.0]);
    let number = |value: f32| {
        let text = format!("{:.3}", (value * 1000.0).round() / 1000.0);
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    Some(format!("cubic-bezier({}, {}, {}, {})", number(x1), number(y1), number(x2), number(y2)))
}

/// The spring that shapes a segment: its out side's, else its in side's.
fn spring_of(out: Interpolation, into: Interpolation) -> Option<Spring> {
    match (out, into) {
        (Interpolation::Spring(spring), _) | (_, Interpolation::Spring(spring)) => Some(spring),
        _ => None,
    }
}

/// How far (0 = the first key's value, 1 = the second's; beyond when the curve overshoots) a segment is at
/// `fraction` of its time.
pub fn progress(out: Interpolation, into: Interpolation, fraction: f32) -> f32 {
    let fraction = fraction.clamp(0.0, 1.0);
    if out == Interpolation::Hold || into == Interpolation::Hold {
        return if fraction >= 1.0 { 1.0 } else { 0.0 };
    }
    if let Some(steps) = steps_of(out, into) {
        return steps.progress(fraction);
    }
    if let Some(spring) = spring_of(out, into) {
        return spring_progress(spring.bounce, fraction);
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

/// A damped spring released from 0 towards 1, timed so it settles at `fraction` 1 (where it is exactly 1).
///
/// The damping ratio is `1 − bounce`; the natural frequency is picked so the swing's envelope has shrunk to 1 % at
/// the end, and the response is scaled by where it is then, so the segment lands exactly on the next key's value.
fn spring_progress(bounce: f32, fraction: f32) -> f32 {
    if fraction >= 1.0 {
        return 1.0;
    }
    if fraction <= 0.0 {
        return 0.0;
    }
    let damping_ratio = 1.0 - bounce.clamp(0.0, MAX_BOUNCE);
    let frequency = SPRING_SETTLE_LN / damping_ratio;
    let response = |time: f32| spring_response(damping_ratio, frequency, time);
    response(fraction) / response(1.0)
}

/// Where a spring of `damping_ratio` and natural `frequency` (radians per segment) is at `time` (0–1).
fn spring_response(damping_ratio: f32, frequency: f32, time: f32) -> f32 {
    let decay = (-damping_ratio * frequency * time).exp();
    if damping_ratio >= 1.0 {
        return 1.0 - decay * (1.0 + frequency * time);
    }
    let swing = frequency * (1.0 - damping_ratio * damping_ratio).sqrt();
    let phase = swing * time;
    1.0 - decay * (phase.cos() + damping_ratio * frequency / swing * phase.sin())
}
