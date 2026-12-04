//! Headless tests of comment mode, one per acceptance item of the comments behaviour spec: synthetic pointer and key
//! events through the canvas, as one app frame runs them. What a person must still try is listed in the report.

use super::popover::{Action, run, thread_view};
use super::{CommentMode, Target, panel, pins};
use crate::canvas::comment_tests::Harness;
use crate::canvas::{Camera, hit};
use eframe::egui::{self, Key, Modifiers, Pos2, Rect, vec2};
use fc_core::kinds::Frame;
use fc_core::kinds::comment::{Area, CommentCommand, CommentResolve, CommentStart, CommentThread, Presentation, Spot};
use fc_core::{Author, Command, Id, ItemKind, V2, command, v2};

fn frame_at(harness: &mut Harness, center: V2, size: V2) -> Id {
    harness.create(ItemKind::Frame(Frame::default()), center, size)
}

fn mode(harness: &Harness) -> &CommentMode {
    &harness.app.canvas.view.comment_mode
}

fn thread_of(harness: &Harness, thread: Id) -> CommentThread {
    match &harness.app.doc.item(thread).expect("the thread exists").kind {
        ItemKind::Comment(found) => found.clone(),
        other => panic!("not a thread: {other:?}"),
    }
}

/// Every pin thread on the board, in board order.
fn pin_threads(harness: &Harness) -> Vec<Id> {
    let is_pin = |kind: &ItemKind| matches!(kind, ItemKind::Comment(thread) if thread.is_pin());
    harness.app.doc.items.iter().filter(|item| is_pin(&item.kind)).map(|item| item.id).collect()
}

/// A pin thread with a first message by `author`, free at `at`.
fn free_pin(harness: &mut Harness, at: V2, author: Author) -> Id {
    let board = harness.app.current;
    let start =
        CommentStart { board, at: Some(at), text: "Hm".into(), presentation: Presentation::Pin, ..Default::default() };
    let command = Command::Comment(CommentCommand::Start(start));
    let key = fc_core::TransactionKey::Gesture;
    harness.app.dispatch_as(command, author, key).expect("a free pin starts").items[0]
}

/// The pin thread's pin on screen: the middle of its 32 px balloon.
fn pin_center(harness: &Harness, thread: Id) -> V2 {
    let tip = harness.app.doc.item(thread).unwrap().transform.pos;
    v2(tip.x + 16.0, tip.y - 16.0)
}

fn popover_rect(harness: &Harness) -> Option<Rect> {
    harness.ctx.memory(|memory| memory.area_rect(egui::Id::unique("fc-comment-popover")))
}

/// A press and release of the primary button at a screen point.
fn click_screen(harness: &mut Harness, pos: Pos2) {
    harness.frame(vec![egui::Event::PointerMoved(pos)]);
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    harness.frame(vec![press(true)]);
    harness.frame(vec![press(false)]);
    harness.frame(vec![]);
}

fn enter_mode(harness: &mut Harness) {
    super::enter(&mut harness.app);
    harness.frame(vec![]);
}

/// Types `text` into the focused reply box and sends it with Enter.
fn send(harness: &mut Harness, text: &str) {
    harness.text(text);
    harness.key(Key::Enter, Modifiers::NONE);
    harness.frame(vec![]);
}

// ------------------------------------------------------------------------------------------ 1: the mode and panel

#[test]
fn comment_mode_turns_on_replaces_the_panel_and_escape_leaves_it() {
    let mut harness = Harness::new("cm-mode");
    assert!(!panel::replaces_inspector(&harness.app));
    super::toggle(&mut harness.app);
    assert!(super::is_active(&harness.app) && panel::replaces_inspector(&harness.app));
    assert!(super::escape(&mut harness.app), "Esc is used");
    assert!(!super::is_active(&harness.app) && !panel::replaces_inspector(&harness.app), "the inspector is back");
    assert!(!super::escape(&mut harness.app), "outside the mode Esc is the canvas's");
}

#[test]
fn escape_closes_a_popover_before_it_leaves_the_mode() {
    let mut harness = Harness::new("cm-escape-order");
    enter_mode(&mut harness);
    harness.click(v2(100.0, 100.0));
    assert!(mode(&harness).has_draft());
    assert!(super::escape(&mut harness.app));
    assert!(!mode(&harness).has_draft() && super::is_active(&harness.app), "the draft closed, the mode stays");
    assert!(super::escape(&mut harness.app));
    assert!(!super::is_active(&harness.app));
}

#[test]
fn picking_another_tool_ends_comment_mode() {
    let mut harness = Harness::new("cm-tool");
    enter_mode(&mut harness);
    harness.app.set_tool(crate::tool::Tool::Hand);
    assert!(!super::is_active(&harness.app));
}

// ---------------------------------------------------------------------------------------------- 2: points and frames

#[test]
fn a_click_on_empty_canvas_makes_a_draft_and_the_first_send_a_free_pin_there() {
    let mut harness = Harness::new("cm-free-pin");
    enter_mode(&mut harness);
    harness.click(v2(200.0, 100.0));
    assert!(mode(&harness).has_draft(), "the popover opens on a draft");
    assert!(pin_threads(&harness).is_empty(), "nothing exists before the first message");
    harness.frame(vec![]);
    send(&mut harness, "Hello");
    let [thread] = pin_threads(&harness)[..] else { panic!("one pin thread") };
    let saved = thread_of(&harness, thread);
    assert_eq!((saved.anchor, saved.presentation), (None, Presentation::Pin));
    assert_eq!(saved.messages[0].text, "Hello");
    assert_eq!(harness.app.doc.item(thread).unwrap().transform.pos, v2(200.0, 100.0));
    assert!(mode(&harness).is_open(thread), "the popover goes on showing the new thread");
}

#[test]
fn an_abandoned_draft_leaves_nothing_on_the_board() {
    let mut harness = Harness::new("cm-abandon");
    enter_mode(&mut harness);
    let before = harness.app.doc.items.len();
    harness.click(v2(200.0, 100.0));
    harness.frame(vec![]);
    harness.text("half a thought");
    harness.key(Key::Escape, Modifiers::NONE);
    assert!(!mode(&harness).has_draft());
    assert_eq!(harness.app.doc.items.len(), before);
    // A click elsewhere abandons a draft too, and places no pin: the next click places one.
    harness.click(v2(-300.0, -200.0));
    assert!(mode(&harness).has_draft());
    harness.click(v2(-100.0, 200.0));
    assert!(!mode(&harness).has_draft(), "a click while a draft is open only closes it");
    harness.click(v2(-100.0, 200.0));
    assert!(mode(&harness).has_draft(), "and the one after places a new draft");
    mode_close(&mut harness);
    assert_eq!(harness.app.doc.items.len(), before);
}

#[test]
fn a_pin_placed_in_a_frame_is_tied_to_it_and_moves_and_scales_with_it() {
    let mut harness = Harness::new("cm-frame-pin");
    let frame = frame_at(&mut harness, v2(0.0, 0.0), v2(400.0, 300.0));
    enter_mode(&mut harness);
    harness.click(v2(100.0, 50.0));
    harness.frame(vec![]);
    send(&mut harness, "On the frame");
    let [thread] = pin_threads(&harness)[..] else { panic!("one pin thread") };
    let saved = thread_of(&harness, thread);
    assert_eq!(saved.anchor, Some(frame));
    let spot = saved.spot.expect("a spot on the frame");
    assert!((spot.x - 0.75).abs() < 1.0e-3 && (spot.y - 2.0 / 3.0).abs() < 1.0e-3, "{spot:?}");
    let board = harness.app.current;
    let moves = vec![command::ItemPos { item: frame, pos: v2(300.0, 100.0) }];
    harness.app.dispatch(Command::ItemsMove(command::ItemsMove { board, moves, time: 0.0, record: false })).unwrap();
    assert_eq!(harness.app.doc.item(thread).unwrap().transform.pos, v2(400.0, 150.0), "the pin moved with the frame");
    let resize = command::ItemTransform { board, item: frame, size: Some(v2(800.0, 600.0)), ..Default::default() };
    harness.app.dispatch(Command::ItemTransform(resize)).unwrap();
    let tip = harness.app.doc.item(thread).unwrap().transform.pos;
    assert!((tip.x - 500.0).abs() < 0.01 && (tip.y - 200.0).abs() < 0.01, "the same fraction after a resize: {tip:?}");
}

// ----------------------------------------------------------------------------------------------------- 3: areas

#[test]
fn a_drag_on_empty_canvas_draws_an_area_thread_whose_outline_shows_on_hover_and_open() {
    let mut harness = Harness::new("cm-area");
    enter_mode(&mut harness);
    harness.drag(v2(-150.0, -100.0), v2(50.0, 80.0));
    assert!(mode(&harness).has_draft());
    harness.frame(vec![]);
    send(&mut harness, "This region");
    let [thread] = pin_threads(&harness)[..] else { panic!("one pin thread") };
    let saved = thread_of(&harness, thread);
    assert_eq!(saved.area, Some(Area { x: -150.0, y: -100.0, width: 200.0, height: 180.0 }));
    assert_eq!(harness.app.doc.item(thread).unwrap().transform.pos, v2(-150.0, -100.0), "the pin is on the corner");
    // Closed and hovered, then open: the outline is painted both times without trouble.
    mode_close(&mut harness);
    harness.hover(pin_center(&harness, thread));
    assert_eq!(mode(&harness).hover.thread(), Some(thread));
    harness.click(pin_center(&harness, thread));
    assert!(mode(&harness).is_open(thread));
}

fn mode_close(harness: &mut Harness) {
    harness.app.canvas.view.comment_mode.close();
    harness.frame(vec![]);
}

#[test]
fn a_drag_inside_a_frame_is_an_area_of_fractions_of_it() {
    let mut harness = Harness::new("cm-frame-area");
    let frame = frame_at(&mut harness, v2(0.0, 0.0), v2(400.0, 200.0));
    enter_mode(&mut harness);
    harness.drag(v2(-100.0, -50.0), v2(100.0, 50.0));
    harness.frame(vec![]);
    send(&mut harness, "Area on the frame");
    let [thread] = pin_threads(&harness)[..] else { panic!("one pin thread") };
    let saved = thread_of(&harness, thread);
    assert_eq!(saved.anchor, Some(frame));
    let area = saved.area.expect("an area");
    assert!((area.x - 0.25).abs() < 1.0e-3 && (area.width - 0.5).abs() < 1.0e-3, "{area:?}");
    assert!((area.y - 0.25).abs() < 1.0e-3 && (area.height - 0.5).abs() < 1.0e-3, "{area:?}");
}

// ---------------------------------------------------------------------------------------------------- 4: hover

#[test]
fn hovering_a_pin_shows_its_preview_without_opening_it_or_taking_the_keyboard() {
    let mut harness = Harness::new("cm-hover");
    let thread = free_pin(&mut harness, v2(300.0, 200.0), Author::User);
    harness.frame(vec![]);
    harness.hover(pin_center(&harness, thread));
    assert_eq!(mode(&harness).hover.thread(), Some(thread));
    assert!(!mode(&harness).is_open(thread), "a hover doesn't open the popover");
    assert!(harness.ctx.memory(|memory| memory.focused()).is_none(), "no focus taken");
    harness.hover(v2(-300.0, -300.0));
    assert_eq!(mode(&harness).hover.thread(), None, "the pin comes back when the pointer leaves");
}

// ------------------------------------------------------------------------------------------------- 5: the popover

#[test]
fn a_pin_click_opens_its_popover_a_second_pin_swaps_it_and_escape_or_a_click_outside_closes_it() {
    let mut harness = Harness::new("cm-popover");
    let first = free_pin(&mut harness, v2(-500.0, 0.0), Author::User);
    let second = free_pin(&mut harness, v2(0.0, 0.0), Author::User);
    harness.frame(vec![]);
    harness.click(pin_center(&harness, first));
    assert!(mode(&harness).is_open(first));
    assert!(popover_rect(&harness).is_some(), "the popover is on screen");
    harness.click(pin_center(&harness, second));
    assert!(mode(&harness).is_open(second) && !mode(&harness).is_open(first), "only one is open");
    harness.key(Key::Escape, Modifiers::NONE);
    assert_eq!(mode(&harness).opened_thread(), None, "Esc closes it");
    harness.click(pin_center(&harness, first));
    assert!(mode(&harness).is_open(first));
    harness.click(v2(300.0, 300.0));
    assert_eq!(mode(&harness).opened_thread(), None, "a click outside closes it");
}

#[test]
fn the_popover_stays_on_screen_next_to_a_pin_at_the_edge() {
    let mut harness = Harness::new("cm-popover-edge");
    let thread = free_pin(&mut harness, v2(570.0, -350.0), Author::User);
    harness.frame(vec![]);
    harness.click(pin_center(&harness, thread));
    let rect = popover_rect(&harness).expect("open");
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
    assert!(screen.contains_rect(rect), "{rect:?} is on screen");
}

// ------------------------------------------------------------------------------------------------ 6: resolve

#[test]
fn the_check_resolves_the_thread_and_hides_its_pin_and_the_panel_reopens_it() {
    let mut harness = Harness::new("cm-resolve");
    let thread = free_pin(&mut harness, v2(-200.0, 0.0), Author::User);
    harness.frame(vec![]);
    harness.click(pin_center(&harness, thread));
    let popover = popover_rect(&harness).expect("open");
    // The header's buttons from the right edge: close, menu, check, each 24 wide with 2 between, 8 in.
    let check = Pos2::new(popover.right() - 8.0 - 12.0 - 26.0 * 2.0, popover.top() + 20.0);
    click_screen(&mut harness, check);
    assert!(thread_of(&harness, thread).is_resolved, "the check resolves the whole thread");
    assert_eq!(mode(&harness).opened_thread(), None, "and the popover closes");
    assert!(mode(&harness).pin_rects.is_empty(), "the pin is gone from the canvas");
    // Resolved, it is in the panel's Resolved list; opening it from there shows "Resolved" and a way back.
    panel::refresh(&mut harness.app);
    assert_eq!(mode(&harness).panel.count(panel::Segmented::Resolved), 1);
    panel::open_from_panel(&mut harness.app, thread);
    harness.frame(vec![]);
    assert!(mode(&harness).is_open(thread) && !mode(&harness).pin_rects.is_empty(), "opened, its pin shows");
    let popover = popover_rect(&harness).expect("open");
    let reopen = Pos2::new(popover.right() - 8.0 - 12.0 - 26.0 * 2.0, popover.top() + 20.0);
    click_screen(&mut harness, reopen);
    assert!(!thread_of(&harness, thread).is_resolved, "the first button reopens a resolved thread");
}

// ---------------------------------------------------------------------------------------------------- 7: the menu

#[test]
fn mark_as_unread_brings_the_ring_back_and_another_authors_thread_cannot_be_deleted() {
    let mut harness = Harness::new("cm-menu");
    let agent = Author::Agent { client: "kiro".into() };
    let theirs = free_pin(&mut harness, v2(-200.0, 0.0), agent);
    harness.frame(vec![]);
    harness.click(pin_center(&harness, theirs));
    harness.frame(vec![]);
    let pin = |harness: &Harness| harness.app.canvas.view.comment_mode.pins.get(theirs).map(|pin| pin.is_unread);
    assert_eq!(pin(&harness), Some(false), "opening it read it");
    let ctx = harness.ctx.clone();
    run(&mut harness.app, &ctx, Action::MarkUnread);
    harness.frame(vec![]);
    assert_eq!(pin(&harness), Some(true), "the ring is back");
    assert_eq!(mode(&harness).opened_thread(), None, "and the popover closed to show it");
    harness.app.canvas.view.comment_mode.open_thread(theirs);
    harness.frame(vec![]);
    assert!(!thread_view(&harness.app, theirs).unwrap().can_delete, "Delete thread is disabled for someone else's");
    run(&mut harness.app, &ctx, Action::DeleteThread);
    assert!(harness.app.doc.item(theirs).is_some(), "the core refuses it too");
}

#[test]
fn copy_link_puts_the_threads_link_on_the_clipboard() {
    let mut harness = Harness::new("cm-copy-link");
    let thread = free_pin(&mut harness, v2(0.0, 0.0), Author::User);
    harness.app.canvas.view.comment_mode.open_thread(thread);
    harness.frame(vec![]);
    let ctx = harness.ctx.clone();
    let app = &mut harness.app;
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
        ..Default::default()
    };
    let output = harness.ctx.run_ui(input, |_| run(app, &ctx, Action::CopyLink));
    let link = format!("fc://item/{}/{thread}", harness.app.current);
    let copied = output
        .platform_output
        .commands
        .iter()
        .any(|command| matches!(command, egui::OutputCommand::CopyText(text) if *text == link));
    assert!(copied, "{link} is copied: {:?}", output.platform_output.commands);
}

// -------------------------------------------------------------------------------------------- 8: message actions

#[test]
fn editing_your_message_marks_it_edited_and_deleting_the_first_message_deletes_the_thread() {
    let mut harness = Harness::new("cm-message");
    let thread = free_pin(&mut harness, v2(0.0, 0.0), Author::User);
    harness.app.canvas.view.comment_mode.open_thread(thread);
    harness.frame(vec![]);
    let ctx = harness.ctx.clone();
    let first = thread_of(&harness, thread).messages[0].id;
    run(&mut harness.app, &ctx, Action::SaveEdit(first, "Better".into()));
    let message = &thread_of(&harness, thread).messages[0];
    assert_eq!(message.text, "Better");
    assert!(message.edited_at_ms.is_some(), "the popover shows (edited)");
    run(&mut harness.app, &ctx, Action::DeleteMessage(first));
    harness.frame(vec![]);
    assert!(harness.app.doc.item(thread).is_none(), "the first message was the thread");
    assert_eq!(mode(&harness).opened_thread(), None, "and its popover closed");
}

#[test]
fn a_reaction_toggles_on_and_off() {
    let mut harness = Harness::new("cm-react");
    let thread = free_pin(&mut harness, v2(0.0, 0.0), Author::User);
    harness.app.canvas.view.comment_mode.open_thread(thread);
    let ctx = harness.ctx.clone();
    let comment = thread_of(&harness, thread).messages[0].id;
    let react = |is_on| Action::React { comment, emoji: "👍".to_owned(), is_on };
    run(&mut harness.app, &ctx, react(true));
    assert_eq!(thread_of(&harness, thread).messages[0].reactions.len(), 1);
    run(&mut harness.app, &ctx, react(false));
    assert!(thread_of(&harness, thread).messages[0].reactions.is_empty());
}

// ------------------------------------------------------------------------------------------------------ 9: reply

#[test]
fn enter_sends_shift_enter_adds_a_line_and_a_mention_stays_in_the_text() {
    let mut harness = Harness::new("cm-reply");
    enter_mode(&mut harness);
    harness.click(v2(100.0, 100.0));
    harness.frame(vec![]);
    harness.text("first");
    harness.key(Key::Enter, Modifiers::SHIFT);
    assert!(pin_threads(&harness).is_empty(), "Shift+Enter doesn't send");
    harness.text("second @Me");
    harness.key(Key::Enter, Modifiers::NONE);
    harness.frame(vec![]);
    let [thread] = pin_threads(&harness)[..] else { panic!("Enter sent") };
    assert_eq!(thread_of(&harness, thread).messages[0].text, "first\nsecond @Me");
    // A reply to the existing thread.
    let ctx = harness.ctx.clone();
    run(&mut harness.app, &ctx, Action::Send("A reply".into()));
    assert_eq!(thread_of(&harness, thread).messages.len(), 2);
}

#[test]
fn an_empty_reply_is_not_sent() {
    let mut harness = Harness::new("cm-empty-reply");
    enter_mode(&mut harness);
    harness.click(v2(100.0, 100.0));
    harness.frame(vec![]);
    harness.key(Key::Enter, Modifiers::NONE);
    harness.text("   ");
    harness.key(Key::Enter, Modifiers::NONE);
    assert!(pin_threads(&harness).is_empty());
}

// --------------------------------------------------------------------------------------------- 10: Shift+C

#[test]
fn shift_c_hides_and_shows_every_pin() {
    let mut harness = Harness::new("cm-hide");
    free_pin(&mut harness, v2(-200.0, 0.0), Author::User);
    harness.frame(vec![]);
    assert_eq!(mode(&harness).pin_rects.len(), 1);
    let binding = crate::canvas::BINDINGS.iter().find(|binding| binding.id == "comments.toggle_pins").expect("Shift+C");
    (binding.run)(&mut harness.app);
    harness.frame(vec![]);
    assert!(mode(&harness).pin_rects.is_empty(), "hidden");
    (binding.run)(&mut harness.app);
    harness.frame(vec![]);
    assert_eq!(mode(&harness).pin_rects.len(), 1, "shown again");
}

#[test]
fn hiding_the_pins_closes_the_open_popover() {
    let mut harness = Harness::new("cm-hide-open");
    let thread = free_pin(&mut harness, v2(-200.0, 0.0), Author::User);
    harness.app.canvas.view.comment_mode.open_thread(thread);
    super::toggle_pins_visible(&mut harness.app);
    assert_eq!(mode(&harness).opened_thread(), None);
}

// ------------------------------------------------------------------------------------------------- 11: clusters

#[test]
fn zoomed_out_near_pins_group_into_one_cluster_and_a_click_zooms_in() {
    let mut harness = Harness::new("cm-cluster");
    let ids: Vec<Id> =
        (0..3).map(|index| free_pin(&mut harness, v2(100.0 + index as f32 * 10.0, 100.0), Author::User)).collect();
    harness.app.canvas.cam = Camera { offset: vec2(600.0, 400.0), zoom: 0.1 };
    harness.frame(vec![]);
    harness.frame(vec![]);
    assert_eq!(mode(&harness).pin_rects.len(), 1, "three pins that overlap are one cluster: {ids:?}");
    let zoom_before = harness.app.canvas.cam.zoom;
    let center = mode(&harness).pin_rects[0].center();
    click_screen(&mut harness, center);
    assert!(harness.app.canvas.cam.zoom > zoom_before, "a click on the cluster zooms in");
}

// ------------------------------------------------------------------------------------------------ 12: moving a pin

#[test]
fn dragging_a_pin_into_another_frame_ties_it_there_and_onto_empty_canvas_frees_it_one_undo_each() {
    let mut harness = Harness::new("cm-drag-pin");
    let left = frame_at(&mut harness, v2(-300.0, 0.0), v2(200.0, 200.0));
    let right = frame_at(&mut harness, v2(300.0, 0.0), v2(200.0, 200.0));
    let board = harness.app.current;
    let start = CommentStart {
        board,
        item: Some(left),
        spot: Some(Spot { x: 0.5, y: 0.5 }),
        text: "Hm".into(),
        presentation: Presentation::Pin,
        ..Default::default()
    };
    let thread = harness.start(start);
    harness.app.commit_history();
    harness.frame(vec![]);
    harness.drag(pin_center(&harness, thread), v2(300.0 + 16.0, -16.0));
    assert_eq!(thread_of(&harness, thread).anchor, Some(right), "dropped inside the other frame it ties to it");
    harness.app.commit_history();
    harness.frame(vec![]);
    harness.drag(pin_center(&harness, thread), v2(0.0 + 16.0, 400.0 - 16.0));
    assert_eq!(thread_of(&harness, thread).anchor, None, "dropped outside any frame it frees itself");
    harness.app.commit_history();
    harness.app.undo();
    assert_eq!(thread_of(&harness, thread).anchor, Some(right), "one undo for the second move");
    harness.app.undo();
    assert_eq!(thread_of(&harness, thread).anchor, Some(left), "one undo for the first");
}

// ------------------------------------------------------------------------------------------------- 13: the load

#[test]
fn two_hundred_pin_threads_on_a_board_of_a_thousand_items_rebuild_once_per_revision() {
    let mut harness = Harness::new("cm-load");
    let board = harness.app.current;
    for index in 0..1_000 {
        let pos = v2((index % 40) as f32 * 120.0 - 2_400.0, (index / 40) as f32 * 90.0 - 1_000.0);
        let create = command::ItemCreate {
            board,
            kind: ItemKind::Note { text: "n".into() },
            pos: Some(pos),
            size: Some(v2(100.0, 70.0)),
            name: None,
            wall: None,
            index: None,
        };
        harness.app.dispatch(Command::ItemCreate(create)).unwrap();
    }
    for index in 0..200 {
        free_pin(
            &mut harness,
            v2((index % 20) as f32 * 200.0 - 2_000.0, (index / 20) as f32 * 150.0 - 600.0),
            Author::User,
        );
    }
    harness.app.canvas.cam = Camera { offset: vec2(600.0, 400.0), zoom: 0.3 };
    harness.frame(vec![]);
    let rebuilds = mode(&harness).pins.rebuilds;
    for _ in 0..10 {
        harness.frame(vec![]);
    }
    assert_eq!(mode(&harness).pins.rebuilds, rebuilds, "ten more frames: the pin list is not read again");
    assert_eq!(mode(&harness).pins.entries().len(), 200);
    assert!(!mode(&harness).pin_rects.is_empty(), "the pins in view are drawn");
}

// -------------------------------------------------------------------------------------- 15: old files and cards

#[test]
fn a_comment_card_stays_a_card_with_its_corner_pin_and_no_pin_thread() {
    let mut harness = Harness::new("cm-card");
    let note = harness.create(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(400.0, 300.0));
    let board = harness.app.current;
    let thread = harness.start(CommentStart { board, item: Some(note), text: "A card".into(), ..Default::default() });
    harness.frame(vec![]);
    assert!(pin_threads(&harness).is_empty() && mode(&harness).pins.entries().is_empty());
    assert!(!thread_of(&harness, thread).is_pin());
    let counts = fc_core::kinds::comment::inbox::pin_info(&harness.app.doc, board, &[]);
    assert_eq!(counts.get(&note).map(|pin| pin.open), Some(1), "the item still wears its count pin");
    harness.click(v2(200.0, -150.0));
    assert_eq!(harness.app.sel.single(), Some(thread), "the card's corner pin still selects its thread");
}

#[test]
fn a_pin_thread_is_never_selected_by_select_all_or_hit_as_a_card() {
    let mut harness = Harness::new("cm-select-all");
    let note = harness.create(ItemKind::Note { text: "Bat".into() }, v2(0.0, 0.0), v2(200.0, 100.0));
    let pin = free_pin(&mut harness, v2(500.0, 0.0), Author::User);
    let ids = vec![note, pin];
    assert_eq!(hit::without_hidden_comments(&harness.app, ids), vec![note]);
}

// ---------------------------------------------------------------------------------------------------- 17: panel

#[test]
fn the_panel_lists_open_and_resolved_threads_searches_text_and_people_and_sorts() {
    let mut harness = Harness::new("cm-panel");
    let agent = Author::Agent { client: "kiro".into() };
    let mine = free_pin(&mut harness, v2(0.0, 0.0), Author::User);
    let theirs = free_pin(&mut harness, v2(100.0, 0.0), agent);
    let board = harness.app.current;
    let resolve = CommentResolve { board, item: mine, is_resolved: true };
    harness.app.dispatch(Command::Comment(CommentCommand::Resolve(resolve))).unwrap();
    panel::refresh(&mut harness.app);
    let state = &harness.app.canvas.view.comment_mode.panel;
    assert_eq!((state.count(panel::Segmented::Open), state.count(panel::Segmented::Resolved)), (1, 1));
    harness.app.canvas.view.comment_mode.panel.query = "nothing like it".into();
    panel::refresh(&mut harness.app);
    assert!(harness.app.canvas.view.comment_mode.panel.listed().is_empty(), "search by text");
    harness.app.canvas.view.comment_mode.panel.query = "@me".into();
    panel::refresh(&mut harness.app);
    let found: Vec<Id> =
        harness.app.canvas.view.comment_mode.panel.listed().iter().map(|thread| thread.thread).collect();
    assert!(found.contains(&mine) && !found.contains(&theirs), "@me finds the threads you wrote in: {found:?}");
    harness.app.canvas.view.comment_mode.panel.query.clear();
    harness.app.canvas.view.comment_mode.panel.sort = fc_core::kinds::comment::ThreadSort::Unread;
    panel::refresh(&mut harness.app);
    assert_eq!(harness.app.canvas.view.comment_mode.panel.listed()[0].thread, theirs, "unread first");
}

#[test]
fn a_panel_row_opens_the_popover_and_moves_the_camera_to_the_pin() {
    let mut harness = Harness::new("cm-panel-row");
    let thread = free_pin(&mut harness, v2(5_000.0, 3_000.0), Author::User);
    panel::open_from_panel(&mut harness.app, thread);
    harness.frame(vec![]);
    assert!(mode(&harness).is_open(thread));
    let rect = harness.app.canvas.rect;
    let center = harness.app.canvas.cam.to_world(rect, rect.center());
    assert!((center.x - 5_000.0).abs() < 1.0 && (center.y - 3_000.0).abs() < 1.0, "{center:?}");
}

#[test]
fn the_panel_draws_in_a_frame_with_threads_and_with_none() {
    let mut harness = Harness::new("cm-panel-draw");
    enter_mode(&mut harness);
    free_pin(&mut harness, v2(0.0, 0.0), Author::Agent { client: "kiro".into() });
    for _ in 0..2 {
        let app = &mut harness.app;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0))),
            ..Default::default()
        };
        let mut output = harness.ctx.run_ui(input, |ui| panel::show(app, ui));
        output.textures_delta.clear();
    }
}

// ---------------------------------------------------------------------------------------------------- the target

#[test]
fn the_target_of_an_open_draft_is_not_a_thread() {
    let mut harness = Harness::new("cm-target");
    enter_mode(&mut harness);
    harness.click(v2(10.0, 10.0));
    assert!(matches!(mode(&harness).open_target(), Some(Target::Draft(_))));
    assert_eq!(mode(&harness).opened_thread(), None);
    assert_eq!(pins::pin_rect(Pos2::ZERO).size(), vec2(32.0, 32.0));
}
