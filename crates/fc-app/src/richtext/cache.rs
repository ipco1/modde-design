//! Layout cache for displayed rich text. A board shows hundreds of text cards every frame; each is parsed and laid
//! out once per (source, width, zoom step, look) and reused until it changes or falls out of the budget.
//!
//! The zoom is snapped to steps of 1/16 octave (4.4 %), so a zoom animation re-lays out a card about every
//! 3 frames instead of every frame, and the font atlas sees a bounded set of sizes. Text is drawn at the step's size,
//! at most 2.2 % off its exact size, positioned at the exact zoom. The layout's `scale` says which step it used.

use super::layout::{LayoutParams, Mode, RichLayout, layout};
use eframe::egui::{self, mutex::Mutex};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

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
        }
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

    /// The display layout of `source` at `params`, with the scale snapped to its zoom step.
    pub fn get(&mut self, ctx: &egui::Context, source: &str, params: &LayoutParams) -> Arc<RichLayout> {
        let frame = ctx.cumulative_pass_nr();
        self.drop_if_atlas_changed(ctx, frame);
        self.sweep(frame);
        let step = scale_step(params.scale);
        let key = Key {
            source_hash: hash_of(source),
            width_steps: (params.width * WIDTH_STEPS_PER_UNIT).round() as i32,
            scale_step: step,
            look_hash: hash_of(&params.look),
        };
        if let Some(entry) = self.entries.get_mut(&key)
            && entry.source == source
        {
            entry.last_used_frame = frame;
            return entry.layout.clone();
        }
        let snapped = LayoutParams { scale: step_scale(step), ..params.clone() };
        let laid_out = Arc::new(layout(ctx, source, &snapped, Mode::Display));
        self.insert(key, source, laid_out.clone(), frame);
        laid_out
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

#[derive(Clone, Default)]
struct SharedCache(Arc<Mutex<LayoutCache>>);
