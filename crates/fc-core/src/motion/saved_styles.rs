//! Saved animation styles (spec MO15.4, MO15.3): the keys of a selection kept under a name on the board, applied
//! later like a preset (`saved_style_apply`), and optionally *linked* (option B of MO15.3): the layer remembers
//! the style it was given ([`StyleLink`]), and when the style is saved again under the same name
//! (`saved_style_save` with `replace`), every linked layer's keys of that style are rewritten. A detached layer
//! (`saved_style_detach`, or applied with `linked: false`) keeps its keys and no longer follows.
//!
//! A style is `keys_copy`'s shape: tracks whose key times count from the first key, with values relative to the
//! design, so it works on any node wherever it is.

use super::apply::CopiedTrack;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Saved styles one board keeps, and the longest name (characters).
pub const MAX_SAVED_STYLES: usize = 200;
pub const MAX_STYLE_NAME_CHARS: usize = 100;

/// A named animation: tracks of keys from time 0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SavedStyle {
    /// Unique on the board, case-insensitively.
    pub name: String,
    pub tracks: Vec<CopiedTrack>,
}

impl SavedStyle {
    /// How long the style plays: its last key's time.
    pub fn duration_ms(&self) -> f32 {
        self.tracks.iter().flat_map(|track| track.keys.iter().map(|key| key.time_ms)).fold(0.0, f32::max)
    }
}

/// A layer that follows a saved style: where in composition time its keys were written (the first key's time).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StyleLink {
    pub style: String,
    pub start_ms: f32,
}
