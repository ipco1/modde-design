//! Left island: the user's projects and the tree of boards/folders inside them.
//! Replaces the old Layers sidebar. Milanote + Storyflow style (see docs/research).
//!
//! OWNER: agent `projects-nav` (this file + breadcrumb.rs).
//! Use `app.ws_op(..)` for every workspace change and `app.open_board(id)` to navigate.

use crate::app::FrankApp;
use eframe::egui;
use fc_core::BoardId;

#[derive(Default)]
pub struct ProjectsState {
    pub renaming: Option<BoardId>,
    pub rename_buf: String,
    pub filter: String,
}

pub fn show(app: &mut FrankApp, ui: &mut egui::Ui) {
    ui.heading("Projects");
    let ids = app.ws.projects.clone();
    for id in ids {
        let name = app.ws.board(id).map(|b| b.name.clone()).unwrap_or_default();
        if ui.selectable_label(app.ws.project_of(app.current) == id, name).clicked() {
            app.open_board(id);
        }
    }
}
