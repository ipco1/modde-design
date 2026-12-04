//! The render log of a queue item (spec MO23.6.1): one block per render, with the dates, the settings used, what
//! each file got and every warning (compatibility notes, a missing encoder) or error. It is a text file in the
//! project's `.render-logs/` folder, written by [`super::render`] itself so the app's queue and the MCP tools log the
//! same way; it is outside the board (like the renders), so "Clear log" empties the history without touching undo.
//! A log that can't be written never fails a render.

use super::Written;
use fc_core::motion::output::{self, RenderItem};
use fc_core::motion::composition::Composition;
use std::path::{Path, PathBuf};

/// The folder of the logs, inside the project and outside `renders/`, so a folder of renders holds only renders.
const LOGS_DIR: &str = ".render-logs";
/// A log keeps about this much text; older blocks go first.
const MAX_LOG_BYTES: usize = 64 * 1024;

/// Where one item's render is logged and what to say about its settings.
#[derive(Clone, Debug)]
pub struct RenderLog {
    /// The project folder.
    pub root: PathBuf,
    pub item: u64,
    /// One line: format, size, fps, quality, range and codec settings.
    pub settings: String,
}

/// The log file of item `item`.
pub fn path(root: &Path, item: u64) -> PathBuf {
    root.join(LOGS_DIR).join(format!("item-{item}.log"))
}

/// The item's log, oldest render first; empty when it never rendered.
pub fn read(root: &Path, item: u64) -> String {
    std::fs::read_to_string(path(root, item)).unwrap_or_default()
}

/// Empties the item's log (the history of its finished renders).
pub fn clear(root: &Path, item: u64) -> Result<(), String> {
    match std::fs::remove_file(path(root, item)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("can't clear the log: {error}")),
    }
}

/// How `item` renders, in a line: modules, size, fps, quality, range, then the codec settings that aren't default.
pub fn settings_line(item: &RenderItem, composition: &Composition, range_label: &str) -> String {
    let formats: Vec<&str> = item.formats().iter().map(|format| format.short_label()).collect();
    let fps = item.fps.unwrap_or(composition.fps);
    let size = match item.fixed_size {
        Some(fixed) => format!("{}×{} ({})", fixed.width, fixed.height, fixed.mode.label().to_lowercase()),
        None => format!("{}×", item.scale),
    };
    let mut parts = vec![formats.join(" + "), size, format!("{fps} fps"), item.quality.label().to_owned(), range_label.to_owned()];
    let settings = &item.settings;
    if let Some(kbps) = settings.bitrate_kbps {
        parts.push(format!("{kbps} kbit/s"));
    }
    if let Some(every) = settings.keyframe_every {
        parts.push(format!("key frame every {every}"));
    }
    if let Some(colors) = settings.gif_colors {
        parts.push(format!("{colors} colours"));
    }
    if !settings.gif_dither.is_default() {
        parts.push(format!("{} dither", settings.gif_dither.label().to_lowercase()));
    }
    if let Some(loops) = settings.loops {
        parts.push(if loops == 0 { "loops forever".to_owned() } else { format!("plays {loops}×") });
    }
    if !settings.colour.is_default() {
        parts.push(settings.colour.label().to_owned());
    }
    if !settings.range.is_default() {
        parts.push(settings.range.label().to_owned());
    }
    if !settings.alpha {
        parts.push("no transparency".to_owned());
    }
    parts.join(" · ")
}

/// The block for one render: when it started and ended, the settings, then each file or the error.
pub fn entry(log: &RenderLog, started_unix: u64, ended_unix: u64, result: &Result<Vec<Written>, String>) -> String {
    let mut text = format!("[{} UTC] Render started\n  Settings: {}\n", output::civil_date_time(started_unix), log.settings);
    let seconds = ended_unix.saturating_sub(started_unix);
    let ended = output::civil_date_time(ended_unix);
    match result {
        Ok(files) => {
            text.push_str(&format!("[{ended} UTC] Done in {seconds} s\n"));
            for file in files {
                let name = file.path.display();
                if file.is_skipped && file.notes.is_empty() {
                    text.push_str(&format!("  Skipped {name}: the file exists and the rule keeps it\n"));
                } else if file.is_skipped {
                    text.push_str(&format!("  Not written: {name}\n"));
                } else {
                    text.push_str(&format!("  {name} · {} × {} · {} frames\n", file.width, file.height, file.frames));
                }
                for note in &file.notes {
                    text.push_str(&format!("  Warning: {}\n", note.note));
                }
            }
        }
        Err(error) if error == "stopped" => text.push_str(&format!("[{ended} UTC] Stopped; partial files were deleted\n")),
        Err(error) => text.push_str(&format!("[{ended} UTC] Failed: {}\n", error.trim())),
    }
    text.push('\n');
    text
}

/// Adds `block` to the item's log, dropping the oldest blocks past [`MAX_LOG_BYTES`].
pub fn append(log: &RenderLog, block: &str) {
    let file = path(&log.root, log.item);
    let Some(folder) = file.parent() else { return };
    if std::fs::create_dir_all(folder).is_err() {
        return;
    }
    let mut text = std::fs::read_to_string(&file).unwrap_or_default();
    text.push_str(block);
    if text.len() > MAX_LOG_BYTES {
        let cut = text.len() - MAX_LOG_BYTES;
        // Start at the next block, not in the middle of one (and on a character boundary).
        let from = text[cut..].find("\n\n").map_or(cut, |blank| cut + blank + 2);
        text = text[from..].to_owned();
    }
    // A log that can't be written only means "View log" shows less; the render itself went on.
    let _ = std::fs::write(&file, text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::motion::markers::RenderRange;
    use fc_core::motion::output::{CompatibilityNote, ExportFormat, NoteTopic};

    fn written(path: &str, is_skipped: bool, notes: Vec<CompatibilityNote>) -> Written {
        Written { format: ExportFormat::Mp4, path: path.into(), frames: 60, width: 1440, height: 1024, notes, is_skipped }
    }

    #[test]
    fn a_log_block_has_the_dates_the_settings_each_file_and_the_warnings() {
        let log = RenderLog { root: "/p".into(), item: 3, settings: "MP4 · 1× · 30 fps".into() };
        let note = CompatibilityNote::whole(NoteTopic::NoTransparency, "MP4 has no transparency.");
        let result = Ok(vec![written("/p/renders/a.mp4", false, vec![note]), written("/p/renders/b.webm", true, Vec::new())]);
        let text = entry(&log, 951_782_400, 951_782_405, &result);
        assert!(text.starts_with("[2000-02-29 00:00:00 UTC] Render started\n  Settings: MP4 · 1× · 30 fps\n"), "{text}");
        assert!(text.contains("[2000-02-29 00:00:05 UTC] Done in 5 s"), "{text}");
        assert!(text.contains("/p/renders/a.mp4 · 1440 × 1024 · 60 frames") && text.contains("Warning: MP4 has no transparency."));
        assert!(text.contains("Skipped /p/renders/b.webm"), "{text}");
        let failed = entry(&log, 0, 1, &Err("ffmpeg failed".into()));
        assert!(failed.contains("Failed: ffmpeg failed"));
        assert!(entry(&log, 0, 1, &Err("stopped".into())).contains("Stopped; partial files were deleted"));
    }

    #[test]
    fn the_log_is_a_file_that_grows_per_render_and_clears() {
        let root = std::env::temp_dir().join(format!("fc-render-log-{}", std::process::id()));
        let log = RenderLog { root: root.clone(), item: 9, settings: String::new() };
        assert_eq!(read(&root, 9), "");
        append(&log, "first\n\n");
        append(&log, "second\n\n");
        assert_eq!(read(&root, 9), "first\n\nsecond\n\n");
        clear(&root, 9).unwrap();
        assert_eq!(read(&root, 9), "");
        clear(&root, 9).unwrap();
        let big = format!("{}\n\n", "x".repeat(40 * 1024));
        append(&log, &big);
        append(&log, &big);
        assert!(read(&root, 9).len() <= MAX_LOG_BYTES, "old blocks go first");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_settings_line_names_what_the_item_changed() {
        let composition = Composition::new(1, "Card".into());
        let mut item = RenderItem::new(1, 1, ExportFormat::Gif, 2.0, RenderRange::Whole);
        item.extra_formats = vec![ExportFormat::Mp4];
        item.settings.gif_colors = Some(64);
        item.settings.alpha = false;
        let line = settings_line(&item, &composition, "Whole composition");
        assert!(line.starts_with("GIF + MP4 · 2× · 60 fps · Best quality · Whole composition"), "{line}");
        assert!(line.contains("64 colours") && line.contains("no transparency"), "{line}");
    }
}
