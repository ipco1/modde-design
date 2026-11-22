//! Tools for video cards (DR5.8). Videos are media items and have no command of their own: grabbing a frame is an
//! image card and a link (`crate::files::frame_grab`).

use super::{Desc, Tool, parse};
use crate::files::VideoFrameGrab;

pub(super) fn tools() -> Vec<Tool> {
    vec![Tool {
        name: "video_frame_grab",
        desc: Desc::Schema("Grabs a video frame as an image card next to the video."),
        schema: || schemars::schema_for!(VideoFrameGrab),
        run: |server, args| crate::files::frame_grab(server, parse::<VideoFrameGrab>(args)?),
    }]
}
