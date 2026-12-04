//! Headless tests of comments at an instant on the Motion screen (MO24): writing one at the playhead, its pins on the
//! ruler and in the viewer, a click on a pin, and replies, edits, deletes, resolving and moving it in time.

use super::*;
use crate::motion::edit;
use crate::motion::tests::Harness;
use eframe::egui::{Key, Modifiers, PointerButton, pos2};
use fc_core::kinds::comment::timed_threads;

/// The Card composition (2000 ms at 60 fps) with the badge fading in, open in Motion.
fn opened(name: &str) -> Harness {
    let mut harness = Harness::new(name);
    harness.app.sel.items = vec![harness.id("badge")];
    edit::styles::apply(&mut harness.app, &edit::styles::QuickStyle::default());
    harness.app.commit_history();
    harness.app.sel.clear();
    harness.frame(vec![]);
    harness
}

fn click(harness: &mut Harness, at: Pos2) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    harness.frame(vec![egui::Event::PointerMoved(at)]);
    harness.frame(vec![button(true)]);
    harness.frame(vec![button(false)]);
    harness.frame(vec![egui::Event::PointerMoved(at)]);
}

/// The timed threads of the open composition as (card, time).
fn timed(harness: &Harness) -> Vec<(Id, TimeAnchor)> {
    timed_threads(&harness.app.doc, harness.composition()).into_iter().map(|thread| (thread.card, thread.time)).collect()
}

fn thread(harness: &Harness, card: Id) -> CommentThread {
    match &harness.app.doc.item(card).unwrap().kind {
        ItemKind::Comment(thread) => thread.clone(),
        other => panic!("not a comment: {other:?}"),
    }
}

/// A timed thread made the way the popover makes one: `comment_start` with a first message.
fn start(harness: &mut Harness, at_ms: f32, spot: Option<Spot>) -> Id {
    let frame = harness.composition().frame;
    let composition = harness.composition().id();
    let time = TimeAnchor { composition: Some(composition), at_ms, ..Default::default() };
    let start = CommentStart { board: harness.app.current, item: Some(frame), text: "Slower?".into(), spot, time: Some(time), ..Default::default() };
    let outcome = harness.app.dispatch(Command::Comment(CommentCommand::Start(start))).unwrap();
    harness.frame(vec![]);
    outcome.items[0]
}

fn ruler_pin(harness: &Harness, at_ms: f32) -> Pos2 {
    let timeline = &harness.app.motion_ui.timeline;
    // The ruler is the top 32 points of the time area; the pin sits 9 up from its bottom.
    pos2(timeline.x_of(at_ms), timeline.area.0.top() + 32.0 - 9.0)
}

#[test]
fn a_comment_written_at_the_playhead_becomes_a_timed_thread_and_the_popover_goes_on_showing_it() {
    let mut harness = opened("comment-write");
    super::super::seek(&mut harness.app, 500.0);
    start_from_ruler(&mut harness.app, pos2(400.0, 300.0));
    harness.frame(vec![]);
    assert!(timed(&harness).is_empty(), "nothing exists until the first message is posted");
    harness.frame(vec![egui::Event::Text("Slower? @kiro".into())]);
    harness.press(Key::Enter, Modifiers::NONE);
    let threads = timed(&harness);
    assert_eq!(threads.len(), 1);
    let (card, time) = threads[0];
    assert_eq!(time.at_ms, 500.0);
    let messages = thread(&harness, card).messages;
    assert_eq!(messages.iter().map(|message| message.text.as_str()).collect::<Vec<_>>(), ["Slower? @kiro"]);
    assert_eq!(harness.app.motion_ui.comments.open_thread(), Some(card), "the popover shows the new thread");
}

#[test]
fn escape_on_an_unwritten_comment_leaves_nothing_behind() {
    let mut harness = opened("comment-escape");
    start_from_ruler(&mut harness.app, pos2(400.0, 300.0));
    harness.frame(vec![]);
    harness.press(Key::Escape, Modifiers::NONE);
    assert!(harness.app.motion_ui.comments.open.is_none());
    assert!(timed(&harness).is_empty());
}

#[test]
fn a_click_on_a_ruler_pin_moves_the_playhead_to_its_time_and_opens_the_thread() {
    let mut harness = opened("comment-ruler-click");
    let card = start(&mut harness, 1_000.0, None);
    super::super::seek(&mut harness.app, 0.0);
    harness.frame(vec![]);
    let pin = ruler_pin(&harness, 1_000.0);
    click(&mut harness, pin);
    assert_eq!(harness.app.motion_ui.playhead_ms, 1_000.0, "the playhead jumps to the comment");
    assert_eq!(harness.app.motion_ui.comments.open_thread(), Some(card));
}

#[test]
fn the_viewer_shows_a_pin_only_while_the_playhead_is_on_the_thread_and_not_when_it_is_resolved() {
    let mut harness = opened("comment-viewer-pin");
    let card = start(&mut harness, 500.0, Some(Spot { x: 0.5, y: 0.5 }));
    super::super::seek(&mut harness.app, 0.0);
    harness.frame(vec![]);
    assert!(harness.app.motion_ui.comments.viewer_pins.is_empty(), "elsewhere in time: no pin");
    super::super::seek(&mut harness.app, 500.0);
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.comments.viewer_pins.len(), 1, "on the thread's time: its pin");
    let pin = harness.app.motion_ui.comments.viewer_pins[0].center();
    assert!(harness.app.motion_ui.comments.is_over_viewer_pin(pin), "the viewer leaves a click there to the pin");
    run(&mut harness.app, Target::Thread(card), Action::Resolve(true));
    harness.frame(vec![]);
    assert!(harness.app.motion_ui.comments.viewer_pins.is_empty(), "a resolved thread shows no pin");
    assert_eq!(timed(&harness).len(), 1, "but it stays on the ruler, dimmed");
}

#[test]
fn a_pin_in_the_viewer_opens_its_thread() {
    let mut harness = opened("comment-viewer-click");
    let card = start(&mut harness, 500.0, Some(Spot { x: 0.5, y: 0.5 }));
    super::super::seek(&mut harness.app, 500.0);
    harness.frame(vec![]);
    let pin = harness.app.motion_ui.comments.viewer_pins[0].center();
    click(&mut harness, pin);
    assert_eq!(harness.app.motion_ui.comments.open_thread(), Some(card));
    assert!(harness.app.motion_ui.comments.open.is_some());
}

#[test]
fn replies_edits_deletes_and_resolving_are_the_board_comment_commands() {
    let mut harness = opened("comment-thread-actions");
    let card = start(&mut harness, 500.0, None);
    let target = Target::Thread(card);
    run(&mut harness.app, target, Action::Post("Agreed, @kiro too".into()));
    assert_eq!(thread(&harness, card).messages.len(), 2);
    let reply = thread(&harness, card).messages[1].id;
    run(&mut harness.app, target, Action::Edit(reply, "Agreed".into()));
    assert_eq!(thread(&harness, card).messages[1].text, "Agreed");
    assert!(thread(&harness, card).messages[1].edited_at_ms.is_some());
    run(&mut harness.app, target, Action::Delete(reply));
    assert_eq!(thread(&harness, card).messages.len(), 1);
    run(&mut harness.app, target, Action::Resolve(true));
    assert!(thread(&harness, card).is_resolved);
    run(&mut harness.app, target, Action::Resolve(false));
    assert!(!thread(&harness, card).is_resolved);
}

#[test]
fn move_to_playhead_keeps_the_point_and_the_layer_and_a_stretch_keeps_its_length() {
    let mut harness = opened("comment-move");
    let frame = harness.composition().frame;
    let composition = harness.composition().id();
    let badge = harness.id("badge");
    let time = TimeAnchor { composition: Some(composition), at_ms: 500.0, end_ms: Some(900.0), layer: Some(badge) };
    let spot = Spot { x: 0.25, y: 0.75 };
    let start = CommentStart { board: harness.app.current, item: Some(frame), text: "x".into(), spot: Some(spot), time: Some(time), ..Default::default() };
    let card = harness.app.dispatch(Command::Comment(CommentCommand::Start(start))).unwrap().items[0];
    super::super::seek(&mut harness.app, 1_000.0);
    run(&mut harness.app, Target::Thread(card), Action::MoveToPlayhead);
    let moved = thread(&harness, card);
    let (_, time) = moved.anchored_time().unwrap();
    assert_eq!((time.at_ms, time.end_ms, time.layer), (1_000.0, Some(1_400.0), Some(badge)));
    assert_eq!(moved.anchored_spot(), Some((frame, spot)));
    super::super::seek(&mut harness.app, 1_900.0);
    run(&mut harness.app, Target::Thread(card), Action::MoveToPlayhead);
    let (_, time) = thread(&harness, card).anchored_time().unwrap();
    assert_eq!((time.at_ms, time.end_ms), (1_900.0, Some(2_000.0)), "the stretch is cut at the composition's end");
}

#[test]
fn a_thread_that_goes_away_closes_its_popover() {
    let mut harness = opened("comment-undo");
    harness.app.commit_history();
    let card = start(&mut harness, 500.0, None);
    harness.app.commit_history();
    open_thread(&mut harness.app, card, 500.0, pos2(400.0, 300.0));
    harness.frame(vec![]);
    assert_eq!(harness.app.motion_ui.comments.open_thread(), Some(card));
    harness.app.undo();
    harness.frame(vec![]);
    assert!(harness.app.motion_ui.comments.open.is_none(), "the thread was undone");
    assert!(timed(&harness).is_empty());
}

#[test]
fn the_mention_text_is_split_so_only_the_mentions_take_the_accent() {
    let job = mention::mention_job("Slower @kiro please", 200.0, theme::regular(theme::UI_SM), theme::text_primary());
    let accented: Vec<&str> = job
        .sections
        .iter()
        .filter(|section| section.format.color == theme::accent_text())
        .map(|section| job.text[section.byte_range.start.0..section.byte_range.end.0].trim())
        .collect();
    assert_eq!(accented, ["@kiro"]);
}
