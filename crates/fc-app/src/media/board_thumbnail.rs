//! Cached thumbnails of boards (DR1.4.1), shared by the board card on the canvas and the project card on Home.
//!
//! A thumbnail is the board's cards as small blocks, laid out once: each card's place relative to the content's
//! top-left corner, its look, and which picture cards are the largest. Drawing it is then a scale and a loop over
//! at most [`MAX_CARDS`] blocks, with no walk over the board's items.
//!
//! **Keyed by the board's last change.** A layout is kept while the board's `changed` stamp and item count stay the
//! same. Every command that edits a board stamps it, so a change anywhere else in the project doesn't touch the
//! layouts. Undo, redo and restoring a version write boards without a new stamp, so
//! [`BoardThumbnails::mark_all_stale`] (called from `FrankApp::with_history`, the one path they all take) bumps a
//! generation that is part of the key. Two edits inside the same millisecond that leave the item count equal can
//! leave a stale layout until the next edit of that board; that is cosmetic.
//!
//! **Off the per-frame path.** A layout is built when its key changes, at most [`MAX_REBUILDS_PER_FRAME`] per
//! frame. A card whose layout is stale and over budget keeps drawing the old one (or the board's icon, when it has
//! none yet) and the frame asks for another repaint, so a project that changes under 100 board cards refreshes
//! over a few frames instead of in one.
//!
//! **Budgets.** One layout is at most [`MAX_CARDS`] cards of ~40 bytes (8 KB); at most [`MAX_ENTRIES`] layouts are
//! kept (2 MB). There is no time-based eviction: dropping layouts after a pause made every board icon come back for a
//! few frames when the user returned to Home or scrolled back.

use crate::theme::vec;
use eframe::egui::{self, Vec2};
use fc_core::{Aabb, AssetId, Board, BoardId, Document, Item, ItemKind, MediaKind, Rgba};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

/// At most this many cards are laid out, so a huge board costs the same as a full one.
pub const MAX_CARDS: usize = 200;
/// Layouts built in one frame; the others wait for the next frame.
const MAX_REBUILDS_PER_FRAME: usize = 4;
/// Layouts kept. Past it, the ones drawn longest ago go first.
const MAX_ENTRIES: usize = 256;

/// How a card of the board looks as a block.
pub enum ThumbLook {
    Wall,
    /// An image, GIF or video. `picture` is set for images and GIFs, which can be drawn as pictures.
    Media { picture: Option<ThumbPicture> },
    /// Anything else, as a block of the card's fill (applied through the active theme when drawn).
    Card { fill: Rgba },
}

/// The asset a picture card shows.
pub struct ThumbPicture {
    pub asset: AssetId,
    pub kind: MediaKind,
}

/// One card of a thumbnail.
pub struct ThumbCard {
    /// Top-left corner from the content's top-left corner (world units).
    pub min: Vec2,
    /// Size on the board (world units).
    pub size: Vec2,
    pub look: ThumbLook,
}

/// A board's cards laid out for drawing, in the board's back-to-front order.
pub struct BoardThumbnail {
    /// Size of the content's bounding box (world units, at least 1 on each side).
    pub span: Vec2,
    pub cards: Vec<ThumbCard>,
    /// The indices (into `cards`) of the picture cards, the largest first.
    pub pictures_by_area: Vec<usize>,
}

impl BoardThumbnail {
    /// Lays out the first [`MAX_CARDS`] cards of `doc` that are not pen strokes. `None` when there are none.
    pub fn build(doc: &Document) -> Option<BoardThumbnail> {
        let boxes: Vec<(&Item, Aabb)> = doc
            .items
            .iter()
            .filter(|item| !matches!(item.kind, ItemKind::Drawing(_) | ItemKind::Path { .. }))
            .take(MAX_CARDS)
            .map(|item| (item, item.transform.aabb()))
            .collect();
        let bounds = boxes.iter().map(|(_, bounds)| *bounds).reduce(union)?;
        let origin = vec(bounds.min);
        let span = (vec(bounds.max) - origin).max(Vec2::splat(1.0));
        let cards: Vec<ThumbCard> = boxes
            .iter()
            .map(|(item, card_box)| ThumbCard {
                min: vec(card_box.min) - origin,
                size: vec(card_box.max) - vec(card_box.min),
                look: look_of(item),
            })
            .collect();
        let pictures_by_area = largest_pictures_first(&cards);
        Some(BoardThumbnail { span, cards, pictures_by_area })
    }
}

fn union(a: Aabb, b: Aabb) -> Aabb {
    Aabb { min: a.min.min(b.min), max: a.max.max(b.max) }
}

fn look_of(item: &Item) -> ThumbLook {
    match &item.kind {
        ItemKind::Wall { .. } => ThumbLook::Wall,
        ItemKind::Media { asset, media: kind @ (MediaKind::Image | MediaKind::Gif) } => {
            ThumbLook::Media { picture: Some(ThumbPicture { asset: asset.clone(), kind: *kind }) }
        }
        ItemKind::Media { .. } => ThumbLook::Media { picture: None },
        _ => ThumbLook::Card { fill: item.style.fill },
    }
}

fn largest_pictures_first(cards: &[ThumbCard]) -> Vec<usize> {
    let mut pictures: Vec<usize> = (0..cards.len())
        .filter(|&index| matches!(cards[index].look, ThumbLook::Media { picture: Some(_) }))
        .collect();
    let area = |index: &usize| {
        let size = cards[*index].size;
        size.x * size.y
    };
    // Stable, so cards of the same size keep the board's order.
    pictures.sort_by(|a, b| area(b).total_cmp(&area(a)));
    pictures
}

/// What a layout was built from. Equal keys mean the layout is still right.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    /// The board's last change (ms since the Unix epoch), `None` for a board nothing has edited.
    changed_ms: Option<u64>,
    item_count: usize,
    /// The cache's `generation` when the layout was built.
    generation: u64,
}

impl Key {
    fn of(board: &Board, doc: &Document, generation: u64) -> Self {
        let changed_ms = board.changed.as_ref().map(|stamp| stamp.at_ms);
        Key { changed_ms, item_count: doc.items.len(), generation }
    }
}

struct Entry {
    key: Key,
    /// `None`: the board had nothing to show when it was laid out.
    thumbnail: Option<Arc<BoardThumbnail>>,
    last_used: Instant,
}

/// The layouts of the boards drawn lately.
#[derive(Default)]
pub struct BoardThumbnails {
    entries: HashMap<BoardId, Entry>,
    rebuilds_this_frame: usize,
    /// Bumped by [`BoardThumbnails::mark_all_stale`]; part of every layout's key.
    generation: u64,
}

impl BoardThumbnails {
    /// The thumbnail of `board`, whose items are `doc` (the open board's items live outside the workspace, so the
    /// caller passes them). `None` when the board has nothing to show, or when it has no layout yet and this frame's
    /// rebuilds are spent.
    pub fn get(&mut self, ctx: &egui::Context, board: &Board, doc: &Document) -> Option<Arc<BoardThumbnail>> {
        let key = Key::of(board, doc, self.generation);
        let now = Instant::now();
        let previous = self.entries.get_mut(&board.id).map(|entry| {
            entry.last_used = now;
            (entry.key == key, entry.thumbnail.clone())
        });
        match previous {
            Some((true, thumbnail)) => return thumbnail,
            Some((false, stale)) if self.rebuilds_this_frame >= MAX_REBUILDS_PER_FRAME => {
                ctx.request_repaint();
                return stale;
            }
            None if self.rebuilds_this_frame >= MAX_REBUILDS_PER_FRAME => {
                ctx.request_repaint();
                return None;
            }
            Some((false, _)) | None => {}
        }
        self.rebuilds_this_frame += 1;
        let thumbnail = BoardThumbnail::build(doc).map(Arc::new);
        self.entries.insert(board.id, Entry { key, thumbnail: thumbnail.clone(), last_used: now });
        thumbnail
    }

    /// Makes every layout rebuild the next time its card is drawn. Undo, redo and a version restore change boards
    /// without stamping them, so the key can't see it. The old layouts keep drawing until their rebuild (a few per
    /// frame), so nothing flashes.
    pub fn mark_all_stale(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    /// How many times [`mark_all_stale`](Self::mark_all_stale) ran: other caches of what a board looks like (the
    /// design space pictures) key on it too, so undo, redo and a version restore refresh them with the layouts.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Starts the next frame's rebuild budget and drops the layouts drawn longest ago past the cap. Called once per
    /// frame.
    pub fn end_frame(&mut self) {
        self.rebuilds_this_frame = 0;
        let excess = self.entries.len().saturating_sub(MAX_ENTRIES);
        if excess == 0 {
            return;
        }
        let mut by_age: Vec<(Instant, BoardId)> =
            self.entries.iter().map(|(id, entry)| (entry.last_used, *id)).collect();
        by_age.sort();
        for (_, id) in by_age.into_iter().take(excess) {
            self.entries.remove(&id);
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_core::author::{Author, Stamp};
    use fc_core::command::{self, ItemCreate};
    use fc_core::{Command, Workspace, v2};

    fn note(board: BoardId, kind: ItemKind, pos: (f32, f32), size: (f32, f32)) -> Command {
        Command::ItemCreate(ItemCreate {
            board,
            kind,
            pos: Some(v2(pos.0, pos.1)),
            size: Some(v2(size.0, size.1)),
            name: None,
            wall: None,
            index: None,
        })
    }

    fn apply(ws: &mut Workspace, cmd: Command, at_ms: u64) {
        command::apply(ws, &cmd, &Stamp::new(Author::User, at_ms)).unwrap();
    }

    fn image(asset: &str) -> ItemKind {
        ItemKind::Media { asset: asset.to_owned(), media: MediaKind::Image }
    }

    fn note_text() -> ItemKind {
        ItemKind::Note { text: "a".into() }
    }

    #[test]
    fn an_empty_board_has_no_thumbnail() {
        assert!(BoardThumbnail::build(&Document::default()).is_none());
    }

    #[test]
    fn cards_sit_relative_to_the_content_corner_and_pen_strokes_are_left_out() {
        let mut ws = Workspace::default();
        let board = ws.add_project("P");
        apply(&mut ws, note(board, note_text(), (100.0, 50.0), (40.0, 20.0)), 1);
        apply(&mut ws, note(board, note_text(), (300.0, 150.0), (40.0, 20.0)), 2);
        let points = vec![
            fc_core::PathPoint { p: v2(-5_000.0, -5_000.0), handle: v2(0.0, 0.0) },
            fc_core::PathPoint { p: v2(-4_000.0, -4_000.0), handle: v2(0.0, 0.0) },
        ];
        let stroke = command::PathCreate { board, points, closed: false, name: None };
        apply(&mut ws, Command::PathCreate(stroke), 3);
        let thumbnail = BoardThumbnail::build(&ws.board(board).unwrap().doc).unwrap();
        assert_eq!(thumbnail.cards.len(), 2);
        assert_eq!(thumbnail.cards[0].min, Vec2::ZERO);
        assert_eq!(thumbnail.cards[1].min, vec2_of(200.0, 100.0));
        assert_eq!(thumbnail.span, vec2_of(240.0, 120.0));
    }

    fn vec2_of(x: f32, y: f32) -> Vec2 {
        egui::vec2(x, y)
    }

    #[test]
    fn a_huge_board_lays_out_no_more_than_the_card_cap() {
        let mut ws = Workspace::default();
        let board = ws.add_project("P");
        for index in 0..MAX_CARDS + 25 {
            apply(&mut ws, note(board, note_text(), (index as f32 * 50.0, 0.0), (40.0, 40.0)), 1);
        }
        let thumbnail = BoardThumbnail::build(&ws.board(board).unwrap().doc).unwrap();
        assert_eq!(thumbnail.cards.len(), MAX_CARDS);
    }

    #[test]
    fn pictures_are_listed_largest_first_and_only_images_and_gifs_count() {
        let mut ws = Workspace::default();
        let board = ws.add_project("P");
        apply(&mut ws, note(board, image("small"), (0.0, 0.0), (10.0, 10.0)), 1);
        apply(&mut ws, note(board, note_text(), (50.0, 0.0), (500.0, 500.0)), 2);
        apply(&mut ws, note(board, image("big"), (600.0, 0.0), (100.0, 100.0)), 3);
        let video = ItemKind::Media { asset: "clip".into(), media: MediaKind::Video };
        apply(&mut ws, note(board, video, (800.0, 0.0), (900.0, 900.0)), 4);
        let thumbnail = BoardThumbnail::build(&ws.board(board).unwrap().doc).unwrap();
        assert_eq!(thumbnail.pictures_by_area, vec![2, 0]);
    }

    fn board_with_notes(count: usize, at_ms: u64) -> (Workspace, BoardId) {
        let mut ws = Workspace::default();
        let board = ws.add_project("P");
        for index in 0..count {
            apply(&mut ws, note(board, note_text(), (index as f32 * 50.0, 0.0), (40.0, 40.0)), at_ms);
        }
        (ws, board)
    }

    #[test]
    fn a_board_that_did_not_change_keeps_its_layout() {
        let (ws, id) = board_with_notes(3, 10);
        let board = ws.board(id).unwrap();
        let ctx = egui::Context::default();
        let mut cache = BoardThumbnails::default();
        let first = cache.get(&ctx, board, &board.doc).unwrap();
        cache.end_frame();
        let second = cache.get(&ctx, board, &board.doc).unwrap();
        assert!(Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn an_edit_of_the_board_builds_a_new_layout() {
        let (mut ws, id) = board_with_notes(3, 10);
        let ctx = egui::Context::default();
        let mut cache = BoardThumbnails::default();
        let before = cache.get(&ctx, ws.board(id).unwrap(), &ws.board(id).unwrap().doc).unwrap();
        cache.end_frame();
        apply(&mut ws, note(id, note_text(), (500.0, 0.0), (40.0, 40.0)), 20);
        let board = ws.board(id).unwrap();
        let after = cache.get(&ctx, board, &board.doc).unwrap();
        assert!(!Arc::ptr_eq(&before, &after));
        assert_eq!(after.cards.len(), 4);
    }

    #[test]
    fn marking_every_layout_stale_rebuilds_a_board_whose_stamp_did_not_change() {
        // Undo writes the board back without touching its `changed` stamp.
        let (mut ws, id) = board_with_notes(2, 10);
        let ctx = egui::Context::default();
        let mut cache = BoardThumbnails::default();
        let before = cache.get(&ctx, ws.board(id).unwrap(), &ws.board(id).unwrap().doc).unwrap();
        cache.end_frame();
        ws.board_mut(id).unwrap().doc.items[0].transform.pos = v2(900.0, 0.0);
        let board = ws.board(id).unwrap();
        let unmarked = cache.get(&ctx, board, &board.doc).unwrap();
        assert!(Arc::ptr_eq(&before, &unmarked), "without a mark the key sees no change");
        cache.end_frame();
        cache.mark_all_stale();
        let after = cache.get(&ctx, board, &board.doc).unwrap();
        assert!(!Arc::ptr_eq(&before, &after));
        assert_ne!(before.span, after.span);
    }

    #[test]
    fn undoing_a_move_rebuilds_the_layout_once_the_history_path_marks_it() {
        let (mut ws, id) = board_with_notes(2, 10);
        let mut journal = fc_core::Journal::new(&ws);
        let first = ws.board(id).unwrap().doc.items[0].id;
        let moves = vec![command::ItemPos { item: first, pos: v2(900.0, 0.0) }];
        let move_cmd = Command::ItemsMove(command::ItemsMove { board: id, moves, time: 0.0, record: false });
        let stamp = Stamp::new(Author::User, 20);
        journal.apply(&mut ws, &move_cmd, &stamp, fc_core::TransactionKey::Gesture).unwrap();
        let ctx = egui::Context::default();
        let mut cache = BoardThumbnails::default();
        let moved = cache.get(&ctx, ws.board(id).unwrap(), &ws.board(id).unwrap().doc).unwrap();
        cache.end_frame();
        journal.settle(&ws);
        assert!(journal.undo(&mut ws));
        cache.mark_all_stale();
        let board = ws.board(id).unwrap();
        let undone = cache.get(&ctx, board, &board.doc).unwrap();
        assert!(!Arc::ptr_eq(&moved, &undone));
        assert!(undone.span.x < moved.span.x);
    }

    #[test]
    fn rebuilds_per_frame_are_capped_and_a_stale_layout_keeps_drawing_meanwhile() {
        let ctx = egui::Context::default();
        let mut cache = BoardThumbnails::default();
        let mut boards = Vec::new();
        for _ in 0..MAX_REBUILDS_PER_FRAME + 2 {
            let (ws, id) = board_with_notes(2, 10);
            boards.push((ws, id));
        }
        // The same id in every workspace would collide: give each board its own id through a distinct cache entry.
        let mut served = 0;
        for (index, (ws, id)) in boards.iter().enumerate() {
            let mut board = ws.board(*id).unwrap().clone();
            board.id = 1_000 + index as BoardId;
            if cache.get(&ctx, &board, &board.doc).is_some() {
                served += 1;
            }
        }
        assert_eq!(served, MAX_REBUILDS_PER_FRAME, "the boards past the budget wait for the next frame");
        cache.end_frame();
        for (index, (ws, id)) in boards.iter().enumerate() {
            let mut board = ws.board(*id).unwrap().clone();
            board.id = 1_000 + index as BoardId;
            assert!(cache.get(&ctx, &board, &board.doc).is_some());
        }
        assert_eq!(cache.len(), MAX_REBUILDS_PER_FRAME + 2);
    }

    #[test]
    fn layouts_past_the_entry_cap_drop_the_least_recently_drawn() {
        let (ws, id) = board_with_notes(1, 10);
        let ctx = egui::Context::default();
        let mut cache = BoardThumbnails::default();
        for index in 0..MAX_ENTRIES + 10 {
            let mut board = ws.board(id).unwrap().clone();
            board.id = 5_000 + index as BoardId;
            cache.get(&ctx, &board, &board.doc);
            cache.end_frame();
        }
        assert_eq!(cache.len(), MAX_ENTRIES);
    }
}
