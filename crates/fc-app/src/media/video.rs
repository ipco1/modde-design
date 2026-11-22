//! Video playback by streaming raw RGBA frames out of an `ffmpeg` child process.
//! No audio (mood boards play muted, like Milanote/Storyflow). Needs `ffmpeg`/`ffprobe` on PATH;
//! when missing, `VideoPlayer::open` returns an error and the card shows a poster placeholder.
//!
//! OWNER: agent `media-video`. Signatures are the contract; bodies are stubs.

use eframe::egui;
use std::path::Path;

pub struct VideoInfo {
    pub width: u32,
    pub height: u32,
    pub duration_s: f32,
    pub fps: f32,
}

pub struct VideoPlayer {
    _private: (),
}

impl VideoPlayer {
    /// Probes the file (ffprobe) and starts a decoder thread that scales frames to fit `max_side` px.
    pub fn open(_path: &Path, _max_side: u32) -> Result<Self, String> {
        Err("video playback not implemented yet".into())
    }

    pub fn info(&self) -> &VideoInfo {
        unimplemented!("media-video")
    }

    /// Latest decoded frame if a new one is due (respects fps and pause). Loops at the end.
    pub fn poll(&mut self) -> Option<egui::ColorImage> {
        None
    }

    pub fn set_playing(&mut self, _playing: bool) {}

    pub fn is_playing(&self) -> bool {
        false
    }

    /// Time until the next frame is due, for `ctx.request_repaint_after`.
    pub fn next_frame_in(&self) -> Option<std::time::Duration> {
        None
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {}
}

/// Grabs one still (at ~10% of the duration) as a poster, scaled to fit `max_side`. Blocking: call off the UI thread.
pub fn poster(_path: &Path, _max_side: u32) -> Result<egui::ColorImage, String> {
    Err("not implemented".into())
}
