//! Exports of a board's items to other formats. Each format gets its own file; `svg.rs` writes SVG (K1), `code.rs` HTML, CSS and Tailwind (K2, K3),
//! `assets_list.rs` the images and logos of a frame for export (K1.4), `board_picture.rs` a sketch of a Draft board for agents that see (DR16.4.5).
//! Exports only read the board: they never change the workspace.

pub mod assets_list;
pub mod board_document;
pub mod board_files;
pub mod board_picture;
pub mod code;
pub mod document;
pub mod lottie;
pub mod preset;
pub mod svg;
