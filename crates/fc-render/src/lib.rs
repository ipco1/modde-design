//! Pictures and videos of Frankencanvas boards, for the app and the MCP server alike: [`raster`] turns the SVG
//! export of a design into pixels (resvg, with the shared fonts), [`video`] renders a Motion composition to MP4,
//! GIF, WebM with transparency or a PNG sequence through ffmpeg, and [`lottie`] writes it as a Lottie file with
//! its pictures drawn. Platform work (threads, child processes, files) lives here, not in fc-core.
//! [`space`] pictures a design space for its Draft cards and agents, and [`drawn_image`] bakes the drawings on an
//! image card into its picture. [`presets`] writes a frame's export presets. [`poppler`] reads a PDF's text and draws its pages.

pub mod blur;
pub mod drawn_image;
pub mod lottie;
pub mod poppler;
pub mod presets;
pub mod raster;
pub mod space;
pub mod video;

pub use raster::{Png, add_face, png};
