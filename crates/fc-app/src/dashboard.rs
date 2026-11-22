//! The projects dashboard (DR1): every project as a card with its cover, status and last change.
//!
//! [`show`] is called once per frame after the canvas and panels, so the dashboard can draw over them when it is
//! open. Today it draws nothing. Changes to projects go through `Command::Project` (`fc_core::project_info`).

use crate::app::FrankApp;
use eframe::egui;

/// What the dashboard remembers between frames (open or not, filters, sort order).
#[derive(Debug, Default)]
pub struct DashboardState {}

/// Draws the dashboard when it is open. Nothing yet.
pub fn show(_app: &mut FrankApp, _ctx: &egui::Context) {}
