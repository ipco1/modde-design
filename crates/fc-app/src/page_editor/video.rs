//! Videos and pictures in the large page editor (DR5.3.3, DR6.6): each media block of the text is a poster with a
//! play mark in the space the layout reserved above its caption line. Click a video to play it in place, click
//! again to stop. A picture (an image or a GIF's first frame) is drawn whole inside the box and has no mark.
//!
//! What a block shows is a file of the project (`![](asset:<file>)`, its kind from its extension: the `/Image` list
//! writes these) or a card (`![](fc://item/<board>/<item>)`, its kind from the card); a card that was deleted shows
//! "Video not found" and the line stays in the text. A page can hold many blocks, so work follows what is on
//! screen: only posters inside the scroll area's clip rectangle are asked of the media cache, they decode at the
//! size shown, and only one video plays at a time. That one is asked for as hovered: the user clicked it, so it
//! plays outside the media cache's budget for the board's videos (`MAX_PLAYING`) and the board's own playback never
//! takes its place.
//!
//! "Add a video from a file" (the page options menu) copies the file into the project on a thread, then puts a
//! video block in the text with `page_video_insert`'s command, below the line the caret is on.

use super::{OpenPage, Shown, board_doc};
use crate::app::FrankApp;
use crate::canvas::paint::{on_scrim, scrim};
use crate::icons::{self, Icon};
use crate::media::{MediaCache, MediaFrame};
use crate::richtext::editor::{self, DrawnText};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Color32, Rect, Sense, vec2};
use fc_core::assets::{self, ImportedAsset};
use fc_core::kinds::PageCommand;
use fc_core::kinds::page::PageVideoInsert;
use fc_core::richtext::VideoSource;
use fc_core::{Command, ItemKind, MediaKind, project};
use std::path::Path;
use std::thread::JoinHandle;

/// Video types the "Add a video" picker offers (the same as a video card's Replace).
const VIDEO_EXTENSIONS: &[&str] = &["mp4", "m4v", "mov", "webm", "mkv", "avi"];
/// Side of the play disc over a poster (points).
const PLAY_DISC: f32 = 48.0;
const PLAY_ICON: f32 = 24.0;

/// What the editor remembers about its videos between frames.
#[derive(Debug, Default)]
pub struct VideoState {
    /// The video playing in place, if any.
    playing: Option<VideoSource>,
    /// A file being copied into the project (off the UI thread).
    upload: Option<Upload>,
}

impl VideoState {
    /// The video playing in place, for tests.
    #[cfg(test)]
    pub(super) fn playing(&self) -> Option<&VideoSource> {
        self.playing.as_ref()
    }
}

#[derive(Debug)]
struct Upload {
    page: OpenPage,
    /// Source line the new video goes before, when the copy started.
    line: usize,
    /// The text of the line above it, to find that place again if the text changes while the file is copied.
    anchor: String,
    handle: JoinHandle<Result<ImportedAsset, String>>,
}

/// The file a media block shows and what it is: its own file (the kind from its extension, a video when the name
/// says nothing), or the file of the card it names (the card's kind). `None` when the card is gone or isn't media.
pub(super) fn media_of<'a>(shown: &'a Shown<'_>, source: &'a VideoSource) -> Option<(&'a str, MediaKind)> {
    match source {
        VideoSource::Asset { asset } => {
            Some((asset.as_str(), fc_core::assets::media_kind_of(asset).unwrap_or(MediaKind::Video)))
        }
        VideoSource::Item { board, item } => {
            let doc = board_doc(shown.ws, shown.doc, shown.open.board, *board)?;
            match &doc.item(*item)?.kind {
                ItemKind::Media { asset, media } => Some((asset.as_str(), *media)),
                _ => None,
            }
        }
    }
}

/// Paints the poster of every video block on screen over the box the layout kept for it, and handles clicks on them.
/// `base` is an id of the text editor, for the posters' own ids.
pub(super) fn paint_posters(
    ui: &mut egui::Ui,
    state: &mut VideoState,
    media: &mut MediaCache,
    shown: &Shown<'_>,
    drawn: &DrawnText,
    base: egui::Id,
) {
    let pixels_per_point = ui.ctx().pixels_per_point();
    for region in drawn.layout.videos() {
        let rect = region.rect.translate(drawn.origin.to_vec2());
        if !ui.clip_rect().intersects(rect) {
            continue;
        }
        let response = ui.interact(rect, base.with(("video", region.line)), Sense::click());
        let is_playing = state.playing.as_ref() == Some(&region.source);
        let block = media_of(shown, &region.source);
        match block {
            Some((asset, kind)) => {
                let display_px = rect.width() * pixels_per_point;
                paint_picture(ui, media, asset, kind, rect, is_playing, display_px);
                if kind != MediaKind::Image {
                    paint_mark(ui.painter(), rect, is_playing, response.hovered());
                }
            }
            None => paint_missing(ui.painter(), rect),
        }
        // A picture has nothing to play: only a video or a GIF answers a click.
        let can_play = block.is_some_and(|(_, kind)| kind != MediaKind::Image);
        let response = if can_play { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
        if response.clicked() && can_play {
            state.playing = if is_playing { None } else { Some(region.source.clone()) };
        }
    }
}

/// The block's picture: a video's poster or its playing frames, an image whole. A grey block while it decodes.
fn paint_picture(
    ui: &mut egui::Ui,
    media: &mut MediaCache,
    asset: &str,
    kind: MediaKind,
    rect: Rect,
    is_playing: bool,
    display_px: f32,
) {
    let ctx = ui.ctx().clone();
    let frame = if is_playing {
        // Hovered, so the budget of the board's videos doesn't hold it back: playing it was an explicit click.
        media.frame_sized(&ctx, asset, kind, true, true, display_px)
    } else {
        media.still_sized(&ctx, asset, kind, display_px)
    };
    match frame {
        MediaFrame::Ready { texture, size } => {
            let (target, uv) = match kind {
                MediaKind::Image => (contained(size, rect), Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0))),
                MediaKind::Video | MediaKind::Gif => (rect, crate::canvas::cover_uv(size, rect.size())),
            };
            // White is the texture's tint (the picture as it is), not a chrome colour.
            let shape =
                egui::epaint::RectShape::filled(target, theme::RADIUS_LG, Color32::WHITE).with_texture(texture, uv);
            ui.painter().add(shape);
        }
        MediaFrame::Loading => {
            widgets::paint_skeleton(ui.painter(), rect, theme::RADIUS_LG);
            ctx.request_repaint();
        }
        MediaFrame::Failed(_) => widgets::paint_skeleton(ui.painter(), rect, theme::RADIUS_LG),
    }
}

/// The largest box of the picture's own proportions that fits inside `rect`, centred in it.
fn contained(natural: egui::Vec2, rect: Rect) -> Rect {
    if natural.x <= 0.0 || natural.y <= 0.0 {
        return rect;
    }
    let scale = (rect.width() / natural.x).min(rect.height() / natural.y);
    Rect::from_center_size(rect.center(), natural * scale)
}

/// The play disc over a still poster; a pause disc over a playing one while the pointer is on it.
fn paint_mark(painter: &egui::Painter, rect: Rect, is_playing: bool, is_hovered: bool) {
    if is_playing && !is_hovered {
        return;
    }
    let icon = if is_playing { Icon::Pause } else { Icon::Play };
    let disc = egui::Rect::from_center_size(rect.center(), vec2(PLAY_DISC, PLAY_DISC));
    painter.rect_filled(disc, PLAY_DISC * 0.5, scrim());
    let mark = egui::Rect::from_center_size(rect.center(), vec2(PLAY_ICON, PLAY_ICON));
    icons::paint(painter, mark, icon, on_scrim());
}

/// A media block whose card is gone (E-03 style: a danger edge, a warning icon and why).
fn paint_missing(painter: &egui::Painter, rect: Rect) {
    painter.rect_filled(rect, theme::RADIUS_LG, theme::bg_hover());
    let edge = egui::Stroke::new(1.0, theme::danger());
    painter.rect_stroke(rect, theme::RADIUS_LG, edge, egui::StrokeKind::Inside);
    let icon_rect = Rect::from_center_size(rect.center() - vec2(0.0, 12.0), vec2(PLAY_ICON, PLAY_ICON));
    icons::paint(painter, icon_rect, Icon::Warning, theme::danger());
    let label_at = rect.center() + vec2(0.0, 16.0);
    let font = theme::regular(theme::UI_MD);
    painter.text(label_at, egui::Align2::CENTER_CENTER, "Video not found", font, theme::text_secondary());
}

/// Asks for a video file and copies it into the project on a thread; [`poll`] puts it in the page when it is there.
pub(super) fn start_upload(app: &mut FrankApp, ctx: &egui::Context, page: OpenPage) {
    if app.page_editor_ui.video.upload.is_some() {
        app.status = "A video is still being added".to_owned();
        return;
    }
    // ponytail: blocking dialog, like the other pickers (import.rs); move them to rfd's async dialog together.
    let Some(path) = rfd::FileDialog::new().add_filter("Videos", VIDEO_EXTENSIONS).pick_file() else { return };
    let content = &app.page_editor_ui.buffers.content;
    let ids = super::EditorIds::new(page);
    let caret = editor::caret_byte(ctx, ids.content, content);
    let line = line_after_caret(content, caret);
    let anchor = content.split('\n').nth(line - 1).unwrap_or_default().to_owned();
    let assets_dir = project::assets_dir(&app.root);
    let spawned = std::thread::Builder::new()
        .name("fc-page-video".into())
        .spawn(move || copy_in(&assets_dir, &path));
    match spawned {
        Ok(handle) => app.page_editor_ui.video.upload = Some(Upload { page, line, anchor, handle }),
        Err(error) => app.status = format!("Could not start copying the video: {error}"),
    }
}

fn copy_in(assets_dir: &Path, path: &Path) -> Result<ImportedAsset, String> {
    let imported = assets::import_file(assets_dir, path).map_err(|error| error.to_string())?;
    if imported.kind != MediaKind::Video {
        return Err(format!("{} is not a video", imported.original_name));
    }
    Ok(imported)
}

/// The source line after the one the caret is on: where a video goes so it doesn't split a paragraph.
fn line_after_caret(text: &str, caret: usize) -> usize {
    let before = &text[..text.floor_char_boundary(caret.min(text.len()))];
    before.matches('\n').count() + 1
}

/// Where the video goes now: below the line it was meant to follow, which may have moved while the file was
/// copied. Of the lines that read like that one, the nearest to where it was; its old place when none does.
fn line_below_anchor(content: &str, anchor: &str, line: usize) -> usize {
    let anchor_index = line.saturating_sub(1);
    let nearest = content
        .split('\n')
        .enumerate()
        .filter(|(_, text)| *text == anchor)
        .min_by_key(|(index, _)| index.abs_diff(anchor_index));
    nearest.map_or(line, |(index, _)| index + 1)
}

/// Picks up a finished copy and puts the video in the page.
pub(super) fn poll(app: &mut FrankApp) {
    let is_done = app.page_editor_ui.video.upload.as_ref().is_some_and(|upload| upload.handle.is_finished());
    if !is_done {
        return;
    }
    let Some(upload) = app.page_editor_ui.video.upload.take() else { return };
    let imported = match upload.handle.join() {
        Ok(Ok(imported)) => imported,
        Ok(Err(error)) => {
            app.status = format!("Could not add the video: {error}");
            return;
        }
        Err(_) => {
            app.status = "The video copy stopped unexpectedly".to_owned();
            return;
        }
    };
    // The page editor holds the text the page has now, when it is the page that is open.
    let buffers = &app.page_editor_ui.buffers;
    let line = match buffers.page {
        Some(open) if open == upload.page => line_below_anchor(&buffers.content, &upload.anchor, upload.line),
        _ => upload.line,
    };
    let caption = Path::new(&imported.original_name).file_stem().map_or(String::new(), |stem| stem.to_string_lossy().into());
    let insert = PageVideoInsert {
        board: upload.page.board,
        item: upload.page.item,
        source: VideoSource::Asset { asset: imported.id },
        caption: caption.replace('\n', " "),
        line: Some(line),
    };
    // A refusal (the page was deleted meanwhile) reaches the status line through `dispatch`.
    let _ = app.dispatch(Command::Page(PageCommand::VideoInsert(insert)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_video_goes_on_the_line_after_the_caret() {
        assert_eq!(line_after_caret("", 0), 1);
        assert_eq!(line_after_caret("one\ntwo\nthree", 5), 2);
        assert_eq!(line_after_caret("one\ntwo", 7), 2);
        assert_eq!(line_after_caret("é\nb", 99), 2, "a caret past the end is the end");
    }

    #[test]
    fn the_video_follows_its_line_when_text_is_added_above_while_the_file_copies() {
        // The caret was on "two" (line index 1), so the video went at line 2.
        assert_eq!(line_below_anchor("one\ntwo\nthree", "two", 2), 2);
        assert_eq!(line_below_anchor("new\nnew\none\ntwo\nthree", "two", 2), 4);
        assert_eq!(line_below_anchor("x\ny\nx\ny", "y", 2), 2, "of equal lines, the nearest to the old place");
        assert_eq!(line_below_anchor("one\nthree", "two", 2), 2, "a line that is gone keeps the old place");
    }
}
