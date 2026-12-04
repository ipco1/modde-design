//! Colour for video files (spec MO22.5): the tags ffmpeg writes (primaries, transfer, matrix, range) and, for
//! Display P3, the pixels converted from sRGB so the colours look the same on a P3 screen.
//!
//! Motion draws in sRGB. Rec. 709 shares sRGB's primaries, so its pixels stay and only the tags change. Display
//! P3 has wider primaries: its pixels are the sRGB colours re-expressed in P3 (a matrix in linear light), which
//! brings every value a little toward grey. Only MP4, WebM and MOV carry a colour tag; other formats stay sRGB.

use fc_core::motion::output::{ColourRange, ColourSpace, EncodeSettings};
use std::sync::OnceLock;

/// sRGB to Display P3, both D65, in linear light.
const SRGB_TO_P3: [[f32; 3]; 3] =
    [[0.822_462, 0.177_538, 0.0], [0.033_194, 0.966_806, 0.0], [0.017_083, 0.072_397, 0.910_520]];
/// Steps of the linear-light to sRGB table (a finer table than 256 keeps the dark end from banding).
const ENCODE_STEPS: usize = 16_384;

/// The ffmpeg arguments that tag a video as `settings` says: range, matrix, primaries and transfer.
pub fn tag_args(settings: &EncodeSettings) -> Vec<String> {
    let (primaries, transfer) = match settings.colour {
        ColourSpace::Srgb => ("bt709", "iec61966-2-1"),
        ColourSpace::DisplayP3 => ("smpte432", "iec61966-2-1"),
        ColourSpace::Rec709 => ("bt709", "bt709"),
    };
    let range = range_name(settings.range);
    ["-color_range", range, "-colorspace", "bt709", "-color_primaries", primaries, "-color_trc", transfer]
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// The scale filter that turns the RGBA frames into `pix_fmt` with the BT.709 matrix and the range, so the colours
/// match the tags (ffmpeg's default matrix is BT.601).
pub fn convert_filter(settings: &EncodeSettings, pix_fmt: &str) -> String {
    let out = match settings.range {
        ColourRange::Limited => "tv",
        ColourRange::Full => "pc",
    };
    format!("scale=out_color_matrix=bt709:out_range={out},format={pix_fmt}")
}

fn range_name(range: ColourRange) -> &'static str {
    match range {
        ColourRange::Limited => "tv",
        ColourRange::Full => "pc",
    }
}

fn decode_table() -> &'static [f32; 256] {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0.0; 256];
        for (code, value) in table.iter_mut().enumerate() {
            let encoded = code as f32 / 255.0;
            *value = if encoded <= 0.04045 { encoded / 12.92 } else { ((encoded + 0.055) / 1.055).powf(2.4) };
        }
        table
    })
}

fn encode_table() -> &'static [u8] {
    static TABLE: OnceLock<Vec<u8>> = OnceLock::new();
    TABLE.get_or_init(|| {
        (0..=ENCODE_STEPS)
            .map(|step| {
                let linear = step as f32 / ENCODE_STEPS as f32;
                let encoded = if linear <= 0.003_130_8 { linear * 12.92 } else { 1.055 * linear.powf(1.0 / 2.4) - 0.055 };
                (encoded * 255.0).round().clamp(0.0, 255.0) as u8
            })
            .collect()
    })
}

/// Re-expresses straight RGBA pixels (sRGB) in Display P3, in place. Alpha stays.
pub fn srgb_to_display_p3(rgba: &mut [u8]) {
    let (decode, encode) = (decode_table(), encode_table());
    let top = ENCODE_STEPS as f32;
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let linear = [decode[pixel[0] as usize], decode[pixel[1] as usize], decode[pixel[2] as usize]];
        for (channel, row) in SRGB_TO_P3.iter().enumerate() {
            let value = row[0] * linear[0] + row[1] * linear[1] + row[2] * linear[2];
            pixel[channel] = encode[(value.clamp(0.0, 1.0) * top).round() as usize];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn white_black_and_greys_do_not_move_and_saturated_colours_lose_a_little_saturation() {
        let mut pixels = vec![255, 255, 255, 255, 0, 0, 0, 255, 128, 128, 128, 77, 255, 0, 0, 255];
        srgb_to_display_p3(&mut pixels);
        assert_eq!(&pixels[..4], &[255, 255, 255, 255]);
        assert_eq!(&pixels[4..8], &[0, 0, 0, 255]);
        for channel in &pixels[8..11] {
            assert!((i32::from(*channel) - 128).abs() <= 1, "grey stays grey: {channel}");
        }
        assert_eq!(pixels[11], 77, "alpha stays");
        // sRGB red is (234, 51, 35) in Display P3.
        let red = &pixels[12..15];
        assert!((i32::from(red[0]) - 234).abs() <= 2 && (i32::from(red[1]) - 51).abs() <= 2 && (i32::from(red[2]) - 35).abs() <= 2, "{red:?}");
    }

    #[test]
    fn tags_and_the_scale_filter_follow_the_settings() {
        let mut settings = EncodeSettings::default();
        assert_eq!(tag_args(&settings).join(" "), "-color_range tv -colorspace bt709 -color_primaries bt709 -color_trc iec61966-2-1");
        settings.colour = ColourSpace::DisplayP3;
        settings.range = ColourRange::Full;
        assert!(tag_args(&settings).join(" ").contains("-color_range pc") && tag_args(&settings).contains(&"smpte432".to_owned()));
        assert_eq!(convert_filter(&settings, "yuv420p"), "scale=out_color_matrix=bt709:out_range=pc,format=yuv420p");
        settings.colour = ColourSpace::Rec709;
        assert!(tag_args(&settings).join(" ").ends_with("-color_trc bt709"));
    }
}
