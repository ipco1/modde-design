//! Conversions of a [`Color16`] into the colour models a swatch can show (DR5.11): RGB, HSL, CMYK, and OKLab
//! for perceptual distances (automatic names, palette extraction).
//!
//! Every conversion reads the 16-bit channels, so values stay as precise as they are stored.

use super::Color16;
use crate::model::Rgba;

/// Hue in degrees (0–360), saturation and lightness in percent (0–100).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsl {
    pub hue: f32,
    pub saturation: f32,
    pub lightness: f32,
}

/// Cyan, magenta, yellow and key (black), each in percent (0–100). A naive conversion without a print profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cmyk {
    pub cyan: f32,
    pub magenta: f32,
    pub yellow: f32,
    pub key: f32,
}

/// A colour in OKLab: `l` lightness 0–1, `a` and `b` the green–red and blue–yellow axes (about −0.4 to 0.4).
/// Euclidean distances in OKLab follow how different two colours look.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

impl Oklab {
    /// Squared perceptual distance to `other`.
    pub fn distance_squared(self, other: Oklab) -> f32 {
        let dl = self.l - other.l;
        let da = self.a - other.a;
        let db = self.b - other.b;
        dl * dl + da * da + db * db
    }
}

impl Color16 {
    /// Red, green and blue as sRGB-encoded values in 0–1.
    pub fn to_unit_rgb(self) -> [f32; 3] {
        let unit = |v: u16| f32::from(v) / f32::from(u16::MAX);
        [unit(self.r), unit(self.g), unit(self.b)]
    }

    /// Alpha in 0–1.
    pub fn alpha(self) -> f32 {
        f32::from(self.a) / f32::from(u16::MAX)
    }

    pub fn to_hsl(self) -> Hsl {
        let [r, g, b] = self.to_unit_rgb();
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let lightness = (max + min) * 0.5;
        let chroma = max - min;
        if chroma <= f32::EPSILON {
            return Hsl { hue: 0.0, saturation: 0.0, lightness: lightness * 100.0 };
        }
        let saturation = chroma / (1.0 - (2.0 * lightness - 1.0).abs());
        let hue_sector = if max == r {
            ((g - b) / chroma).rem_euclid(6.0)
        } else if max == g {
            (b - r) / chroma + 2.0
        } else {
            (r - g) / chroma + 4.0
        };
        Hsl { hue: hue_sector * 60.0, saturation: saturation * 100.0, lightness: lightness * 100.0 }
    }

    pub fn to_cmyk(self) -> Cmyk {
        let [r, g, b] = self.to_unit_rgb();
        let key = 1.0 - r.max(g).max(b);
        if key >= 1.0 - f32::EPSILON {
            return Cmyk { cyan: 0.0, magenta: 0.0, yellow: 0.0, key: 100.0 };
        }
        let ink = |channel: f32| (1.0 - channel - key) / (1.0 - key) * 100.0;
        Cmyk { cyan: ink(r), magenta: ink(g), yellow: ink(b), key: key * 100.0 }
    }

    pub fn to_oklab(self) -> Oklab {
        let [r, g, b] = self.to_unit_rgb();
        linear_to_oklab([to_linear(r), to_linear(g), to_linear(b)])
    }
}

/// OKLab of an 8-bit colour (alpha ignored).
pub fn rgba_to_oklab(color: Rgba) -> Oklab {
    Color16::from(color).to_oklab()
}

/// The 8-bit sRGB colour of an OKLab value, clamped into the sRGB gamut. Opaque.
pub fn oklab_to_rgba(lab: Oklab) -> Rgba {
    let [r, g, b] = oklab_to_linear(lab);
    let encode = |linear: f32| (to_srgb(linear.clamp(0.0, 1.0)) * 255.0).round() as u8;
    Rgba([encode(r), encode(g), encode(b), u8::MAX])
}

/// sRGB transfer function, encoded → linear light.
fn to_linear(encoded: f32) -> f32 {
    if encoded <= 0.04045 { encoded / 12.92 } else { ((encoded + 0.055) / 1.055).powf(2.4) }
}

/// sRGB transfer function, linear light → encoded.
fn to_srgb(linear: f32) -> f32 {
    if linear <= 0.003_130_8 { linear * 12.92 } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 }
}

/// Björn Ottosson's OKLab matrices (https://bottosson.github.io/posts/oklab/).
fn linear_to_oklab([r, g, b]: [f32; 3]) -> Oklab {
    let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
    Oklab {
        l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    }
}

fn oklab_to_linear(lab: Oklab) -> [f32; 3] {
    let l = lab.l + 0.396_337_78 * lab.a + 0.215_803_76 * lab.b;
    let m = lab.l - 0.105_561_346 * lab.a - 0.063_854_17 * lab.b;
    let s = lab.l - 0.089_484_18 * lab.a - 1.291_485_5 * lab.b;
    let (l, m, s) = (l * l * l, m * m * m, s * s * s);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(hex: &str) -> Color16 {
        Color16::from_hex(hex).unwrap()
    }

    #[test]
    fn hsl_matches_the_css_values_of_known_colours() {
        let blue = color("#2563EB").to_hsl();
        assert_eq!((blue.hue.round(), blue.saturation.round(), blue.lightness.round()), (221.0, 83.0, 53.0));
        let grey = color("#808080").to_hsl();
        assert_eq!((grey.hue, grey.saturation, grey.lightness.round()), (0.0, 0.0, 50.0));
        let red = color("#FF0000").to_hsl();
        assert_eq!((red.hue, red.saturation, red.lightness), (0.0, 100.0, 50.0));
    }

    #[test]
    fn cmyk_of_black_is_all_key_and_of_a_primary_is_two_inks() {
        assert_eq!(color("#000000").to_cmyk(), Cmyk { cyan: 0.0, magenta: 0.0, yellow: 0.0, key: 100.0 });
        let red = color("#FF0000").to_cmyk();
        assert_eq!((red.cyan, red.magenta, red.yellow, red.key), (0.0, 100.0, 100.0, 0.0));
    }

    #[test]
    fn oklab_round_trips_8_bit_colours() {
        for hex in ["#2563EB", "#000000", "#FFFFFF", "#7C3AED", "#16A34A", "#E4E4E7"] {
            let rgba = Rgba::from(color(hex));
            assert_eq!(oklab_to_rgba(rgba_to_oklab(rgba)), rgba, "{hex}");
        }
        let white = color("#FFFFFF").to_oklab();
        assert!((white.l - 1.0).abs() < 1e-3 && white.a.abs() < 1e-3 && white.b.abs() < 1e-3);
    }
}
