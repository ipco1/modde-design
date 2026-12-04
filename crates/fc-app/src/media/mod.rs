//! Media cache: decodes assets off the UI thread and hands out textures.
//!
//! The pub API below is the contract used by canvas.rs and import.rs.
//!
//! Decoding, GIF frames, video posters and `VideoPlayer::open` (ffprobe) run on a small
//! worker pool. Results come back over a channel that `frame()` drains and uploads as textures.
//!
//! Images, GIFs and videos decode near the size their card covers on screen, and decode again sharper when the
//! card grows past that. The GIFs on screen share `GIF_TEXTURE_BUDGET` for their frames: a GIF that landed while few
//! were on screen keeps its bigger share until the budget runs out, and then decodes again smaller.
//!
//! A card that drew its skeleton while its picture decoded fades the picture in over it ([`MediaCache::reveal`]).
//!
//! Settings › Media reaches the cache through [`MediaCache::set_playback`] (how many videos play, when GIFs move,
//! video sound), which the canvas calls once per frame, and [`MediaCache::set_heard_video`] (the one video whose
//! sound plays).

pub mod audio;
pub mod board_thumbnail;
pub mod frame_preview;
pub mod glass;
pub mod pdf;
pub mod space_preview;
pub mod still;
pub mod tools;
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
/// At most this many videos decode at once by default (each is an ffmpeg process + a texture upload per frame);
/// Settings › Media › Videos playing at once changes it (`PlaybackPrefs::max_playing`).
/// The hovered card always plays on top of this. Others keep their last frame / poster.
// ponytail: 6 keeps a laptop smooth with 1080p sources; raise if machines are faster.
const MAX_PLAYING: usize = 6;
/// Smallest decode size. Media decodes near the size the card covers on screen: 128, 256, 512 and so on, up to
/// each kind's own limit.
const MIN_DECODE_SIDE: u32 = 128;
/// Texture bytes that the frames of the GIFs on screen share. Each GIF that arrives gets an equal share and keeps
/// fewer frames if it needs more; GIFs off screen are dropped first when the total is over.
// ponytail: 512 MiB is a guess. 40 GIFs of 60 frames at 256 px (16:9) take ~350 MB and fit; at 512 px on a HiDPI
// screen they would take ~1.2 GB, so each keeps about every third frame. Raise it on machines with more VRAM.
const GIF_TEXTURE_BUDGET: usize = 512 * 1024 * 1024;
/// A GIF decodes again smaller when the cache is over `GIF_TEXTURE_BUDGET` and the GIF was thinned to a share at least
/// this many times its share now. A smaller change (a GIF more or less on screen) isn't worth a decode.
const GIF_REDECODE_RATIO: usize = 2;
/// How long a picture takes to fade in over its skeleton.
const REVEAL_SECS: f64 = 0.25;
/// Repaint interval for a playing video whose player gives no hint.
// ponytail: guess, ~30 fps.
const VIDEO_FALLBACK_TICK: Duration = Duration::from_millis(33);

pub enum MediaFrame {
    /// Still decoding/probing. Draw a skeleton block.
    Loading,
    /// Current frame. `size` = natural pixel size (use it for aspect ratio).
    Ready { texture: egui::TextureId, size: egui::Vec2 },
    /// Why the file can't be shown. Cards say it in a tooltip while they are hovered.
    Failed(String),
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
    /// Settings › Media: the video budget, when GIFs move, video sound.
    playback: PlaybackPrefs,
    /// Share of the size a card asks for that is decoded (1.0 = all): Motion's preview resolution lowers it while
    /// it draws the viewer ([`set_preview_scale`](Self::set_preview_scale)).
    preview_scale: f32,
    /// The video whose sound may play (the one clicked), and the one whose sound plays now.
    heard_video: Option<HeardVideo>,
    sounding_video: Option<audio::CardKey>,
    /// `GIF_TEXTURE_BUDGET`, kept as a field so tests can make it small.
    gif_budget: usize,
    /// While the GIFs hold more than the budget: the equal share of it each GIF on screen may keep. Set by
    /// [`end_frame`](Self::end_frame) for the frames that follow; a GIF holding more re-decodes smaller.
    gif_share_cap: Option<usize>,
    /// Playback speed of each video the user sped up or slowed down (`video.rs`), kept while the app runs.
    video_rates: HashMap<String, f32>,
    /// The sound playing on an audio card (DR5.9).
    pub audio: audio::AudioPlayer,
    /// PDF page previews of file cards (DR5.7.1).
    pub pdf: pdf::PdfPreviews,
    /// Design frames sent to Draft, still or playing (MO28).
    pub frame_previews: frame_preview::FramePreviews,
    /// What frosted shapes show under themselves: their background blur (D7.5).
    pub glasses: glass::Glasses,
    /// Design space cards' pictures (DR5.21.4).
    pub space_previews: space_preview::SpacePreviews,
    /// Cached layouts of board thumbnails, shared by board cards and Home's project cards.
    pub board_thumbnails: board_thumbnail::BoardThumbnails,
    /// Whether ffmpeg and pdftoppm are on this computer (Settings › Media).
    pub tools: tools::ToolsCheck,
}

/// Settings › Media's playback preferences, as the cache uses them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackPrefs {
    /// Videos that play at once besides the hovered one.
    pub max_playing: usize,
    pub gif_playback: crate::prefs::GifPlayback,
    pub video_sound: crate::prefs::VideoSound,
}

impl Default for PlaybackPrefs {
    fn default() -> Self {
        PlaybackPrefs {
            max_playing: MAX_PLAYING,
            gif_playback: crate::prefs::GifPlayback::default(),
            video_sound: crate::prefs::VideoSound::default(),
        }
    }
}

/// A video card whose sound may play: its card and its asset (the cache key the card asks with).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeardVideo {
    pub card: audio::CardKey,
    pub asset: String,
}

/// Whether a GIF steps through its frames (a card on the canvas) or stays on its first one (a thumbnail).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    Animated,
    Still,
}

/// What one card or thumbnail asks the cache for this frame.
struct Request {
    /// Videos only: wants playback (within the `MAX_PLAYING` budget unless `hovered`).
    playing: bool,
    hovered: bool,
    /// Longest side covered on screen, in physical pixels.
    display_px: f32,
    motion: Motion,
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

struct ImageTexture {
    texture: egui::TextureHandle,
    /// Longest side the pixels were decoded at (see `decode_side`).
    side: u32,
    /// A sharper decode is on its way; the card keeps showing these pixels until it lands.
    is_redecoding: bool,
}

struct Gif {
    frames: Vec<egui::TextureHandle>,
    delays_ms: Vec<u32>,
    /// Longest side the frames were decoded at (see `decode_side`).
    side: u32,
    /// Texture bytes of all frames, counted against the GIF budget.
    bytes: usize,
    /// The bytes the frames were thinned to fit when they landed: this GIF's share of the budget at that time.
    allowance: usize,
    /// Another decode is on its way (sharper, or smaller to fit the budget); the card keeps showing these frames
    /// until it lands.
    is_redecoding: bool,
}

enum Player {
    None,
    Opening,
    Open(Box<VideoPlayer>),
    Failed(String),
}

enum Content {
    Image(Slot<ImageTexture>),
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
    /// A card drew this entry's skeleton, so its picture fades in when it lands.
    was_drawn_loading: bool,
    /// When the picture landed after a skeleton (egui time, seconds): the start of its fade-in.
    revealed_at: Option<f64>,
}

enum JobKind {
    Probe,
    /// Decode fitting inside this longest side.
    Image(u32),
    /// Decode the frames fitting inside this longest side.
    Gif(u32),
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
    Image { side: u32, result: Result<(egui::ColorImage, [u32; 2]), String> },
    Gif { side: u32, result: Result<still::GifFrames, String> },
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
        JobKind::Image(side) => {
            let (_, adjust) = still::split_key(&asset);
            Outcome::Image { side, result: still::decode_image(&path, side, adjust) }
        }
        JobKind::Gif(side) => {
            let (_, adjust) = still::split_key(&asset);
            Outcome::Gif { side, result: still::decode_gif(&path, side, adjust) }
        }
        JobKind::Poster => Outcome::Poster(video::poster(&path, POSTER_SIDE)),
        JobKind::OpenVideo(side) => Outcome::OpenVideo(VideoPlayer::open(&path, side)),
    };
    if reply.send(Done { asset, generation, result }).is_ok()
        && let Some(ctx) = ctx
    {
        ctx.request_repaint();
    }
}

/// Decode size bucket for a card covering `display_px` physical pixels: 128, 256, 512 and so on, up to `max_side`.
fn decode_side(display_px: f32, max_side: u32) -> u32 {
    let mut side = MIN_DECODE_SIDE;
    while (side as f32) < display_px && side < max_side {
        side *= 2;
    }
    side.min(max_side)
}

/// How a GIF moves under Settings › Media › Play GIFs: thumbnails never move; on the canvas "Always" moves every
/// GIF, "On hover" only the one under the pointer (`is_engaged`), "Never" none.
fn gif_motion(motion: Motion, playback: crate::prefs::GifPlayback, is_engaged: bool) -> Motion {
    use crate::prefs::GifPlayback;
    match (motion, playback) {
        (Motion::Still, _) | (_, GifPlayback::Never) => Motion::Still,
        (Motion::Animated, GifPlayback::Always) => Motion::Animated,
        (Motion::Animated, GifPlayback::WhenHovered) if is_engaged => Motion::Animated,
        (Motion::Animated, GifPlayback::WhenHovered) => Motion::Still,
    }
}

/// What the video sound does this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SoundDecision {
    Keep,
    Stop,
    Start { from_ms: u64 },
}

/// The video sound's next step: `sounding` plays now, `wanted` is the clicked video, `position_ms` where that video
/// is while it plays (`None` while it doesn't).
fn sound_decision(
    sounding: Option<audio::CardKey>,
    wanted: Option<audio::CardKey>,
    position_ms: Option<u64>,
) -> SoundDecision {
    match (sounding, wanted, position_ms) {
        (Some(now), Some(card), Some(_)) if now == card => SoundDecision::Keep,
        (_, Some(_), Some(from_ms)) => SoundDecision::Start { from_ms },
        (Some(_), _, _) => SoundDecision::Stop,
        (None, _, _) => SoundDecision::Keep,
    }
}

/// Whether a card needs a sharper decode: it now covers at least twice the side its pixels were decoded at, and
/// the source (`natural` pixel size, if known) has more pixels to give.
fn wants_sharper(decoded_side: u32, wanted_side: u32, natural: Option<egui::Vec2>) -> bool {
    let source_side = natural.map_or(f32::INFINITY, |size| size.x.max(size.y));
    wanted_side >= decoded_side.saturating_mul(2) && source_side > decoded_side as f32
}

/// Texture bytes held by a decoded GIF (0 for anything else).
fn gif_bytes(entry: &Entry) -> usize {
    match &entry.content {
        Content::Gif(Slot::Ready(gif)) => gif.bytes,
        _ => 0,
    }
}

/// Whether a GIF on screen holds more texture bytes than `share_cap` (the cache is over budget, see
/// `MediaCache::share_cap_over_budget`) and was thinned to a share at least [`GIF_REDECODE_RATIO`] times that: a
/// decode now, thinned to the share it has, would be worth it.
fn holds_more_than_its_share(gif: &Gif, share_cap: Option<usize>) -> bool {
    share_cap.is_some_and(|share| gif.bytes > share && gif.allowance >= share.saturating_mul(GIF_REDECODE_RATIO))
}

/// When the picture that just landed in `entry` starts to fade in: now, if its card drew the skeleton and no picture
/// has landed yet; else what it was (a sharper or smaller decode of a picture on show doesn't fade again).
fn reveal_start(entry: &Entry, now_secs: f64) -> Option<f64> {
    if entry.revealed_at.is_none() && entry.was_drawn_loading { Some(now_secs) } else { entry.revealed_at }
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
            entries: HashMap::new(),
            jobs: spawn_workers(WORKERS),
            results_tx,
            results,
            ctx: None,
            frame_no: 0,
            next_gen: 0,
            playing_now: 0,
            playback: PlaybackPrefs::default(),
            preview_scale: 1.0,
            heard_video: None,
            sounding_video: None,
            gif_budget: GIF_TEXTURE_BUDGET,
            gif_share_cap: None,
            video_rates: HashMap::new(),
            audio: audio::AudioPlayer::default(),
            pdf: pdf::PdfPreviews::default(),
            frame_previews: frame_preview::FramePreviews::new(assets_dir.clone()),
            glasses: glass::Glasses::new(assets_dir.clone()),
            space_previews: space_preview::SpacePreviews::new(assets_dir.clone()),
            board_thumbnails: board_thumbnail::BoardThumbnails::default(),
            tools: tools::ToolsCheck::default(),
            assets_dir,
        }
    }

    /// Current frame of an asset. GIFs and videos advance with time and request repaints themselves.
    /// `playing` only matters for videos (GIFs always animate, like Milanote).
    /// Call every frame for every visible media card.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn frame(&mut self, ctx: &egui::Context, asset: &str, kind: MediaKind, playing: bool) -> MediaFrame {
        // An unbounded card: every kind decodes at its own limit.
        self.frame_sized(ctx, asset, kind, playing, playing, f32::INFINITY)
    }

    /// Like [`frame`](Self::frame), for cards on the canvas:
    /// - `hovered` videos always play; other `playing` videos share a budget of `MAX_PLAYING` per frame.
    /// - `display_px` = longest side the card covers on screen in physical pixels. Images, GIFs and video
    ///   playback decode near that size (128/256/512...) and decode again sharper when you zoom in a lot.
    pub fn frame_sized(
        &mut self,
        ctx: &egui::Context,
        asset: &str,
        kind: MediaKind,
        playing: bool,
        hovered: bool,
        display_px: f32,
    ) -> MediaFrame {
        let request = Request { playing, hovered, display_px, motion: Motion::Animated };
        self.frame_for(ctx, asset, kind, request)
    }

    /// A still picture of an asset, for thumbnails that never move (the tray, search results, Home covers, the
    /// cover picker): an image as it is, a GIF's first frame, a video's poster (or the last frame it played).
    /// It requests no repaint for motion, so an idle screen of thumbnails costs no frames. Ask with the item's real
    /// kind: the entry is shared with the canvas card of the same asset (assets are content-addressed), and asking
    /// for a GIF as an image would restart its entry every frame.
    pub fn still_sized(&mut self, ctx: &egui::Context, asset: &str, kind: MediaKind, display_px: f32) -> MediaFrame {
        let request = Request { playing: false, hovered: false, display_px, motion: Motion::Still };
        self.frame_for(ctx, asset, kind, request)
    }

    /// Decodes media at `scale` (0.25 to 1) of the size cards ask for, until set again: Motion's preview resolution
    /// (MO4.3.1). Whoever lowers it puts it back to 1.0 after drawing.
    pub fn set_preview_scale(&mut self, scale: f32) {
        self.preview_scale = scale.clamp(0.25, 1.0);
    }

    /// Settings › Media's preferences for the frames that follow. Cheap; call once per frame.
    pub fn set_playback(&mut self, playback: PlaybackPrefs) {
        self.playback = playback;
    }

    /// The one video whose sound plays while it plays (the card clicked alone), or `None`. Under "Always muted" no
    /// sound plays. Call once per frame; [`end_frame`](Self::end_frame) starts and stops the sound.
    pub fn set_heard_video(&mut self, video: Option<HeardVideo>) {
        self.heard_video = video;
    }

    fn frame_for(&mut self, ctx: &egui::Context, asset: &str, kind: MediaKind, request: Request) -> MediaFrame {
        let Request { playing, hovered, display_px, motion } = request;
        let display_px = display_px * self.preview_scale;
        let motion = gif_motion(motion, self.playback.gif_playback, playing || hovered);
        let playing = kind == MediaKind::Video && playing && (hovered || self.playing_now < self.playback.max_playing);
        if playing {
            self.playing_now += 1;
        }
        let want_side = decode_side(display_px, VIDEO_MAX_SIDE);
        let mut drop_player: Option<Box<VideoPlayer>> = None;
        if self.ctx.is_none() {
            self.ctx = Some(ctx.clone());
        }
        self.drain(ctx);
        self.touch(asset, kind);

        let now = ctx.input(|i| i.time);
        let gif_share_cap = self.gif_share_cap;
        let mut want: Option<JobKind> = None;
        let mut want2: Option<JobKind> = None;
        let entry = self.entries.get_mut(asset).expect("touched above");
        let size = entry.size;
        let out = match &mut entry.content {
            Content::Image(slot) => {
                let wanted_side = decode_side(display_px, still::IMAGE_MAX_SIDE);
                match slot {
                    Slot::Empty => {
                        *slot = Slot::Pending;
                        want = Some(JobKind::Image(wanted_side));
                        MediaFrame::Loading
                    }
                    Slot::Pending => MediaFrame::Loading,
                    Slot::Ready(image) => {
                        if !image.is_redecoding && wants_sharper(image.side, wanted_side, size) {
                            image.is_redecoding = true;
                            want = Some(JobKind::Image(wanted_side));
                        }
                        let texture = &image.texture;
                        MediaFrame::Ready { texture: texture.id(), size: size.unwrap_or_else(|| tex_size(texture)) }
                    }
                    Slot::Failed(e) => MediaFrame::Failed(e.clone()),
                }
            }
            Content::Gif(slot) => match slot {
                Slot::Empty => {
                    *slot = Slot::Pending;
                    want = Some(JobKind::Gif(decode_side(display_px, still::GIF_MAX_SIDE)));
                    MediaFrame::Loading
                }
                Slot::Pending => MediaFrame::Loading,
                Slot::Ready(gif) => {
                    let wanted_side = decode_side(display_px, still::GIF_MAX_SIDE);
                    let is_sharper_wanted = wants_sharper(gif.side, wanted_side, size);
                    if !gif.is_redecoding && (is_sharper_wanted || holds_more_than_its_share(gif, gif_share_cap)) {
                        gif.is_redecoding = true;
                        want = Some(JobKind::Gif(wanted_side));
                    }
                    let i = match motion {
                        Motion::Still => 0,
                        Motion::Animated => {
                            let (i, next_s) = still::gif_frame_at(&gif.delays_ms, now);
                            if next_s.is_finite() {
                                ctx.request_repaint_after(Duration::from_secs_f64(next_s.max(0.001)));
                            }
                            i
                        }
                    };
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
        if matches!(out, MediaFrame::Loading) {
            entry.was_drawn_loading = true;
        }
        for kind in [want, want2].into_iter().flatten() {
            self.submit(asset, kind);
        }
        if let Some(p) = drop_player {
            let _ = self.jobs.send(Job::Drop(p));
        }
        out
    }

    /// How much of `asset`'s picture shows while it fades in over the skeleton its card drew: 0 as it lands, 1 once
    /// the fade is over. 1 for a picture whose card never drew a skeleton (it was decoded already) and for one
    /// that is not known. Cards ask once a frame while they draw the picture, and call for a repaint while it is
    /// below 1.
    pub fn reveal(&self, asset: &str, time_secs: f64) -> f32 {
        let Some(started_secs) = self.entries.get(asset).and_then(|entry| entry.revealed_at) else { return 1.0 };
        ((time_secs - started_secs) / REVEAL_SECS).clamp(0.0, 1.0) as f32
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
        let gif_bytes_left = self.evict_gifs_over_budget();
        self.gif_share_cap = self.share_cap_over_budget(gif_bytes_left);
        self.update_video_sound();
        self.pdf.end_frame();
        self.space_previews.end_frame();
        self.board_thumbnails.end_frame();
        self.audio.end_frame(self.ctx.as_ref());
        self.frame_no += 1;
        self.playing_now = 0;
    }

    /// Starts the clicked video's sound when its video plays, and stops it when the video stops, another video is
    /// clicked or the sound is turned off. A sound an audio card started is never stopped here.
    // ponytail: the sound is a separate ffplay started at the video's position, so it can drift from the picture and
    // stops at the end while the video loops; a sped-up or slowed-down video stays muted.
    fn update_video_sound(&mut self) {
        let wanted = match self.playback.video_sound {
            crate::prefs::VideoSound::MutedUntilClicked => self.heard_video.clone(),
            crate::prefs::VideoSound::AlwaysMuted => None,
        };
        let position_ms = wanted.as_ref().and_then(|video| self.audible_position_ms(&video.asset));
        let decision = sound_decision(self.sounding_video, wanted.as_ref().map(|video| video.card), position_ms);
        match decision {
            SoundDecision::Keep => {}
            SoundDecision::Stop => {
                if let Some(card) = self.sounding_video.take()
                    && self.audio.is_playing(card)
                {
                    self.audio.pause();
                }
            }
            SoundDecision::Start { from_ms } => {
                let Some(video) = wanted else { return };
                let path = fc_core::assets::asset_path(&self.assets_dir, still::split_key(&video.asset).0);
                self.audio.play(video.card, &audio::AudioSource::File(path), from_ms, None);
                self.sounding_video = Some(video.card);
            }
        }
    }

    /// Where `asset`'s video is (ms) while it plays at normal speed; `None` otherwise.
    fn audible_position_ms(&self, asset: &str) -> Option<u64> {
        let Some(Content::Video { player: Player::Open(player), .. }) = self.entries.get(asset).map(|e| &e.content)
        else {
            return None;
        };
        let is_normal_speed = (player.rate() - 1.0).abs() < f32::EPSILON;
        (player.is_playing() && is_normal_speed).then(|| player.position_ms())
    }

    /// Texture bytes a GIF that just finished decoding may keep: an equal share of the budget among the GIFs on
    /// screen (drawn this frame or the last one). A GIF that arrived while fewer GIFs were on screen keeps its bigger
    /// share, so the total can pass the budget until GIFs leave the screen and `evict_gifs_over_budget` drops them.
    /// The other way round, letting the first GIFs fill the budget, would leave the rest frozen on their first frame.
    fn gif_allowance(&self, asset: &str) -> usize {
        let other_gifs_on_screen = self
            .entries
            .iter()
            .filter(|(other, entry)| other.as_str() != asset && entry.used_frame + 1 >= self.frame_no)
            .filter(|(_, entry)| matches!(entry.content, Content::Gif(_)))
            .count();
        self.gif_budget / (other_gifs_on_screen + 1)
    }

    /// Over the GIF budget: drops the GIFs that weren't drawn this frame, least recently used first, until the rest
    /// fit. A GIF on screen is never dropped here; it decodes again smaller instead (`share_cap_over_budget`).
    /// Returns the texture bytes the GIFs hold afterwards.
    fn evict_gifs_over_budget(&mut self) -> usize {
        let mut total_bytes: usize = self.entries.values().map(gif_bytes).sum();
        if total_bytes <= self.gif_budget {
            return total_bytes;
        }
        let mut off_screen: Vec<(Instant, String)> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.used_frame != self.frame_no && gif_bytes(entry) > 0)
            .map(|(asset, entry)| (entry.last_used, asset.clone()))
            .collect();
        off_screen.sort();
        for (_, asset) in off_screen {
            if total_bytes <= self.gif_budget {
                break;
            }
            if let Some(entry) = self.entries.remove(&asset) {
                total_bytes -= gif_bytes(&entry);
            }
        }
        total_bytes
    }

    /// The share of the budget each GIF on screen may keep while the GIFs hold `total_bytes`, more than the budget:
    /// an equal one. `None` while they fit. A GIF that landed while fewer were on screen holds a bigger share
    /// (`gif_allowance`), and zooming out puts them all on screen at once, so the ones over their share decode
    /// again smaller (`holds_more_than_its_share`) instead of keeping the total above the budget until they leave.
    fn share_cap_over_budget(&self, total_bytes: usize) -> Option<usize> {
        if total_bytes <= self.gif_budget {
            return None;
        }
        let is_gif_on_screen =
            |entry: &&Entry| entry.used_frame == self.frame_no && matches!(entry.content, Content::Gif(_));
        let on_screen = self.entries.values().filter(is_gif_on_screen).count();
        if on_screen == 0 {
            return None;
        }
        Some(self.gif_budget / on_screen)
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
                was_drawn_loading: false,
                revealed_at: None,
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
            // An adjusted image's key names its asset plus the adjustments (`still::cache_key`).
            path: fc_core::assets::asset_path(&self.assets_dir, still::split_key(asset).0),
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
        let now_secs = ctx.input(|input| input.time);
        while let Ok(done) = self.results.try_recv() {
            // Measured before borrowing the entry, because it reads the other GIFs.
            let gif_allowance = match &done.result {
                Outcome::Gif { result: Ok(_), .. } => self.gif_allowance(&done.asset),
                _ => 0,
            };
            let video_rate = self.video_rates.get(&done.asset).copied();
            let Some(entry) = self.entries.get_mut(&done.asset).filter(|e| e.generation == done.generation) else {
                if let Outcome::OpenVideo(Ok(p)) = done.result {
                    let _ = self.jobs.send(Job::Drop(Box::new(p)));
                }
                continue;
            };
            let name = format!("media:{}", done.asset);
            // Where the fade-in starts, if a picture landing now makes one (read before `entry.content` is borrowed).
            let revealed_at = reveal_start(entry, now_secs);
            match (done.result, &mut entry.content) {
                (Outcome::Probe(r), _) => {
                    if let (Ok(s), None) = (r, entry.size) {
                        entry.size = Some(vec2(s));
                    }
                }
                (Outcome::Image { side, result }, Content::Image(slot)) => match result {
                    Ok((pixels, natural)) => {
                        entry.revealed_at = revealed_at;
                        entry.size = Some(vec2(natural));
                        let texture = ctx.load_texture(name, pixels, egui::TextureOptions::LINEAR);
                        *slot = Slot::Ready(ImageTexture { texture, side, is_redecoding: false });
                    }
                    // A sharper decode that fails keeps the pixels the card shows, and `is_redecoding` stays set
                    // so it isn't retried every frame.
                    Err(_) if matches!(slot, Slot::Ready(_)) => {}
                    Err(e) => *slot = Slot::Failed(e),
                },
                (Outcome::Gif { side, result }, Content::Gif(slot)) => match result {
                    Ok(mut decoded) => {
                        entry.revealed_at = revealed_at;
                        entry.size = Some(vec2(decoded.natural));
                        still::thin_frames(&mut decoded, gif_allowance);
                        let bytes: usize =
                            decoded.frames.iter().map(|frame| frame.pixels.len() * size_of::<egui::Color32>()).sum();
                        let frames = decoded
                            .frames
                            .into_iter()
                            .enumerate()
                            .map(|(i, img)| ctx.load_texture(format!("{name}#{i}"), img, egui::TextureOptions::LINEAR))
                            .collect();
                        let delays_ms = decoded.delays_ms;
                        let allowance = gif_allowance;
                        *slot = Slot::Ready(Gif { frames, delays_ms, side, bytes, allowance, is_redecoding: false });
                    }
                    // Same as for images: keep the frames the card shows.
                    Err(_) if matches!(slot, Slot::Ready(_)) => {}
                    Err(e) => *slot = Slot::Failed(e),
                },
                (Outcome::Poster(r), Content::Video { poster, .. }) => match r {
                    Ok(img) => {
                        entry.revealed_at = revealed_at;
                        if entry.size.is_none() {
                            entry.size = Some(img.source_size);
                        }
                        *poster = Slot::Ready(ctx.load_texture(format!("{name}:poster"), img, egui::TextureOptions::LINEAR));
                    }
                    Err(e) => *poster = Slot::Failed(e),
                },
                (Outcome::OpenVideo(r), Content::Video { player, last_played, .. }) => match r {
                    Ok(mut p) if matches!(player, Player::Opening) && last_played.elapsed() < EVICT_AFTER => {
                        if let Some(rate) = video_rate {
                            p.set_rate(rate);
                        }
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
                (Outcome::Image { .. } | Outcome::Gif { .. } | Outcome::Poster(_) | Outcome::OpenVideo(_), _) => {}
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

    /// Draws one card `display_px` wide every frame until its media is ready; returns the natural size.
    fn wait_ready_at(
        cache: &mut MediaCache,
        ctx: &egui::Context,
        asset: &str,
        kind: MediaKind,
        display_px: f32,
    ) -> egui::Vec2 {
        for _ in 0..500 {
            match cache.frame_sized(ctx, asset, kind, false, false, display_px) {
                MediaFrame::Ready { size, .. } => return size,
                MediaFrame::Failed(e) => panic!("{asset}: {e}"),
                MediaFrame::Loading => std::thread::sleep(Duration::from_millis(10)),
            }
            cache.end_frame();
        }
        panic!("{asset} never loaded");
    }

    /// A GIF of `frame_count` frames in different colours, 100 ms each.
    fn write_gif(path: &std::path::Path, width: u32, height: u32, frame_count: u8) {
        use image::codecs::gif::GifEncoder;
        use image::{Delay, Frame, Rgba};
        let mut encoder = GifEncoder::new(std::fs::File::create(path).unwrap());
        for index in 0..frame_count {
            let pixels = image::RgbaImage::from_pixel(width, height, Rgba([index.saturating_mul(40), 0, 0, 255]));
            encoder.encode_frame(Frame::from_parts(pixels, 0, 0, Delay::from_numer_denom_ms(100, 1))).unwrap();
        }
    }

    /// The decoded GIF behind `asset`, once it is ready.
    fn ready_gif<'a>(cache: &'a MediaCache, asset: &str) -> Option<&'a Gif> {
        match &cache.entries.get(asset)?.content {
            Content::Gif(Slot::Ready(gif)) => Some(gif),
            _ => None,
        }
    }

    #[test]
    fn gifs_decode_at_the_size_on_screen_and_again_sharper_when_the_card_grows() {
        let dir = std::env::temp_dir().join(format!("fc-media-gif-side-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_gif(&dir.join("wide.gif"), 600, 300, 2);
        let ctx = egui::Context::default();
        let mut cache = MediaCache::new(dir.clone());

        // A card 100 px wide on screen: the frames decode at the smallest size, the card keeps the natural aspect.
        assert_eq!(wait_ready_at(&mut cache, &ctx, "wide.gif", MediaKind::Gif, 100.0), egui::vec2(600.0, 300.0));
        let gif = ready_gif(&cache, "wide.gif").unwrap();
        assert_eq!((gif.side, gif.frames[0].size()), (MIN_DECODE_SIDE, [128, 64]));

        // The card grows to 500 px: a sharper decode replaces the frames.
        for _ in 0..500 {
            cache.frame_sized(&ctx, "wide.gif", MediaKind::Gif, false, false, 500.0);
            cache.end_frame();
            if ready_gif(&cache, "wide.gif").is_some_and(|gif| gif.side == 512) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(ready_gif(&cache, "wide.gif").unwrap().frames[0].size(), [512, 256]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gifs_over_the_budget_keep_fewer_frames_and_off_screen_gifs_go_first() {
        let dir = std::env::temp_dir().join(format!("fc-media-gif-budget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_gif(&dir.join("first.gif"), 8, 8, 4);
        write_gif(&dir.join("second.gif"), 8, 8, 4);
        let ctx = egui::Context::default();
        let mut cache = MediaCache::new(dir.clone());
        let frame_bytes = 8 * 8 * size_of::<egui::Color32>();
        cache.gif_budget = frame_bytes * 4; // room for one whole GIF

        wait_ready_at(&mut cache, &ctx, "first.gif", MediaKind::Gif, 100.0);
        assert_eq!(ready_gif(&cache, "first.gif").unwrap().frames.len(), 4);

        // The second GIF lands while the first one is on screen: it gets an equal share, half the budget.
        for _ in 0..500 {
            cache.frame_sized(&ctx, "first.gif", MediaKind::Gif, false, false, 100.0);
            cache.frame_sized(&ctx, "second.gif", MediaKind::Gif, false, false, 100.0);
            cache.end_frame();
            if ready_gif(&cache, "second.gif").is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(ready_gif(&cache, "second.gif").unwrap().frames.len(), 2);
        assert!(ready_gif(&cache, "first.gif").is_some(), "a GIF on screen is never dropped for the budget");

        // The first GIF leaves the screen while the cache is over budget: it goes, and the one on screen stays.
        cache.frame_sized(&ctx, "second.gif", MediaKind::Gif, false, false, 100.0);
        cache.end_frame();
        assert!(!cache.entries.contains_key("first.gif"));
        assert!(ready_gif(&cache, "second.gif").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn gifs_that_landed_while_few_were_on_screen_decode_again_smaller_when_the_budget_runs_out() {
        let dir = std::env::temp_dir().join(format!("fc-media-gif-shrink-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_gif(&dir.join("first.gif"), 8, 8, 10);
        write_gif(&dir.join("second.gif"), 8, 8, 10);
        let ctx = egui::Context::default();
        let mut cache = MediaCache::new(dir.clone());
        let frame_bytes = 8 * 8 * size_of::<egui::Color32>();
        cache.gif_budget = frame_bytes * 12; // one whole GIF (10 frames) fits, two don't

        // Zoomed in on the first GIF alone: it keeps every frame and is allowed the whole budget.
        wait_ready_at(&mut cache, &ctx, "first.gif", MediaKind::Gif, 100.0);
        let first = ready_gif(&cache, "first.gif").unwrap();
        assert_eq!((first.frames.len(), first.allowance), (10, cache.gif_budget));

        // Zoomed out, the second GIF is on screen too and lands with half the budget: five frames. Together they
        // are over the budget, so the first decodes again to its own half and neither is dropped meanwhile.
        for _ in 0..500 {
            cache.frame_sized(&ctx, "first.gif", MediaKind::Gif, false, false, 100.0);
            cache.frame_sized(&ctx, "second.gif", MediaKind::Gif, false, false, 100.0);
            cache.end_frame();
            let half = cache.gif_budget / 2;
            let is_first_smaller = ready_gif(&cache, "first.gif").is_some_and(|gif| gif.allowance == half);
            if is_first_smaller && ready_gif(&cache, "second.gif").is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let (first, second) = (ready_gif(&cache, "first.gif").unwrap(), ready_gif(&cache, "second.gif").unwrap());
        assert_eq!((first.frames.len(), second.frames.len()), (5, 5));
        assert!(first.bytes + second.bytes <= cache.gif_budget, "the GIFs on screen fit the budget again");
        assert_eq!(cache.gif_share_cap, None, "nothing is over the budget any more");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_gif_decodes_again_for_the_budget_only_when_it_holds_more_than_its_share_by_a_clear_margin() {
        let gif = |bytes: usize, allowance: usize| Gif {
            frames: Vec::new(),
            delays_ms: Vec::new(),
            side: 256,
            bytes,
            allowance,
            is_redecoding: false,
        };
        assert!(!holds_more_than_its_share(&gif(900, 1_000), None), "the budget is not over");
        assert!(holds_more_than_its_share(&gif(900, 1_000), Some(500)), "it holds more and was given twice the share");
        assert!(!holds_more_than_its_share(&gif(400, 1_000), Some(500)), "it holds less than the share");
        let small_change = holds_more_than_its_share(&gif(900, 900), Some(500));
        assert!(!small_change, "a small change in the share isn't worth a decode");
        assert!(!holds_more_than_its_share(&gif(900, 1_000), Some(usize::MAX)), "no overflow");
    }

    #[test]
    fn a_picture_that_landed_after_its_skeleton_fades_in_over_a_quarter_second() {
        let dir = std::env::temp_dir().join(format!("fc-media-reveal-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        image::RgbaImage::from_pixel(40, 20, image::Rgba([1, 2, 3, 255])).save(dir.join("late.png")).unwrap();
        let ctx = egui::Context::default();
        let mut cache = MediaCache::new(dir.clone());
        assert_eq!(cache.reveal("late.png", 0.0), 1.0, "an asset the cache doesn't know shows as it is");

        // The first frame draws the skeleton; the picture lands on a later one, whose time starts the fade.
        let mut time_secs = 10.0;
        let mut landed_secs = None;
        for _ in 0..500 {
            let draw = |ctx: &egui::Context| cache.frame_sized(ctx, "late.png", MediaKind::Image, false, false, 100.0);
            let (frame, _) = draw_once(&ctx, time_secs, draw);
            if matches!(frame, MediaFrame::Ready { .. }) {
                landed_secs = Some(time_secs);
                break;
            }
            time_secs += 0.016;
            std::thread::sleep(Duration::from_millis(10));
        }
        let landed_secs = landed_secs.expect("the picture never landed");
        assert_eq!(cache.reveal("late.png", landed_secs), 0.0);
        assert!((cache.reveal("late.png", landed_secs + REVEAL_SECS / 2.0) - 0.5).abs() < 1e-3);
        assert_eq!(cache.reveal("late.png", landed_secs + REVEAL_SECS), 1.0);
        assert_eq!(cache.reveal("late.png", landed_secs + 60.0), 1.0, "it stays shown");
        assert_eq!(cache.reveal("late.png", landed_secs - 5.0), 0.0, "a clock that went back is not a reveal past 1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_sharper_decode_of_a_picture_on_show_does_not_fade_in_again_and_one_never_drawn_loading_does_not_fade() {
        let mut entry = Entry {
            generation: 1,
            kind: MediaKind::Image,
            size: None,
            probing: false,
            content: Content::Image(Slot::Empty),
            last_used: Instant::now(),
            used_frame: 0,
            was_drawn_loading: false,
            revealed_at: None,
        };
        assert_eq!(reveal_start(&entry, 5.0), None, "its card never drew a skeleton, so there is nothing to fade from");
        entry.was_drawn_loading = true;
        assert_eq!(reveal_start(&entry, 5.0), Some(5.0));
        entry.revealed_at = Some(5.0);
        assert_eq!(reveal_start(&entry, 9.0), Some(5.0), "the fade starts once");
    }

    /// Runs one frame at `time_secs` that draws with `draw`; returns what it drew and whether the frame asked
    /// for another one.
    fn draw_once(
        ctx: &egui::Context,
        time_secs: f64,
        mut draw: impl FnMut(&egui::Context) -> MediaFrame,
    ) -> (MediaFrame, bool) {
        let input = egui::RawInput { time: Some(time_secs), ..Default::default() };
        let mut drawn = None;
        let mut output = ctx.run_ui(input, |ui| drawn = Some(draw(ui.ctx())));
        output.textures_delta.clear();
        let repaint_delay = output.viewport_output.get(&egui::ViewportId::ROOT).map(|viewport| viewport.repaint_delay);
        (drawn.expect("drawn"), repaint_delay.is_some_and(|delay| delay < Duration::MAX))
    }

    #[test]
    fn a_gif_still_is_its_first_frame_shares_the_cards_entry_and_never_asks_for_a_repaint() {
        let dir = std::env::temp_dir().join(format!("fc-media-gif-still-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_gif(&dir.join("loop.gif"), 8, 8, 4);
        let ctx = egui::Context::default();
        let mut cache = MediaCache::new(dir.clone());
        wait_ready_at(&mut cache, &ctx, "loop.gif", MediaKind::Gif, 100.0);
        cache.end_frame();
        let generation = cache.entries["loop.gif"].generation;
        let first_frame = ready_gif(&cache, "loop.gif").unwrap().frames[0].id();

        // 250 ms in, the card shows the third frame and asks for the next one; the thumbnail stays on the first.
        let (card, card_repaints) =
            draw_once(&ctx, 0.25, |ctx| cache.frame_sized(ctx, "loop.gif", MediaKind::Gif, false, false, 100.0));
        assert!(matches!(card, MediaFrame::Ready { texture, .. } if texture != first_frame));
        assert!(card_repaints, "an animated GIF asks for its next frame");
        // The frame after the card's still shows its request, so the thumbnail is drawn alone for a few frames.
        let mut drawn = None;
        for frame in 0..3 {
            let time_secs = 0.3 + f64::from(frame) * 0.1;
            drawn = Some(draw_once(&ctx, time_secs, |ctx| cache.still_sized(ctx, "loop.gif", MediaKind::Gif, 40.0)));
        }
        let (still, still_repaints) = drawn.expect("three frames");
        assert!(matches!(still, MediaFrame::Ready { texture, .. } if texture == first_frame));
        assert!(!still_repaints, "a still never repaints");
        cache.end_frame();
        assert_eq!(cache.entries["loop.gif"].generation, generation, "the card and the thumbnail share one entry");
        let _ = std::fs::remove_dir_all(&dir);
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
mod playback_prefs_tests {
    use super::*;
    use crate::prefs::GifPlayback;

    #[test]
    fn play_gifs_moves_every_gif_only_the_hovered_one_or_none_and_thumbnails_never() {
        assert_eq!(gif_motion(Motion::Animated, GifPlayback::Always, false), Motion::Animated);
        assert_eq!(gif_motion(Motion::Animated, GifPlayback::WhenHovered, false), Motion::Still);
        assert_eq!(gif_motion(Motion::Animated, GifPlayback::WhenHovered, true), Motion::Animated);
        assert_eq!(gif_motion(Motion::Animated, GifPlayback::Never, true), Motion::Still);
        assert_eq!(gif_motion(Motion::Still, GifPlayback::Always, true), Motion::Still);
    }

    #[test]
    fn the_clicked_videos_sound_starts_with_its_picture_and_stops_when_it_is_let_go() {
        let first: audio::CardKey = (1, 10);
        let second: audio::CardKey = (1, 11);
        assert_eq!(sound_decision(None, Some(first), Some(1_500)), SoundDecision::Start { from_ms: 1_500 });
        assert_eq!(sound_decision(Some(first), Some(first), Some(1_600)), SoundDecision::Keep, "plays on");
        assert_eq!(sound_decision(Some(first), Some(second), Some(0)), SoundDecision::Start { from_ms: 0 });
        assert_eq!(sound_decision(Some(first), None, None), SoundDecision::Stop, "nothing clicked");
        assert_eq!(sound_decision(Some(first), Some(first), None), SoundDecision::Stop, "its video stopped");
        assert_eq!(sound_decision(None, Some(first), None), SoundDecision::Keep, "waits for the picture");
        assert_eq!(sound_decision(None, None, None), SoundDecision::Keep);
    }

    #[test]
    fn the_video_budget_follows_the_preference() {
        let dir = std::env::temp_dir().join(format!("fc-media-prefs-{}", std::process::id()));
        let mut cache = MediaCache::new(dir);
        assert_eq!(cache.playback.max_playing, MAX_PLAYING, "6 until the canvas hands over the preferences");
        let playback = PlaybackPrefs { max_playing: 2, ..PlaybackPrefs::default() };
        cache.set_playback(playback);
        assert_eq!(cache.playback, playback);
    }
}

#[cfg(test)]
mod video_tests {
    use super::*;
    use std::process::Stdio;

    /// Many selected videos: only MAX_PLAYING decode at once, plus the hovered one.
    #[test]
    fn playback_budget_caps_decoders() {
        let ffmpeg_ok = fc_core::bundled::command("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status();
        if !ffmpeg_ok.is_ok_and(|s| s.success()) {
            eprintln!("skipping: ffmpeg not installed");
            return;
        }
        let dir = std::env::temp_dir().join(format!("fc-media-budget-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = fc_core::bundled::command("ffmpeg")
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
        let ffmpeg_ok = fc_core::bundled::command("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status();
        if !ffmpeg_ok.is_ok_and(|s| s.success()) {
            eprintln!("skipping: ffmpeg not installed");
            return;
        }
        let dir = std::env::temp_dir().join(format!("fc-media-video-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ok = fc_core::bundled::command("ffmpeg")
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
    fn decode_sizes_double_from_128_up_to_each_kinds_limit() {
        assert_eq!(decode_side(10.0, VIDEO_MAX_SIDE), 128);
        assert_eq!(decode_side(129.0, VIDEO_MAX_SIDE), 256);
        assert_eq!(decode_side(500.0, VIDEO_MAX_SIDE), 512);
        assert_eq!(decode_side(5000.0, VIDEO_MAX_SIDE), VIDEO_MAX_SIDE);
        assert_eq!(decode_side(600.0, still::GIF_MAX_SIDE), still::GIF_MAX_SIDE, "the limit sits between buckets");
        assert_eq!(decode_side(f32::INFINITY, still::IMAGE_MAX_SIDE), still::IMAGE_MAX_SIDE);
    }

    #[test]
    fn a_sharper_decode_needs_a_card_twice_as_big_and_more_source_pixels() {
        let big_source = Some(egui::vec2(2000.0, 1000.0));
        assert!(!wants_sharper(256, 256, big_source));
        assert!(wants_sharper(256, 512, big_source));
        assert!(!wants_sharper(512, 1024, Some(egui::vec2(400.0, 300.0))), "the source has no more pixels to give");
    }
}
