//! The large page editor (DR5.3): a page card opens its whole text here, edited with `richtext::RichEditor`.
//!
//! [`show`] is called once per frame after the canvas and panels, so the editor draws over the board. Today it
//! draws nothing. Changes go through `Command::Page` (`fc_core::kinds::page`).

use crate::app::FrankApp;
use eframe::egui;

/// What the page editor remembers between frames (the open page, its scroll position).
#[derive(Debug, Default)]
pub struct PageEditorState {}

/// Draws the open page. Nothing yet.
pub fn show(_app: &mut FrankApp, _ctx: &egui::Context) {}
