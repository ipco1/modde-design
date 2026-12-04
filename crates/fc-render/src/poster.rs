//! A frame of a video as a small JPEG: the poster a video card shows before it plays, and the picture an agent that
//! sees gets of a video (`board_render`, `image_view`). ffmpeg seeks to the moment, decodes one frame and scales it
//! to the size it will be seen at, so a 4K clip costs one frame at a few hundred pixels, never a full-size decode
//! in this process.
//!
//! The moment is the app's: a tenth of the way in (the card's poster), or the first frame when the length isn't
//! known. ffmpeg and ffprobe are the copies the release bundles, else the ones on `PATH`; they are optional, and
//! without them every function says to install FFmpeg. A video is outside data, so each run is time-limited and its
//! output capped (`poppler::run`).

use crate::poppler::{self, RunError, operand};
use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

/// Longest ffmpeg or ffprobe may run on one frame before it is stopped.
// ponytail: 20 s. A frame near the start of a local file takes well under a second; this only stops a hung or
// hostile file, and a card that times out is drawn without its poster.
const RUN_TIMEOUT: Duration = Duration::from_secs(20);
/// Most bytes one JPEG frame may be (a frame scaled to 4096 px is under 2 MB).
const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
/// Most bytes ffprobe may print for a duration.
const MAX_PROBE_BYTES: usize = 4 * 1024;
/// Where the poster is, as a share of the video's length.
const POSTER_SHARE: f64 = 0.1;
/// JPEG quality ffmpeg writes at (2 best to 31 worst): 3 is about quality 90.
const JPEG_QUALITY: &str = "3";

/// The frame at `at_ms` (the poster moment when `None`) of the video at `path`, scaled down to fit `side` pixels
/// (never up) and encoded as a JPEG. Blocking: runs on a worker.
pub fn video_frame(path: &Path, at_ms: Option<u64>, side: u32) -> Result<Vec<u8>, String> {
    let moment = match at_ms {
        Some(at_ms) => at_ms as f64 / 1000.0,
        None => duration_seconds(path).map_or(0.0, |length| length * POSTER_SHARE),
    };
    match frame_at(path, moment, side) {
        Ok(frame) => Ok(frame),
        // A file with a wrong length or no index can't seek there; its first frame is a fine poster.
        Err(_) if moment > 0.0 && at_ms.is_none() => frame_at(path, 0.0, side),
        Err(error) => Err(error),
    }
}

/// How long the video is, in seconds, when ffprobe can say.
fn duration_seconds(path: &Path) -> Option<f64> {
    let args: Vec<OsString> = vec![
        "-v".into(),
        "error".into(),
        "-show_entries".into(),
        "format=duration".into(),
        "-of".into(),
        "csv=p=0".into(),
        operand(path),
    ];
    let run = poppler::run(
        fc_core::bundled::program("ffprobe"),
        &args,
        MAX_PROBE_BYTES,
        RUN_TIMEOUT,
    )
    .ok()?;
    let length: f64 = String::from_utf8_lossy(&run.stdout).trim().parse().ok()?;
    (length.is_finite() && length > 0.0).then_some(length)
}

fn frame_at(path: &Path, seconds: f64, side: u32) -> Result<Vec<u8>, String> {
    let side = side.max(1);
    // `min` keeps a small video at its own size; the quotes keep the comma out of the filter graph's syntax.
    let scale = format!("scale='min({side},iw)':'min({side},ih)':force_original_aspect_ratio=decrease");
    let args: Vec<OsString> = vec![
        "-v".into(),
        "error".into(),
        "-nostdin".into(),
        "-ss".into(),
        format!("{seconds:.3}").into(),
        "-i".into(),
        operand(path),
        "-an".into(),
        "-sn".into(),
        "-dn".into(),
        "-frames:v".into(),
        "1".into(),
        "-vf".into(),
        scale.into(),
        "-c:v".into(),
        "mjpeg".into(),
        "-q:v".into(),
        JPEG_QUALITY.into(),
        "-f".into(),
        "image2pipe".into(),
        "-".into(),
    ];
    let run = poppler::run(fc_core::bundled::program("ffmpeg"), &args, MAX_FRAME_BYTES, RUN_TIMEOUT)
        .map_err(|error| explain(&error))?;
    if run.stdout.is_empty() {
        return Err(format!(
            "no frame at {seconds:.1} s (a damaged video, or the time is past its end)"
        ));
    }
    Ok(run.stdout)
}

fn explain(error: &RunError) -> String {
    match error {
        RunError::Start(error) => format!("can't run ffmpeg (install FFmpeg to see video frames): {error}"),
        RunError::TimedOut => "ffmpeg took too long and was stopped (a damaged or huge video?)".to_owned(),
        RunError::Io(error) => format!("ffmpeg: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    /// A tiny test clip of `seconds` seconds, or `None` (the test is skipped) when ffmpeg isn't installed.
    fn clip(folder: &Path, seconds: u32) -> Option<std::path::PathBuf> {
        let path = folder.join("clip.mp4");
        let made = Command::new(fc_core::bundled::program("ffmpeg"))
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(format!("testsrc=size=320x180:rate=10:duration={seconds}"))
            .args(["-pix_fmt", "yuv420p"])
            .arg(&path)
            .stdin(Stdio::null())
            .status()
            .ok()?;
        made.success().then_some(path)
    }

    #[test]
    fn a_video_frame_is_a_jpeg_scaled_down_to_the_side_asked() {
        let folder = tempfile::tempdir().unwrap();
        let Some(path) = clip(folder.path(), 2) else { return };
        let small = video_frame(&path, None, 160).unwrap();
        assert_eq!(&small[..2], &[0xFF, 0xD8], "a JPEG starts with its marker");
        let big = video_frame(&path, Some(500), 4096).unwrap();
        assert!(
            big.len() > small.len(),
            "a clip is not scaled up past its own size, but 160 px is smaller"
        );
    }

    #[test]
    fn a_time_past_the_end_is_an_error_and_a_missing_file_is_one_too() {
        let folder = tempfile::tempdir().unwrap();
        let Some(path) = clip(folder.path(), 1) else { return };
        assert!(video_frame(&path, Some(600_000), 160).is_err());
        assert!(video_frame(&folder.path().join("gone.mp4"), None, 160).is_err());
    }
}
