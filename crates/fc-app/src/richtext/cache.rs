//! Layout cache for displayed rich text. A board shows hundreds of text cards every frame; each is parsed and laid
//! out once per (source, width, scale, look) and reused until it changes or falls out of the budget.
//!
//! Every text has one reference layout, at the scale cards measure at (1, step 0): it decides the rows, and every
//! other layout of the text keeps them (`rows.rs`), so a layout of any scale can stand in for another one, drawn
//! scaled. Which scale a frame asks for comes from `zoom.rs`: the exact scale once it has settled, else the nearest
//! zoom step of 1/16 octave (4.4 %), so a zoom animation re-lays out a card about every 3 frames instead of every
//! frame and the font atlas sees a bounded set of sizes. [`LayoutCache::display`] says how to draw what it returns.
//!
//! Laying out text that isn't cached is the one slow thing a frame can ask of the cache for hundreds of cards at
//! once (an agent just created 500 notes, or the zoom crossed a step). [`LayoutCache::get_within_budget`] and
//! [`LayoutCache::display`] stop laying out once the frame has spent [`LAYOUT_BUDGET_PER_FRAME`], and the
//! cards that wait get their text on the next frames, so the app keeps answering meanwhile.
//!
//! Memory: a text on screen holds its reference and, at rest, its exact layout; while zooming, the steps it passed
//! through stay until the byte budget or [`EVICT_AFTER_FRAMES`] drops them, least recently drawn first.

use super::layout::{LayoutParams, Mode, Pin, RichLayout, layout, layout_pinned};
use super::rows::RowSnap;
use super::zoom::{SettleClock, Shown};
use eframe::egui::{self, mutex::Mutex};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Zoom steps per doubling of the scale.
pub const SCALE_STEPS_PER_OCTAVE: f32 = 16.0;
/// Source bytes kept laid out, over all entries (a byte is at most one character, so this bounds characters too).
/// A laid-out character costs about 170 B (glyph 68 B, 4 vertices and 6 indices 104 B), so 300 000 is about
/// 50 MB. That holds 500 notes of 300 characters at two scales (the reference and the zoom on screen), which
/// covers a heavy board; while zooming, older steps make room for new ones.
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
/// Zoom steps either side of the wanted one that [`LayoutCache::display`] looks in for a stand-in.
const NEAREST_STEPS: i32 = 3;

/// The width is keyed in quarter world units, so float noise doesn't miss the cache.
const WIDTH_STEPS_PER_UNIT: f32 = 4.0;

/// The scale a layout was made at: a zoom step, or an exact scale (its bits) once the zoom settled there.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum ScaleKey {
    Step(i32),
    Exact(u32),
}

/// The reference layout's scale: step 0, one layout point per world unit (`rich_card::MEASURE_SCALE`).
const REFERENCE: ScaleKey = ScaleKey::Step(0);

impl ScaleKey {
    /// The key of exactly `scale`. Scale 1 is the reference itself.
    fn exact(scale: f32) -> ScaleKey {
        if scale == step_scale(0) { REFERENCE } else { ScaleKey::Exact(scale.to_bits()) }
    }

    fn scale(self) -> f32 {
        match self {
            ScaleKey::Step(step) => step_scale(step),
            ScaleKey::Exact(bits) => f32::from_bits(bits),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    source_hash: u64,
    width_steps: i32,
    scale: ScaleKey,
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
    /// Which scales have stopped changing (`zoom.rs`).
    clock: SettleClock,
    /// Layouts made since the cache was created, for the tests that count them.
    #[cfg(test)]
    layouts_made: u64,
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
            clock: SettleClock::default(),
            #[cfg(test)]
            layouts_made: 0,
            spent_frame: 0,
            spent: Duration::ZERO,
        }
    }

    /// Layouts made since the cache was created.
    #[cfg(test)]
    pub fn layouts_made(&self) -> u64 {
        self.layouts_made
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

    /// The layout of `source` at `params`, with the scale snapped to its zoom step. Laid out now when it isn't
    /// cached, whatever the frame has spent. At scale 1 this is the reference layout cards are measured by.
    pub fn get(&mut self, ctx: &egui::Context, source: &str, params: &LayoutParams) -> Arc<RichLayout> {
        let frame = self.begin_frame(ctx);
        let key = key_of(source, params, ScaleKey::Step(scale_step(params.scale)));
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
        let key = key_of(source, params, ScaleKey::Step(scale_step(params.scale)));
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

    /// The text to draw at exactly `params.scale`, and how (see `zoom.rs`): the exact layout once that scale has
    /// settled, the zoom step's layout drawn scaled while it moves. A layout that isn't cached is made only while the
    /// frame has layout time left; after that another scale's layout of the same text stands in, drawn scaled to the
    /// right size (the nearest zoom steps first, then the reference), and a repaint is asked for the wanted one.
    /// `None` when the text was never laid out at all.
    pub fn display(&mut self, ctx: &egui::Context, source: &str, params: &LayoutParams) -> Option<Shown> {
        self.display_with(ctx, source, params, Spend::WithinBudget)
    }

    /// Like [`Self::display`], but the wanted layout is made now whatever the frame has spent. For texts drawn one
    /// or a few at a time (a comment's messages, a table's cells, a line's label).
    pub fn display_now(&mut self, ctx: &egui::Context, source: &str, params: &LayoutParams) -> Shown {
        let shown = self.display_with(ctx, source, params, Spend::Always);
        shown.expect("a layout is always made without a budget")
    }

    /// The layout at exactly `params.scale`, laid out now when it isn't cached: what a settled text draws, for
    /// hit tests (a click comes after the zoom stopped).
    pub fn exact(&mut self, ctx: &egui::Context, source: &str, params: &LayoutParams) -> Arc<RichLayout> {
        let frame = self.begin_frame(ctx);
        let key = key_of(source, params, ScaleKey::exact(params.scale));
        match self.cached(key, source, frame) {
            Some(found) => found,
            None => self.lay_out(ctx, key, source, params, frame),
        }
    }

    /// Whether `scale` has settled (see `zoom.rs`), asking for the repaint that sharpens text once it does.
    pub fn is_settled(&mut self, ctx: &egui::Context, scale: f32) -> bool {
        let frame = self.begin_frame(ctx);
        let now = ctx.input(|input| input.time);
        let remaining = self.clock.remaining(frame, now, scale);
        if !remaining.is_zero() {
            ctx.request_repaint_after(remaining);
        }
        remaining.is_zero()
    }

    fn display_with(
        &mut self,
        ctx: &egui::Context,
        source: &str,
        params: &LayoutParams,
        spend: Spend,
    ) -> Option<Shown> {
        let is_settled = self.is_settled(ctx, params.scale);
        let frame = self.begin_frame(ctx);
        let step = scale_step(params.scale);
        let wanted_scale = if is_settled { ScaleKey::exact(params.scale) } else { ScaleKey::Step(step) };
        let key = key_of(source, params, wanted_scale);
        let shown = |layout: Arc<RichLayout>, is_exact: bool| Shown {
            factor: params.scale / layout.scale,
            is_settled: is_settled && is_exact,
            layout,
        };
        if let Some(found) = self.cached(key, source, frame) {
            return Some(shown(found, true));
        }
        if spend == Spend::Always || self.has_time(frame) {
            return Some(shown(self.lay_out(ctx, key, source, params, frame), true));
        }
        // The wanted layout is made on a later frame: one has to come even if nothing else asks for it.
        ctx.request_repaint();
        let nearest_steps = (1..=NEAREST_STEPS).flat_map(|distance| [step - distance, step + distance]);
        let stand_ins = std::iter::once(step).chain(nearest_steps).map(ScaleKey::Step).chain([REFERENCE]);
        stand_ins.filter(|&scale| scale != wanted_scale).find_map(|scale| {
            let found = self.cached(Key { scale, ..key }, source, frame)?;
            Some(shown(found, false))
        })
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

    /// Lays `source` out at the scale of `key` and caches it, counting the time against `frame`. The reference is
    /// laid out (and cached) first when another scale needs its rows and it isn't cached.
    fn lay_out(
        &mut self,
        ctx: &egui::Context,
        key: Key,
        source: &str,
        params: &LayoutParams,
        frame: u64,
    ) -> Arc<RichLayout> {
        let started = Instant::now();
        let reference_key = Key { scale: REFERENCE, ..key };
        let reference = match self.cached(reference_key, source, frame) {
            Some(found) => found,
            None => {
                let at_reference = LayoutParams { scale: REFERENCE.scale(), ..params.clone() };
                let laid_out = Arc::new(layout(ctx, source, &at_reference, Mode::Display));
                self.count_layout();
                self.insert(reference_key, source, laid_out.clone(), frame);
                laid_out
            }
        };
        let laid_out = if key.scale == REFERENCE {
            reference
        } else {
            let at = LayoutParams { scale: key.scale.scale(), ..params.clone() };
            // A step's layout is drawn scaled; an exact one as it is, on whole pixels.
            let snap = match key.scale {
                ScaleKey::Step(_) => RowSnap::Exact,
                ScaleKey::Exact(_) => RowSnap::ToPixels,
            };
            let pinned = match reference.row_plan() {
                Some(plan) => layout_pinned(ctx, source, &at, Mode::Display, Pin { plan: &plan, snap }),
                None => layout(ctx, source, &at, Mode::Display),
            };
            let pinned = Arc::new(pinned);
            self.count_layout();
            self.insert(key, source, pinned.clone(), frame);
            pinned
        };
        self.start_counting(frame);
        self.spent += started.elapsed();
        laid_out
    }

    fn count_layout(&mut self) {
        #[cfg(test)]
        {
            self.layouts_made += 1;
        }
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

/// Whether a layout that isn't cached may wait for a later frame.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Spend {
    WithinBudget,
    Always,
}

fn key_of(source: &str, params: &LayoutParams, scale: ScaleKey) -> Key {
    Key {
        source_hash: hash_of(source),
        width_steps: (params.width * WIDTH_STEPS_PER_UNIT).round() as i32,
        scale,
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

/// What to draw `source` with at `params.scale`, from the shared cache, within the frame's layout time (see
/// [`LayoutCache::display`]).
pub fn shared_display(ctx: &egui::Context, source: &str, params: &LayoutParams) -> Option<Shown> {
    shared(ctx).lock().display(ctx, source, params)
}

/// What to draw `source` with at `params.scale`, from the shared cache, laid out now if needed (see
/// [`LayoutCache::display_now`]).
pub fn shared_display_now(ctx: &egui::Context, source: &str, params: &LayoutParams) -> Shown {
    shared(ctx).lock().display_now(ctx, source, params)
}

/// The layout of `source` at exactly `params.scale`, from the shared cache (see [`LayoutCache::exact`]).
pub fn shared_exact(ctx: &egui::Context, source: &str, params: &LayoutParams) -> Arc<RichLayout> {
    shared(ctx).lock().exact(ctx, source, params)
}

/// Whether text drawn at `scale` lays out at it exactly (see `zoom.rs`).
pub fn is_settled(ctx: &egui::Context, scale: f32) -> bool {
    shared(ctx).lock().is_settled(ctx, scale)
}

#[derive(Clone, Default)]
struct SharedCache(Arc<Mutex<LayoutCache>>);
