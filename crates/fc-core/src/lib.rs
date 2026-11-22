//! Frankencanvas core: framework-agnostic document model.
//!
//! The UI crate only renders and edits this model, so the UI toolkit
//! (egui today, maybe GPUI later) can be swapped without touching the data.

pub mod assets;
pub mod command;
pub mod history;
pub mod math;
pub mod model;
pub mod motion;
pub mod project;
pub mod query;
pub mod remote;
pub mod richtext;
pub mod wall;
pub mod workspace;

pub use assets::{AssetId, MediaKind};
pub use command::{Command, CommandError, Outcome};
pub use history::History;
pub use math::{Aabb, V2, v2};
pub use model::*;
pub use motion::*;
pub use workspace::{Board, BoardId, BoardKind, Workspace};
