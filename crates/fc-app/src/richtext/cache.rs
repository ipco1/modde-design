//! Layout cache for displayed rich text. A board shows hundreds of text cards every frame; each is parsed and laid
//! out once per (source, width, zoom step, look) and reused until it changes or falls out of the budget.
//!
//! The zoom is snapped to steps of 1/16 octave (4.4 %), so a zoom animation re-lays out a card about every
//! 3 frames instead of every frame, and the font atlas sees a bounded set of sizes. Text is drawn at the step's size,
//! at most 2.2 % off its exact size, positioned at the exact zoom. The layout's `scale` says which step it used.
//!
//! Laying out text that isn't cached is the one slow thing a frame can ask of the cache for hundreds of cards at
//! once (an agent just created 500 notes, or the zoom crossed a step). [`LayoutCache::get_within_budget`] and
//! [`LayoutCache::get_or_nearest`] stop laying out once the frame has spent [`LAYOUT_BUDGET_PER_FRAME`], and the
//! cards that wait get their text on the next frames, so the app keeps answering meanwhile.

use super::layout::{LayoutParams, Mode, RichLayout, layout};
use eframe::egui::{self, mutex::Mutex};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Zoom steps per doubling of the scale.
pub const SCALE_STEPS_PER_OCTAVE: f32 = 16.0;
/// Source bytes kept laid out, over all entries (a byte is at most one character, so this bounds characters too).
/// A laid-out character costs about 170 B (glyph 68 B, 4 vertices and 6 indices 104 B), so 300 000 is about
/// 50 MB. That holds 500 notes of 300 characters at two zoom steps, which covers a heavy board while zooming.
pub const MAX_CACHED_BYTES: usize = 300_000;
/// Entries kept, whatever their size (many short notes).
pub const MAX_ENTRIES: usize = 2_048;
/// An entry not drawn for this many frames is dropped (about 10 s at 60 fps; an idle board draws no frames).
pub const EVICT_AFTER_FRAMES: u64 = 600;
/// How often stale entries are looked for.
const SWEEP_EVERY_FRAMES: u64 = 60;
/// The time one frame may spend laying out text that isn't cached, once it has laid out one. The texts left wait
/// for the next frame, so a hundred new notes take a few frames instead of one long one. A frame always makes
/// one layout, so no text waits for ever.
// ponytail: 6 ms is a third of a 60 fps frame, a guess: `canvas::rich_bench` laid 30 notes out in 12 ms in a debug
// build. Measure it in a release build on a board of 1 500 notes and tune.
pub const LAYOUT_BUDGET_PER_FRAME: Duration = Duration::from_millis(6);
/// Zoom steps either side of the wanted one that [`LayoutCache::get_or_nearest`] looks in for a stand-in.
const NEAREST_STEPS: i32 = 3;

/// The width is keyed in quarter world units, so float noise doesn't miss the cache.
const WIDTH_STEPS_PER_UNIT: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    source_hash: u64,
    width_steps: i32,
    scale_step: i32,
    look_hash: u64,
}

struct Entry {
    /// Kept to rule out hash collisions.
    source: String,
    layout: Arc<RichLayout>,
    last_used_frame: u64,
}

/// The cache. One per app; the canvas asks it for every visible text card.
pub struct LayoutCache {
    entries: HashMap<Key, Entry>,
    cached_bytes: usize,
    max_bytes: usize,
    max_entries: usize,
    last_sweep_frame: u64,
    /// The font atlas the cached galleys point into, checked once per frame.
    atlas: Option<AtlasMark>,
    atlas_checked_frame: Option<u64>,
    /// How long one frame may spend on layouts that aren't cached (see [`LAYOUT_BUDGET_PER_FRAME`]).
    layout_budget: Duration,
    /// The frame `spent` counts for, and the time its layouts took.
    spent_frame: u64,
    spent: Duration,
}

/// What tells a font atlas apart from the one before it. egui builds a new atlas when fonts are added (a font card
/// loads its faces, `swatch_font::fonts`) or the text options change, and clears it when it gets full; galleys laid
/// out before point at glyphs that are no longer there and draw as scrambled letters.
#[derive(Clone, Debug, PartialEq)]
struct AtlasMark {
    font_count: usize,
    options: egui::epaint::text::TextOptions,
    fill_ratio: f32,
}

impl AtlasMark {
    fn of(ctx: &egui::Context) -> AtlasMark {
        ctx.fonts(|fonts| AtlasMark {
            font_count: fonts.definitions().font_data.len(),
            options: *fonts.options(),
            fill_ratio: fonts.font_atlas_fill_ratio(),
        })
    }

    /// Whether `now` is a different atlas: other fonts or options, or emptied (it only fills up otherwise).
    fn is_replaced_by(&self, now: &AtlasMark) -> bool {
        self.font_count != now.font_count || self.options != now.options || now.fill_ratio < self.fill_ratio
    }
}

impl Default for LayoutCache {
    fn default() -> Self {
        LayoutCache::with_budget(MAX_CACHED_BYTES, MAX_ENTRIES)
    }
}

/// The zoom step for `scale` (see the module docs).
pub fn scale_step(scale: f32) -> i32 {
    (scale.max(f32::MIN_POSITIVE).log2() * SCALE_STEPS_PER_OCTAVE).round() as i32
}

/// The scale a step stands for.
pub fn step_scale(step: i32) -> f32 {
    (step as f32 / SCALE_STEPS_PER_OCTAVE).exp2()
}

/// The layout time a new cache gives a frame. Tests lay out every text a frame asks for, as a heavily loaded test
/// machine would otherwise cut frames short, unless a test sets its own budget.
const fn default_layout_budget() -> Duration {
    if cfg!(test) { Duration::MAX } else { LAYOUT_BUDGET_PER_FRAME }
}

impl LayoutCache {
    pub fn with_budget(max_bytes: usize, max_entries: usize) -> Self {
        LayoutCache {
            entries: HashMap::new(),
            cached_bytes: 0,
            max_bytes,
            max_entries,
            last_sweep_frame: 0,
            atlas: None,
            atlas_checked_frame: None,
            layout_budget: default_layout_budget(),
            spent_frame: 0,
            spent: Duration::ZERO,
        }
    }

    /// Sets the time a frame may spend on layouts that aren't cached.
    #[cfg(test)]
    pub fn set_layout_budget(&mut self, budget: Duration) {
        self.layout_budget = budget;
    }

    /// Drops every layout when the font atlas was replaced or emptied since the last frame, so no galley points
    /// into an old atlas.
    fn drop_if_atlas_changed(&mut self, ctx: &egui::Context, frame: u64) {
        if self.atlas_checked_frame == Some(frame) {
            return;
        }
        self.atlas_checked_frame = Some(frame);
        let now = AtlasMark::of(ctx);
        if self.atlas.as_ref().is_some_and(|before| before.is_replaced_by(&now)) {
            self.entries.clear();
            self.cached_bytes = 0;
        }
        self.atlas = Some(now);
    }

    /// The display layout of `source` at `params`, with the scale snapped to its zoom step. Laid out now when it
    /// isn't cached, whatever the frame has spent.
    pub fn get(&mut self, ctx: &egui::Context, source: &str, params: &LayoutParams) -> Arc<RichLayout> {
        let frame = self.begin_frame(ctx);
        let key = key_of(source, params);
        match self.cached(key, source, frame) {
            Some(found) => found,
            None => self.lay_out(ctx, key, source, params, frame),
        }
    }

    /// Like [`Self::get`], but a layout that isn't cached is made only while the frame has layout time left, and is
    /// `None` after that, with a repaint asked: the caller draws without it and asks again next frame. For the
    /// exact layout a card is sized by, which no other can stand in for.
    pub fn get_within_budget(
        &mut self,
        ctx: &egui::Context,
        source: &str,
        params: &LayoutParams,
    ) -> Option<Arc<RichLayout>> {
        let frame = self.begin_frame(ctx);
        let key = key_of(source, params);
        if let Some(found) = self.cached(key, source, frame) {
            return Some(found);
        }
        if !self.has_time(frame) {
            // The text is laid out on a later frame: one has to come even if nothing else asks for it.
            ctx.request_repaint();
            return None;
        }
        Some(self.lay_out(ctx, key, source, params, frame))
    }

    /// Like [`Self::get_within_budget`], but when the frame has no layout time left, the layout of the same text at
    /// the nearest zoom step that is cached stands in (up to [`NEAREST_STEPS`] away, drawn a few percent too big or
    /// small for a frame or two) instead of nothing, and a repaint is asked for the exact one. For text drawn while
    /// zooming.
    pub fn get_or_nearest(
        &mut self,
        ctx: &egui::Context,
        source: &str,
        params: &LayoutParams,
    ) -> Option<Arc<RichLayout>> {
        let frame = self.begin_frame(ctx);
        let key = key_of(source, params);
        if let Some(found) = self.cached(key, source, frame) {
            return Some(found);
        }
        if self.has_time(frame) {
            return Some(self.lay_out(ctx, key, source, params, frame));
        }
        // The exact layout is made on a later frame: one has to come even if nothing else asks for it.
        ctx.request_repaint();
        (1..=NEAREST_STEPS)
            .flat_map(|distance| [key.scale_step - distance, key.scale_step + distance])
            .find_map(|scale_step| self.cached(Key { scale_step, ..key }, source, frame))
    }

    /// Checks the font atlas and sweeps stale entries, once per frame. Returns the frame's number.
    fn begin_frame(&mut self, ctx: &egui::Context) -> u64 {
        let frame = ctx.cumulative_pass_nr();
        self.drop_if_atlas_changed(ctx, frame);
        self.sweep(frame);
        frame
    }

    /// The layout under `key` if it is cached for exactly this `source`, marked as used in `frame`.
    fn cached(&mut self, key: Key, source: &str, frame: u64) -> Option<Arc<RichLayout>> {
        let entry = self.entries.get_mut(&key).filter(|entry| entry.source == source)?;
        entry.last_used_frame = frame;
        Some(entry.layout.clone())
    }

    /// Whether `frame` may make another layout: it has made none yet, or has not used its budget up.
    fn has_time(&mut self, frame: u64) -> bool {
        self.start_counting(frame);
        self.spent.is_zero() || self.spent < self.layout_budget
    }

    /// Lays `source` out at the step of `key` and caches it, counting the time against `frame`.
    fn lay_out(
        &mut self,
        ctx: &egui::Context,
        key: Key,
        source: &str,
        params: &LayoutParams,
        frame: u64,
    ) -> Arc<RichLayout> {
        let started = Instant::now();
        let snapped = LayoutParams { scale: step_scale(key.scale_step), ..params.clone() };
        let laid_out = Arc::new(layout(ctx, source, &snapped, Mode::Display));
        self.start_counting(frame);
        self.spent += started.elapsed();
        self.insert(key, source, laid_out.clone(), frame);
        laid_out
    }

    /// Starts `spent` from zero when `frame` is not the frame it was counting.
    fn start_counting(&mut self, frame: u64) {
        if self.spent_frame != frame {
            self.spent_frame = frame;
            self.spent = Duration::ZERO;
        }
    }

    /// Entries held now.
    #[cfg_attr(not(test), expect(dead_code, reason = "read by the tests and the rich text demo"))]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Source bytes held now (see [`MAX_CACHED_BYTES`]).
    #[cfg_attr(not(test), expect(dead_code, reason = "read by the tests and the rich text demo"))]
    pub fn cached_bytes(&self) -> usize {
        self.cached_bytes
    }

    fn insert(&mut self, key: Key, source: &str, layout: Arc<RichLayout>, frame: u64) {
        let entry = Entry { source: source.to_owned(), layout, last_used_frame: frame };
        if let Some(replaced) = self.entries.insert(key, entry) {
            self.cached_bytes -= replaced.source.len();
        }
        self.cached_bytes += source.len();
        self.evict_over_budget(frame);
    }

    /// Drops the least recently drawn entries until the budget holds. Entries drawn in this frame stay even past
    /// the budget: evicting them would lay the same cards out again next frame, on every frame, while more text is
    /// on screen than the budget holds. The overshoot goes on the next frame's inserts or the sweep.
    fn evict_over_budget(&mut self, frame: u64) {
        while self.cached_bytes > self.max_bytes || self.entries.len() > self.max_entries {
            let oldest = self.entries.iter().min_by_key(|(_, entry)| entry.last_used_frame);
            let Some((&oldest, entry)) = oldest else { return };
            if entry.last_used_frame == frame {
                return;
            }
            if let Some(removed) = self.entries.remove(&oldest) {
                self.cached_bytes -= removed.source.len();
            }
        }
    }

    fn sweep(&mut self, frame: u64) {
        if frame < self.last_sweep_frame + SWEEP_EVERY_FRAMES {
            return;
        }
        self.last_sweep_frame = frame;
        let mut freed = 0;
        self.entries.retain(|_, entry| {
            let is_fresh = frame.saturating_sub(entry.last_used_frame) < EVICT_AFTER_FRAMES;
            if !is_fresh {
                freed += entry.source.len();
            }
            is_fresh
        });
        self.cached_bytes -= freed;
    }
}

fn key_of(source: &str, params: &LayoutParams) -> Key {
    Key {
        source_hash: hash_of(source),
        width_steps: (params.width * WIDTH_STEPS_PER_UNIT).round() as i32,
        scale_step: scale_step(params.scale),
        look_hash: hash_of(&params.look),
    }
}

fn hash_of(value: &(impl Hash + ?Sized)) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

/// The app's one layout cache, kept in egui's memory so every card reaches it through the `Context` (cards don't
/// get the app). Clone the handle, then lock it only around `get`.
pub fn shared(ctx: &egui::Context) -> Arc<Mutex<LayoutCache>> {
    let key = egui::Id::unique("fc-rich-text-layout-cache");
    ctx.data_mut(|data| data.get_temp_mut_or_default::<SharedCache>(key).0.clone())
}

/// The display layout of `source` from the shared cache (see [`LayoutCache::get`]).
pub fn shared_layout(ctx: &egui::Context, source: &str, params: &LayoutParams) -> Arc<RichLayout> {
    let cache = shared(ctx);
    let mut cache = cache.lock();
    cache.get(ctx, source, params)
}

/// The layout of `source` from the shared cache while the frame has layout time left, else `None` (see
/// [`LayoutCache::get_within_budget`]).
pub fn shared_layout_within_budget(
    ctx: &egui::Context,
    source: &str,
    params: &LayoutParams,
) -> Option<Arc<RichLayout>> {
    shared(ctx).lock().get_within_budget(ctx, source, params)
}

/// The layout of `source` from the shared cache, or the nearest zoom step's when the frame has no layout time left
/// (see [`LayoutCache::get_or_nearest`]).
pub fn shared_layout_or_nearest(ctx: &egui::Context, source: &str, params: &LayoutParams) -> Option<Arc<RichLayout>> {
    shared(ctx).lock().get_or_nearest(ctx, source, params)
}

#[derive(Clone, Default)]
struct SharedCache(Arc<Mutex<LayoutCache>>);
