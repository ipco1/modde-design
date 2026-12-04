//! What a thread is about inside its item (DR10.5.1): some words of its text or a place on it, through the commands
//! that make and move threads.

use super::*;
use crate::author::Author;
use crate::math::{V2, v2};

fn agent() -> Stamp {
    Stamp::new(Author::Agent { client: "kiro".into() }, 5)
}

fn quote(text: &str, start: usize) -> TextQuote {
    TextQuote { text: text.to_owned(), start }
}

fn note(doc: &mut Document, text: &str) -> Id {
    doc.add_item(ItemKind::Note { text: text.to_owned() }, V2::ZERO, v2(200.0, 100.0))
}

fn start(item: Id, quote: Option<TextQuote>, spot: Option<Spot>) -> CommentCommand {
    CommentCommand::Start(CommentStart { board: 1, item: Some(item), text: "Hm".to_owned(), quote, spot, time: None, ..Default::default() })
}

fn anchor(item: Id, target: Option<Id>, quote: Option<TextQuote>, spot: Option<Spot>) -> CommentCommand {
    CommentCommand::Anchor(CommentAnchor { board: 1, item, target, quote, spot, time: None })
}

fn thread_of(doc: &Document, card: Id) -> CommentThread {
    match &doc.item(card).unwrap().kind {
        ItemKind::Comment(thread) => thread.clone(),
        other => panic!("not a comment: {other:?}"),
    }
}

#[test]
fn a_thread_started_on_some_words_quotes_them_from_the_place_they_really_begin_at() {
    let mut doc = Document::default();
    let text = note(&mut doc, "too dark, too dark");
    let card = apply(&mut doc, &start(text, Some(quote("dark", 13)), None), &agent()).unwrap().items[0];
    let thread = thread_of(&doc, card);
    assert_eq!(thread.anchor, Some(text));
    assert_eq!(thread.quote, Some(quote("dark", 14)), "the copy nearest to where the user pointed");
    assert_eq!(thread.spot, None);
    assert_eq!(thread.messages[0].posted, agent(), "marked as the agent's");
    assert_eq!(thread.anchored_quote(), Some((text, &quote("dark", 14))));
    assert_eq!(thread.anchored_spot(), None);
}

#[test]
fn words_that_are_not_in_the_text_or_an_item_with_no_text_create_nothing() {
    let mut doc = Document::default();
    let text = note(&mut doc, "too dark");
    let wall = doc.add_item(ItemKind::Wall { title: "Refs".into() }, V2::ZERO, v2(100.0, 100.0));
    let before = doc.items.len();
    let missing = apply(&mut doc, &start(text, Some(quote("bright", 0)), None), &agent()).unwrap_err().to_string();
    assert!(missing.contains("not in item"), "{missing}");
    let no_text = apply(&mut doc, &start(wall, Some(quote("Refs", 0)), None), &agent()).unwrap_err().to_string();
    assert!(no_text.contains("no text to quote"), "{no_text}");
    assert!(apply(&mut doc, &start(text, Some(quote("  ", 0)), None), &agent()).is_err(), "blank words");
    assert_eq!(doc.items.len(), before, "a refusal leaves the board as it was");
}

#[test]
fn a_thread_started_on_a_place_keeps_it_and_a_place_off_the_item_creates_nothing() {
    let mut doc = Document::default();
    let image = note(&mut doc, "Hero");
    let spot = Spot { x: 0.25, y: 0.75 };
    let card = apply(&mut doc, &start(image, None, Some(spot)), &agent()).unwrap().items[0];
    let thread = thread_of(&doc, card);
    assert_eq!(thread.anchored_spot(), Some((image, spot)));
    assert_eq!(thread.quote, None);
    let before = doc.items.len();
    for off in [Spot { x: 1.5, y: 0.5 }, Spot { x: 0.5, y: -0.1 }, Spot { x: f32::NAN, y: 0.5 }] {
        let refusal = apply(&mut doc, &start(image, None, Some(off)), &agent()).unwrap_err().to_string();
        assert!(refusal.contains("between 0 and 1"), "{refusal}");
    }
    assert_eq!(doc.items.len(), before);
}

#[test]
fn a_thread_is_about_words_or_a_place_never_both() {
    let mut doc = Document::default();
    let text = note(&mut doc, "too dark");
    let both = start(text, Some(quote("dark", 4)), Some(Spot { x: 0.5, y: 0.5 }));
    let refusal = apply(&mut doc, &both, &agent()).unwrap_err().to_string();
    assert!(refusal.contains("not both"), "{refusal}");
    let card = apply(&mut doc, &start(text, None, None), &agent()).unwrap().items[0];
    let both = anchor(card, Some(text), Some(quote("dark", 4)), Some(Spot { x: 0.5, y: 0.5 }));
    assert!(apply(&mut doc, &both, &agent()).is_err());
}

#[test]
fn anchoring_again_replaces_what_the_thread_is_about_and_detaching_clears_it() {
    let mut doc = Document::default();
    let text = note(&mut doc, "too dark");
    let other = note(&mut doc, "too small");
    let card = apply(&mut doc, &start(text, Some(quote("dark", 4)), None), &agent()).unwrap().items[0];

    let to_place = anchor(card, Some(text), None, Some(Spot { x: 0.1, y: 0.2 }));
    apply(&mut doc, &to_place, &agent()).unwrap();
    let thread = thread_of(&doc, card);
    assert_eq!((thread.quote.clone(), thread.spot), (None, Some(Spot { x: 0.1, y: 0.2 })));

    apply(&mut doc, &anchor(card, Some(other), Some(quote("small", 0)), None), &agent()).unwrap();
    let thread = thread_of(&doc, card);
    assert_eq!((thread.anchor, thread.quote.clone(), thread.spot), (Some(other), Some(quote("small", 4)), None));

    apply(&mut doc, &anchor(card, Some(other), None, None), &agent()).unwrap();
    let thread = thread_of(&doc, card);
    assert_eq!((thread.anchor, thread.quote.clone(), thread.spot), (Some(other), None, None), "the whole item");

    apply(&mut doc, &anchor(card, Some(other), Some(quote("small", 4)), None), &agent()).unwrap();
    apply(&mut doc, &anchor(card, None, None, None), &agent()).unwrap();
    let thread = thread_of(&doc, card);
    assert_eq!((thread.anchor, thread.quote, thread.spot), (None, None, None), "a free comment is about no words");
}

#[test]
fn a_quote_or_a_place_with_nothing_to_anchor_to_changes_nothing() {
    let mut doc = Document::default();
    let text = note(&mut doc, "too dark");
    let card = apply(&mut doc, &start(text, Some(quote("dark", 4)), None), &agent()).unwrap().items[0];
    let before = thread_of(&doc, card);
    let detach_with_words = anchor(card, None, Some(quote("dark", 4)), None);
    let refusal = apply(&mut doc, &detach_with_words, &agent()).unwrap_err().to_string();
    assert!(refusal.contains("send `target`"), "{refusal}");
    let missing_words = anchor(card, Some(text), Some(quote("bright", 0)), None);
    assert!(apply(&mut doc, &missing_words, &agent()).is_err());
    assert_eq!(thread_of(&doc, card), before, "a refusal leaves the thread as it was");
}

#[test]
fn a_thread_made_with_item_create_has_its_quote_and_spot_checked_for_their_shape() {
    let stamp = agent();
    let words = CommentThread { anchor: Some(3), quote: Some(quote("dark", 4)), ..Default::default() };
    assert!(words.clone().prepare_new(&stamp).is_ok());
    let place = CommentThread { anchor: Some(3), spot: Some(Spot { x: 0.5, y: 0.5 }), ..Default::default() };
    assert!(place.clone().prepare_new(&stamp).is_ok());

    let both = CommentThread { spot: place.spot, ..words.clone() };
    assert!(both.clone().prepare_new(&stamp).unwrap_err().to_string().contains("not both"));
    let free_words = CommentThread { anchor: None, ..words.clone() };
    assert!(free_words.clone().prepare_new(&stamp).unwrap_err().to_string().contains("set `anchor`"));
    let blank = CommentThread { quote: Some(quote(" ", 0)), ..words };
    assert!(blank.clone().prepare_new(&stamp).is_err());
    let off = CommentThread { spot: Some(Spot { x: 2.0, y: 0.5 }), ..place };
    assert!(off.clone().prepare_new(&stamp).is_err());
}

#[test]
fn comment_list_says_whether_the_quoted_words_are_still_in_the_text() {
    let mut doc = Document::default();
    let text = note(&mut doc, "too dark for the cover");
    let image = note(&mut doc, "Hero");
    let words = apply(&mut doc, &start(text, Some(quote("dark", 4)), None), &agent()).unwrap().items[0];
    let place = apply(&mut doc, &start(image, None, Some(Spot { x: 0.9, y: 0.1 })), &agent()).unwrap().items[0];
    let whole = apply(&mut doc, &start(image, None, None), &agent()).unwrap().items[0];

    let threads = list_threads(&doc, 1, &ThreadQuery::default(), &[]);
    let find = |card: Id| threads.iter().find(|summary| summary.thread == card).unwrap();
    assert_eq!((find(words).quote.clone(), find(words).is_quote_in_text), (Some(quote("dark", 4)), Some(true)));
    assert_eq!((find(place).spot, find(place).quote.clone()), (Some(Spot { x: 0.9, y: 0.1 }), None));
    assert_eq!((find(whole).spot, find(whole).quote.clone(), find(whole).is_quote_in_text), (None, None, None));

    doc.item_mut(text).unwrap().kind = ItemKind::Note { text: "far too bright".into() };
    let edited = list_threads(&doc, 1, &ThreadQuery { anchor: Some(text), ..Default::default() }, &[]);
    assert_eq!(edited[0].is_quote_in_text, Some(false), "the words were edited away");
    assert_eq!(edited[0].quote, Some(quote("dark", 4)), "the thread keeps them");
}

#[test]
fn open_counts_include_threads_about_words_and_places() {
    let mut doc = Document::default();
    let text = note(&mut doc, "too dark");
    apply(&mut doc, &start(text, Some(quote("dark", 4)), None), &agent()).unwrap();
    apply(&mut doc, &start(text, None, Some(Spot { x: 0.5, y: 0.5 })), &agent()).unwrap();
    apply(&mut doc, &start(text, None, None), &agent()).unwrap();
    assert_eq!(open_counts(&doc), BTreeMap::from([(text, 3)]));
}

#[test]
fn a_thread_from_an_older_file_loads_without_quote_or_spot_and_writes_none() {
    let json = r#"{"messages": [], "is_resolved": false, "anchor": 4}"#;
    let thread: CommentThread = serde_json::from_str(json).unwrap();
    assert_eq!((thread.anchor, thread.quote.clone(), thread.spot), (Some(4), None, None));
    let written = serde_json::to_string(&thread).unwrap();
    assert!(!written.contains("quote") && !written.contains("spot"), "{written}");

    let with_both = r#"{"anchor": 4, "quote": {"text": "dark"}, "spot": {"x": 0.5, "y": 0.5}}"#;
    let hand_edited: CommentThread = serde_json::from_str(with_both).unwrap();
    assert_eq!(hand_edited.quote, Some(quote("dark", 0)), "start is optional");
    assert_eq!(hand_edited.anchored_spot(), None, "a thread with both is about the words");
    assert!(hand_edited.anchored_quote().is_some());
}

#[test]
fn a_thread_copied_without_its_item_forgets_the_words_and_the_place() {
    let new_ids = HashMap::from([(10, 20)]);
    let mut with_item = CommentThread { anchor: Some(10), quote: Some(quote("dark", 4)), ..Default::default() };
    with_item.follow_copy(&new_ids);
    assert_eq!((with_item.anchor, with_item.quote), (Some(20), Some(quote("dark", 4))), "about the copy");

    let mut alone = CommentThread { anchor: Some(99), spot: Some(Spot { x: 0.5, y: 0.5 }), ..Default::default() };
    alone.follow_copy(&new_ids);
    assert_eq!((alone.anchor, alone.spot), (None, None), "a free comment points at nothing");
}

/// A board of `notes` notes with a thread about the words, a place or the whole of every note that has an index
/// divisible by `every`.
fn heavy_board(notes: usize, every: usize) -> Document {
    let mut doc = Document::default();
    let user = Stamp::new(Author::User, 1);
    for index in 0..notes {
        let center = v2((index % 50) as f32 * 400.0, (index / 50) as f32 * 300.0);
        let text = format!("note {index}: too dark for the cover, too small for the wall");
        let item = doc.add_item(ItemKind::Note { text }, center, v2(300.0, 100.0));
        if index % every != 0 {
            continue;
        }
        let about_words = Some(quote("too dark", 0));
        let about_place = Some(Spot { x: 0.5, y: 0.5 });
        let (words, place) = match index % 3 {
            0 => (about_words, None),
            1 => (None, about_place),
            _ => (None, None),
        };
        apply(&mut doc, &start(item, words, place), &user).unwrap();
    }
    doc
}

#[test]
fn on_a_heavy_board_every_thread_still_follows_and_marks_its_words_and_place() {
    let mut doc = heavy_board(2_000, 5);
    assert_eq!(doc.items.len(), 2_000 + 400);
    for item in doc.items.iter_mut().filter(|item| matches!(item.kind, ItemKind::Note { .. })) {
        item.transform.pos.y += 1_000.0;
    }
    follow_anchors(&mut doc);
    let by_item = open_counts(&doc);
    assert_eq!(by_item.len(), 400);
    let marks = open_quote_marks(&doc);
    assert_eq!(marks.len(), 134, "a third of the threads quote words that are in their notes' text");
    assert_eq!(open_spots(&doc).len(), 133, "a third point at a place");
    for (note, count) in by_item {
        let thread = threads_on(&doc, note).next().expect("a thread");
        assert_eq!(count, 1);
        let note_top = doc.item(note).unwrap().transform.aabb().min.y;
        let card = doc.item(thread.0).unwrap();
        assert_eq!(card.transform.pos.y - card.transform.size.y * 0.5, note_top, "level with its note");
    }
}

/// Prints how long `work` takes, on average over 200 calls.
fn time(label: &str, mut work: impl FnMut()) {
    let runs = 200;
    let started = std::time::Instant::now();
    for _ in 0..runs {
        work();
    }
    println!("{label}: {:.1} µs a call", started.elapsed().as_secs_f64() * 1e6 / f64::from(runs));
}

/// Times what a board with many threads pays: after every command, and when the canvas reads the board again.
/// Run with `cargo test -p fc-core -- --ignored --nocapture heavy_board_timings`.
#[test]
#[ignore = "a timing: run it by hand with --nocapture"]
fn heavy_board_timings() {
    let mut doc = heavy_board(2_000, 5);
    println!("{} items, {} open threads", doc.items.len(), open_counts(&doc).len());
    time("open_counts", || drop(open_counts(&doc)));
    time("open_quote_marks", || drop(open_quote_marks(&doc)));
    time("open_spots", || drop(open_spots(&doc)));
    time("follow_anchors (after every command)", || follow_anchors(&mut doc));
}
