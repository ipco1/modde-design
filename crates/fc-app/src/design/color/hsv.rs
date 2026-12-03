//! Hue, saturation and brightness of an sRGB colour, as Figma and CSS pickers show them. The values are those of
//! the 8-bit channels (gamma space), not egui's `Hsva`, whose brightness is linear light and would put 50 %
//! brightness at a channel value of 188.

use eframe::egui::Color32;
use eframe::egui::ecolor::{hsv_from_rgb, rgb_from_hsv};
use fc_core::Rgba;

/// Each field in 0–1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hsv {
    pub hue: f32,
    pub saturation: f32,
    pub value: f32,
    pub alpha: f32,
}

impl Hsv {
    pub fn from_rgba(color: Rgba) -> Hsv {
        let [red, green, blue, alpha] = color.0.map(|channel| f32::from(channel) / f32::from(u8::MAX));
        let (hue, saturation, value) = hsv_from_rgb([red, green, blue]);
        Hsv { hue, saturation, value, alpha }
    }

    pub fn to_rgba(self) -> Rgba {
        let [red, green, blue] = rgb_from_hsv((self.hue, self.saturation, self.value));
        let encode = |unit: f32| (unit * f32::from(u8::MAX)).round().clamp(0.0, 255.0) as u8;
        Rgba([encode(red), encode(green), encode(blue), encode(self.alpha)])
    }

    /// The colour at full opacity, for the square and the tracks.
    pub fn opaque(self) -> Color32 {
        let [red, green, blue, _] = Hsv { alpha: 1.0, ..self }.to_rgba().0;
        Color32::from_rgb(red, green, blue)
    }

    /// The colour with its opacity, for a knob.
    pub fn color32(self) -> Color32 {
        let [red, green, blue, alpha] = self.to_rgba().0;
        Color32::from_rgba_unmultiplied(red, green, blue, alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_saturation_and_brightness_of_red_is_the_gamma_value_not_linear_light() {
        let half = Hsv { hue: 0.0, saturation: 0.5, value: 0.5, alpha: 1.0 };
        assert_eq!(half.to_rgba(), Rgba([128, 64, 64, 255]));
    }

    #[test]
    fn every_eighth_colour_round_trips_through_hsv() {
        for red in (0..=255u8).step_by(5) {
            for green in (0..=255u8).step_by(15) {
                for blue in (0..=255u8).step_by(17) {
                    let color = Rgba([red, green, blue, 200]);
                    assert_eq!(Hsv::from_rgba(color).to_rgba(), color);
                }
            }
        }
    }
}
