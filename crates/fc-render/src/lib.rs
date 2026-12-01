//! Pictures and videos of Frankencanvas boards, for the app and the MCP server alike: [`raster`] turns the SVG
//! export of a design into pixels (resvg, with the shared fonts), [`video`] renders a Motion composition to MP4,
//! GIF, WebM with transparency or a PNG sequence through ffmpeg, and [`lottie`] writes it as a Lottie file with
//! its pictures drawn. Platform work (threads, child processes, files) lives here, not in fc-core.

pub mod lottie;
pub mod raster;
pub mod video;

pub use raster::{Png, add_face, png};
