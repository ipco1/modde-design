//! Media cache: decodes assets off the UI thread and hands out textures.
//!
//! OWNER: agent `media-image` (this file + image.rs). `video.rs` is owned by agent `media-video`.
//! The pub API below is the contract used by canvas.rs and import.rs.

pub mod video;

use eframe::egui;
use fc_core::MediaKind;
use std::path::PathBuf;

pub enum MediaFrame {
    /// Still decoding/probing. Draw a skeleton block.
    Loading,
    /// Current frame. `size` = natural pixel size (use it for aspect ratio).
    Ready { texture: egui::TextureId, size: egui::Vec2 },
    Failed(String),
}

pub struct MediaCache {
    pub assets_dir: PathBuf,
}

impl MediaCache {
    pub fn new(assets_dir: PathBuf) -> Self {
        MediaCache { assets_dir }
    }

    /// Current frame of an asset. GIFs and videos advance with time and request repaints themselves.
    /// `playing` only matters for videos (GIFs always animate, like Milanote).
    /// Call every frame for every visible media card.
    pub fn frame(&mut self, _ctx: &egui::Context, _asset: &str, _kind: MediaKind, _playing: bool) -> MediaFrame {
        MediaFrame::Loading
    }

    /// Natural pixel size once known (images: header probe; videos: first decoded frame).
    pub fn natural_size(&mut self, _asset: &str, _kind: MediaKind) -> Option<egui::Vec2> {
        None
    }

    /// Frees textures/decoders for assets not requested for ~10 s (call once per frame).
    pub fn end_frame(&mut self) {}
}
