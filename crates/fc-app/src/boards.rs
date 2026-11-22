//! Board settings and the icon picker (DR2): icon, colour, background, grid and start zoom of a board.
//!
//! [`show`] is called once per frame after the canvas and panels, so its popups draw on top. Today it draws
//! nothing. Changes go through `Command::Board` (`fc_core::board`); colours are picked with `color_picker::pick`.

use crate::app::FrankApp;
use eframe::egui;

/// What board settings remember between frames (which board's settings or icon picker is open).
#[derive(Debug, Default)]
pub struct BoardsState {}

/// Draws the open board settings or icon picker. Nothing yet.
pub fn show(_app: &mut FrankApp, _ctx: &egui::Context) {}
