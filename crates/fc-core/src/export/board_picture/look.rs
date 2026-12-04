//! Colours, sizes and the type scale of the board picture: the app's light theme and the sizes its cards use, so the
//! picture reads like the canvas the user sees.
// ponytail: copied from `theme.rs` (LIGHT) and the cards' constants in fc-app, which fc-core can't read. Change both
// together until the tokens live in one crate.

use crate::model::Rgba;

/// What is behind the cards (`bg/canvas`).
pub(super) const CANVAS: Rgba = Rgba::rgb(0xF5, 0xF5, 0xF5);
pub(super) const WHITE: Rgba = Rgba::rgb(0xFF, 0xFF, 0xFF);
/// A card's hairline (`border/default`).
pub(super) const BORDER: Rgba = Rgba::rgb(0xE6, 0xE6, 0xE6);
/// Body text (`text/primary`).
pub(super) const INK: Rgba = Rgba::rgb(0x1E, 0x1E, 0x1E);
/// Meta text, counts and hints (`text/secondary`, 5.3:1 on white).
pub(super) const INK_MUTED: Rgba = Rgba::rgb(0x6B, 0x6B, 0x6B);
/// Where a picture should be and isn't: its file is missing, unreadable or still being prepared.
pub(super) const PLACEHOLDER: Rgba = Rgba::rgb(0xE4, 0xE4, 0xE7);
/// A video without a poster, and the backing of a badge over a picture.
pub(super) const DARK: Rgba = Rgba::rgb(0x27, 0x27, 0x2A);
/// The dark backing of a badge or a play disc over a picture.
// ponytail: the app's scrim is a theme token (`overlay/scrim`); this is a dark of my pick at about 70 % opacity.
pub(super) const SCRIM: Rgba = Rgba([0x1E, 0x1E, 0x1E, 0xB8]);
/// The tick of a done guide step.
// ponytail: the app has a success colour token; this green is my pick.
pub(super) const DONE_GREEN: Rgba = Rgba::rgb(0x2E, 0x9E, 0x5B);
/// A wall's body. The app paints it as the canvas (`bg/wall`); a touch darker here so a wall reads in a small
/// picture.
// ponytail: #EFEFEF is not a token of the app; the picture is meant to be read small.
pub(super) const WALL_BODY: Rgba = Rgba::rgb(0xEF, 0xEF, 0xEF);
/// The colour of the page-like cards' map and font previews.
pub(super) const MAP_GROUND: Rgba = Rgba::rgb(0xE3, 0xEA, 0xE0);

/// Corner radius of cards and walls (`radius/lg`).
pub(super) const CARD_RADIUS: f32 = 8.0;
/// Corner radius of a board card's tile (`radius/xl`).
pub(super) const TILE_RADIUS: f32 = 12.0;
/// Inner padding of a card's content (world units).
pub(super) const PADDING: f32 = 12.0;
/// Gap between a card's parts (world units).
pub(super) const GAP: f32 = 8.0;

/// Body text and its line height (the type scale of the app's rich text).
pub(super) const BODY: f32 = 14.0;
pub(super) const BODY_LINE: f32 = 20.0;
/// Small text (counts, meta lines) and its line height.
pub(super) const SMALL: f32 = 12.0;
pub(super) const SMALL_LINE: f32 = 16.0;
/// Text smaller than this on screen (pixels) is left out: it can't be read, and a thousand tiny words only slow the
/// render down.
pub(super) const MIN_TEXT_PX: f32 = 4.0;
