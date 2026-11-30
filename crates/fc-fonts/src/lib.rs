//! Fonts for Frankencanvas, shared by the app and the MCP server: every font family the user has installed, every
//! Google Fonts family, and copying the files of a font into a project so it travels with it.
//!
//! - [`installed`]: the installed families (fontdb's scan of the system folders plus the user folders it misses),
//!   their styles, the bytes of one face and whether its licence bits let a project carry a copy.
//! - [`catalogue`]: the Google Fonts families (about 1 960, no API key). A snapshot is compiled in, so the list
//!   works offline; [`catalogue::refresh_in_background`] fetches the live list at most once a day into the cache.
//! - [`google`]: downloads the TTF files of a family's styles from Google Fonts on first use, through `fc-net`
//!   (SSRF-safe, size and time limits), and keeps them in the user's cache folder ([`cache::cache_dir`]).
//! - [`obtain`]: the files of a family from wherever it is (installed first, then Google Fonts), copied into a
//!   project's `assets/` as the `project_font_embed` command (`fc_core::project_info::ProjectFontEmbed`).
//! - [`search`]: one search over the project's fonts, the installed ones and Google Fonts (the font picker and
//!   the `font_search` tool).
//! - [`usage`]: the families a board's text uses, and whether the project already carries them.
//!
//! Everything here that touches the disk or the network blocks: call it from a worker thread, never from the UI
//! thread. The first call to [`installed::database`] scans the system's fonts (up to a second on a big machine).

pub mod cache;
pub mod catalogue;
pub mod google;
pub mod installed;
pub mod obtain;
pub mod search;
pub mod usage;

use serde::{Deserialize, Serialize};

/// The weight a family is asked for when nothing says otherwise (regular).
pub const REGULAR: u16 = 400;

/// One style of a family: a weight and whether it is the italic face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Style {
    /// 1–1000, such as 400 for regular and 700 for bold.
    pub weight: u16,
    #[serde(default)]
    pub is_italic: bool,
}

impl Style {
    pub const fn new(weight: u16, is_italic: bool) -> Style {
        Style { weight, is_italic }
    }

    /// The upright face at `weight`.
    pub const fn upright(weight: u16) -> Style {
        Style { weight, is_italic: false }
    }
}

/// The style in `styles` nearest `wanted`: the same slant if there is one, then the closest weight (the heavier
/// one on a tie, as CSS does for weights above 500). `None` when `styles` is empty.
pub fn nearest_style(styles: &[Style], wanted: Style) -> Option<Style> {
    styles.iter().copied().min_by_key(|style| {
        let is_other_slant = style.is_italic != wanted.is_italic;
        let distance = style.weight.abs_diff(wanted.weight);
        let is_lighter = style.weight < wanted.weight;
        (is_other_slant, distance, is_lighter)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearest_style_keeps_the_slant_then_the_closest_weight() {
        let styles = [Style::upright(400), Style::upright(700), Style::new(400, true)];
        assert_eq!(nearest_style(&styles, Style::upright(600)), Some(Style::upright(700)));
        assert_eq!(nearest_style(&styles, Style::new(700, true)), Some(Style::new(400, true)));
        assert_eq!(nearest_style(&styles, Style::upright(520)), Some(Style::upright(400)));
        assert_eq!(nearest_style(&[], Style::upright(400)), None);
    }

    #[test]
    fn a_weight_halfway_between_two_takes_the_heavier_one() {
        let styles = [Style::upright(400), Style::upright(600)];
        assert_eq!(nearest_style(&styles, Style::upright(500)), Some(Style::upright(600)));
    }
}
