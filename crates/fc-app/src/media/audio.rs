//! Sound for audio cards (DR5.9), played by an `ffplay` child process, like videos decode through ffmpeg. Without
//! ffplay the card still shows its cover, title and length, and playing says what is missing.
//!
//! One sound plays at a time: starting another card stops the one before. Pausing stops the process and keeps the
//! position, so playing again starts there. A card with a loop region plays that region over and over. The
//! position is counted by the clock from the moment ffplay started, which is close enough for a progress bar.
//! Lengths come from `ffprobe` on worker threads.
// ponytail: ffplay instead of an audio output crate (rodio and cpal would add a native audio stack to the build).
// The position is the wall clock, and each loop of a region can drift by the time ffplay takes to seek back.

use fc_core::kinds::audio::LoopRegion;
use fc_core::{BoardId, Id};
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How often the frame loop wakes up while a sound plays, to move the progress bar.
const PROGRESS_TICK: Duration = Duration::from_millis(250);
/// How often it wakes up while lengths are being read.
const PROBE_TICK: Duration = Duration::from_millis(100);
/// `ffprobe` runs at once. A board has a few audio cards; each probe takes ~50 ms.
const MAX_PROBES: usize = 2;
/// Paused positions kept (one per card). Past it the oldest are forgotten and those cards start from the top.
const MAX_PAUSED: usize = 64;

/// An audio card, by board and item.
pub type CardKey = (BoardId, Id);

/// What a card plays: its file in `assets/` or its streaming link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AudioSource {
    File(PathBuf),
    /// An `http` or `https` link.
    Url(String),
}

impl AudioSource {
    /// The key lengths are cached by.
    fn key(&self) -> String {
        match self {
            AudioSource::File(path) => path.to_string_lossy().into_owned(),
            AudioSource::Url(url) => url.clone(),
        }
    }

    fn input(&self) -> OsString {
        match self {
            AudioSource::File(path) => path.clone().into_os_string(),
            AudioSource::Url(url) => OsString::from(url),
        }
    }
}

#[derive(Default)]
pub struct AudioPlayer {
    playing: Option<Playing>,
    /// Where each paused card stopped (ms), with when, so the oldest go first past `MAX_PAUSED`.
    paused_at: HashMap<CardKey, (u64, Instant)>,
    /// Length of each source (ms); `None` when ffprobe couldn't tell.
    durations: HashMap<String, Option<u64>>,
    probes: Vec<(String, JoinHandle<Option<u64>>)>,
    /// Why the last play failed, until another play starts. The card's controls show it.
    pub last_error: Option<String>,
}

/// The sound playing now.
struct Playing {
    card: CardKey,
    child: Child,
    started: Instant,
    /// Position ffplay started at (ms).
    from_ms: u64,
    region: Option<LoopRegion>,
    duration_ms: Option<u64>,
}

impl AudioPlayer {
    /// Plays `card` from where it was paused (or from the start of its loop region), or pauses it if it plays.
    pub fn toggle(&mut self, card: CardKey, source: &AudioSource, region: Option<LoopRegion>) {
        if self.is_playing(card) {
            self.pause();
            return;
        }
        let from_ms = self.position_ms(card);
        self.play(card, source, from_ms, region);
    }

    /// Plays `card` from `from_ms` (from its region's start when it loops a region), stopping any other sound.
    pub fn play(&mut self, card: CardKey, source: &AudioSource, from_ms: u64, region: Option<LoopRegion>) {
        self.pause();
        self.last_error = None;
        let duration_ms = self.durations.get(&source.key()).copied().flatten();
        let from_ms = start_ms(from_ms, region, duration_ms);
        // Spawning is a fork and exec (about a millisecond); the sound itself decodes in ffplay.
        match spawn_ffplay(source, from_ms, region) {
            Ok(child) => {
                self.paused_at.remove(&card);
                let started = Instant::now();
                self.playing = Some(Playing { card, child, started, from_ms, region, duration_ms });
            }
            Err(error) => self.last_error = Some(error),
        }
    }

    /// Stops the sound and remembers where it was.
    pub fn pause(&mut self) {
        let Some(mut playing) = self.playing.take() else { return };
        let at_ms = playing.position_ms();
        stop(&mut playing.child);
        self.remember(playing.card, at_ms);
    }

    /// Moves `card` to `at_ms`: playing on from there if it plays, else starting there next time.
    pub fn seek(&mut self, card: CardKey, source: &AudioSource, at_ms: u64, region: Option<LoopRegion>) {
        if self.is_playing(card) {
            self.play(card, source, at_ms, region);
        } else {
            self.remember(card, at_ms);
        }
    }

    pub fn is_playing(&self, card: CardKey) -> bool {
        self.playing.as_ref().is_some_and(|playing| playing.card == card)
    }

    /// Where `card` is (ms): the playing position, the paused one, or 0.
    pub fn position_ms(&self, card: CardKey) -> u64 {
        match &self.playing {
            Some(playing) if playing.card == card => playing.position_ms(),
            _ => self.paused_at.get(&card).map_or(0, |(at_ms, _)| *at_ms),
        }
    }

    /// Length of `source` (ms), once ffprobe has read it. The first call starts reading it on a worker.
    pub fn duration_ms(&mut self, source: &AudioSource) -> Option<u64> {
        let key = source.key();
        if let Some(duration_ms) = self.durations.get(&key) {
            return *duration_ms;
        }
        let is_probing = self.probes.iter().any(|(probing, _)| *probing == key);
        if !is_probing && self.probes.len() < MAX_PROBES {
            let input = source.input();
            let spawned = std::thread::Builder::new().name("fc-audio-probe".to_owned()).spawn(move || probe(&input));
            match spawned {
                Ok(worker) => self.probes.push((key, worker)),
                Err(_) => {
                    self.durations.insert(key, None);
                }
            }
        }
        None
    }

    /// Notices a sound that ended, picks up finished length probes, and keeps the frame loop waking up while a
    /// sound plays or a probe runs. Call once per frame.
    pub fn end_frame(&mut self, ctx: Option<&eframe::egui::Context>) {
        if let Some(playing) = &mut self.playing
            && matches!(playing.child.try_wait(), Ok(Some(_)) | Err(_))
        {
            // It played to the end (or ffplay failed): the next play starts from the top.
            let card = playing.card;
            self.playing = None;
            self.paused_at.remove(&card);
        }
        let probes = std::mem::take(&mut self.probes);
        let (finished, running): (Vec<_>, Vec<_>) = probes.into_iter().partition(|(_, worker)| worker.is_finished());
        self.probes = running;
        for (key, worker) in finished {
            // A probe thread that panicked counts as a length nobody knows.
            let duration_ms = worker.join().unwrap_or(None);
            self.durations.insert(key, duration_ms);
        }
        let Some(ctx) = ctx else { return };
        if self.playing.is_some() {
            ctx.request_repaint_after(PROGRESS_TICK);
        } else if !self.probes.is_empty() {
            ctx.request_repaint_after(PROBE_TICK);
        }
    }

    fn remember(&mut self, card: CardKey, at_ms: u64) {
        if self.paused_at.len() >= MAX_PAUSED
            && let Some(oldest) = self.paused_at.iter().min_by_key(|(_, (_, when))| *when).map(|(key, _)| *key)
        {
            self.paused_at.remove(&oldest);
        }
        self.paused_at.insert(card, (at_ms, Instant::now()));
    }
}

impl Drop for AudioPlayer {
    fn drop(&mut self) {
        if let Some(playing) = &mut self.playing {
            stop(&mut playing.child);
        }
    }
}

impl Playing {
    fn position_ms(&self) -> u64 {
        let elapsed_ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        playing_position_ms(self.from_ms, elapsed_ms, self.region, self.duration_ms)
    }
}

/// Where a play from `from_ms` starts: the region's start when a region loops, the top when `from_ms` is at or
/// past the end.
fn start_ms(from_ms: u64, region: Option<LoopRegion>, duration_ms: Option<u64>) -> u64 {
    if let Some(region) = region {
        return region.start_ms;
    }
    match duration_ms {
        Some(duration_ms) if from_ms >= duration_ms => 0,
        _ => from_ms,
    }
}

/// The position `elapsed_ms` after starting at `from_ms`: wrapped into the loop region, or held at the end.
fn playing_position_ms(from_ms: u64, elapsed_ms: u64, region: Option<LoopRegion>, duration_ms: Option<u64>) -> u64 {
    if let Some(region) = region {
        let length_ms = region.end_ms.saturating_sub(region.start_ms).max(1);
        return region.start_ms + elapsed_ms % length_ms;
    }
    let at_ms = from_ms.saturating_add(elapsed_ms);
    match duration_ms {
        Some(duration_ms) => at_ms.min(duration_ms),
        None => at_ms,
    }
}

/// The ffplay arguments that play `from_ms` on, or the region over and over.
fn ffplay_args(from_ms: u64, region: Option<LoopRegion>) -> Vec<String> {
    let seconds = |ms: u64| format!("{:.3}", ms as f64 / 1000.0);
    let mut args: Vec<String> = ["-nodisp", "-autoexit", "-loglevel", "quiet", "-nostats"].map(String::from).to_vec();
    args.extend(["-ss".to_owned(), seconds(from_ms)]);
    if let Some(region) = region {
        let length_ms = region.end_ms.saturating_sub(region.start_ms);
        args.extend(["-t".to_owned(), seconds(length_ms), "-loop".to_owned(), "0".to_owned()]);
    }
    args
}

fn spawn_ffplay(source: &AudioSource, from_ms: u64, region: Option<LoopRegion>) -> Result<Child, String> {
    Command::new(fc_core::bundled::program("ffplay"))
        .args(ffplay_args(from_ms, region))
        .arg(source.input())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => "ffplay not found; install FFmpeg to play sounds".to_owned(),
            _ => format!("could not run ffplay: {error}"),
        })
}

/// Kills ffplay and reaps it. ffplay exits at once on SIGKILL, so the wait doesn't hold the frame.
fn stop(child: &mut Child) {
    // Either call fails only when ffplay has already exited, which is what we want.
    let _ = child.kill();
    let _ = child.wait();
}

/// Length of a sound (ms) by ffprobe. Blocking: runs on a worker.
fn probe(input: &OsString) -> Option<u64> {
    let output = Command::new(fc_core::bundled::program("ffprobe"))
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "default=noprint_wrappers=1:nokey=1"])
        .arg(input)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    parse_duration_ms(&String::from_utf8_lossy(&output.stdout))
}

/// ffprobe's `12.345000` seconds as milliseconds.
fn parse_duration_ms(text: &str) -> Option<u64> {
    let seconds: f64 = text.trim().parse().ok()?;
    if !seconds.is_finite() || seconds <= 0.0 {
        return None;
    }
    Some((seconds * 1000.0).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REGION: LoopRegion = LoopRegion { start_ms: 2_000, end_ms: 5_000 };

    #[test]
    fn a_loop_region_always_starts_at_its_start_and_wraps() {
        assert_eq!(start_ms(9_000, Some(REGION), Some(10_000)), 2_000);
        assert_eq!(playing_position_ms(2_000, 1_000, Some(REGION), None), 3_000);
        assert_eq!(playing_position_ms(2_000, 3_500, Some(REGION), None), 2_500);
    }

    #[test]
    fn without_a_region_playing_starts_where_it_paused_and_stops_at_the_end() {
        assert_eq!(start_ms(4_000, None, Some(10_000)), 4_000);
        assert_eq!(start_ms(10_000, None, Some(10_000)), 0, "at the end it starts over");
        assert_eq!(playing_position_ms(4_000, 9_000, None, Some(10_000)), 10_000);
        assert_eq!(playing_position_ms(4_000, 9_000, None, None), 13_000);
    }

    #[test]
    fn ffplay_loops_only_a_region() {
        let once = ffplay_args(1_500, None);
        assert!(once.windows(2).any(|pair| pair == ["-ss", "1.500"]));
        assert!(!once.iter().any(|arg| arg == "-loop"));
        let looping = ffplay_args(2_000, Some(REGION));
        assert!(looping.windows(2).any(|pair| pair == ["-t", "3.000"]));
        assert!(looping.windows(2).any(|pair| pair == ["-loop", "0"]));
    }

    #[test]
    fn durations_are_read_in_seconds_and_kept_in_milliseconds() {
        assert_eq!(parse_duration_ms("12.345000\n"), Some(12_345));
        assert_eq!(parse_duration_ms("N/A"), None);
        assert_eq!(parse_duration_ms("0"), None);
    }

    #[test]
    fn paused_positions_are_bounded() {
        let mut player = AudioPlayer::default();
        for item in 0..(MAX_PAUSED as u64 + 10) {
            player.remember((1, item), 1_000);
        }
        assert_eq!(player.paused_at.len(), MAX_PAUSED);
        assert_eq!(player.position_ms((1, MAX_PAUSED as u64 + 9)), 1_000);
    }
}
