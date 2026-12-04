//! Rich text on screen (DR6): layout, painting, the layout cache and the editor widget, over the Markdown engine in
//! `fc_core::richtext` (which owns the syntax, the tree and the editing rules).
//!
//! How a card uses it (the canvas does this for every card with `Card::rich_text`, in `canvas/rich_card.rs`):
//! - Skip text too small to read first (the canvas's level of detail), then ask the app's shared layout cache
//!   what to draw the source with at `LayoutParams { width, scale, look }` ([`cache::shared_display`]; the
//!   reference at scale 1, [`cache::shared_layout`], is what the card is measured by and whose rows every zoom
//!   keeps, `rows.rs`).
//! - `Shown::place` then `Shown::paint` draw it, sharp at a settled zoom and smooth while it moves (`zoom.rs`);
//!   `RichLayout::height()` is the text's height in world units.
//! - `RichLayout::hit(top_left, pointer)` says whether a click is on a checkbox, a toggle arrow or a link. A
//!   checkbox or arrow becomes `Command::RichText` (`rich_text_check_toggle` / `rich_text_fold_toggle` over MCP).
//! - To edit, show [`editor::RichEditor`] at the same place and turn `changed` into the kind's update command.
//!
//! Try it without the canvas: `cargo run -p fc-app --example richtext`.

pub mod cache;
pub mod editor;
pub mod emoji;
pub mod layout;
pub mod look;
pub mod popup;
pub mod rows;
pub mod zoom;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod zoom_tests;
