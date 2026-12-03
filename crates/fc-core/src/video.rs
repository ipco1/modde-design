//! Video helpers shared by the app and the MCP server (DR5.8).
//!
//! Grabbing a frame (DR5.8.3) is two plain commands, so it undoes as one step with whatever else the gesture or
//! the agent's turn did: an `ItemCreate` of an image next to the video ([`frame_create`]), then a `LinkCreate`
//! from the video to it ([`frame_link`]), then, for a video that came from the web, an `ItemUpdate` that copies
//! its origin onto the frame ([`frame_origin`]). Pulling the frame out of the file needs ffmpeg, which lives in
//! the app and in fc-mcp, not here.
//!
//! A web video card (YouTube, Vimeo) has no file to read, and YouTube forbids downloading one. Its frames are the
//! stills the service publishes ([`WebFrame`]): YouTube's cover and three stills near the start, the middle and
//! the end; Vimeo's cover. [`web_frame_create`] places one like a grabbed frame, credited to the video's page.
// ponytail: public thumbnails instead of a screen capture of the player is the lead's call (owner's open question
// in TODO, "Frames from YouTube / Vimeo"); a capture of any moment needs the player inside the app first.

use crate::assets::{AssetId, MediaKind};
use crate::command::{CommandError, ItemCreate, ItemUpdate, LinkCreate};
use crate::kinds::bookmark::{EmbedProvider, WebEmbed};
use crate::math::{V2, v2};
use crate::model::{Document, Id, Item, ItemKind};
use crate::origin::Origin;
use crate::wall;
use crate::workspace::BoardId;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
    let name = frame_name(&item.name, &timecode(at_ms));
    Ok(placed_frame(doc, board, item, asset, frame_px, name))
}

/// A still a web video's service publishes (DR5.8.3). YouTube has all four; Vimeo only its cover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WebFrame {
    /// The video's thumbnail (its cover picture).
    #[default]
    Cover,
    /// A still from near the start (YouTube picks it, about a quarter in).
    Start,
    /// A still from the middle.
    Middle,
    /// A still from near the end (about three quarters in).
    End,
}

impl WebFrame {
    pub const ALL: [WebFrame; 4] = [WebFrame::Cover, WebFrame::Start, WebFrame::Middle, WebFrame::End];

    /// How the menu and the frame's name say it.
    pub fn label(self) -> &'static str {
        match self {
            WebFrame::Cover => "Cover",
            WebFrame::Start => "Near the start",
            WebFrame::Middle => "Middle",
            WebFrame::End => "Near the end",
        }
    }

    /// The stills `embed`'s service publishes.
    pub fn offered_by(embed: &WebEmbed) -> &'static [WebFrame] {
        match embed.provider {
            EmbedProvider::Youtube => &WebFrame::ALL,
            EmbedProvider::Vimeo => &[WebFrame::Cover],
        }
    }

    /// The picture addresses of this still on YouTube, sharpest first: the HD still only exists for HD videos,
    /// so the 480×360 one is the fallback. Empty for Vimeo, whose cover address comes from its oEmbed answer, and
    /// for a video id that isn't one (a hand-edited file), so no address is built from it.
    pub fn youtube_urls(self, embed: &WebEmbed) -> Vec<String> {
        let is_id = !embed.video_id.is_empty()
            && embed.video_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
        if embed.provider != EmbedProvider::Youtube || !is_id {
            return Vec::new();
        }
        let (sharp, fallback) = match self {
            WebFrame::Cover => ("maxresdefault", "hqdefault"),
            WebFrame::Start => ("maxres1", "hq1"),
            WebFrame::Middle => ("maxres2", "hq2"),
            WebFrame::End => ("maxres3", "hq3"),
        };
        let url = |name: &str| format!("https://i.ytimg.com/vi/{}/{name}.jpg", embed.video_id);
        vec![url(sharp), url(fallback)]
    }
}

/// The `ItemCreate` for still `frame` of the web video card `video`, stored as `asset` with `frame_px` pixels.
/// Placed like [`frame_create`]'s frame. Refused for a card that isn't a web video, or a still its service
/// doesn't publish.
pub fn web_frame_create(
    doc: &Document,
    board: BoardId,
    video: Id,
    asset: AssetId,
    frame_px: Option<(u32, u32)>,
    frame: WebFrame,
) -> Result<ItemCreate, CommandError> {
    let (item, embed) = web_video_item(doc, video)?;
    if !WebFrame::offered_by(embed).contains(&frame) {
        let message = format!("{} gives only a cover picture, not \"{}\"", embed.provider_name(), frame.label());
        return Err(CommandError(message));
    }
    // The video's own title says more than the card's automatic name ("Web video 1").
    let title = match &item.kind {
        ItemKind::Bookmark(bookmark) if !bookmark.title.trim().is_empty() => bookmark.title.clone(),
        _ => item.name.clone(),
    };
    let name = frame_name(&title, &frame.label().to_lowercase());
    Ok(placed_frame(doc, board, item, asset, frame_px, name))
}

/// The web video card `video` and its embed.
pub fn web_video_item(doc: &Document, video: Id) -> Result<(&Item, &WebEmbed), CommandError> {
    let Some(item) = doc.item(video) else {
        return Err(CommandError(format!("item {video} does not exist on this board")));
    };
    if let ItemKind::Bookmark(bookmark) = &item.kind
        && let Some(embed) = &bookmark.embed
    {
        return Ok((item, embed));
    }
    Err(CommandError(format!("item {video} is a {}, not a web video", item.kind.label())))
}

/// An image card for a frame of `video`, as wide as it with the frame's aspect ratio: under it in its wall, else
/// right of it in the first free place down that column.
fn placed_frame(
    doc: &Document,
    board: BoardId,
    item: &Item,
    asset: AssetId,
    frame_px: Option<(u32, u32)>,
    name: String,
) -> ItemCreate {
    let video = item.id;
    let width = item.transform.size.x;
    let size = match frame_px {
        Some((frame_width, frame_height)) if frame_width > 0 && frame_height > 0 => {
            v2(width, width * frame_height as f32 / frame_width as f32)
        }
        _ => item.transform.size,
    };
    let kind = ItemKind::Media { asset, media: MediaKind::Image };
    if let Some(wall_id) = item.parent.filter(|parent| wall::is_wall(doc, *parent)) {
        let below = wall::children(doc, wall_id).iter().position(|child| *child == video).map(|index| index + 1);
        return ItemCreate {
            board,
            kind,
            pos: None,
            size: Some(size),
            name: Some(name),
            wall: Some(wall_id),
            index: below,
        };
    }
    let pos = free_slot_right_of(doc, item, size);
    ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: Some(name), wall: None, index: None }
}

/// The link from the video to its grabbed frame.
pub fn frame_link(board: BoardId, video: Id, frame: Id) -> LinkCreate {
    LinkCreate { board, from: video, to: frame, label: None }
}

/// The `ItemUpdate` that gives a grabbed frame the video's origin (DR5.8.3), so a frame of a video downloaded from
/// the web still says where it came from; a web video card's frame is credited to the video's page. `None` when
/// the video has no origin (an uploaded file): the link from the video and the timecode in the frame's name are
/// its source then.
pub fn frame_origin(doc: &Document, board: BoardId, video: Id, frame: Id) -> Option<ItemUpdate> {
    let item = doc.item(video)?;
    let origin = match (&item.origin, &item.kind) {
        (Some(origin), _) => origin.clone(),
        (None, ItemKind::Bookmark(bookmark)) if bookmark.embed.is_some() => Origin::of_url(&bookmark.url),
        (None, _) => return None,
    };
    Some(ItemUpdate { board, item: frame, origin: Some(Some(origin)), ..Default::default() })
}

/// `m:ss.d` for a time in a video: `0:12.4`, `61:05.0`.
pub fn timecode(at_ms: u64) -> String {
    let tenths = at_ms / 100;
    let seconds = tenths / 10;
    format!("{}:{:02}.{}", seconds / 60, seconds % 60, tenths % 10)
}

/// `clip.mp4 · 0:12.4`, or `Frame at 0:12.4` for a video without a name. `moment` is the timecode or the still.
fn frame_name(video_name: &str, moment: &str) -> String {
    let video_name = video_name.trim();
    if video_name.is_empty() {
        format!("Frame at {moment}")
    } else {
        format!("{video_name} · {moment}")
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

    fn board_with_web_video(url: &str) -> (Workspace, BoardId, Id) {
        let mut workspace = Workspace::default();
        let board = workspace.add_project("Refs");
        let doc = &mut workspace.board_mut(board).unwrap().doc;
        let mut bookmark = crate::kinds::Bookmark::of_url(url);
        bookmark.title = "Fog machine test".into();
        let video = doc.add_item(ItemKind::Bookmark(bookmark), V2::ZERO, v2(320.0, 180.0));
        (workspace, board, video)
    }

    #[test]
    fn a_web_video_frame_lands_right_of_the_card_named_after_the_still_and_credited_to_the_page() {
        let url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
        let (mut workspace, board, video) = board_with_web_video(url);
        let doc = &workspace.board(board).unwrap().doc;
        let create = web_frame_create(doc, board, video, "still.jpg".into(), Some((480, 360)), WebFrame::Middle);
        let create = create.unwrap();
        assert_eq!(create.name.as_deref(), Some("Fog machine test · middle"));
        assert_eq!(create.size, Some(v2(320.0, 240.0)));
        assert_eq!(create.pos.unwrap().x, 160.0 + FRAME_GAP + 160.0);
        let stamp = Stamp::now(Author::User);
        let frame = apply(&mut workspace, &Command::ItemCreate(create), &stamp).unwrap().items[0];
        let doc = &workspace.board(board).unwrap().doc;
        let origin = frame_origin(doc, board, video, frame).unwrap().origin.unwrap().unwrap();
        assert_eq!(origin.url, url);
    }

    #[test]
    fn youtube_offers_four_stills_and_vimeo_only_its_cover() {
        let (workspace, board, video) = board_with_web_video("https://vimeo.com/76979871");
        let doc = &workspace.board(board).unwrap().doc;
        assert!(web_frame_create(doc, board, video, "a".into(), None, WebFrame::Cover).is_ok());
        let refused = web_frame_create(doc, board, video, "a".into(), None, WebFrame::Start).unwrap_err();
        assert!(refused.0.contains("only a cover"), "{refused}");

        let youtube = WebEmbed { provider: EmbedProvider::Youtube, video_id: "dQw4w9WgXcQ".into() };
        assert_eq!(WebFrame::offered_by(&youtube), &WebFrame::ALL);
        assert_eq!(
            WebFrame::Start.youtube_urls(&youtube),
            ["https://i.ytimg.com/vi/dQw4w9WgXcQ/maxres1.jpg", "https://i.ytimg.com/vi/dQw4w9WgXcQ/hq1.jpg"]
        );
        let hostile = WebEmbed { provider: EmbedProvider::Youtube, video_id: "x/../../@evil.com".into() };
        assert!(WebFrame::Cover.youtube_urls(&hostile).is_empty(), "no address from a broken id");
    }

    #[test]
    fn only_web_video_cards_give_web_frames() {
        let (mut workspace, board, uploaded) = board_with_video();
        let doc = &mut workspace.board_mut(board).unwrap().doc;
        let page_kind = ItemKind::Bookmark(crate::kinds::Bookmark::of_url("https://example.com"));
        let page = doc.add_item(page_kind, V2::ZERO, v2(10.0, 10.0));
        assert!(web_frame_create(doc, board, uploaded, "a".into(), None, WebFrame::Cover).is_err());
        assert!(web_frame_create(doc, board, page, "a".into(), None, WebFrame::Cover).is_err());
    }

    #[test]
    fn timecodes_show_minutes_seconds_and_tenths() {
        assert_eq!(timecode(0), "0:00.0");
        assert_eq!(timecode(12_449), "0:12.4");
        assert_eq!(timecode(3_665_000), "61:05.0");
    }
}
