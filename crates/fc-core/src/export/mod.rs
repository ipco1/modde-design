//! Exports of a board's items to other formats. Each format gets its own file; `svg.rs` writes SVG (K1), `code.rs` HTML, CSS and Tailwind (K2, K3).
//! Exports only read the board: they never change the workspace.

pub mod code;
pub mod lottie;
pub mod svg;
