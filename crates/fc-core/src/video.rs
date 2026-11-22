//! Video helpers shared by the app and the MCP server (DR5.8).
//!
//! Grabbing a frame (DR5.8.3) is two plain commands, so it undoes as one step with whatever else the gesture or
//! the agent's turn did: an `ItemCreate` of an image next to the video ([`frame_create`]), then a `LinkCreate`
//! from the video to it ([`frame_link`]), then, for a video that came from the web, an `ItemUpdate` that copies
//! its origin onto the frame ([`frame_origin`]). Pulling the frame out of the file needs ffmpeg, which lives in
//! the app and in fc-mcp, not here.

use crate::assets::{AssetId, MediaKind};
use crate::command::{CommandError, ItemCreate, ItemUpdate, LinkCreate};
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind};
use crate::wall;
use crate::workspace::BoardId;

/// Gap between a video and the frames grabbed from it (world units).
pub const FRAME_GAP: f32 = 16.0;
/// How many places below the first one a new frame tries before it accepts an overlap.
const MAX_FRAME_SLOTS: usize = 24;

/// The `ItemCreate` for a frame grabbed from `video` at `at_ms`, stored as `asset` with `frame_px` pixels.
///
/// The frame is an image card as wide as the video, with the frame's aspect ratio. In a wall it goes right under
/// the video. On the board it goes right of the video, in the first place down that column that is free.
pub fn frame_create(
    doc: &Document,
    board: BoardId,
    video: Id,
    asset: AssetId,
    frame_px: Option<(u32, u32)>,
    at_ms: u64,
) -> Result<ItemCreate, CommandError> {
    let item = video_item(doc, video)?;
    let width = item.transform.size.x;
    let size = match frame_px {
        Some((frame_width, frame_height)) if frame_width > 0 && frame_height > 0 => {
            v2(width, width * frame_height as f32 / frame_width as f32)
        }
        _ => item.transform.size,
    };
    let name = frame_name(&item.name, at_ms);
    let kind = ItemKind::Media { asset, media: MediaKind::Image };
    if let Some(wall_id) = item.parent.filter(|parent| wall::is_wall(doc, *parent)) {
        let below = wall::children(doc, wall_id).iter().position(|child| *child == video).map(|index| index + 1);
        return Ok(ItemCreate {
            board,
            kind,
            pos: None,
            size: Some(size),
            name: Some(name),
            wall: Some(wall_id),
            index: below,
        });
    }
    let pos = free_slot_right_of(doc, item, size);
    Ok(ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: Some(name), wall: None, index: None })
}

/// The link from the video to its grabbed frame.
pub fn frame_link(board: BoardId, video: Id, frame: Id) -> LinkCreate {
    LinkCreate { board, from: video, to: frame, label: None }
}

/// The `ItemUpdate` that gives a grabbed frame the video's origin (DR5.8.3), so a frame of a video downloaded from
/// the web still says where it came from. `None` when the video has no origin (an uploaded file): the link from
/// the video and the timecode in the frame's name are its source then.
pub fn frame_origin(doc: &Document, board: BoardId, video: Id, frame: Id) -> Option<ItemUpdate> {
    let origin = doc.item(video)?.origin.clone()?;
    Some(ItemUpdate { board, item: frame, origin: Some(Some(origin)), ..Default::default() })
}

/// `m:ss.d` for a time in a video: `0:12.4`, `61:05.0`.
pub fn timecode(at_ms: u64) -> String {
    let tenths = at_ms / 100;
    let seconds = tenths / 10;
    format!("{}:{:02}.{}", seconds / 60, seconds % 60, tenths % 10)
}

fn frame_name(video_name: &str, at_ms: u64) -> String {
    let video_name = video_name.trim();
    if video_name.is_empty() {
        format!("Frame at {}", timecode(at_ms))
    } else {
        format!("{video_name} · {}", timecode(at_ms))
    }
}

fn video_item(doc: &Document, video: Id) -> Result<&Item, CommandError> {
    let Some(item) = doc.item(video) else {
        return Err(CommandError(format!("item {video} does not exist on this board")));
    };
    match item.kind {
        ItemKind::Media { media: MediaKind::Video, .. } => Ok(item),
        _ => Err(CommandError(format!("item {video} is a {}, not a video", item.kind.label()))),
    }
}

/// Center of a `size` box right of `video`, top-aligned with it, moved down a slot at a time past the items in
/// the way (top-level items only; cards in walls move with their wall).
fn free_slot_right_of(doc: &Document, video: &Item, size: V2) -> V2 {
    let bounds = video.transform.aabb();
    let x = bounds.max.x + FRAME_GAP + size.x * 0.5;
    let mut y = bounds.min.y + size.y * 0.5;
    let obstacles: Vec<crate::math::Aabb> =
        doc.items.iter().filter(|item| item.parent.is_none()).map(|item| item.transform.aabb()).collect();
    for _ in 0..MAX_FRAME_SLOTS {
        let slot = crate::math::Aabb::from_points(v2(x, y) - size * 0.5, v2(x, y) + size * 0.5);
        let in_the_way = obstacles.iter().filter(|other| other.intersects(&slot));
        let blocker = in_the_way.map(|other| other.max.y).reduce(f32::max);
        let Some(blocker_bottom) = blocker else { return v2(x, y) };
        y = blocker_bottom + FRAME_GAP + size.y * 0.5;
    }
    v2(x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Command, apply};
    use crate::{Author, Stamp, Workspace};

    fn board_with_video() -> (Workspace, BoardId, Id) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Refs");
        let doc = &mut workspace.board_mut(board).unwrap().doc;
        let kind = ItemKind::Media { asset: "clip.mp4".into(), media: MediaKind::Video };
        let video = doc.add_item(kind, V2::ZERO, v2(280.0, 160.0));
        doc.item_mut(video).unwrap().name = "clip.mp4".into();
        (workspace, board, video)
    }

    fn grab(workspace: &mut Workspace, board: BoardId, video: Id, at_ms: u64) -> Id {
        let doc = &workspace.board(board).unwrap().doc;
        let create = frame_create(doc, board, video, "frame.png".into(), Some((1920, 1080)), at_ms).unwrap();
        let stamp = Stamp::now(Author::User);
        let frame = apply(workspace, &Command::ItemCreate(create), &stamp).unwrap().items[0];
        apply(workspace, &Command::LinkCreate(frame_link(board, video, frame)), &stamp).unwrap();
        frame
    }

    #[test]
    fn a_grabbed_frame_lands_right_of_the_video_linked_from_it() {
        let (mut workspace, board, video) = board_with_video();
        let frame = grab(&mut workspace, board, video, 12_400);
        let doc = &workspace.board(board).unwrap().doc;
        let item = doc.item(frame).unwrap();
        assert_eq!(item.kind, ItemKind::Media { asset: "frame.png".into(), media: MediaKind::Image });
        assert_eq!(item.name, "clip.mp4 · 0:12.4");
        assert_eq!(item.transform.size, v2(280.0, 157.5));
        assert_eq!(item.transform.pos.x, 140.0 + FRAME_GAP + 140.0);
        assert_eq!(item.transform.aabb().min.y, -80.0, "top-aligned with the video");
        assert!(doc.links.iter().any(|link| link.from.item_id() == Some(video) && link.to.item_id() == Some(frame)));
    }

    #[test]
    fn a_second_frame_goes_under_the_first() {
        let (mut workspace, board, video) = board_with_video();
        let first = grab(&mut workspace, board, video, 1000);
        let second = grab(&mut workspace, board, video, 2000);
        let doc = &workspace.board(board).unwrap().doc;
        let (first, second) = (doc.item(first).unwrap().transform, doc.item(second).unwrap().transform);
        assert_eq!(first.pos.x, second.pos.x);
        assert_eq!(second.aabb().min.y, first.aabb().max.y + FRAME_GAP);
    }

    #[test]
    fn a_frame_of_a_web_video_keeps_the_video_origin() {
        let (mut workspace, board, video) = board_with_video();
        let frame = grab(&mut workspace, board, video, 1000);
        let doc = &workspace.board(board).unwrap().doc;
        assert!(frame_origin(doc, board, video, frame).is_none(), "an uploaded video has no origin to copy");

        let origin = crate::origin::Origin::of_url("https://example.com/clip.mp4");
        workspace.board_mut(board).unwrap().doc.item_mut(video).unwrap().origin = Some(origin.clone());
        let doc = &workspace.board(board).unwrap().doc;
        let update = frame_origin(doc, board, video, frame).unwrap();
        apply(&mut workspace, &Command::ItemUpdate(update), &Stamp::now(Author::User)).unwrap();
        let doc = &workspace.board(board).unwrap().doc;
        assert_eq!(doc.item(frame).unwrap().origin, Some(origin));
    }

    #[test]
    fn only_videos_give_frames() {
        let (mut workspace, board, _) = board_with_video();
        let doc = &mut workspace.board_mut(board).unwrap().doc;
        let note = doc.add_item(ItemKind::Note { text: "hi".into() }, V2::ZERO, v2(10.0, 10.0));
        assert!(frame_create(doc, board, note, "f.png".into(), None, 0).is_err());
        assert!(frame_create(doc, board, 999, "f.png".into(), None, 0).is_err());
    }

    #[test]
    fn timecodes_show_minutes_seconds_and_tenths() {
        assert_eq!(timecode(0), "0:00.0");
        assert_eq!(timecode(12_449), "0:12.4");
        assert_eq!(timecode(3_665_000), "61:05.0");
    }
}
