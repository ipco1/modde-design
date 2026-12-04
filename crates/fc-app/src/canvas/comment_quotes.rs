//! The words a comment thread quotes, marked inside the card (DR10.5.1): a tint and an underline behind the words
//! of a note or a text card, found again in the text as it is now, so they follow the words when the text changes
//! and mark nothing when the words were edited away.
//!
//! Once per frame [`publish`] leaves the marks of the board in egui's memory (the card painters have no access to
//! the app), and a card that shows rich text calls [`paint`] under its text. The marks are read from the board only
//! when it changes (`comment_marks.rs`), so a board with no quoted thread costs one lookup in egui's memory for each
//! card it paints. The thread that is selected is marked stronger than the others. Hidden comments
//! (`view_set comments_hidden`) mark nothing.

use super::comment_marks::ThreadMarks;
use crate::app::FrankApp;
use crate::theme;
use eframe::egui::{self, Galley, Painter, Pos2, Stroke};
use fc_core::Id;
use fc_core::kinds::comment::QuoteMark;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Opacity of the tint behind quoted words, and behind the words of the selected thread.
// ponytail: the accent at these opacities; check them against the pen once comments have a frame there.
const MARK_OPACITY: f32 = 0.22;
const SELECTED_MARK_OPACITY: f32 = 0.45;
const MARK_RADIUS: f32 = 2.0;
/// Thickness of the line under quoted words (screen points).
const UNDERLINE_WIDTH: f32 = 1.5;

/// What the card painters mark this frame.
struct FrameMarks {
    /// The egui pass the marks were made for: a canvas that doesn't publish (a presentation) leaves old marks behind,
    /// and they must not show there.
    pass: u64,
    quotes: Arc<BTreeMap<Id, Vec<QuoteMark>>>,
    /// The thread that is selected, whose words are marked stronger.
    selected_thread: Option<Id>,
}

fn memory_id() -> egui::Id {
    egui::Id::unique("fc-comment-quote-marks")
}

/// Works out what to mark this frame and leaves it in egui's memory for the cards. Call before the canvas paints.
pub fn publish(app: &mut FrankApp, ctx: &egui::Context) {
    let marks: &mut ThreadMarks = &mut app.canvas.view.thread_marks;
    marks.refresh(&app.doc, app.current, app.doc_revision);
    let quotes = marks.quotes().clone();
    let is_marked = !app.canvas.view.are_comments_hidden && !quotes.is_empty();
    if !is_marked {
        ctx.data_mut(|data| data.remove::<Arc<FrameMarks>>(memory_id()));
        return;
    }
    let frame = FrameMarks { pass: ctx.cumulative_pass_nr(), quotes, selected_thread: app.sel.single() };
    ctx.data_mut(|data| data.insert_temp(memory_id(), Arc::new(frame)));
}

/// Paints the quoted words of card `item` behind its text. `galley` holds the card's whole text, source and markup
/// included, and its top-left corner is at `origin`. Call before the text itself.
pub fn paint(painter: &Painter, item: Id, galley: &Galley, origin: Pos2, card_opacity: f32) {
    let ctx = painter.ctx();
    let Some(frame) = ctx.data(|data| data.get_temp::<Arc<FrameMarks>>(memory_id())) else { return };
    if frame.pass != ctx.cumulative_pass_nr() {
        return;
    }
    let Some(marks) = frame.quotes.get(&item) else { return };
    for mark in marks {
        let is_selected = frame.selected_thread == Some(mark.thread);
        let strength = if is_selected { SELECTED_MARK_OPACITY } else { MARK_OPACITY };
        let tint = theme::accent().gamma_multiply(strength * card_opacity);
        let line = Stroke::new(UNDERLINE_WIDTH, theme::accent().gamma_multiply(card_opacity));
        for rect in crate::search::range_rects(galley, std::slice::from_ref(&mark.range)) {
            let rect = rect.translate(origin.to_vec2());
            painter.rect_filled(rect, MARK_RADIUS, tint);
            painter.line_segment([rect.left_bottom(), rect.right_bottom()], line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Color32, FontId, Rect, Shape, text::LayoutJob, vec2};
    use fc_core::kinds::comment::{CommentCommand, CommentStart, TextQuote};
    use fc_core::{Command, ItemKind, command};

    /// An app on a board with a note and, if `words` is given, a thread that quotes them. Returns the note and
    /// the thread.
    fn app_with_quote(name: &str, words: Option<&str>) -> (FrankApp, Id, Option<Id>) {
        let dir = std::env::temp_dir().join(format!("fc-comment-quotes-{}-{name}", std::process::id()));
        let mut app = FrankApp::new(Some(dir));
        let create = command::ProjectCreate { name: "Test".into() };
        let board = app.dispatch(Command::ProjectCreate(create)).unwrap().boards[0];
        app.open_board(board);
        let kind = ItemKind::Note { text: "too dark for the cover".into() };
        let item = command::ItemCreate { board, kind, pos: None, size: None, name: None, wall: None, index: None };
        let note = app.dispatch(Command::ItemCreate(item)).unwrap().items[0];
        let thread = words.map(|text| {
            let quote = Some(TextQuote { text: text.into(), start: 0 });
            let start = CommentStart { board, item: Some(note), text: "Hm".into(), quote, ..Default::default() };
            app.dispatch(Command::Comment(CommentCommand::Start(start))).unwrap().items[0]
        });
        (app, note, thread)
    }

    /// The fills of the rectangles painted for the words of `note`, in one frame that publishes the marks first.
    fn tints_painted(app: &mut FrankApp, note: Id, publishes: bool) -> Vec<Color32> {
        let ctx = egui::Context::default();
        let mut tints = Vec::new();
        let screen_rect = Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)));
        let input = egui::RawInput { screen_rect, ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            if publishes {
                publish(app, ui.ctx());
            }
            let galley = ui.painter().layout_job(note_text_job());
            paint(ui.painter(), note, &galley, Pos2::new(10.0, 10.0), 1.0);
        });
        output.textures_delta.clear();
        for clipped in &output.shapes {
            collect_fills(&clipped.shape, &mut tints);
        }
        tints
    }

    /// The note's text as one laid-out job.
    fn note_text_job() -> LayoutJob {
        let font = FontId::proportional(14.0);
        LayoutJob::simple("too dark for the cover".to_owned(), font, Color32::BLACK, 400.0)
    }

    fn collect_fills(shape: &Shape, fills: &mut Vec<Color32>) {
        match shape {
            Shape::Rect(rect) => fills.push(rect.fill),
            Shape::Vec(shapes) => shapes.iter().for_each(|inner| collect_fills(inner, fills)),
            _ => {}
        }
    }

    #[test]
    fn the_quoted_words_are_tinted_behind_the_text_and_the_selected_thread_stronger() {
        let (mut app, note, thread) = app_with_quote("tint", Some("dark"));
        let tint = theme::accent().gamma_multiply(MARK_OPACITY);
        assert_eq!(tints_painted(&mut app, note, true), vec![tint]);
        app.sel.set(thread.unwrap());
        let selected = theme::accent().gamma_multiply(SELECTED_MARK_OPACITY);
        assert_eq!(tints_painted(&mut app, note, true), vec![selected], "the selected thread is marked stronger");
    }

    #[test]
    fn nothing_is_tinted_for_hidden_comments_resolved_threads_words_that_are_gone_or_another_card() {
        let (mut app, note, thread) = app_with_quote("none", Some("dark"));
        assert_eq!(tints_painted(&mut app, note + 100, true), vec![], "another card");
        app.canvas.view.are_comments_hidden = true;
        assert_eq!(tints_painted(&mut app, note, true), vec![], "hidden comments");
        app.canvas.view.are_comments_hidden = false;
        let (board, item) = (app.current, thread.unwrap());
        let resolve = fc_core::kinds::comment::CommentResolve { board, item, is_resolved: true };
        app.dispatch(Command::Comment(CommentCommand::Resolve(resolve))).unwrap();
        assert_eq!(tints_painted(&mut app, note, true), vec![], "resolved thread");

        let (mut app, note, _) = app_with_quote("gone", Some("dark"));
        let rewrite = command::ItemUpdate {
            board: app.current,
            item: note,
            text: Some("far too bright".into()),
            ..Default::default()
        };
        app.dispatch(Command::ItemUpdate(rewrite)).unwrap();
        assert_eq!(tints_painted(&mut app, note, true), vec![], "the words were edited away");
    }

    #[test]
    fn marks_left_by_an_earlier_frame_are_not_painted_by_a_canvas_that_does_not_publish() {
        let (mut app, note, _) = app_with_quote("stale", Some("dark"));
        let ctx = egui::Context::default();
        let run = |publishes: bool, app: &mut FrankApp| {
            let mut fills = Vec::new();
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                if publishes {
                    publish(app, ui.ctx());
                }
                let galley = ui.painter().layout_job(note_text_job());
                paint(ui.painter(), note, &galley, Pos2::ZERO, 1.0);
            });
            output.textures_delta.clear(); // no renderer in tests
            output.shapes.iter().for_each(|clipped| collect_fills(&clipped.shape, &mut fills));
            fills
        };
        assert_eq!(run(true, &mut app).len(), 1, "published this frame");
        assert!(run(false, &mut app).is_empty(), "a presentation never publishes, so it never shows them");
    }
}
