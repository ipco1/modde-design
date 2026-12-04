//! Pin threads: starting, following their item, areas, moving, deleting and finding the item under a point.

use super::*;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, ItemCreate};
use crate::components::{ComponentRole, Part};
use crate::ids::CommentId;
use crate::kinds::comment::{
    CommentAdd, CommentCommand, CommentDelete, CommentDeleteThread, CommentStart, CommentThread, NEW_THREAD_SIZE, STACK_GAP,
    apply, follow_anchors,
};
use crate::kinds::frame::FrameRole;
use crate::kinds::{Frame, FreeWall, Zone};
use crate::workspace::Workspace;
use std::collections::BTreeSet;
use std::f32::consts::FRAC_PI_2;

fn user() -> Stamp {
    Stamp::new(Author::User, 10)
}

fn agent() -> Stamp {
    Stamp::new(Author::Agent { client: "kiro".into() }, 20)
}

fn close(a: V2, b: V2) -> bool {
    (a.x - b.x).abs() < 0.001 && (a.y - b.y).abs() < 0.001
}

/// A frame spanning `center ± size / 2`.
fn frame(doc: &mut Document, center: V2, size: V2) -> Id {
    doc.add_item(ItemKind::Frame(Frame::default()), center, size)
}

/// The start of a pin thread with a first message; `item` of `None` is a free pin.
fn start(item: Option<Id>) -> CommentStart {
    CommentStart { board: 1, item, text: "Here".into(), presentation: Presentation::Pin, ..Default::default() }
}

fn start_pin(doc: &mut Document, command: CommentStart, stamp: &Stamp) -> Result<Id, CommandError> {
    apply(doc, &CommentCommand::Start(command), stamp).map(|outcome| outcome.items[0])
}

fn thread_of(doc: &Document, card: Id) -> CommentThread {
    match &doc.item(card).unwrap().kind {
        ItemKind::Comment(thread) => thread.clone(),
        other => panic!("not a comment: {other:?}"),
    }
}

fn pos_of(doc: &Document, card: Id) -> V2 {
    doc.item(card).unwrap().transform.pos
}

fn move_to(doc: &mut Document, card: Id, to: PinTarget) -> Result<Outcome, CommandError> {
    apply(doc, &CommentCommand::Move(CommentMove { board: 1, item: card, to }), &user())
}

// ------------------------------------------------------------------ starting

#[test]
fn a_free_pin_sits_at_its_point_with_the_pin_size_and_no_item() {
    let mut doc = Document::default();
    let card = start_pin(&mut doc, CommentStart { at: Some(v2(120.0, -40.0)), ..start(None) }, &agent()).unwrap();
    let item = doc.item(card).unwrap();
    assert_eq!((item.transform.pos, item.transform.size), (v2(120.0, -40.0), PIN_SIZE));
    let thread = thread_of(&doc, card);
    assert!(thread.is_pin());
    assert_eq!((thread.anchor, thread.spot, thread.area), (None, None, None));
    assert_eq!(thread.messages[0].posted, agent(), "signed by the command's stamp");
}

#[test]
fn a_pin_on_an_item_sits_on_its_spot_and_follows_the_item_moved_resized_and_turned() {
    let mut doc = Document::default();
    let target = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let spot = Spot { x: 0.25, y: 0.5 };
    let pin = start_pin(&mut doc, CommentStart { spot: Some(spot), ..start(Some(target)) }, &user()).unwrap();
    assert!(close(pos_of(&doc, pin), v2(50.0, 100.0)), "a quarter across, halfway down");

    doc.item_mut(target).unwrap().transform.pos = v2(300.0, 100.0);
    follow_anchors(&mut doc);
    assert!(close(pos_of(&doc, pin), v2(250.0, 100.0)), "moved with the item");

    doc.item_mut(target).unwrap().transform.size = v2(400.0, 100.0);
    follow_anchors(&mut doc);
    assert!(close(pos_of(&doc, pin), v2(200.0, 100.0)), "the same fraction of the new width");

    let transform = &mut doc.item_mut(target).unwrap().transform;
    transform.size = v2(200.0, 100.0);
    transform.pos = v2(0.0, 0.0);
    transform.rotation = FRAC_PI_2;
    transform.scale = 2.0;
    follow_anchors(&mut doc);
    // Local (-50, 0) scaled by 2 and turned a quarter clockwise: (0, -100).
    assert!(close(pos_of(&doc, pin), v2(0.0, -100.0)), "scale and rotation count");
    assert_eq!(doc.item(pin).unwrap().transform.size, PIN_SIZE, "a pin keeps its size");
}

#[test]
fn a_pin_never_stacks_beside_its_item_and_does_not_push_a_card_thread() {
    let mut doc = Document::default();
    let target = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let pin = start_pin(&mut doc, CommentStart { spot: Some(Spot { x: 0.5, y: 0.5 }), ..start(Some(target)) }, &user()).unwrap();
    let card_start = CommentStart { board: 1, item: Some(target), text: "Hm".into(), ..Default::default() };
    let first = start_pin(&mut doc, card_start.clone(), &user()).unwrap();
    let second = start_pin(&mut doc, card_start, &user()).unwrap();
    let top = |card: Id| pos_of(&doc, card).y - doc.item(card).unwrap().transform.size.y * 0.5;
    assert_eq!(top(first), 50.0, "the first card is level with the item's top: the pin took no place in the stack");
    assert_eq!(top(second), 50.0 + NEW_THREAD_SIZE.y + STACK_GAP);
    assert!(close(pos_of(&doc, pin), v2(100.0, 100.0)), "the pin is on its spot, not beside the item");
}

#[test]
fn a_pin_about_an_area_of_an_item_has_the_corner_as_its_spot_and_an_outline_that_follows_the_item() {
    let mut doc = Document::default();
    let target = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let area = Area { x: 0.1, y: 0.2, width: 0.3, height: 0.4 };
    let pin = start_pin(&mut doc, CommentStart { area: Some(area), ..start(Some(target)) }, &user()).unwrap();
    let thread = thread_of(&doc, pin);
    assert_eq!((thread.spot, thread.area), (Some(Spot { x: 0.1, y: 0.2 }), Some(area)));
    assert!(close(pos_of(&doc, pin), v2(20.0, 70.0)), "the pin is on the area's top-left corner");
    let transform = doc.item(target).unwrap().transform;
    let corners = area.corners(Some(&transform));
    assert!(close(corners[0], v2(20.0, 70.0)) && close(corners[2], v2(80.0, 110.0)), "{corners:?}");
}

#[test]
fn a_free_area_is_a_world_rectangle_and_its_corner_is_the_pin_whatever_moves_the_card() {
    let mut doc = Document::default();
    let area = Area { x: 10.0, y: 20.0, width: 30.0, height: 40.0 };
    let pin = start_pin(&mut doc, CommentStart { area: Some(area), ..start(None) }, &user()).unwrap();
    assert!(close(pos_of(&doc, pin), v2(10.0, 20.0)));
    assert_eq!(area.corners(None), [v2(10.0, 20.0), v2(40.0, 20.0), v2(40.0, 60.0), v2(10.0, 60.0)]);
    doc.item_mut(pin).unwrap().transform.pos = v2(500.0, 500.0);
    follow_anchors(&mut doc);
    assert!(close(pos_of(&doc, pin), v2(10.0, 20.0)), "the area is where the pin is, so a stray move is undone");
}

#[test]
fn a_pin_whose_item_is_gone_stays_where_it_was() {
    let mut doc = Document::default();
    let target = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let spot = Spot { x: 0.0, y: 0.0 };
    let pin = start_pin(&mut doc, CommentStart { spot: Some(spot), ..start(Some(target)) }, &user()).unwrap();
    doc.remove(&[target]);
    follow_anchors(&mut doc);
    assert!(close(pos_of(&doc, pin), v2(0.0, 50.0)));
    assert_eq!(doc.item(pin).unwrap().transform.size, PIN_SIZE);
}

#[test]
fn a_pin_that_asks_for_something_impossible_creates_nothing() {
    let mut doc = Document::default();
    let target = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let comment = start_pin(&mut doc, CommentStart { at: Some(V2::ZERO), ..start(None) }, &user()).unwrap();
    let spot = Some(Spot { x: 0.5, y: 0.5 });
    let area = |x, y, width, height| Some(Area { x, y, width, height });
    let time = crate::kinds::comment::TimeAnchor { composition: None, at_ms: 0.0, end_ms: None, layer: None };
    let words = crate::kinds::comment::TextQuote { text: "n".into(), start: 0 };
    let cases: Vec<(&str, CommentStart)> = vec![
        ("words", CommentStart { quote: Some(words), ..start(Some(target)) }),
        ("an item with no place", start(Some(target))),
        ("`at` with an item", CommentStart { at: Some(V2::ZERO), spot, ..start(Some(target)) }),
        ("a spot and an area", CommentStart { spot, area: area(0.1, 0.1, 0.2, 0.2), ..start(Some(target)) }),
        ("a pin on a comment", CommentStart { spot, ..start(Some(comment)) }),
        ("a spot off the item", CommentStart { spot: Some(Spot { x: 1.5, y: 0.0 }), ..start(Some(target)) }),
        ("a free pin with no place", start(None)),
        ("`at` and `area`", CommentStart { at: Some(V2::ZERO), area: area(0.0, 0.0, 1.0, 1.0), ..start(None) }),
        ("a spot with no item", CommentStart { at: Some(V2::ZERO), spot, ..start(None) }),
        ("a moment with no item", CommentStart { at: Some(V2::ZERO), time: Some(time), ..start(None) }),
        ("a point at infinity", CommentStart { at: Some(v2(f32::INFINITY, 0.0)), ..start(None) }),
        ("a point beyond the limit", CommentStart { at: Some(v2(0.0, WORLD_LIMIT * 2.0)), ..start(None) }),
        ("a not-a-number point", CommentStart { at: Some(v2(f32::NAN, 0.0)), ..start(None) }),
        ("a flat world area", CommentStart { area: area(0.0, 0.0, 0.0, 5.0), ..start(None) }),
        ("a negative world area", CommentStart { area: area(0.0, 0.0, -5.0, 5.0), ..start(None) }),
        ("a huge world area", CommentStart { area: area(0.0, 0.0, WORLD_LIMIT * 2.0, 5.0), ..start(None) }),
        ("an area off the left of the item", CommentStart { area: area(-0.1, 0.0, 0.5, 0.5), ..start(Some(target)) }),
        ("an area past the right of the item", CommentStart { area: area(0.6, 0.0, 0.5, 0.5), ..start(Some(target)) }),
        ("a card with `at`", CommentStart { presentation: Presentation::Card, at: Some(V2::ZERO), ..start(Some(target)) }),
        ("a card with an area", CommentStart { presentation: Presentation::Card, area: area(0.0, 0.0, 0.5, 0.5), ..start(Some(target)) }),
        ("a card with no item", CommentStart { presentation: Presentation::Card, ..start(None) }),
    ];
    let items_before = doc.items.len();
    for (what, command) in cases {
        assert!(start_pin(&mut doc, command, &user()).is_err(), "{what} should be refused");
        assert_eq!(doc.items.len(), items_before, "{what} created something");
    }
}

#[test]
fn an_area_that_ends_exactly_at_the_item_s_edge_is_inside_it() {
    let mut doc = Document::default();
    let target = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let whole = Area { x: 0.0, y: 0.0, width: 1.0, height: 1.0 };
    assert!(start_pin(&mut doc, CommentStart { area: Some(whole), ..start(Some(target)) }, &user()).is_ok());
}

// ------------------------------------------------------------------ moving

#[test]
fn a_point_pin_moves_between_free_canvas_and_items_and_follows_the_new_item() {
    let mut doc = Document::default();
    let first = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let second = frame(&mut doc, v2(1_000.0, 0.0), v2(100.0, 100.0));
    let pin = start_pin(&mut doc, CommentStart { at: Some(v2(5.0, 5.0)), ..start(None) }, &user()).unwrap();

    move_to(&mut doc, pin, PinTarget::Anchored { item: first, spot: Spot { x: 1.0, y: 0.0 } }).unwrap();
    assert_eq!(thread_of(&doc, pin).anchor, Some(first));
    assert!(close(pos_of(&doc, pin), v2(200.0, 50.0)), "on the item's top-right corner");

    move_to(&mut doc, pin, PinTarget::Anchored { item: second, spot: Spot { x: 0.5, y: 0.5 } }).unwrap();
    doc.item_mut(second).unwrap().transform.pos = v2(1_000.0, 300.0);
    follow_anchors(&mut doc);
    assert!(close(pos_of(&doc, pin), v2(1_000.0, 300.0)), "it follows the second item now");

    move_to(&mut doc, pin, PinTarget::Free { at: v2(-70.0, 12.0) }).unwrap();
    let thread = thread_of(&doc, pin);
    assert_eq!((thread.anchor, thread.spot), (None, None), "freed");
    assert!(close(pos_of(&doc, pin), v2(-70.0, 12.0)));
    assert_eq!(thread.messages.len(), 1, "the conversation is untouched");
}

#[test]
fn an_area_keeps_its_size_when_its_pin_moves_between_world_and_items() {
    let mut doc = Document::default();
    let wide = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let small = frame(&mut doc, v2(1_000.0, 0.0), v2(100.0, 100.0));
    let area = Area { x: 100.0, y: 100.0, width: 50.0, height: 25.0 };
    let pin = start_pin(&mut doc, CommentStart { area: Some(area), ..start(None) }, &user()).unwrap();

    move_to(&mut doc, pin, PinTarget::Anchored { item: wide, spot: Spot { x: 0.0, y: 0.0 } }).unwrap();
    let on_wide = thread_of(&doc, pin).area.unwrap();
    assert!((on_wide.width - 0.25).abs() < 1e-5 && (on_wide.height - 0.25).abs() < 1e-5, "{on_wide:?}");
    assert_eq!(thread_of(&doc, pin).spot, Some(Spot { x: 0.0, y: 0.0 }));

    move_to(&mut doc, pin, PinTarget::Anchored { item: small, spot: Spot { x: 0.2, y: 0.2 } }).unwrap();
    let on_small = thread_of(&doc, pin).area.unwrap();
    assert!((on_small.width - 0.5).abs() < 1e-5 && (on_small.height - 0.25).abs() < 1e-5, "{on_small:?}");

    move_to(&mut doc, pin, PinTarget::Free { at: v2(7.0, 9.0) }).unwrap();
    let freed = thread_of(&doc, pin).area.unwrap();
    assert!(close(v2(freed.width, freed.height), v2(50.0, 25.0)), "back to world units: {freed:?}");
    assert!(close(pos_of(&doc, pin), v2(7.0, 9.0)));
}

#[test]
fn a_move_that_cannot_hold_the_area_or_names_nothing_real_changes_nothing() {
    let mut doc = Document::default();
    let small = frame(&mut doc, v2(100.0, 100.0), v2(100.0, 100.0));
    let area = Area { x: 0.0, y: 0.0, width: 80.0, height: 20.0 };
    let pin = start_pin(&mut doc, CommentStart { area: Some(area), ..start(None) }, &user()).unwrap();
    let before = thread_of(&doc, pin);
    let anchored = |item, x, y| PinTarget::Anchored { item, spot: Spot { x, y } };
    let refused = [
        ("an area that sticks out", anchored(small, 0.5, 0.0)),
        ("a spot off the item", anchored(small, 2.0, 0.0)),
        ("an item that isn't there", anchored(999, 0.0, 0.0)),
        ("the pin itself", anchored(pin, 0.0, 0.0)),
        ("a point at infinity", PinTarget::Free { at: v2(f32::INFINITY, 0.0) }),
    ];
    for (what, to) in refused {
        assert!(move_to(&mut doc, pin, to).is_err(), "{what} should be refused");
        assert_eq!(thread_of(&doc, pin), before, "{what} changed the thread");
    }
}

#[test]
fn only_pins_move_and_a_moment_survives_only_on_the_same_item() {
    let mut doc = Document::default();
    let target = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let other = frame(&mut doc, v2(900.0, 100.0), v2(200.0, 100.0));
    let card = start_pin(
        &mut doc,
        CommentStart { board: 1, item: Some(target), text: "Hm".into(), ..Default::default() },
        &user(),
    )
    .unwrap();
    assert!(move_to(&mut doc, card, PinTarget::Free { at: V2::ZERO }).is_err(), "a card moves with items_move");

    let pin = start_pin(&mut doc, CommentStart { spot: Some(Spot { x: 0.5, y: 0.5 }), ..start(Some(target)) }, &user()).unwrap();
    if let Some(ItemKind::Comment(thread)) = doc.item_mut(pin).map(|item| &mut item.kind) {
        thread.time = Some(crate::kinds::comment::TimeAnchor { composition: None, at_ms: 500.0, end_ms: None, layer: None });
    }
    move_to(&mut doc, pin, PinTarget::Anchored { item: target, spot: Spot { x: 0.9, y: 0.1 } }).unwrap();
    assert!(thread_of(&doc, pin).time.is_some(), "same item: the moment stays");
    move_to(&mut doc, pin, PinTarget::Anchored { item: other, spot: Spot { x: 0.1, y: 0.1 } }).unwrap();
    assert!(thread_of(&doc, pin).time.is_none(), "another item has another composition");
}

#[test]
fn comment_anchor_keeps_a_pin_valid() {
    use crate::kinds::comment::CommentAnchor;
    let mut doc = Document::default();
    let target = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let area = Area { x: 0.1, y: 0.1, width: 0.2, height: 0.2 };
    let pin = start_pin(&mut doc, CommentStart { area: Some(area), ..start(Some(target)) }, &user()).unwrap();
    let anchor = |target, spot| CommentCommand::Anchor(CommentAnchor { board: 1, item: pin, target, spot, ..Default::default() });
    assert!(apply(&mut doc, &anchor(Some(target), None), &user()).is_err(), "a pin on an item needs a spot");
    assert!(thread_of(&doc, pin).area.is_some(), "nothing changed");
    apply(&mut doc, &anchor(Some(target), Some(Spot { x: 0.5, y: 0.5 })), &user()).unwrap();
    assert_eq!(thread_of(&doc, pin).area, None, "a new spot drops the old area");
    apply(&mut doc, &anchor(None, None), &user()).unwrap();
    assert_eq!(thread_of(&doc, pin).anchor, None, "detached: a free pin where it was");
    assert!(thread_of(&doc, pin).is_pin());
}

// ------------------------------------------------------------------ deleting

#[test]
fn only_the_author_of_the_first_message_deletes_a_thread() {
    let mut doc = Document::default();
    let pin = start_pin(&mut doc, CommentStart { at: Some(V2::ZERO), ..start(None) }, &agent()).unwrap();
    let delete = CommentCommand::DeleteThread(CommentDeleteThread { board: 1, item: pin });
    assert!(apply(&mut doc, &delete, &user()).is_err(), "someone else's thread");
    assert!(doc.item(pin).is_some());
    apply(&mut doc, &delete, &agent()).unwrap();
    assert!(doc.item(pin).is_none(), "the author deleted it, with everything in it");

    let empty = start_pin(&mut doc, CommentStart { text: String::new(), at: Some(V2::ZERO), ..start(None) }, &agent()).unwrap();
    let delete = CommentCommand::DeleteThread(CommentDeleteThread { board: 1, item: empty });
    apply(&mut doc, &delete, &user()).unwrap();
    assert!(doc.item(empty).is_none(), "a thread with no message has no author to protect");
}

#[test]
fn deleting_a_thread_that_is_not_one_is_refused() {
    let mut doc = Document::default();
    let note = doc.add_item(ItemKind::Note { text: "n".into() }, V2::ZERO, v2(10.0, 10.0));
    let delete = |item| CommentCommand::DeleteThread(CommentDeleteThread { board: 1, item });
    assert!(apply(&mut doc, &delete(note), &user()).is_err());
    assert!(apply(&mut doc, &delete(999), &user()).is_err());
    assert!(doc.item(note).is_some());
}

#[test]
fn deleting_the_first_message_of_a_pin_deletes_the_thread_but_a_reply_only_the_reply() {
    let mut doc = Document::default();
    let pin = start_pin(&mut doc, CommentStart { at: Some(V2::ZERO), ..start(None) }, &agent()).unwrap();
    let add = CommentCommand::Add(CommentAdd { board: 1, item: pin, text: "Agreed".into(), ..Default::default() });
    let reply = CommentId(apply(&mut doc, &add, &user()).unwrap().parts[0]);
    let delete = |comment| CommentCommand::Delete(CommentDelete { board: 1, item: pin, comment });
    apply(&mut doc, &delete(reply), &user()).unwrap();
    assert_eq!(thread_of(&doc, pin).messages.len(), 1, "a reply goes alone");
    apply(&mut doc, &delete(CommentId(1)), &agent()).unwrap();
    assert!(doc.item(pin).is_none(), "the first message was the thread");
}

#[test]
fn deleting_the_only_message_of_a_card_still_leaves_the_empty_card() {
    let mut doc = Document::default();
    let target = frame(&mut doc, v2(100.0, 100.0), v2(200.0, 100.0));
    let card = start_pin(
        &mut doc,
        CommentStart { board: 1, item: Some(target), text: "Hm".into(), ..Default::default() },
        &user(),
    )
    .unwrap();
    let delete = CommentCommand::Delete(CommentDelete { board: 1, item: card, comment: CommentId(1) });
    apply(&mut doc, &delete, &user()).unwrap();
    assert!(thread_of(&doc, card).messages.is_empty(), "Draft's card stays, ready for a new message");
}

// ------------------------------------------------------------------ through the workspace (undo, old files)

fn workspace_with_frames() -> (Workspace, u64, Id, Id) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let mut create = |pos: V2| {
        let create = ItemCreate {
            board,
            kind: ItemKind::Frame(Frame::default()),
            pos: Some(pos),
            size: Some(v2(200.0, 100.0)),
            name: None,
            wall: None,
            index: None,
        };
        command::apply(&mut ws, &Command::ItemCreate(create), &user()).unwrap().items[0]
    };
    let (first, second) = (create(v2(0.0, 0.0)), create(v2(1_000.0, 0.0)));
    (ws, board, first, second)
}

fn run(ws: &mut Workspace, command: CommentCommand) -> Outcome {
    command::apply(ws, &Command::Comment(command), &user()).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn dragging_a_pin_to_another_frame_is_one_command_and_one_undo_step() {
    let (mut ws, board, first, second) = workspace_with_frames();
    let start = CommentStart { board, spot: Some(Spot { x: 0.5, y: 0.5 }), ..start(Some(first)) };
    let pin = run(&mut ws, CommentCommand::Start(start)).items[0];
    assert_eq!(ws.board(board).unwrap().doc.item(pin).unwrap().frame, None, "a pin is tied by its anchor, not nested");
    let before = ws.clone();
    let to = PinTarget::Anchored { item: second, spot: Spot { x: 0.0, y: 0.0 } };
    run(&mut ws, CommentCommand::Move(CommentMove { board, item: pin, to }));
    let place = |ws: &Workspace| ws.board(board).unwrap().doc.item(pin).unwrap().transform.pos;
    assert!(close(place(&ws), v2(900.0, -50.0)), "on the second frame's top-left corner");

    let changes = crate::history::diff(&before, &ws);
    assert_eq!(changes.units.len(), 1, "the pin is the only thing that changed: {:?}", changes.units);
    crate::history::revert(&mut ws, &changes);
    assert!(close(place(&ws), v2(0.0, 0.0)), "undone in one step, back on the first frame's middle");
}

#[test]
fn deleting_a_thread_through_the_workspace_removes_it_and_undo_brings_it_back() {
    let (mut ws, board, first, _) = workspace_with_frames();
    let start = CommentStart { board, spot: Some(Spot { x: 0.5, y: 0.5 }), ..start(Some(first)) };
    let pin = run(&mut ws, CommentCommand::Start(start)).items[0];
    let before = ws.clone();
    run(&mut ws, CommentCommand::DeleteThread(CommentDeleteThread { board, item: pin }));
    assert!(ws.board(board).unwrap().doc.item(pin).is_none());
    let changes = crate::history::diff(&before, &ws);
    crate::history::revert(&mut ws, &changes);
    let back = ws.board(board).unwrap().doc.item(pin).expect("undo restored it");
    assert!(matches!(&back.kind, ItemKind::Comment(thread) if thread.is_pin() && thread.messages.len() == 1));
}

#[test]
fn a_thread_saved_before_pins_loads_as_a_card_and_a_card_writes_nothing_new() {
    let old = r#"{"messages":[{"id":1,"text":"Too dark?"}],"is_resolved":false,"anchor":7,"spot":{"x":0.5,"y":0.25}}"#;
    let thread: CommentThread = serde_json::from_str(old).unwrap();
    assert_eq!(thread.presentation, Presentation::Card);
    assert_eq!(thread.area, None);
    assert_eq!((thread.anchor, thread.spot), (Some(7), Some(Spot { x: 0.5, y: 0.25 })));
    let written = serde_json::to_value(&thread).unwrap();
    assert!(written.get("presentation").is_none() && written.get("area").is_none(), "{written}");

    let pin = CommentThread { presentation: Presentation::Pin, area: Some(Area { x: 1.0, y: 2.0, width: 3.0, height: 4.0 }), ..thread };
    let back: CommentThread = serde_json::from_str(&serde_json::to_string(&pin).unwrap()).unwrap();
    assert_eq!(back, pin);
}

// ------------------------------------------------------------------ the item under a point (K12)

fn part_of(doc: &mut Document, id: Id) {
    doc.item_mut(id).unwrap().component = Some(ComponentRole::Part(Part { source: 1, overridden: BTreeSet::new() }));
}

#[test]
fn on_a_design_board_the_topmost_frame_under_the_point_is_the_container() {
    let mut doc = Document::default();
    let outer = frame(&mut doc, v2(0.0, 0.0), v2(400.0, 400.0));
    let inner = frame(&mut doc, v2(0.0, 0.0), v2(100.0, 100.0));
    let rect = doc.add_item(ItemKind::Rect { radius: 0.0 }, v2(0.0, 0.0), v2(50.0, 50.0));
    assert_eq!(container_at(&doc, BoardKind::Design, v2(10.0, 10.0)), Some(inner), "the innermost, drawn last");
    assert_eq!(container_at(&doc, BoardKind::Design, v2(150.0, 0.0)), Some(outer));
    assert_eq!(container_at(&doc, BoardKind::Design, v2(500.0, 0.0)), None, "empty canvas");
    assert_ne!(container_at(&doc, BoardKind::Design, v2(0.0, 0.0)), Some(rect), "only frames hold pins");
}

#[test]
fn a_frame_that_is_hidden_a_slice_or_a_part_of_an_instance_does_not_hold_a_pin() {
    let mut doc = Document::default();
    let outer = frame(&mut doc, v2(0.0, 0.0), v2(400.0, 400.0));
    let hidden = frame(&mut doc, v2(0.0, 0.0), v2(300.0, 300.0));
    doc.item_mut(hidden).unwrap().is_hidden = true;
    doc.add_item(ItemKind::Frame(Frame { role: FrameRole::Slice, ..Frame::default() }), v2(0.0, 0.0), v2(200.0, 200.0));
    let part = frame(&mut doc, v2(0.0, 0.0), v2(100.0, 100.0));
    part_of(&mut doc, part);
    assert_eq!(container_at(&doc, BoardKind::Design, v2(0.0, 0.0)), Some(outer));
}

#[test]
fn a_turned_frame_holds_only_the_points_on_the_frame_not_in_its_bounding_box() {
    let mut doc = Document::default();
    let long = frame(&mut doc, v2(0.0, 0.0), v2(400.0, 20.0));
    doc.item_mut(long).unwrap().transform.rotation = std::f32::consts::FRAC_PI_4;
    assert_eq!(container_at(&doc, BoardKind::Design, v2(100.0, 100.0)), Some(long), "on the diagonal frame");
    let corner = v2(140.0, -140.0);
    assert!(long_bounds_hold(&doc, long, corner), "the corner is inside the frame's bounding box");
    assert_eq!(container_at(&doc, BoardKind::Design, corner), None, "but it is not on the frame");
}

fn long_bounds_hold(doc: &Document, item: Id, point: V2) -> bool {
    doc.item(item).unwrap().transform.aabb().contains(point)
}

#[test]
fn on_a_draft_board_walls_and_free_walls_and_frames_hold_pins_but_zones_and_cards_do_not() {
    let mut doc = Document::default();
    let zone = doc.add_item(ItemKind::Zone(Zone::default()), v2(0.0, 0.0), v2(1_000.0, 1_000.0));
    assert_eq!(container_at(&doc, BoardKind::Board, v2(0.0, 0.0)), None, "a zone only marks an area");
    let free_wall = doc.add_item(ItemKind::FreeWall(FreeWall::default()), v2(0.0, 0.0), v2(600.0, 600.0));
    let wall = doc.add_item(ItemKind::Wall { title: "Act I".into() }, v2(0.0, 0.0), v2(300.0, 300.0));
    let note = doc.add_item(ItemKind::Note { text: "n".into() }, v2(0.0, 0.0), v2(100.0, 100.0));
    assert_eq!(container_at(&doc, BoardKind::Board, v2(0.0, 0.0)), Some(wall), "a card in a wall: the wall holds it");
    assert_eq!(container_at(&doc, BoardKind::Board, v2(250.0, 0.0)), Some(free_wall));
    assert_eq!(container_at(&doc, BoardKind::Board, v2(800.0, 0.0)), None);
    let framed = frame(&mut doc, v2(2_000.0, 0.0), v2(100.0, 100.0));
    assert_eq!(container_at(&doc, BoardKind::Board, v2(2_000.0, 0.0)), Some(framed));
    assert!(![wall, free_wall, framed].contains(&note) && zone != note);
}

#[test]
fn finding_the_container_stays_one_pass_on_a_big_board() {
    let mut doc = Document::default();
    for index in 0..2_000 {
        let center = v2((index % 50) as f32 * 300.0, (index / 50) as f32 * 300.0);
        doc.add_item(ItemKind::Note { text: "n".into() }, center, v2(100.0, 100.0));
    }
    let target = frame(&mut doc, v2(6_000.0, 6_000.0), v2(100.0, 100.0));
    let started = std::time::Instant::now();
    for _ in 0..200 {
        assert_eq!(container_at(&doc, BoardKind::Design, v2(6_000.0, 6_000.0)), Some(target));
    }
    assert!(started.elapsed().as_millis() < 500, "200 lookups on 2 000 items took {:?}", started.elapsed());
}

#[test]
fn two_hundred_pins_on_a_thousand_items_follow_their_items_in_one_pass() {
    let mut doc = Document::default();
    let mut pins = Vec::new();
    for index in 0..1_000 {
        let target = frame(&mut doc, v2(index as f32 * 300.0, 0.0), v2(100.0, 100.0));
        if index % 5 == 0 {
            let spot = Some(Spot { x: 0.5, y: 0.5 });
            pins.push((target, start_pin(&mut doc, CommentStart { spot, ..start(Some(target)) }, &user()).unwrap()));
        }
    }
    assert_eq!(pins.len(), 200);
    for (target, _) in &pins {
        doc.item_mut(*target).unwrap().transform.pos.y = 777.0;
    }
    follow_anchors(&mut doc);
    for (target, pin) in pins {
        assert_eq!(pos_of(&doc, pin).y, 777.0, "pin of frame {target}");
    }
}

#[test]
fn a_thread_made_with_item_create_has_its_pin_shape_checked() {
    let area = Some(Area { x: 1.0, y: 1.0, width: 5.0, height: 5.0 });
    let mut card_with_area = CommentThread { area, ..Default::default() };
    assert!(card_with_area.prepare_new(&agent()).is_err(), "an area belongs to a pin");
    let mut pin_on_item_without_spot = CommentThread { presentation: Presentation::Pin, anchor: Some(3), ..Default::default() };
    assert!(pin_on_item_without_spot.prepare_new(&agent()).is_err());
    let mut free_area = CommentThread { presentation: Presentation::Pin, area, ..Default::default() };
    assert!(free_area.prepare_new(&agent()).is_ok());
    let mut off_item = CommentThread {
        presentation: Presentation::Pin,
        anchor: Some(3),
        spot: Some(Spot { x: 0.0, y: 0.0 }),
        area: Some(Area { x: 0.0, y: 0.0, width: 2.0, height: 1.0 }),
        ..Default::default()
    };
    assert!(off_item.prepare_new(&agent()).is_err(), "fractions past the item");
}

#[test]
fn a_copied_pin_keeps_its_area_with_the_copied_item_and_becomes_a_point_without_it() {
    let area = Area { x: 0.1, y: 0.1, width: 0.2, height: 0.2 };
    let pin = CommentThread {
        presentation: Presentation::Pin,
        anchor: Some(7),
        spot: Some(Spot { x: 0.1, y: 0.1 }),
        area: Some(area),
        ..Default::default()
    };
    let mut with_item = pin.clone();
    with_item.follow_copy(&std::collections::HashMap::from([(7, 8)]));
    assert_eq!((with_item.anchor, with_item.area), (Some(8), Some(area)));
    let mut alone = pin;
    alone.follow_copy(&std::collections::HashMap::new());
    assert_eq!((alone.anchor, alone.spot, alone.area, alone.is_pin()), (None, None, None, true));
}
