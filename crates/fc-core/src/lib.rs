//! Frankencanvas core: framework-agnostic document model.
//!
//! The UI crate only renders and edits this model, so the UI toolkit
//! (egui today, maybe GPUI later) can be swapped without touching the data.

pub mod bundled;
pub mod arrange;
pub mod assets;
pub mod auto_layout;
pub mod author;
pub mod board;
pub mod branch;
pub mod board_icon;
pub mod board_info;
pub mod board_settings;
pub mod color;
pub mod deep_link;
pub mod favourites;
pub mod formula;
pub mod command;
pub mod components;
pub mod corners;
#[cfg(test)]
mod corners_tests;
pub mod design_import;
pub mod design_tree;
pub mod design_pages;
pub mod export;
pub mod gallery;
pub mod history;
pub mod ids;
pub mod items;
pub mod journal;
pub mod kinds;
pub mod labels;
pub mod layers;
pub mod layout_guides;
pub mod link;
pub mod math;
mod migrate;
pub mod model;
pub mod moodboard;
pub mod motion;
pub mod organisation;
pub mod origin;
pub mod paint;
pub mod projection;
pub mod patch;
pub mod people;
pub mod place;
pub mod project;
mod project_copy;
pub mod project_archive;
pub mod space_card;
pub mod project_dashboard;
pub mod project_pages;
pub mod project_info;
pub mod query;
pub mod reactions;
pub mod ruler_guides;
pub mod remote;
pub mod richtext;
pub mod search;
pub mod select;
pub mod svg;
pub mod typeface;
pub mod typography;
pub mod tray;
pub mod trash;
pub mod vector;
pub mod versions;
pub mod tasks;
pub mod text_metrics;
pub mod templates;
pub mod video;
pub mod variables;
pub mod view_state;
pub mod wall;
pub mod workspace;

pub use assets::{AssetId, MediaKind};
pub use command::{Command, CommandError, Outcome};
pub use author::{Author, Stamp};

pub use journal::{Journal, TransactionKey};
pub use math::{Aabb, V2, v2};
pub use model::*;
pub use motion::*;
pub use workspace::{Board, BoardId, BoardKind, Workspace};
