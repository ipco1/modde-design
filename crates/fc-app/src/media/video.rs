//! Video playback by streaming raw RGBA frames out of an `ffmpeg` child process.
//! No audio (mood boards play muted, like Milanote/Storyflow). Needs `ffmpeg`/`ffprobe` on PATH;
//! when missing, `VideoPlayer::open` returns an error and the card shows a poster placeholder.
//!
//! OWNER: agent `media-video`. Signatures are the contract.
//!
//! How it works:
//! - `ffprobe` reads size, frame rate, duration and display rotation.
//! - `ffmpeg -stream_loop -1 … -f rawvideo -` decodes forever (looping) into a pipe, at a constant
//!   frame rate (`fps` filter) and already scaled to the output size.
//! - A reader thread cuts the pipe into `W*H*4` frames and pushes them into a `sync_channel(2)`.
//!   That is the backpressure: while paused nobody receives, the channel and the pipe fill up and
//!   ffmpeg blocks on write, so a paused video costs no CPU.
//! - `poll()` paces frames by wall clock on the UI thread and drops queued frames when it falls behind.
//! - Speed control (DR5.8.2) only changes that pacing: at 2× `poll` takes frames twice as often, so ffmpeg decodes
//!   faster; at 0.5× it waits twice as long. The player counts the frames it took, which gives the position the
//!   card is showing (for "Grab frame", DR5.8.3).

use eframe::egui;
use serde_json::Value;
use std::io::{ErrorKind, Read};
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Hard cap on the decoded frame size (longest side, px). A 1920² RGBA frame is ~14 MB.
const MAX_SIDE_CAP: u32 = 1920;
/// Frame-rate range we pace at. Rates outside it (bogus metadata) are clamped.
// ponytail: the 60 fps cap is my judgment; mood board cards don't need more and it bounds texture uploads.
const MIN_FPS: f32 = 1.0;
const MAX_FPS: f32 = 60.0;
const DEFAULT_FPS: f32 = 30.0;
/// Playback speeds the player accepts (1.0 = normal). Faster than 4× makes ffmpeg decode 4× the frames, which a
/// few playing videos at once can't keep up with.
pub const MIN_RATE: f32 = 0.25;
pub const MAX_RATE: f32 = 4.0;
/// The speeds offered in the video's controls and menu.
pub const RATES: [f32; 6] = [0.25, 0.5, 1.0, 1.5, 2.0, 4.0];

pub struct VideoInfo {
    /// Display size (rotation applied) of the source, in px.
    pub width: u32,
    pub height: u32,
    /// 0.0 when the container does not report a duration.
    pub duration_s: f32,
    /// Frame rate playback is paced at (clamped to 1..=60).
    pub fps: f32,
}

pub struct VideoPlayer {
    info: VideoInfo,
    /// Size of the decoded frames (fits `max_side`, both even).
    #[cfg_attr(not(test), allow(dead_code))]
    out_size: [usize; 2],
    /// Time between frames at the current speed.
    frame_dur: Duration,
    /// Playback speed, `MIN_RATE..=MAX_RATE`.
    rate: f32,
    /// Frames taken from the decoder so far (shown or dropped to catch up), which tells the position.
    frames_taken: u64,
    child: Option<Child>,
    /// `Option` so `Drop` can close the channel first, which unblocks a reader stuck on `send`.
    rx: Option<Receiver<egui::ColorImage>>,
    reader: Option<JoinHandle<()>>,
    playing: bool,
    /// When the next frame should be shown. `None` until the first frame was shown.
    next_due: Option<Instant>,
}

impl VideoPlayer {
    /// Probes the file (ffprobe) and starts a decoder thread that scales frames to fit `max_side` px.
    /// Starts in the playing state; the first frame is returned by `poll` as soon as it is decoded,
    /// even if the player was paused before (so a paused card still shows a still).
    pub fn open(path: &Path, max_side: u32) -> Result<Self, String> {
        let info = probe(path)?;
        let (w, h) = fit_even(info.width, info.height, max_side);
        let fps = info.fps;

        let mut child = Command::new(fc_core::bundled::program("ffmpeg"))
            .args(["-v", "error", "-nostdin", "-threads", "2", "-stream_loop", "-1", "-i"])
            .arg(path)
            .args(["-an", "-sn", "-dn", "-vf"])
            .arg(format!("fps={fps:.6},scale={w}:{h}:flags=bilinear"))
            .args(["-pix_fmt", "rgba", "-f", "rawvideo", "-"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| spawn_error("ffmpeg", &e))?;

        let Some(stdout) = child.stdout.take() else {
            kill_and_reap(&mut child);
            return Err("ffmpeg: no stdout pipe".into());
        };
        let frame_bytes = w as usize * h as usize * 4;
        let (tx, rx) = mpsc::sync_channel(2);
        let reader = std::thread::Builder::new()
            .name("fc-video-reader".into())
            .spawn(move || read_frames(stdout, [w as usize, h as usize], frame_bytes, tx));
        let reader = match reader {
            Ok(handle) => handle,
            Err(e) => {
                kill_and_reap(&mut child);
                return Err(format!("could not start the video reader thread: {e}"));
            }
        };

        Ok(VideoPlayer {
            info,
            out_size: [w as usize, h as usize],
            frame_dur: Duration::from_secs_f32(1.0 / fps),
            rate: 1.0,
            frames_taken: 0,
            child: Some(child),
            rx: Some(rx),
            reader: Some(reader),
            playing: true,
            next_due: None,
        })
    }

    pub fn info(&self) -> &VideoInfo {
        &self.info
    }

    /// Latest decoded frame if a new one is due (respects fps and pause). Loops at the end.
    pub fn poll(&mut self) -> Option<egui::ColorImage> {
        let rx = self.rx.as_ref()?;
        let now = Instant::now();

        let Some(due) = self.next_due else {
            // First frame: show it as soon as it exists, playing or not.
            match rx.try_recv() {
                Ok(frame) => {
                    self.next_due = Some(now + self.frame_dur);
                    self.frames_taken += 1;
                    return Some(frame);
                }
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => return self.decoder_gone(),
            }
        };
        if !self.playing || now < due {
            return None;
        }

        // How many whole frames late we are; drop that many queued frames (if available) to catch up.
        let behind = ((now - due).as_secs_f64() / self.frame_dur.as_secs_f64()) as u32;
        let mut latest = None;
        let mut taken = 0u32;
        let mut gone = false;
        while taken <= behind {
            match rx.try_recv() {
                Ok(frame) => {
                    latest = Some(frame);
                    taken += 1;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    gone = true;
                    break;
                }
            }
        }
        let Some(frame) = latest else {
            // Decoder is behind: stay due and retry next poll. Or it died: stop asking.
            return if gone { self.decoder_gone() } else { None };
        };
        self.frames_taken += u64::from(taken);

        let mut next = due + self.frame_dur * taken;
        if next <= now {
            // Still behind (decoder can't keep up, or the app was asleep): restart the clock.
            next = now + self.frame_dur;
        }
        self.next_due = Some(next);
        Some(frame)
    }

    pub fn set_playing(&mut self, playing: bool) {
        if playing && !self.playing && self.next_due.is_some() {
            // Resume from now instead of "catching up" on the paused time.
            self.next_due = Some(Instant::now() + self.frame_dur);
        }
        self.playing = playing;
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    /// Sets the playback speed (clamped to `MIN_RATE..=MAX_RATE`). The next frame keeps its due time.
    pub fn set_rate(&mut self, rate: f32) {
        let rate = rate.clamp(MIN_RATE, MAX_RATE);
        self.rate = rate;
        self.frame_dur = Duration::from_secs_f32(1.0 / (self.info.fps * rate));
    }

    /// The playback speed (1.0 = normal).
    pub(super) fn rate(&self) -> f32 {
        self.rate
    }

    /// Where in the video the frame on screen is (ms from the start), looping with the video. 0 before the first
    /// frame. A file without a duration counts up without looping.
    pub fn position_ms(&self) -> u64 {
        position_ms(self.frames_taken, self.info.fps, self.info.duration_s)
    }

    /// Time until the next frame is due, for `ctx.request_repaint_after`.
    /// `Some(ZERO)` while waiting for the first frame or when a frame is overdue.
    pub fn next_frame_in(&self) -> Option<Duration> {
        self.rx.as_ref()?;
        match self.next_due {
            None => Some(Duration::ZERO),
            Some(_) if !self.playing => None,
            Some(due) => Some(due.saturating_duration_since(Instant::now())),
        }
    }

    /// ffmpeg exited (corrupt file, killed). Stop polling so `next_frame_in` stops requesting repaints;
    /// the last frame stays on screen.
    fn decoder_gone(&mut self) -> Option<egui::ColorImage> {
        self.rx = None;
        None
    }


    #[cfg(test)]
    fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }
}

impl Drop for VideoPlayer {
    fn drop(&mut self) {
        // Order matters: closing the channel makes a reader blocked on `send` exit; killing ffmpeg
        // closes the pipe so a reader blocked on `read` gets EOF. Then the join cannot hang.
        self.rx = None;
        if let Some(mut child) = self.child.take() {
            kill_and_reap(&mut child);
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// Time of the `frames_taken`-th frame (the one on screen) in a video of `duration_s` (0 = unknown) at `fps`.
fn position_ms(frames_taken: u64, fps: f32, duration_s: f32) -> u64 {
    let shown = frames_taken.saturating_sub(1);
    let at_ms = (shown as f64 * 1000.0 / f64::from(fps)).round() as u64;
    let duration_ms = (f64::from(duration_s) * 1000.0).round() as u64;
    if duration_ms == 0 { at_ms } else { at_ms % duration_ms }
}

/// The frame at `at_ms` as PNG bytes, at the video's own size, for "Grab frame" (DR5.8.3). Blocking: call off the
/// UI thread. Same ffmpeg call as fc-mcp's `video_frame_grab`.
pub fn frame_png(path: &Path, at_ms: u64) -> Result<Vec<u8>, String> {
    let output = Command::new(fc_core::bundled::program("ffmpeg"))
        .args(["-v", "error", "-nostdin", "-ss"])
        .arg(format!("{:.3}", at_ms as f64 / 1000.0))
        .arg("-i")
        .arg(path)
        .args(["-an", "-sn", "-dn", "-frames:v", "1", "-f", "image2pipe", "-c:v", "png", "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| spawn_error("ffmpeg", &e))?;
    if output.stdout.is_empty() {
        return Err(format!("no frame there: {}", first_line(&output.stderr)));
    }
    Ok(output.stdout)
}

/// Grabs one still (at ~10% of the duration) as a poster, scaled to fit `max_side`. Blocking: call off the UI thread.
pub fn poster(path: &Path, max_side: u32) -> Result<egui::ColorImage, String> {
    let info = probe(path)?;
    let (w, h) = fit_even(info.width, info.height, max_side);
    let at = (info.duration_s * 0.1).max(0.0);
    match grab_frame(path, at, w, h) {
        Ok(img) => Ok(img),
        // Some files report a wrong duration or can't seek; the first frame is a fine poster.
        Err(_) if at > 0.0 => grab_frame(path, 0.0, w, h),
        Err(e) => Err(e),
    }
}

fn grab_frame(path: &Path, at_s: f32, w: u32, h: u32) -> Result<egui::ColorImage, String> {
    let out = Command::new(fc_core::bundled::program("ffmpeg"))
        .args(["-v", "error", "-nostdin", "-ss"])
        .arg(format!("{at_s:.3}"))
        .arg("-i")
        .arg(path)
        .args(["-an", "-sn", "-dn", "-frames:v", "1", "-vf"])
        .arg(format!("scale={w}:{h}:flags=bilinear"))
        .args(["-pix_fmt", "rgba", "-f", "rawvideo", "-"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| spawn_error("ffmpeg", &e))?;
    let need = w as usize * h as usize * 4;
    if out.stdout.len() < need {
        return Err(format!(
            "ffmpeg returned no frame for {}: {}",
            path.display(),
            first_line(&out.stderr)
        ));
    }
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        &out.stdout[..need],
    ))
}

/// Reader thread: exact-size frames from the pipe into the channel until EOF or the receiver is gone.
/// Converts to `ColorImage` here so the UI thread only uploads.
fn read_frames(mut stdout: ChildStdout, size: [usize; 2], frame_bytes: usize, tx: SyncSender<egui::ColorImage>) {
    let mut buf = vec![0u8; frame_bytes];
    loop {
        if stdout.read_exact(&mut buf).is_err() {
            return;
        }
        if tx.send(egui::ColorImage::from_rgba_unmultiplied(size, &buf)).is_err() {
            return;
        }
    }
}

fn kill_and_reap(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

fn spawn_error(tool: &str, e: &std::io::Error) -> String {
    if e.kind() == ErrorKind::NotFound {
        format!("`{tool}` not found on PATH; install FFmpeg to play videos")
    } else {
        format!("could not run `{tool}`: {e}")
    }
}

fn first_line(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    s.lines().next().unwrap_or("no error output").trim().to_owned()
}

fn probe(path: &Path) -> Result<VideoInfo, String> {
    let out = Command::new(fc_core::bundled::program("ffprobe"))
        .args(["-v", "error", "-select_streams", "v:0", "-show_entries"])
        .arg("stream=width,height,r_frame_rate,avg_frame_rate:stream_side_data=rotation:stream_tags=rotate:format=duration")
        .args(["-of", "json"])
        .arg(path)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| spawn_error("ffprobe", &e))?;
    if !out.status.success() {
        return Err(format!(
            "ffprobe could not read {}: {}",
            path.display(),
            first_line(&out.stderr)
        ));
    }
    parse_probe(&out.stdout).map_err(|e| format!("{}: {e}", path.display()))
}

fn parse_probe(json: &[u8]) -> Result<VideoInfo, String> {
    let v: Value = serde_json::from_slice(json).map_err(|e| format!("bad ffprobe output: {e}"))?;
    let stream = v["streams"]
        .get(0)
        .ok_or_else(|| "no video stream".to_owned())?;
    let dim = |key: &str| stream[key].as_u64().filter(|&n| n > 0 && n <= 32_768);
    let (Some(mut width), Some(mut height)) = (dim("width"), dim("height")) else {
        return Err("video stream has no size".into());
    };

    // Phones store portrait video as landscape + rotation; ffmpeg autorotates when decoding.
    let rotation = stream["side_data_list"]
        .as_array()
        .and_then(|list| list.iter().find_map(|sd| sd["rotation"].as_f64()))
        .or_else(|| stream["tags"]["rotate"].as_str().and_then(|s| s.parse().ok()))
        .unwrap_or(0.0);
    if (rotation.abs().round() as i64) % 180 == 90 {
        std::mem::swap(&mut width, &mut height);
    }

    let fps = [&stream["avg_frame_rate"], &stream["r_frame_rate"]]
        .into_iter()
        .find_map(|r| r.as_str().and_then(parse_rate))
        .unwrap_or(DEFAULT_FPS)
        .clamp(MIN_FPS, MAX_FPS);

    let duration_s = v["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse::<f32>().ok())
        .filter(|d| d.is_finite() && *d > 0.0)
        .unwrap_or(0.0);

    Ok(VideoInfo {
        width: width as u32,
        height: height as u32,
        duration_s,
        fps,
    })
}

/// "30000/1001" → 29.97. `None` for "0/0", garbage, or non-positive rates.
fn parse_rate(s: &str) -> Option<f32> {
    let (num, den) = s.split_once('/').unwrap_or((s, "1"));
    let (num, den): (f64, f64) = (num.trim().parse().ok()?, den.trim().parse().ok()?);
    let fps = num / den;
    (fps.is_finite() && fps > 0.0).then_some(fps as f32)
}

/// Scales (w, h) down to fit `max_side` (clamped to 2..=1920), never up, keeping aspect; both even.
fn fit_even(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    let max_side = max_side.clamp(2, MAX_SIDE_CAP) as f64;
    let (wf, hf) = (w.max(1) as f64, h.max(1) as f64);
    let scale = (max_side / wf.max(hf)).min(1.0);
    let even = |x: f64| (((x * scale) / 2.0).round() as u32 * 2).max(2);
    (even(wf), even(hf))
}

/// Speed and position of the videos the cache plays (the controls under a selected video read and set them).
/// Speed is per file, like the player, and kept while the app runs; it isn't saved with the board.
impl super::MediaCache {
    /// Sets how fast `asset`'s video plays, `MIN_RATE..=MAX_RATE` (1.0 = normal).
    pub fn set_video_rate(&mut self, asset: &str, rate: f32) {
        let rate = rate.clamp(MIN_RATE, MAX_RATE);
        if rate == 1.0 {
            self.video_rates.remove(asset);
        } else {
            self.video_rates.insert(asset.to_owned(), rate);
        }
        if let Some(player) = self.open_player(asset) {
            player.set_rate(rate);
        }
    }

    pub fn video_rate(&self, asset: &str) -> f32 {
        self.video_rates.get(asset).copied().unwrap_or(1.0)
    }

    /// Position of the frame `asset`'s card shows (ms), while its player is open. `None` shows the poster, which
    /// is taken at a tenth of the video.
    pub fn video_position_ms(&self, asset: &str) -> Option<u64> {
        match self.entries.get(asset).map(|entry| &entry.content) {
            Some(super::Content::Video { player: super::Player::Open(player), .. }) => Some(player.position_ms()),
            _ => None,
        }
    }

    /// Length of `asset`'s video (ms), once its player has read it. `None` while unknown.
    pub fn video_duration_ms(&self, asset: &str) -> Option<u64> {
        match self.entries.get(asset).map(|entry| &entry.content) {
            Some(super::Content::Video { player: super::Player::Open(player), .. }) => {
                let duration_s = player.info().duration_s;
                (duration_s > 0.0).then(|| (f64::from(duration_s) * 1000.0).round() as u64)
            }
            _ => None,
        }
    }

    fn open_player(&mut self, asset: &str) -> Option<&mut VideoPlayer> {
        match self.entries.get_mut(asset).map(|entry| &mut entry.content) {
            Some(super::Content::Video { player: super::Player::Open(player), .. }) => Some(player),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn rates_and_sizes() {
        assert_eq!(parse_rate("15/1"), Some(15.0));
        assert!((parse_rate("30000/1001").unwrap() - 29.97).abs() < 0.01);
        assert_eq!(parse_rate("0/0"), None);
        assert_eq!(parse_rate("abc"), None);
        assert_eq!(fit_even(320, 180, 640), (320, 180)); // never upscale
        assert_eq!(fit_even(1920, 1080, 480), (480, 270));
        assert_eq!(fit_even(1921, 1081, 10_000), (1920, 1080)); // capped at 1920, even
        assert_eq!(fit_even(4000, 3, 100), (100, 2)); // never below 2
    }

    #[test]
    fn the_position_is_the_frame_on_screen_and_loops_with_the_video() {
        assert_eq!(position_ms(0, 25.0, 2.0), 0);
        assert_eq!(position_ms(1, 25.0, 2.0), 0);
        assert_eq!(position_ms(26, 25.0, 2.0), 1000);
        assert_eq!(position_ms(51, 25.0, 2.0), 0, "frame 50 is the first frame again");
        assert_eq!(position_ms(301, 25.0, 0.0), 12_000, "no duration: no loop");
    }

    #[test]
    fn probe_json_rotation_and_fallbacks() {
        let json = br#"{"streams":[{"width":1920,"height":1080,"r_frame_rate":"30/1",
            "avg_frame_rate":"0/0","side_data_list":[{"rotation":-90}]}],"format":{"duration":"N/A"}}"#;
        let info = parse_probe(json).unwrap();
        assert_eq!((info.width, info.height), (1080, 1920));
        assert_eq!(info.fps, 30.0);
        assert_eq!(info.duration_s, 0.0);
        assert!(parse_probe(br#"{"streams":[],"format":{}}"#).is_err());
    }

    /// A 2 s 320x180 15 fps test clip in its own temp dir, removed on drop.
    struct Clip {
        dir: PathBuf,
        path: PathBuf,
    }

    impl Clip {
        /// `None` (test skipped) when ffmpeg/ffprobe are not installed.
        fn new(name: &str) -> Option<Clip> {
            let has = |tool: &str| {
                Command::new(tool)
                    .arg("-version")
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            };
            if !has("ffmpeg") || !has("ffprobe") {
                eprintln!("skipping: ffmpeg/ffprobe not installed");
                return None;
            }
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!("fc-video-{name}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let path = dir.join("out.mp4");
            let ok = Command::new(fc_core::bundled::program("ffmpeg"))
                .args(["-v", "error", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc=size=320x180:rate=15"])
                .args(["-t", "2", "-pix_fmt", "yuv420p"])
                .arg(&path)
                .status()
                .unwrap();
            assert!(ok.success(), "could not generate the test clip");
            Some(Clip { dir, path })
        }
    }

    impl Drop for Clip {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Polls for `window`, returning how many frames came out.
    fn count_frames(p: &mut VideoPlayer, window: Duration) -> usize {
        let end = Instant::now() + window;
        let mut n = 0;
        while Instant::now() < end {
            if let Some(img) = p.poll() {
                assert_eq!(img.size, p.out_size);
                n += 1;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        n
    }

    #[test]
    fn info_matches_clip() {
        let Some(clip) = Clip::new("info") else { return };
        let p = VideoPlayer::open(&clip.path, 640).unwrap();
        let info = p.info();
        assert_eq!((info.width, info.height), (320, 180));
        assert!((info.fps - 15.0).abs() < 0.01, "fps {}", info.fps);
        assert!((info.duration_s - 2.0).abs() < 0.1, "duration {}", info.duration_s);
        assert_eq!(p.out_size, [320, 180]);
    }

    #[test]
    fn poster_has_pixels() {
        let Some(clip) = Clip::new("poster") else { return };
        let img = poster(&clip.path, 160).unwrap();
        assert_eq!(img.size, [160, 90]);
        assert!(img.pixels.iter().any(|c| c.r() > 16 || c.g() > 16 || c.b() > 16));
        assert!(img.pixels.iter().all(|c| c.a() == 255));
    }

    #[test]
    fn plays_then_pauses() {
        let Some(clip) = Clip::new("play") else { return };
        let mut p = VideoPlayer::open(&clip.path, 320).unwrap();
        assert!(p.is_playing());
        let played = count_frames(&mut p, Duration::from_millis(1000));
        assert!(played >= 3, "only {played} frames in 1 s");
        assert!(played <= 20, "{played} frames in 1 s at 15 fps: pacing broken");

        p.set_playing(false);
        assert!(!p.is_playing());
        assert_eq!(p.next_frame_in(), None);
        assert_eq!(count_frames(&mut p, Duration::from_millis(300)), 0);

        p.set_playing(true);
        assert!(count_frames(&mut p, Duration::from_millis(500)) >= 2);
    }

    #[test]
    fn double_speed_takes_frames_twice_as_often() {
        let Some(clip) = Clip::new("rate") else { return };
        let mut p = VideoPlayer::open(&clip.path, 160).unwrap();
        p.set_rate(2.0);
        assert_eq!(p.rate(), 2.0);
        let played = count_frames(&mut p, Duration::from_millis(1000));
        // 15 fps at 2× is 30 frames a second; a slow test machine shows fewer, never more.
        assert!(played > 20, "only {played} frames in 1 s at 2×");
        assert!(played <= 36, "{played} frames in 1 s at 2×: pacing broken");
        assert!(p.position_ms() > 1000, "the position follows the frames taken");
        p.set_rate(100.0);
        assert_eq!(p.rate(), MAX_RATE);
    }

    #[test]
    fn loops_past_the_end() {
        let Some(clip) = Clip::new("loop") else { return };
        let mut p = VideoPlayer::open(&clip.path, 160).unwrap();
        // 2 s clip at 15 fps = 30 frames; 2.6 s of playback needs the loop.
        let n = count_frames(&mut p, Duration::from_millis(2600));
        assert!(n > 32, "only {n} frames: did not loop");
    }

    #[test]
    fn drop_kills_ffmpeg() {
        let Some(clip) = Clip::new("drop") else { return };
        let mut p = VideoPlayer::open(&clip.path, 320).unwrap();
        // Let the pipe fill so ffmpeg is blocked on write and the reader on send.
        let _ = p.poll();
        std::thread::sleep(Duration::from_millis(300));
        let pid = p.pid().unwrap();
        let proc_dir = PathBuf::from(format!("/proc/{pid}"));
        let started = Instant::now();
        drop(p);
        assert!(started.elapsed() < Duration::from_secs(2), "drop hung");
        if cfg!(target_os = "linux") {
            // Reaped by `wait`: no /proc entry, not even a zombie.
            assert!(!proc_dir.exists(), "ffmpeg {pid} still exists after drop");
        }
    }

    #[test]
    fn missing_file_is_an_error() {
        if Clip::new("missing").is_none() {
            return;
        }
        let missing = std::env::temp_dir().join("fc-video-definitely-missing.mp4");
        assert!(VideoPlayer::open(&missing, 320).is_err());
        assert!(poster(&missing, 320).is_err());
    }
}
