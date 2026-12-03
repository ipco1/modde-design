//! Motion blur (spec MO18, MO8.3.2), After Effects' way: a layer with its blur switch on is drawn as the average of
//! several instants inside the camera's shutter, so what moves fast smears along its path and what stands still
//! stays sharp. The composition's own switch turns it on or off for every layer at once (previews and renders).
//!
//! Only the settings are shared data; the sampling is pure. [`MotionBlur::offsets_ms`] says which instants around a
//! frame are drawn, `PosedBoard::blur_samples` (`pose_cache.rs`) poses the blurred layers at them and merges the
//! instants that look the same, and `fc_render::blur` averages the pictures.
//!
//! **Shutter.** `shutter_angle` is the share of a frame the shutter stays open (360° is the whole frame, 180° half
//! of it, After Effects' default) and `shutter_phase` where it opens, in degrees of a frame counted from the frame's
//! own instant. The default phase of -90° centres a 180° shutter on the frame, so a blurred frame stays in step
//! with the sharp one.

use super::composition::Composition;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The shutter After Effects starts with.
pub const DEFAULT_SHUTTER_ANGLE: f32 = 180.0;
/// Widest shutter: two frames' worth (After Effects' limit).
pub const MAX_SHUTTER_ANGLE: f32 = 720.0;
/// Centres a 180° shutter on the frame.
pub const DEFAULT_SHUTTER_PHASE: f32 = -90.0;
pub const MIN_SHUTTER_PHASE: f32 = -360.0;
pub const MAX_SHUTTER_PHASE: f32 = 360.0;
/// Instants drawn per blurred frame in a render (After Effects' default).
pub const DEFAULT_SAMPLES: u32 = 16;
pub const MIN_SAMPLES: u32 = 2;
/// Most instants per frame: each one is a whole picture drawn, so 64 already makes a render 64 times slower
/// where something moves fast, and the sum of their pixels must fit 16 bits (64 × 255).
pub const MAX_SAMPLES: u32 = 64;
/// Instants the viewer's preview draws per frame ("the preview can use fewer samples than the render", MO18.2).
pub const PREVIEW_SAMPLES: u32 = 6;

/// A composition's motion blur settings (MO18). The layers' own switches are `TimeLayer::has_motion_blur`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MotionBlur {
    /// The composition's switch: off, no layer is blurred whatever its own switch says.
    #[serde(default)]
    pub is_on: bool,
    /// Degrees, 0–720; 0 draws every frame sharp.
    #[serde(default = "default_shutter_angle")]
    pub shutter_angle: f32,
    /// Degrees from the frame's instant to where the shutter opens, -360 to 360.
    #[serde(default = "default_shutter_phase")]
    pub shutter_phase: f32,
    /// Instants drawn per frame in a render, 2–64.
    #[serde(default = "default_samples")]
    pub samples: u32,
}

fn default_shutter_angle() -> f32 {
    DEFAULT_SHUTTER_ANGLE
}

fn default_shutter_phase() -> f32 {
    DEFAULT_SHUTTER_PHASE
}

fn default_samples() -> u32 {
    DEFAULT_SAMPLES
}

impl Default for MotionBlur {
    fn default() -> Self {
        MotionBlur {
            is_on: false,
            shutter_angle: DEFAULT_SHUTTER_ANGLE,
            shutter_phase: DEFAULT_SHUTTER_PHASE,
            samples: DEFAULT_SAMPLES,
        }
    }
}

impl MotionBlur {
    pub fn is_default(&self) -> bool {
        *self == MotionBlur::default()
    }

    /// The instants one frame at `frame_ms` long is drawn at, relative to the frame's own, `count` of them evenly
    /// spread over the open shutter (each one stands for its slice's middle). A closed shutter (angle 0) is the
    /// frame itself.
    pub fn offsets_ms(&self, frame_ms: f32, count: u32) -> Vec<f32> {
        if self.shutter_angle <= 0.0 {
            return vec![0.0];
        }
        let count = count.clamp(1, MAX_SAMPLES);
        let opens_ms = self.shutter_phase / 360.0 * frame_ms;
        let open_for_ms = self.shutter_angle / 360.0 * frame_ms;
        (0..count).map(|index| opens_ms + open_for_ms * (index as f32 + 0.5) / count as f32).collect()
    }
}

impl Composition {
    /// Whether a frame of this composition is drawn blurred: its switch is on (`is_enabled` overrides it, a render
    /// queue item's own choice), the shutter is open and a layer has its switch on. `with_instances` first, if the
    /// layers of the animated components inside count.
    pub fn is_blurred(&self, is_enabled: Option<bool>) -> bool {
        let is_on = is_enabled.unwrap_or(self.motion_blur.is_on);
        is_on && self.motion_blur.shutter_angle > 0.0 && self.layers.iter().any(|layer| layer.has_motion_blur)
    }
}

/// `angle` if a shutter can have it.
pub fn check_shutter_angle(angle: f32) -> Result<f32, String> {
    if !angle.is_finite() || !(0.0..=MAX_SHUTTER_ANGLE).contains(&angle) {
        return Err(format!("the shutter angle goes from 0 to {MAX_SHUTTER_ANGLE} degrees, not {angle}"));
    }
    Ok(angle)
}

/// `phase` if a shutter can have it.
pub fn check_shutter_phase(phase: f32) -> Result<f32, String> {
    if !phase.is_finite() || !(MIN_SHUTTER_PHASE..=MAX_SHUTTER_PHASE).contains(&phase) {
        let range = format!("{MIN_SHUTTER_PHASE} to {MAX_SHUTTER_PHASE}");
        return Err(format!("the shutter phase goes from {range} degrees, not {phase}"));
    }
    Ok(phase)
}

/// `samples` if a render can draw that many instants per frame.
pub fn check_samples(samples: u32) -> Result<u32, String> {
    if !(MIN_SAMPLES..=MAX_SAMPLES).contains(&samples) {
        return Err(format!("motion blur draws {MIN_SAMPLES} to {MAX_SAMPLES} samples per frame, not {samples}"));
    }
    Ok(samples)
}

/// One instant of a blurred frame, and how many of the asked instants looked the same (so it counts that many
/// times in the average).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlurSample {
    /// Relative to the frame's instant.
    pub offset_ms: f32,
    pub weight: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_shutter_is_centred_on_the_frame_and_half_a_frame_wide() {
        let offsets = MotionBlur::default().offsets_ms(20.0, 4);
        let expected = [-3.75, -1.25, 1.25, 3.75];
        assert_eq!(offsets.len(), 4);
        for (offset, expected) in offsets.iter().zip(expected) {
            assert!((offset - expected).abs() < 1e-4, "{offsets:?}");
        }
        let middle: f32 = offsets.iter().sum::<f32>() / offsets.len() as f32;
        assert!(middle.abs() < 1e-4, "centred, not {middle}");
    }

    #[test]
    fn a_closed_shutter_is_the_frame_itself() {
        let closed = MotionBlur { shutter_angle: 0.0, ..MotionBlur::default() };
        assert_eq!(closed.offsets_ms(16.0, 16), vec![0.0]);
    }

    #[test]
    fn the_phase_moves_where_the_shutter_opens() {
        let from_the_frame = MotionBlur { shutter_phase: 0.0, shutter_angle: 360.0, ..MotionBlur::default() };
        let offsets = from_the_frame.offsets_ms(10.0, 2);
        assert!((offsets[0] - 2.5).abs() < 1e-4 && (offsets[1] - 7.5).abs() < 1e-4, "{offsets:?}");
    }

    #[test]
    fn settings_outside_their_range_are_refused() {
        assert!(check_shutter_angle(721.0).is_err() && check_shutter_angle(f32::NAN).is_err());
        assert!(check_shutter_angle(0.0).is_ok() && check_shutter_angle(720.0).is_ok());
        assert!(check_shutter_phase(-361.0).is_err() && check_shutter_phase(360.0).is_ok());
        assert!(check_samples(1).is_err() && check_samples(65).is_err() && check_samples(64).is_ok());
    }
}
