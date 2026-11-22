//! Frankencanvas core: framework-agnostic document model.
//!
//! The UI crate only renders and edits this model, so the UI toolkit
//! (egui today, maybe GPUI later) can be swapped without touching the data.

pub mod history;
pub mod math;
pub mod model;
pub mod motion;

pub use history::History;
pub use math::{Aabb, V2, v2};
pub use model::*;
pub use motion::*;
