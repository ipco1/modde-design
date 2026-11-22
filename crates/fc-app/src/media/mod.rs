//! Media cache: decodes assets off the UI thread and hands out textures.
//!
//! OWNER: agent `media-image` (this file + still.rs). `video.rs` is owned by agent `media-video`.
//! The pub API below is the contract used by canvas.rs and import.rs.
//!
//! Decoding, GIF frames, video posters and `VideoPlayer::open` (ffprobe) run on a small
//! worker pool. Results come back over a channel that `frame()` drains and uploads as textures.

mod still;
pub mod video;

use eframe::egui;
use fc_core::MediaKind;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use video::VideoPlayer;

/// Worker threads for decoding.
const WORKERS: usize = 4;
/// Entries not requested for this long are evicted.
const EVICT_AFTER: Duration = Duration::from_secs(10);
/// Longest side of video posters and playback frames.
// ponytail: 1024 px is a guess; enough for a large card on a HiDPI screen.
const VIDEO_MAX_SIDE: u32 = 1024;
/// Posters are stills shown on every video card, so they stay small.
// ponytail: 512 px keeps 50 posters ~60 MB of VRAM; zoomed-in paused videos look a bit soft.
const POSTER_SIDE: u32 = 512;
/// At most this many videos decode at once (each is an ffmpeg process + a texture upload per frame).
/// The hovered card always plays on top of this. Others keep their last frame / poster.
// ponytail: 6 keeps a laptop smooth with 1080p sources; raise if machines are faster.
const MAX_PLAYING: usize = 6;
/// Smallest decode size; playback is decoded near the size the card covers on screen.
const VIDEO_MIN_SIDE: u32 = 128;
/// Repaint interval for a playing video whose player gives no hint.
// ponytail: guess, ~30 fps.
const VIDEO_FALLBACK_TICK: Duration = Duration::from_millis(33);

pub enum MediaFrame {
    /// Still decoding/probing. Draw a skeleton block.
    Loading,
    /// Current frame. `size` = natural pixel size (use it for aspect ratio).
    Ready { texture: egui::TextureId, size: egui::Vec2 },
    // ponytail: the message isn't shown yet; surface it in a card tooltip.
    Failed(#[allow(dead_code)] String),
}

pub struct MediaCache {
    pub assets_dir: PathBuf,
    entries: HashMap<String, Entry>,
    jobs: Sender<Job>,
    results_tx: Sender<Done>,
    results: Receiver<Done>,
    /// Stored on the first `frame()` call so workers can wake the UI and `natural_size` can drain.
    ctx: Option<egui::Context>,
    frame_no: u64,
    next_gen: u64,
    /// Videos granted playback this frame (see MAX_PLAYING).
    playing_now: usize,
}

/// What a texture slot holds.
enum Slot<T> {
    Empty,
    Pending,
    Ready(T),
    Failed(String),
}

impl<T> Slot<T> {
    fn is_empty(&self) -> bool {
        matches!(self, Slot::Empty)
    }
}

struct Gif {
    frames: Vec<egui::TextureHandle>,
    delays_ms: Vec<u32>,
}

enum Player {
    None,
    Opening,
    Open(Box<VideoPlayer>),
    Failed(String),
}

enum Content {
    Image(Slot<egui::TextureHandle>),
    Gif(Slot<Gif>),
    Video {
        poster: Slot<egui::TextureHandle>,
        player: Player,
        /// One texture reused for every playback frame (kept when paused, so the card shows its last frame).
        live: Option<egui::TextureHandle>,
        last_played: Instant,
        /// Longest side the current/opening player decodes at.
        side: u32,
    },
}

struct Entry {
    /// Matches job results to this entry (an evicted and re-created entry gets a new one).
    generation: u64,
    kind: MediaKind,
    size: Option<egui::Vec2>,
    /// Header probe already queued (images/GIFs).
    probing: bool,
    content: Content,
    last_used: Instant,
    used_frame: u64,
}

enum JobKind {
    Probe,
    Image,
    Gif,
    Poster,
    /// Open a player decoding at this longest side.
    OpenVideo(u32),
}

enum Job {
    Work { asset: String, generation: u64, path: PathBuf, kind: JobKind, ctx: Option<egui::Context>, reply: Sender<Done> },
    /// Drops something whose destructor may block (a video player killing its child process).
    Drop(#[allow(dead_code)] Box<dyn Send>),
}

struct Done {
    asset: String,
    generation: u64,
    result: Outcome,
}

enum Outcome {
    Probe(Result<[u32; 2], String>),
    Image(Result<(egui::ColorImage, [u32; 2]), String>),
    Gif(Result<still::GifFrames, String>),
    Poster(Result<egui::ColorImage, String>),
    OpenVideo(Result<VideoPlayer, String>),
}

fn spawn_workers(n: usize) -> Sender<Job> {
    let (tx, rx) = mpsc::channel::<Job>();
    let rx = Arc::new(Mutex::new(rx));
    for i in 0..n {
        let rx = Arc::clone(&rx);
        let spawned = std::thread::Builder::new().name(format!("fc-media-{i}")).spawn(move || loop {
            let job = match rx.lock() {
                Ok(guard) => guard.recv(),
                Err(_) => return,
            };
            let Ok(job) = job else { return };
            run_job(job);
        });
        if let Err(e) = spawned {
            eprintln!("media: could not spawn worker: {e}");
        }
    }
    tx
}

fn run_job(job: Job) {
    let Job::Work { asset, generation, path, kind, ctx, reply } = job else {
        return; // Job::Drop: dropping it here is the work.
    };
    let result = match kind {
        JobKind::Probe => Outcome::Probe(still::probe_size(&path)),
        JobKind::Image => Outcome::Image(still::decode_image(&path)),
        JobKind::Gif => Outcome::Gif(still::decode_gif(&path)),
        JobKind::Poster => Outcome::Poster(video::poster(&path, POSTER_SIDE)),
        JobKind::OpenVideo(side) => Outcome::OpenVideo(VideoPlayer::open(&path, side)),
    };
    if reply.send(Done { asset, generation, result }).is_ok()
        && let Some(ctx) = ctx
    {
        ctx.request_repaint();
    }
}

/// Decode size bucket for a card covering `display_px` physical pixels.
fn video_side(display_px: f32) -> u32 {
    let mut side = VIDEO_MIN_SIDE;
    while (side as f32) < display_px && side < VIDEO_MAX_SIDE {
        side *= 2;
    }
    side
}

fn vec2(s: [u32; 2]) -> egui::Vec2 {
    egui::vec2(s[0] as f32, s[1] as f32)
}

fn tex_size(t: &egui::TextureHandle) -> egui::Vec2 {
    let [w, h] = t.size();
    egui::vec2(w as f32, h as f32)
}

impl MediaCache {
    pub fn new(assets_dir: PathBuf) -> Self {
        let (results_tx, results) = mpsc::channel();
        MediaCache {
            assets_dir,
            entries: HashMap::new(),
            jobs: spawn_workers(WORKERS),
            results_tx,
            results,
            ctx: None,
            frame_no: 0,
            next_gen: 0,
            playing_now: 0,
        }
    }

    /// Current frame of an asset. GIFs and videos advance with time and request repaints themselves.
    /// `playing` only matters for videos (GIFs always animate, like Milanote).
    /// Call every frame for every visible media card.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn frame(&mut self, ctx: &egui::Context, asset: &str, kind: MediaKind, playing: bool) -> MediaFrame {
        self.frame_sized(ctx, asset, kind, playing, playing, VIDEO_MAX_SIDE as f32)
    }

    /// Like [`frame`](Self::frame), for cards on the canvas:
    /// - `hovered` videos always play; other `playing` videos share a budget of `MAX_PLAYING` per frame.
    /// - `display_px` = longest side the card covers on screen in physical pixels; playback decodes near
    ///   that size (128/256/512/1024) and reopens bigger when you zoom in a lot.
    pub fn frame_sized(
        &mut self,
        ctx: &egui::Context,
        asset: &str,
        kind: MediaKind,
        playing: bool,
        hovered: bool,
        display_px: f32,
    ) -> MediaFrame {
        let playing = kind == MediaKind::Video && playing && (hovered || self.playing_now < MAX_PLAYING);
        if playing {
            self.playing_now += 1;
        }
        let want_side = video_side(display_px);
        let mut drop_player: Option<Box<VideoPlayer>> = None;
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        self.drain(ctx);
        self.touch(asset, kind);

        let now = ctx.input(|i| i.time);
        let mut want: Option<JobKind> = None;
        let mut want2: Option<JobKind> = None;
        let entry = self.entries.get_mut(asset).expect("touched above");
        let size = entry.size;
        let out = match &mut entry.content {
            Content::Image(slot) => match slot {
                Slot::Empty => {
                    *slot = Slot::Pending;
                    want = Some(JobKind::Image);
                    MediaFrame::Loading
                }
                Slot::Pending => MediaFrame::Loading,
                Slot::Ready(t) => MediaFrame::Ready { texture: t.id(), size: size.unwrap_or_else(|| tex_size(t)) },
                Slot::Failed(e) => MediaFrame::Failed(e.clone()),
            },
            Content::Gif(slot) => match slot {
                Slot::Empty => {
                    *slot = Slot::Pending;
                    want = Some(JobKind::Gif);
                    MediaFrame::Loading
                }
                Slot::Pending => MediaFrame::Loading,
                Slot::Ready(gif) => {
                    let (i, next_s) = still::gif_frame_at(&gif.delays_ms, now);
                    if next_s.is_finite() {
                        ctx.request_repaint_after(Duration::from_secs_f64(next_s.max(0.001)));
                    }
                    let t = &gif.frames[i];
                    MediaFrame::Ready { texture: t.id(), size: size.unwrap_or_else(|| tex_size(t)) }
                }
                Slot::Failed(e) => MediaFrame::Failed(e.clone()),
            },
            Content::Video { poster, player, live, last_played, side } => {
                if poster.is_empty() {
                    *poster = Slot::Pending;
                    want = Some(JobKind::Poster);
                }
                if playing {
                    *last_played = Instant::now();
                    // Zoomed in well past the decode size: reopen sharper (old frame stays until the new one lands).
                    if matches!(player, Player::Open(_))
                        && want_side >= *side * 2
                        && let Player::Open(p) = std::mem::replace(player, Player::None)
                    {
                        drop_player = Some(p);
                    }
                    if matches!(player, Player::None) {
                        *player = Player::Opening;
                        *side = want_side;
                        want2 = Some(JobKind::OpenVideo(want_side));
                    }
                }
                let mut size = size;
                let mut live_ready = false;
                if let Player::Open(p) = player {
                    if p.is_playing() != playing {
                        p.set_playing(playing);
                    }
                    if playing {
                        if let Some(img) = p.poll() {
                            match live {
                                Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                                None => {
                                    *live = Some(ctx.load_texture(format!("media:{asset}:live"), img, egui::TextureOptions::LINEAR));
                                }
                            }
                        }
                        ctx.request_repaint_after(p.next_frame_in().unwrap_or(VIDEO_FALLBACK_TICK));
                        live_ready = live.is_some();
                    }
                    let info = p.info();
                    if info.width > 0 && info.height > 0 {
                        size = Some(egui::vec2(info.width as f32, info.height as f32));
                    }
                }
                entry.size = size;
                let poster_frame = |t: &egui::TextureHandle| MediaFrame::Ready { texture: t.id(), size: size.unwrap_or_else(|| tex_size(t)) };
                let _ = live_ready;
                match (live, &*poster, &*player) {
                    (Some(t), _, _) => poster_frame(t),
                    (_, Slot::Ready(t), _) => poster_frame(t),
                    (_, _, Player::Failed(e)) if playing => MediaFrame::Failed(e.clone()),
                    (_, Slot::Failed(e), _) if !playing || matches!(player, Player::Failed(_)) => MediaFrame::Failed(e.clone()),
                    _ => MediaFrame::Loading,
                }
            }
        };
        for kind in [want, want2].into_iter().flatten() {
            self.submit(asset, kind);
        }
        if let Some(p) = drop_player {
            let _ = self.jobs.send(Job::Drop(p));
        }
        out
    }

    /// True while this asset's video is actually decoding (it may be asked to play but be over budget).
    pub fn is_playing(&self, asset: &str) -> bool {
        matches!(self.entries.get(asset).map(|e| &e.content), Some(Content::Video { player: Player::Open(p), .. }) if p.is_playing())
            || matches!(self.entries.get(asset).map(|e| &e.content), Some(Content::Video { player: Player::Opening, .. }))
    }

    /// Natural pixel size once known (images: header probe; videos: poster or player info).
    pub fn natural_size(&mut self, asset: &str, kind: MediaKind) -> Option<egui::Vec2> {
        if let Some(ctx) = self.ctx.clone() {
            self.drain(&ctx);
        }
        self.touch(asset, kind);
        let entry = self.entries.get_mut(asset).expect("touched above");
        if entry.size.is_some() {
            return entry.size;
        }
        let job = match &mut entry.content {
            Content::Image(Slot::Empty) | Content::Gif(Slot::Empty) if !entry.probing => {
                entry.probing = true;
                Some(JobKind::Probe)
            }
            Content::Video { poster: poster @ Slot::Empty, .. } => {
                *poster = Slot::Pending;
                Some(JobKind::Poster)
            }
            _ => None,
        };
        if let Some(job) = job {
            self.submit(asset, job);
        }
        None
    }

    /// Frees textures/decoders for assets not requested for ~10 s and pauses videos
    /// not requested this frame (call once per frame, after drawing).
    pub fn end_frame(&mut self) {
        let now = Instant::now();
        let frame = self.frame_no;
        let mut dropped: Vec<Box<VideoPlayer>> = Vec::new();
        self.entries.retain(|_, e| {
            let keep = now.duration_since(e.last_used) < EVICT_AFTER;
            if let Content::Video { player, live, last_played, .. } = &mut e.content {
                if let Player::Open(p) = player
                    && e.used_frame != frame
                    && p.is_playing()
                {
                    p.set_playing(false);
                }
                // A paused player is dropped too once it has not played for a while.
                // An `Opening` player is left alone: `drain` drops it on arrival if it is stale.
                if (!keep || now.duration_since(*last_played) >= EVICT_AFTER) && matches!(player, Player::Open(_)) {
                    if let Player::Open(p) = std::mem::replace(player, Player::None) {
                        dropped.push(p);
                    }
                    *live = None;
                }
            }
            keep
        });
        for p in dropped {
            let _ = self.jobs.send(Job::Drop(p));
        }
        self.frame_no += 1;
        self.playing_now = 0;
    }

    /// Marks an entry as used this frame, creating it if needed.
    fn touch(&mut self, asset: &str, kind: MediaKind) {
        let frame = self.frame_no;
        let now = Instant::now();
        let entry = self.entries.entry(asset.to_owned()).or_insert_with(|| {
            self.next_gen += 1;
            Entry {
                generation: self.next_gen,
                kind,
                size: None,
                probing: false,
                content: match kind {
                    MediaKind::Image => Content::Image(Slot::Empty),
                    MediaKind::Gif => Content::Gif(Slot::Empty),
                    MediaKind::Video => Content::Video { poster: Slot::Empty, player: Player::None, live: None, last_played: now, side: 0 },
                },
                last_used: now,
                used_frame: frame,
            }
        });
        if entry.kind != kind {
            // ponytail: same asset id asked as another kind; restart with the new kind.
            self.entries.remove(asset);
            return self.touch(asset, kind);
        }
        entry.last_used = now;
        entry.used_frame = frame;
    }

    fn submit(&self, asset: &str, kind: JobKind) {
        let Some(entry) = self.entries.get(asset) else { return };
        let job = Job::Work {
            asset: asset.to_owned(),
            generation: entry.generation,
            path: fc_core::assets::asset_path(&self.assets_dir, asset),
            kind,
            ctx: self.ctx.clone(),
            reply: self.results_tx.clone(),
        };
        if self.jobs.send(job).is_err() {
            eprintln!("media: worker pool is gone");
        }
    }

    /// Applies finished jobs: uploads textures, records sizes and failures.
    fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(done) = self.results.try_recv() {
            let Some(entry) = self.entries.get_mut(&done.asset).filter(|e| e.generation == done.generation) else {
                if let Outcome::OpenVideo(Ok(p)) = done.result {
                    let _ = self.jobs.send(Job::Drop(Box::new(p)));
                }
                continue;
            };
            let name = format!("media:{}", done.asset);
            match (done.result, &mut entry.content) {
                (Outcome::Probe(r), _) => {
                    if let (Ok(s), None) = (r, entry.size) {
                        entry.size = Some(vec2(s));
                    }
                }
                (Outcome::Image(r), Content::Image(slot)) => match r {
                    Ok((img, natural)) => {
                        entry.size = Some(vec2(natural));
                        *slot = Slot::Ready(ctx.load_texture(name, img, egui::TextureOptions::LINEAR));
                    }
                    Err(e) => *slot = Slot::Failed(e),
                },
                (Outcome::Gif(r), Content::Gif(slot)) => match r {
                    Ok(g) => {
                        entry.size = Some(vec2(g.natural));
                        let frames = g
                            .frames
                            .into_iter()
                            .enumerate()
                            .map(|(i, img)| ctx.load_texture(format!("{name}#{i}"), img, egui::TextureOptions::LINEAR))
                            .collect();
                        *slot = Slot::Ready(Gif { frames, delays_ms: g.delays_ms });
                    }
                    Err(e) => *slot = Slot::Failed(e),
                },
                (Outcome::Poster(r), Content::Video { poster, .. }) => match r {
                    Ok(img) => {
                        if entry.size.is_none() {
                            entry.size = Some(img.source_size);
                        }
                        *poster = Slot::Ready(ctx.load_texture(format!("{name}:poster"), img, egui::TextureOptions::LINEAR));
                    }
                    Err(e) => *poster = Slot::Failed(e),
                },
                (Outcome::OpenVideo(r), Content::Video { player, last_played, .. }) => match r {
                    Ok(p) if matches!(player, Player::Opening) && last_played.elapsed() < EVICT_AFTER => {
                        let info = p.info();
                        if info.width > 0 && info.height > 0 {
                            entry.size = Some(egui::vec2(info.width as f32, info.height as f32));
                        }
                        *player = Player::Open(Box::new(p));
                    }
                    Ok(p) => {
                        *player = Player::None;
                        let _ = self.jobs.send(Job::Drop(Box::new(p)));
                    }
                    Err(e) => *player = Player::Failed(e),
                },
                (Outcome::Image(_) | Outcome::Gif(_) | Outcome::Poster(_) | Outcome::OpenVideo(_), _) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait_ready(cache: &mut MediaCache, ctx: &egui::Context, asset: &str, kind: MediaKind) -> egui::Vec2 {
        for _ in 0..500 {
            match cache.frame(ctx, asset, kind, false) {
                MediaFrame::Ready { size, .. } => return size,
                MediaFrame::Failed(e) => panic!("{asset}: {e}"),
                MediaFrame::Loading => std::thread::sleep(Duration::from_millis(10)),
            }
            cache.end_frame();
        }
        panic!("{asset} never loaded");
    }

    #[test]
    fn decodes_on_workers_and_caches_failures() {
        let dir = std::env::temp_dir().join(format!("fc-media-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::from_pixel(3000, 1500, image::Rgba([10, 20, 30, 255])).save(dir.join("big.png")).unwrap();
        image::RgbaImage::from_pixel(40, 20, image::Rgba([1, 2, 3, 255])).save(dir.join("anim.gif")).unwrap();
        std::fs::write(dir.join("bad.png"), b"not an image").unwrap();

        let ctx = egui::Context::default();
        let mut cache = MediaCache::new(dir.clone());
        assert_eq!(wait_ready(&mut cache, &ctx, "big.png", MediaKind::Image), egui::vec2(3000.0, 1500.0));
        assert_eq!(wait_ready(&mut cache, &ctx, "anim.gif", MediaKind::Gif), egui::vec2(40.0, 20.0));
        assert_eq!(cache.natural_size("anim.gif", MediaKind::Gif), Some(egui::vec2(40.0, 20.0)));

        let mut failed = false;
        for _ in 0..500 {
            if let MediaFrame::Failed(_) = cache.frame(&ctx, "bad.png", MediaKind::Image, false) {
                failed = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(failed);
        // Cached: the next call fails immediately without a new job.
        assert!(matches!(cache.frame(&ctx, "bad.png", MediaKind::Image, false), MediaFrame::Failed(_)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod video_tests {
    use super::*;
    use std::process::{Command, Stdio};

    /// Many selected videos: only MAX_PLAYING decode at once, plus the hovered one.
    #[test]
    fn playback_budget_caps_decoders() {
        let ffmpeg_ok = Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status();
        if !ffmpeg_ok.is_ok_and(|s| s.success()) {
            eprintln!("skipping: ffmpeg not installed");
            return;
        }
        let dir = std::env::temp_dir().join(format!("fc-media-budget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=15"])
            .args(["-t", "1", "-pix_fmt", "yuv420p"])
            .arg(dir.join("a.mp4"))
            .status()
            .unwrap();
        assert!(ok.success());
        let names: Vec<String> = (0..12).map(|i| format!("v{i}.mp4")).collect();
        for n in &names {
            std::fs::copy(dir.join("a.mp4"), dir.join(n)).unwrap();
        }
        let ctx = egui::Context::default();
        let mut cache = MediaCache::new(dir.clone());
        for _ in 0..5 {
            for (i, n) in names.iter().enumerate() {
                cache.frame_sized(&ctx, n, MediaKind::Video, true, i == 11, 100.0);
            }
            cache.end_frame();
        }
        let active = names.iter().filter(|n| cache.is_playing(n)).count();
        assert_eq!(active, MAX_PLAYING + 1, "budget plus the hovered card");
        assert!(cache.is_playing("v11.mp4"), "hovered card always plays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn video_poster_then_live_frames() {
        let ffmpeg_ok = Command::new("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status();
        if !ffmpeg_ok.is_ok_and(|s| s.success()) {
            eprintln!("skipping: ffmpeg not installed");
            return;
        }
        let dir = std::env::temp_dir().join(format!("fc-media-video-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = Command::new("ffmpeg")
            .args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=15"])
            .args(["-t", "2", "-pix_fmt", "yuv420p"])
            .arg(dir.join("clip.mp4"))
            .status()
            .unwrap();
        assert!(ok.success());

        let ctx = egui::Context::default();
        let mut cache = MediaCache::new(dir.clone());
        // Paused: poster.
        let mut poster = None;
        for _ in 0..500 {
            if let MediaFrame::Ready { texture, size } = cache.frame(&ctx, "clip.mp4", MediaKind::Video, false) {
                assert_eq!(size, egui::vec2(320.0, 180.0));
                poster = Some(texture);
                break;
            }
            cache.end_frame();
            std::thread::sleep(Duration::from_millis(10));
        }
        let poster = poster.expect("poster never loaded");
        // Playing: switches to the live texture.
        let mut live = false;
        for _ in 0..500 {
            if let MediaFrame::Ready { texture, .. } = cache.frame(&ctx, "clip.mp4", MediaKind::Video, true)
                && texture != poster
            {
                live = true;
                break;
            }
            cache.end_frame();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(live, "no live frame");
        // Paused again: keeps the last played frame (not a jump back to the poster).
        assert!(matches!(cache.frame(&ctx, "clip.mp4", MediaKind::Video, false), MediaFrame::Ready { texture, .. } if texture != poster));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decode_side_buckets() {
        assert_eq!(video_side(10.0), 128);
        assert_eq!(video_side(129.0), 256);
        assert_eq!(video_side(500.0), 512);
        assert_eq!(video_side(5000.0), VIDEO_MAX_SIDE);
    }
}
