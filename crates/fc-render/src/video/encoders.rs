//! Which ffmpeg encoders this computer has (spec MO22.4, "never a crash"): a build of ffmpeg without `libvpx-vp9`,
//! `prores_ks` or `libwebp_anim` can't write that format. The list is read once per process with
//! `ffmpeg -encoders`; a render checks its formats against it and reports a missing one as a warning on that file
//! instead of failing half way.

use fc_core::motion::output::{CompatibilityNote, ExportFormat, NoteTopic};
use std::collections::HashSet;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// The ffmpeg encoder `format` is written with; `None` for formats that are not ffmpeg's (PNG sequence, Lottie).
pub fn encoder_name(format: ExportFormat) -> Option<&'static str> {
    match format {
        ExportFormat::Mp4 => Some("libx264"),
        ExportFormat::Gif => Some("gif"),
        ExportFormat::WebM => Some("libvpx-vp9"),
        ExportFormat::Mov => Some("prores_ks"),
        ExportFormat::Apng => Some("apng"),
        ExportFormat::WebP => Some("libwebp_anim"),
        ExportFormat::PngSequence | ExportFormat::Lottie => None,
    }
}

/// The encoder names in an `ffmpeg -encoders` listing: each line is `<flags> <name> <description>`, after a header
/// that ends with a line of dashes.
pub fn parse_encoders(listing: &str) -> HashSet<String> {
    let after_header = listing.split_once("------").map_or(listing, |(_, rest)| rest);
    after_header.lines().filter_map(|line| line.split_whitespace().nth(1)).map(str::to_owned).collect()
}

/// What this computer's ffmpeg encodes with; `None` when ffmpeg couldn't be asked (then a render tries anyway and
/// says "is it installed?" if it can't start).
fn installed() -> Option<&'static HashSet<String>> {
    static ENCODERS: OnceLock<Option<HashSet<String>>> = OnceLock::new();
    ENCODERS
        .get_or_init(|| {
            let output = Command::new(fc_core::bundled::program("ffmpeg"))
                .args(["-hide_banner", "-encoders"])
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .ok()?;
            output.status.success().then(|| parse_encoders(&String::from_utf8_lossy(&output.stdout)))
        })
        .as_ref()
}

/// A note saying `format` can't be written here, or `None` when it can (or can't be told).
pub fn missing(format: ExportFormat) -> Option<CompatibilityNote> {
    let name = encoder_name(format)?;
    missing_in(format, name, installed())
}

fn missing_in(format: ExportFormat, name: &str, encoders: Option<&HashSet<String>>) -> Option<CompatibilityNote> {
    let encoders = encoders?;
    if encoders.contains(name) {
        return None;
    }
    let note = format!(
        "This computer's ffmpeg has no {name} encoder, so no {} file was written. Install a full ffmpeg build (one \
         with {name}) or pick another format.",
        format.short_label()
    );
    Some(CompatibilityNote::whole(NoteTopic::EncoderMissing, &note))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = "Encoders:\n V..... = video\n ------\n V....D libx264              libx264 H.264\n \
                           V....D gif                  GIF (Graphics Interchange Format)\n A....D aac AAC\n";

    #[test]
    fn the_listing_gives_every_encoder_name_after_the_header() {
        let names = parse_encoders(LISTING);
        assert!(names.contains("libx264") && names.contains("gif") && names.contains("aac"));
        assert!(!names.contains("V.....") && !names.contains("="), "{names:?}");
    }

    #[test]
    fn a_format_whose_encoder_is_not_listed_is_a_warning_and_one_that_is_listed_is_not() {
        let names = parse_encoders(LISTING);
        assert!(missing_in(ExportFormat::Mp4, "libx264", Some(&names)).is_none());
        let note = missing_in(ExportFormat::WebM, "libvpx-vp9", Some(&names)).expect("not in the listing");
        assert_eq!(note.topic, NoteTopic::EncoderMissing);
        assert!(note.note.contains("libvpx-vp9") && note.note.contains("WebM"));
        assert!(missing_in(ExportFormat::WebM, "libvpx-vp9", None).is_none(), "ffmpeg unreadable: try anyway");
    }

    #[test]
    fn every_ffmpeg_format_has_an_encoder_and_the_others_have_none() {
        for format in ExportFormat::ALL {
            let is_ffmpeg = !matches!(format, ExportFormat::PngSequence | ExportFormat::Lottie);
            assert_eq!(encoder_name(format).is_some(), is_ffmpeg, "{format:?}");
        }
    }
}
