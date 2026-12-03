use super::*;
use crate::author::Author;
use crate::items::ItemsCommand;
use crate::journal::{Journal, TransactionKey};
use crate::math::{Aabb, v2};
use crate::wall;

fn user() -> Stamp {
    Stamp::new(Author::User, 0)
}

fn note(text: &str) -> NewItem {
    NewItem {
        key: None,
        kind: ItemKind::Note { text: text.into() },
        pos: None,
        size: Some(v2(100.0, 40.0)),
        name: None,
        wall: None,
        index: None,
        near: None,
        side: Side::Right,
        caption: None,
        origin: None,
    }
}

fn keyed(key: &str, mut item: NewItem) -> NewItem {
    item.key = Some(key.into());
    item
}

fn in_wall(wall_key: &str, mut item: NewItem) -> NewItem {
    item.wall = Some(ItemRef::Key(wall_key.into()));
    item
}

fn link(from: &str, to: &str) -> NewLink {
    NewLink {
        from: ItemRef::Key(from.into()),
        to: ItemRef::Key(to.into()),
        label: None,
    }
}

fn call(board: BoardId, items: Vec<NewItem>) -> ItemsCreate {
    ItemsCreate {
        board,
        items,
        links: Vec::new(),
        layout: None,
    }
}

fn layout(shape: LayoutShape) -> NewLayout {
    NewLayout {
        shape,
        gap: None,
        columns: None,
        column_width: None,
        center: None,
    }
}

fn run(ws: &mut Workspace, create: ItemsCreate) -> Result<Outcome, CommandError> {
    command::apply(ws, &Command::Items(ItemsCommand::Create(create)), &user())
}

fn board() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    (ws, board)
}

fn pos_of(ws: &Workspace, board: BoardId, id: Id) -> V2 {
    ws.board(board).unwrap().doc.item(id).unwrap().transform.pos
}

fn box_of(ws: &Workspace, board: BoardId, id: Id) -> Aabb {
    ws.board(board).unwrap().doc.item(id).unwrap().transform.aabb()
}

/// Whether two of the board's items that aren't stacked in a wall share area.
fn has_overlap(ws: &Workspace, board: BoardId) -> bool {
    let doc = &ws.board(board).unwrap().doc;
    let boxes: Vec<Aabb> = doc
        .items
        .iter()
        .filter(|item| item.parent.is_none())
        .map(|item| item.transform.aabb())
        .collect();
    let share_area =
        |a: &Aabb, b: &Aabb| a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y;
    boxes
        .iter()
        .enumerate()
        .any(|(at, first)| boxes[at + 1..].iter().any(|second| share_area(first, second)))
}

#[test]
fn a_wall_and_its_cards_are_made_in_one_call() {
    let (mut ws, board) = board();
    let wall_entry = NewItem {
        kind: ItemKind::Wall { title: "Mood".into() },
        size: None,
        ..note("")
    };
    let items = vec![
        keyed("mood", wall_entry),
        in_wall("mood", note("fog")),
        in_wall("mood", note("candles")),
    ];
    let outcome = run(&mut ws, call(board, items)).unwrap();
    assert_eq!(outcome.items.len(), 3);
    assert!(outcome.skipped.is_empty());
    let wall_id = outcome.names["mood"];
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(wall::children(doc, wall_id), vec![outcome.items[1], outcome.items[2]]);
}

#[test]
fn a_bad_item_is_skipped_with_its_reason_and_the_rest_is_made() {
    let (mut ws, board) = board();
    let bad = in_wall("nowhere", note("lost"));
    let links = vec![link("a", "b"), link("a", "ghost")];
    let items = vec![keyed("a", note("a")), bad, keyed("b", note("b"))];
    let outcome = run(
        &mut ws,
        ItemsCreate {
            links,
            ..call(board, items)
        },
    )
    .unwrap();
    assert_eq!(outcome.items.len(), 2);
    assert_eq!(outcome.links.len(), 1);
    assert_eq!(outcome.skipped.len(), 2);
    assert_eq!(
        (outcome.skipped[0].part, outcome.skipped[0].index),
        (SkippedPart::Item, 1)
    );
    assert!(outcome.skipped[0].reason.contains("nowhere"), "{:?}", outcome.skipped);
    assert_eq!(
        (outcome.skipped[1].part, outcome.skipped[1].index),
        (SkippedPart::Link, 1)
    );
}

#[test]
fn a_call_where_nothing_can_be_made_fails_and_changes_nothing() {
    let (mut ws, board) = board();
    let before = ws.clone();
    let bad = NewItem {
        wall: Some(ItemRef::Id(999)),
        ..note("x")
    };
    assert!(run(&mut ws, call(board, vec![bad])).is_err());
    assert_eq!(ws, before);
}

#[test]
fn items_without_a_position_go_beside_near_without_overlapping() {
    let (mut ws, board) = board();
    let hub = NewItem {
        pos: Some(V2::ZERO),
        ..note("hub")
    };
    let anchor = run(&mut ws, call(board, vec![hub])).unwrap().items[0];
    // Something already sits right of the anchor: the first new note has to go past it.
    let blocker = NewItem {
        pos: Some(v2(50.0 + place::NEXT_GAP + 50.0, 0.0)),
        ..note("blocker")
    };
    run(&mut ws, call(board, vec![blocker])).unwrap();
    let near = |text| NewItem {
        near: Some(ItemRef::Id(anchor)),
        ..note(text)
    };
    let below = NewItem {
        near: Some(ItemRef::Id(anchor)),
        side: Side::Below,
        ..note("under")
    };
    let outcome = run(&mut ws, call(board, vec![near("one"), near("two"), below])).unwrap();
    assert!(!has_overlap(&ws, board));
    assert_eq!(
        pos_of(&ws, board, outcome.items[0]).y,
        0.0,
        "beside, top edges lined up"
    );
    assert!(pos_of(&ws, board, outcome.items[0]).x > 100.0);
    assert!(pos_of(&ws, board, outcome.items[1]).x > pos_of(&ws, board, outcome.items[0]).x);
    assert_eq!(pos_of(&ws, board, outcome.items[2]), v2(0.0, 40.0 + place::NEXT_GAP));
}

#[test]
fn items_without_near_make_a_row_after_the_content() {
    let (mut ws, board) = board();
    let outcome = run(&mut ws, call(board, vec![note("a"), note("b"), note("c")])).unwrap();
    let pos: Vec<V2> = outcome.items.iter().map(|id| pos_of(&ws, board, *id)).collect();
    assert_eq!(pos[1].y, pos[0].y);
    assert_eq!(pos[2].x - pos[1].x, 100.0 + place::NEXT_GAP);
}

#[test]
fn the_whole_batch_is_one_undo_step() {
    let (mut ws, board) = board();
    let mut journal = Journal::new(&ws);
    let create = ItemsCreate {
        links: vec![link("a", "b")],
        ..call(board, vec![keyed("a", note("a")), keyed("b", note("b"))])
    };
    let cmd = Command::Items(ItemsCommand::Create(create));
    journal.apply(&mut ws, &cmd, &user(), TransactionKey::Gesture).unwrap();
    journal.settle(&ws);
    assert_eq!(ws.board(board).unwrap().doc.items.len(), 2);
    journal.undo(&mut ws);
    // Ids aren't handed out again after an undo, so the board's id counter may differ; its content may not.
    let doc = &ws.board(board).unwrap().doc;
    assert!(doc.items.is_empty() && doc.links.is_empty());
}

#[test]
fn a_caption_and_a_credit_are_set_on_the_item_they_were_given_to() {
    let (mut ws, board) = board();
    let credit = Origin {
        url: "https://example.com/fog".into(),
        author: "Ana Ruiz".into(),
        site: "Flickr via Openverse".into(),
        license: "CC BY 2.0".into(),
        ..Default::default()
    };
    let credited = NewItem {
        caption: Some("Fog at dawn".into()),
        origin: Some(credit.clone()),
        ..note("fog")
    };
    let outcome = run(&mut ws, call(board, vec![credited, note("plain")])).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    let first = doc.item(outcome.items[0]).unwrap();
    assert_eq!(first.caption, "Fog at dawn");
    assert_eq!(first.origin, Some(credit));
    let second = doc.item(outcome.items[1]).unwrap();
    assert_eq!((second.caption.as_str(), &second.origin), ("", &None));
}

#[test]
fn a_bad_credit_skips_that_item_and_makes_the_others() {
    let (mut ws, board) = board();
    let nameless = Origin::default();
    let not_web = Origin {
        url: "file:///etc/passwd".into(),
        ..Default::default()
    };
    let items = vec![
        NewItem {
            origin: Some(nameless),
            ..note("one")
        },
        NewItem {
            origin: Some(not_web),
            ..note("two")
        },
        note("three"),
    ];
    let outcome = run(&mut ws, call(board, items)).unwrap();
    assert_eq!(outcome.items.len(), 1, "only the one without a credit is made");
    assert_eq!(
        outcome.skipped.iter().map(|skipped| skipped.index).collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert!(
        outcome.skipped[1].reason.contains("not an http or https URL"),
        "{:?}",
        outcome.skipped
    );
    assert_eq!(
        ws.board(board).unwrap().doc.items.len(),
        1,
        "nothing half-made is left behind"
    );
}

#[test]
fn a_mind_map_is_made_and_laid_out_as_a_tree_in_one_call() {
    let (mut ws, board) = board();
    let nodes = ["root", "mood", "sound", "light", "fog", "candles"];
    let items: Vec<NewItem> = nodes.iter().map(|key| keyed(key, note(key))).collect();
    let links = vec![
        link("root", "mood"),
        link("root", "sound"),
        link("root", "light"),
        link("mood", "fog"),
        link("light", "candles"),
    ];
    let tree = NewLayout {
        center: Some(ItemRef::Key("root".into())),
        ..layout(LayoutShape::Tree)
    };
    let create = ItemsCreate {
        links,
        layout: Some(tree),
        ..call(board, items)
    };
    let outcome = run(&mut ws, create).unwrap();
    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
    assert_eq!(outcome.links.len(), 5);
    let at = |key: &str| pos_of(&ws, board, outcome.names[key]);
    assert!(at("mood").x > at("root").x, "branches grow to the right of the centre");
    assert_eq!(
        (at("mood").x, at("sound").x),
        (at("light").x, at("light").x),
        "one column per depth"
    );
    assert!(at("fog").x > at("mood").x, "the grandchildren are one column further");
    assert!(
        at("mood").y < at("sound").y && at("sound").y < at("light").y,
        "siblings keep the order of the call"
    );
    assert!(!has_overlap(&ws, board));
}

#[test]
fn the_layout_of_a_call_keeps_the_order_of_its_items_whatever_their_first_spots_were() {
    let (mut ws, board) = board();
    // Placed right to left on purpose: the call's order is the one the row must follow.
    let items = vec![
        NewItem {
            pos: Some(v2(900.0, 0.0)),
            ..keyed("first", note("1"))
        },
        NewItem {
            pos: Some(v2(500.0, 0.0)),
            ..keyed("second", note("2"))
        },
        NewItem {
            pos: Some(v2(100.0, 0.0)),
            ..keyed("third", note("3"))
        },
    ];
    let create = ItemsCreate {
        layout: Some(layout(LayoutShape::Row)),
        ..call(board, items)
    };
    let outcome = run(&mut ws, create).unwrap();
    let x = |key: &str| pos_of(&ws, board, outcome.names[key]).x;
    assert!(
        x("first") < x("second") && x("second") < x("third"),
        "first, second, third from the left"
    );
}

#[test]
fn a_flow_chart_follows_its_arrows_down_the_page() {
    let (mut ws, board) = board();
    let items: Vec<NewItem> = ["start", "left", "right", "end"]
        .iter()
        .map(|key| keyed(key, note(key)))
        .collect();
    let links = vec![
        link("start", "left"),
        link("start", "right"),
        link("left", "end"),
        link("right", "end"),
    ];
    let create = ItemsCreate {
        links,
        layout: Some(layout(LayoutShape::Flow)),
        ..call(board, items)
    };
    let outcome = run(&mut ws, create).unwrap();
    let y = |key: &str| pos_of(&ws, board, outcome.names[key]).y;
    assert!(y("start") < y("left") && y("left") == y("right") && y("right") < y("end"));
    assert!(!has_overlap(&ws, board));
}

#[test]
fn a_layout_arranges_the_walls_and_leaves_their_cards_in_them() {
    let (mut ws, board) = board();
    let wall_entry = |title: &str| NewItem {
        kind: ItemKind::Wall { title: title.into() },
        size: None,
        ..note("")
    };
    let items = vec![
        keyed("a", wall_entry("A")),
        in_wall("a", note("a1")),
        in_wall("a", note("a2")),
        keyed("b", wall_entry("B")),
        in_wall("b", note("b1")),
        keyed("c", wall_entry("C")),
    ];
    let grid = NewLayout {
        columns: Some(3),
        ..layout(LayoutShape::Grid)
    };
    let outcome = run(
        &mut ws,
        ItemsCreate {
            layout: Some(grid),
            ..call(board, items)
        },
    )
    .unwrap();
    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
    let (a, b, c) = (outcome.names["a"], outcome.names["b"], outcome.names["c"]);
    assert!(
        box_of(&ws, board, a).max.x <= box_of(&ws, board, b).min.x,
        "A, B and C in one row"
    );
    assert!(box_of(&ws, board, b).max.x <= box_of(&ws, board, c).min.x);
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(wall::children(doc, a), vec![outcome.items[1], outcome.items[2]]);
    for card in [outcome.items[1], outcome.items[2]] {
        let (inside, wall_box) = (box_of(&ws, board, card), box_of(&ws, board, a));
        assert!(
            inside.min.x >= wall_box.min.x && inside.max.x <= wall_box.max.x,
            "a card follows its wall"
        );
    }
    assert!(!has_overlap(&ws, board));
}

#[test]
fn a_layout_that_cannot_be_applied_is_reported_and_the_items_stay_made() {
    let (mut ws, board) = board();
    let lonely = ItemsCreate {
        layout: Some(layout(LayoutShape::Masonry)),
        ..call(board, vec![note("only one")])
    };
    let outcome = run(&mut ws, lonely).unwrap();
    assert_eq!(outcome.items.len(), 1);
    assert_eq!(outcome.skipped.len(), 1);
    assert_eq!(
        (outcome.skipped[0].part, outcome.skipped[0].index),
        (SkippedPart::Layout, 0)
    );
    assert!(
        outcome.skipped[0].reason.contains("two or more items"),
        "{:?}",
        outcome.skipped
    );

    let nowhere = NewLayout {
        center: Some(ItemRef::Key("ghost".into())),
        ..layout(LayoutShape::Tree)
    };
    let ghost = ItemsCreate {
        layout: Some(nowhere),
        ..call(board, vec![note("a"), note("b")])
    };
    let outcome = run(&mut ws, ghost).unwrap();
    assert_eq!(outcome.items.len(), 2);
    assert!(
        outcome.skipped[0].reason.contains("no item with key \"ghost\""),
        "{:?}",
        outcome.skipped
    );
}

#[test]
fn a_layout_with_a_gap_that_is_not_allowed_is_reported_and_changes_no_position() {
    let (mut ws, board) = board();
    let gap = NewLayout {
        gap: Some(f32::INFINITY),
        ..layout(LayoutShape::Row)
    };
    let create = ItemsCreate {
        layout: Some(gap),
        ..call(board, vec![note("a"), note("b")])
    };
    let outcome = run(&mut ws, create).unwrap();
    assert_eq!(outcome.items.len(), 2);
    assert!(
        outcome.skipped[0].reason.contains("gap must be"),
        "{:?}",
        outcome.skipped
    );
    assert!(!has_overlap(&ws, board), "they stay where the call placed them");
}

#[test]
fn a_call_over_the_item_limit_is_refused_and_changes_nothing() {
    let (mut ws, board) = board();
    let before = ws.clone();
    let too_many: Vec<NewItem> = (0..=MAX_BATCH_ITEMS).map(|number| note(&number.to_string())).collect();
    let error = run(&mut ws, call(board, too_many)).unwrap_err();
    assert!(error.0.contains("at most 500 items"), "{}", error.0);
    let links: Vec<NewLink> = (0..=MAX_BATCH_LINKS).map(|_| link("a", "b")).collect();
    let error = run(
        &mut ws,
        ItemsCreate {
            links,
            ..call(board, vec![keyed("a", note("a")), keyed("b", note("b"))])
        },
    );
    assert!(error.unwrap_err().0.contains("1000 links"));
    assert_eq!(ws, before);
}

#[test]
fn a_position_that_is_not_a_finite_number_skips_that_item() {
    let (mut ws, board) = board();
    let items = vec![
        NewItem {
            pos: Some(v2(f32::INFINITY, 0.0)),
            ..note("far")
        },
        NewItem {
            pos: Some(v2(0.0, f32::NAN)),
            ..note("lost")
        },
        NewItem {
            size: Some(v2(f32::NAN, 10.0)),
            ..note("shapeless")
        },
        note("fine"),
    ];
    let outcome = run(&mut ws, call(board, items)).unwrap();
    assert_eq!(outcome.items.len(), 1);
    assert_eq!(outcome.skipped.len(), 3);
    assert!(
        outcome.skipped[0].reason.contains("pos must be finite"),
        "{:?}",
        outcome.skipped
    );
    assert!(
        outcome.skipped[2].reason.contains("size must be positive"),
        "{:?}",
        outcome.skipped
    );
}

#[test]
fn five_hundred_items_with_their_links_and_a_layout_are_made_in_one_call_without_overlaps() {
    let (mut ws, board) = board();
    let items: Vec<NewItem> = (0..MAX_BATCH_ITEMS)
        .map(|number| keyed(&format!("n{number}"), note("x")))
        .collect();
    let links: Vec<NewLink> = (1..MAX_BATCH_ITEMS)
        .map(|number| link(&format!("n{}", (number - 1) / 3), &format!("n{number}")))
        .collect();
    let tree = NewLayout {
        center: Some(ItemRef::Key("n0".into())),
        ..layout(LayoutShape::Tree)
    };
    let outcome = run(
        &mut ws,
        ItemsCreate {
            links,
            layout: Some(tree),
            ..call(board, items)
        },
    )
    .unwrap();
    assert_eq!((outcome.items.len(), outcome.links.len()), (500, 499));
    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
    assert!(!has_overlap(&ws, board));
}
