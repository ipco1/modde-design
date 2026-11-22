//! Rich text on screen (DR6): layout, painting, the layout cache and the editor widget, over the Markdown engine in
//! `fc_core::richtext` (which owns the syntax, the tree and the editing rules).
//!
//! How a card uses it:
//! - Skip text too small to read first (the canvas's level of detail), then ask the app's [`cache::LayoutCache`]
//!   for `get(ctx, source, &LayoutParams { width, scale, look })`. The source is the item's Markdown text.
//! - `RichLayout::paint(painter, top_left, opacity)` draws it; `height()` is the text's height in world units.
//! - `RichLayout::hit(top_left, pointer)` says whether a click is on a checkbox, a toggle arrow or a link. Turn a
//!   checkbox or arrow into an item update with `fc_core::richtext::edit::toggle_check` / `toggle_fold`.
//! - To edit, show [`editor::RichEditor`] at the same place and turn `changed` into an item update.
//!
//! Try it without the canvas: `cargo run -p fc-app --example richtext`.

#![expect(dead_code, reason = "cards start using the engine when the canvas wires it in")]

pub mod cache;
pub mod editor;
pub mod layout;
pub mod look;

#[cfg(test)]
mod tests;
