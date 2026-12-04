//! Comments at an instant (MO24): a thread about a moment of a frame's composition, through the commands that make
//! and move threads.

use super::*;
use crate::author::Author;
use crate::math::{V2, v2};
use crate::motion::composition::Composition;

fn agent() -> Stamp {
    Stamp::new(Author::Agent { client: "kiro".into() }, 5)
}

/// A board with a frame that has a 2 000 ms composition with a layer on `node`; returns (doc, frame, node).
fn animated() -> (Document, Id, Id) {
    let mut doc = Document::default();
    let frame = doc.add_item(ItemKind::Note { text: "Frame".into() }, V2::ZERO, v2(400.0, 300.0));
    let node = doc.add_item(ItemKind::Note { text: "Logo".into() }, V2::ZERO, v2(40.0, 40.0));
    let mut composition = Composition::new(frame, "Intro".into());
    composition.layer_mut(node);
    doc.timeline.compositions.push(composition);
    (doc, frame, node)
}

fn at(at_ms: f32) -> TimeAnchor {
    TimeAnchor { at_ms, ..Default::default() }
}

fn start(item: Id, spot: Option<Spot>, time: Option<TimeAnchor>) -> CommentCommand {
    CommentCommand::Start(CommentStart { board: 1, item: Some(item), text: "Slower?".into(), spot, time, ..Default::default() })
}

fn thread_of(doc: &Document, card: Id) -> CommentThread {
    match &doc.item(card).unwrap().kind {
        ItemKind::Comment(thread) => thread.clone(),
        other => panic!("not a comment: {other:?}"),
    }
}

#[test]
fn a_timed_thread_names_its_composition_and_keeps_its_point_layer_and_replies() {
    let (mut doc, frame, node) = animated();
    let spot = Spot { x: 0.25, y: 0.5 };
    let time = TimeAnchor { layer: Some(node), end_ms: Some(900.0), ..at(500.0) };
    let card = apply(&mut doc, &start(frame, Some(spot), Some(time)), &agent()).unwrap().items[0];
    let thread = thread_of(&doc, card);
    let stored = TimeAnchor { composition: Some(frame), ..time };
    assert_eq!(thread.anchored_time(), Some((frame, stored)), "the default composition is named by its frame");
    assert_eq!(thread.anchored_spot(), Some((frame, spot)), "the point of the frame in the viewer");
    // Replies, edits, deletes and resolving are the board comments' own commands.
    let reply = CommentCommand::Add(CommentAdd { board: 1, item: card, text: "@kiro yes".into(), ..Default::default() });
    apply(&mut doc, &reply, &Stamp::new(Author::User, 9)).unwrap();
    let resolve = CommentCommand::Resolve(CommentResolve { board: 1, item: card, is_resolved: true });
    apply(&mut doc, &resolve, &Stamp::new(Author::User, 10)).unwrap();
    let thread = thread_of(&doc, card);
    assert_eq!((thread.messages.len(), thread.is_resolved, thread.time), (2, true, Some(stored)));
}

#[test]
fn a_time_outside_the_composition_or_on_something_else_creates_nothing() {
    let (mut doc, frame, node) = animated();
    let plain = doc.add_item(ItemKind::Note { text: "Plain".into() }, V2::ZERO, v2(100.0, 100.0));
    let before = doc.items.len();
    let refusals = [
        start(frame, None, Some(at(2_500.0))),
        start(frame, None, Some(at(-1.0))),
        start(frame, None, Some(at(f32::NAN))),
        start(frame, None, Some(TimeAnchor { end_ms: Some(100.0), ..at(500.0) })),
        start(frame, None, Some(TimeAnchor { end_ms: Some(2_100.0), ..at(500.0) })),
        start(frame, None, Some(TimeAnchor { composition: Some(99), ..at(500.0) })),
        start(frame, None, Some(TimeAnchor { layer: Some(plain), ..at(500.0) })),
        start(plain, None, Some(at(500.0))),
        start(frame, Some(Spot { x: 2.0, y: 0.0 }), Some(at(500.0))),
    ];
    for refusal in refusals {
        assert!(apply(&mut doc, &refusal, &agent()).is_err(), "{refusal:?}");
    }
    assert_eq!(doc.items.len(), before, "a refusal leaves the board as it was");
    assert!(apply(&mut doc, &start(frame, None, Some(TimeAnchor { layer: Some(node), ..at(2_000.0) })), &agent()).is_ok());
}

#[test]
fn a_time_and_some_words_are_not_both() {
    let (mut doc, frame, _) = animated();
    let quote = TextQuote { text: "Frame".into(), start: 0 };
    let both = CommentCommand::Start(CommentStart {
        board: 1,
        item: Some(frame),
        text: "x".into(),
        quote: Some(quote.clone()),
        time: Some(at(100.0)),
        ..Default::default()
    });
    assert!(apply(&mut doc, &both, &agent()).is_err());
    let mut hand_made = CommentThread { anchor: Some(frame), quote: Some(quote), time: Some(at(1.0)), ..Default::default() };
    assert!(hand_made.prepare_new(&agent()).is_err());
    let loose = CommentThread { time: Some(at(1.0)), ..Default::default() };
    assert!(loose.clone().prepare_new(&agent()).is_err(), "a time is about an item");
}

#[test]
fn re_anchoring_moves_a_thread_in_time_and_leaving_the_time_out_clears_it() {
    let (mut doc, frame, _) = animated();
    let card = apply(&mut doc, &start(frame, None, Some(at(500.0))), &agent()).unwrap().items[0];
    let anchor = |time: Option<TimeAnchor>| {
        CommentCommand::Anchor(CommentAnchor { board: 1, item: card, target: Some(frame), time, ..Default::default() })
    };
    apply(&mut doc, &anchor(Some(at(1_200.0))), &agent()).unwrap();
    assert_eq!(thread_of(&doc, card).time.map(|time| time.at_ms), Some(1_200.0));
    assert!(apply(&mut doc, &anchor(Some(at(9_000.0))), &agent()).is_err());
    assert_eq!(thread_of(&doc, card).time.map(|time| time.at_ms), Some(1_200.0), "a refusal changes nothing");
    apply(&mut doc, &anchor(None), &agent()).unwrap();
    assert_eq!(thread_of(&doc, card).time, None);
    let detach_with_time = CommentCommand::Anchor(CommentAnchor {
        board: 1,
        item: card,
        time: Some(at(1.0)),
        ..Default::default()
    });
    assert!(apply(&mut doc, &detach_with_time, &agent()).is_err());
}

#[test]
fn timed_threads_come_in_time_order_for_their_composition_and_ignore_a_missing_layer() {
    let (mut doc, frame, node) = animated();
    let other = doc.add_item(ItemKind::Note { text: "Other".into() }, V2::ZERO, v2(100.0, 100.0));
    let mut hover = Composition::new(frame, "Hover".into());
    hover.id = Some(777);
    doc.timeline.compositions.push(hover);
    let late = apply(&mut doc, &start(frame, None, Some(at(1_500.0))), &agent()).unwrap().items[0];
    let early_on_node = TimeAnchor { layer: Some(node), ..at(100.0) };
    let early = apply(&mut doc, &start(frame, None, Some(early_on_node)), &agent()).unwrap().items[0];
    let in_hover = TimeAnchor { composition: Some(777), ..at(300.0) };
    let hover_card = apply(&mut doc, &start(frame, None, Some(in_hover)), &agent()).unwrap().items[0];
    apply(&mut doc, &start(other, None, None), &agent()).unwrap();

    let intro = doc.timeline.compositions[0].clone();
    let timed = timed_threads(&doc, &intro);
    assert_eq!(timed.iter().map(|timed| timed.card).collect::<Vec<_>>(), [early, late]);
    let hover = doc.timeline.compositions[1].clone();
    assert_eq!(timed_threads(&doc, &hover).iter().map(|timed| timed.card).collect::<Vec<_>>(), [hover_card]);

    // The layer goes (deleted from Motion's rows): the thread is about the whole composition, not lost.
    doc.timeline.compositions[0].layers.clear();
    let intro = doc.timeline.compositions[0].clone();
    assert_eq!(timed_threads(&doc, &intro)[0].time.layer, None);
    // The composition goes (and may come back from the trash): its threads wait, unseen.
    doc.timeline.compositions.remove(0);
    assert!(timed_threads(&doc, &intro).len() == 2, "the thread data is kept as written");
    assert!(thread_of(&doc, early).time.is_some());
}

#[test]
fn the_playhead_is_on_an_instant_within_half_a_frame_and_on_a_stretch_inside_it() {
    let frame_ms = 1_000.0 / 60.0;
    assert!(at(500.0).is_at(500.0 + frame_ms * 0.4, frame_ms));
    assert!(!at(500.0).is_at(500.0 + frame_ms, frame_ms));
    let stretch = TimeAnchor { end_ms: Some(900.0), ..at(500.0) };
    assert!(stretch.is_at(700.0, frame_ms) && !stretch.is_at(1_000.0, frame_ms));
}

#[test]
fn a_copied_thread_follows_the_copy_of_its_frame_and_composition_or_loses_its_time() {
    let (mut doc, frame, _) = animated();
    let card = apply(&mut doc, &start(frame, None, Some(at(500.0))), &agent()).unwrap().items[0];
    let mut thread = thread_of(&doc, card);
    let mut copy = thread.clone();
    copy.follow_copy(&HashMap::from([(frame, 50)]));
    assert_eq!(copy.anchored_time().map(|(target, time)| (target, time.composition)), Some((50, Some(50))));
    thread.follow_copy(&HashMap::new());
    assert_eq!((thread.anchor, thread.time), (None, None));
}

#[test]
fn a_thread_with_a_time_saves_and_old_files_load_without_one() {
    let timed = CommentThread { anchor: Some(3), time: Some(TimeAnchor { layer: Some(4), ..at(250.0) }), ..Default::default() };
    let json = serde_json::to_string(&timed).unwrap();
    assert_eq!(serde_json::from_str::<CommentThread>(&json).unwrap(), timed);
    let old: CommentThread = serde_json::from_str(r#"{"messages":[],"is_resolved":false,"anchor":3}"#).unwrap();
    assert_eq!(old.time, None);
    let plain = serde_json::to_string(&CommentThread::default()).unwrap();
    assert!(!plain.contains("time"), "an untimed thread saves as before: {plain}");
}
