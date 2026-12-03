//! Pictures for agents that see (DR16.4.5, DR16.7), returned as MCP image content: one image, GIF, video or image
//! stack card's file (`image_view`, `view.rs`) and a picture of a Draft board, or of a part of it (`board_render`,
//! `render.rs`, drawn by `fc_core::export::board_picture`). Design frames have `design_render` and Motion
//! compositions `composition_frame_render`.
//!
//! Both only read, and neither needs the app: the picture is made from the data and the project's files, so it works
//! offline. Pictures are made small before they travel (an agent's context pays for every pixel), and the small
//! copies of a board's files are made once and kept: `decode.rs` makes one, `pictures.rs` makes many in parallel
//! within a time budget, `cache.rs` keeps them.

mod cache;
mod decode;
mod pictures;
mod render;
mod view;

pub(super) use decode::small_copy;

use super::{Desc, Tool};

/// Sides a call can ask for (pixels).
const MIN_SIDE: u32 = 64;
const MAX_SIDE: u32 = decode::MAX_SIDE;

pub(super) fn tools() -> Vec<Tool> {
    vec![
        Tool {
            name: "image_view",
            desc: Desc::Schema("Returns the picture of an image card."),
            schema: || schemars::schema_for!(view::ImageViewArgs),
            run: view::image_view,
        },
        Tool {
            name: "board_render",
            desc: Desc::Schema("Returns a picture of a Draft board."),
            schema: || schemars::schema_for!(render::BoardRenderArgs),
            run: render::board_render,
        },
    ]
}

pub(super) fn side_or(side: Option<u32>, default: u32) -> Result<u32, String> {
    let side = side.unwrap_or(default);
    if !(MIN_SIDE..=MAX_SIDE).contains(&side) {
        return Err(format!("max_side must be {MIN_SIDE}–{MAX_SIDE} pixels"));
    }
    Ok(side)
}
