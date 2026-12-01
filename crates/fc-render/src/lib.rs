//! Pictures and videos of Frankencanvas boards, for the app and the MCP server alike: [`raster`] turns the SVG
//! export of a design into pixels (resvg, with the shared fonts), and [`video`] renders a Motion composition to MP4,
//! GIF or a PNG sequence through ffmpeg. Platform work (threads, child processes, files) lives here, not in fc-core.

pub mod raster;
pub mod video;

pub use raster::{Png, add_face, png};
