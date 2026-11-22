use super::*;
use crate::author::Author;
use crate::command::{Command, ItemCreate, apply};
use crate::items::{ItemsCommand, ItemsLock};

fn user() -> Stamp {
    Stamp::new(Author::User, 1_000)
}

fn run(ws: &mut Workspace, cmd: Command) -> Result<Outcome, CommandError> {
    apply(ws, &cmd, &user())
}

fn create(ws: &mut Workspace, board: BoardId, kind: ItemKind, pos: V2, size: V2, wall: Option<Id>) -> Id {
    let create = ItemCreate { board, kind, pos: Some(pos), size: Some(size), name: None, wall, index: None };
    run(ws, Command::ItemCreate(create)).unwrap().items[0]
}

fn note(ws: &mut Workspace, board: BoardId, pos: V2) -> Id {
    create(ws, board, ItemKind::Note { text: "boo".into() }, pos, v2(200.0, 100.0), None)
}

fn next(board: BoardId, item: Id, direction: Direction, connect: bool) -> Command {
    Command::Place(PlaceCommand::Next(PlaceNext { board, item, direction, connect }))
}

fn project() -> (Workspace, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    (ws, board)
}

fn transform(ws: &Workspace, board: BoardId, id: Id) -> crate::model::Transform {
    ws.board(board).unwrap().doc.item(id).unwrap().transform
}

#[test]
fn next_creates_an_empty_item_of_the_same_kind_and_size_to_the_right() {
    let (mut ws, board) = project();
    let source = note(&mut ws, board, v2(0.0, 0.0));
    let outcome = run(&mut ws, next(board, source, Direction::Right, false)).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    let created = doc.item(outcome.items[0]).unwrap();
    assert_eq!(created.kind, ItemKind::Note { text: String::new() });
    assert_eq!(created.transform.size, v2(200.0, 100.0));
    assert_eq!(created.transform.pos, v2(200.0 + NEXT_GAP, 0.0), "top edges lined up, one gap to the right");
    assert!(outcome.links.is_empty());
}

#[test]
fn next_below_lines_up_left_edges_and_skips_a_taken_spot() {
    let (mut ws, board) = project();
    let source = note(&mut ws, board, v2(0.0, 0.0));
    let blocker = note(&mut ws, board, v2(0.0, 100.0 + NEXT_GAP));
    let outcome = run(&mut ws, next(board, source, Direction::Below, false)).unwrap();
    let pos = transform(&ws, board, outcome.items[0]).pos;
    assert_eq!(pos, v2(0.0, 2.0 * (100.0 + NEXT_GAP)), "one step past the blocker");
    assert_ne!(outcome.items[0], blocker);
}

#[test]
fn next_with_connect_draws_an_arrow_from_the_source() {
    let (mut ws, board) = project();
    let wall = create(&mut ws, board, ItemKind::Wall { title: "Act I".into() }, V2::ZERO, v2(288.0, 120.0), None);
    let outcome = run(&mut ws, next(board, wall, Direction::Right, true)).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    assert!(matches!(doc.item(outcome.items[0]).unwrap().kind, ItemKind::Wall { .. }));
    let link = doc.links.iter().find(|link| link.id == outcome.links[0]).unwrap();
    assert_eq!((link.from.item_id(), link.to.item_id()), (Some(wall), Some(outcome.items[0])));
}

#[test]
fn next_below_a_card_in_a_wall_stacks_the_new_card_right_after_it() {
    let (mut ws, board) = project();
    let wall_id = create(&mut ws, board, ItemKind::Wall { title: "Fog".into() }, V2::ZERO, v2(288.0, 120.0), None);
    let first = create(&mut ws, board, ItemKind::Note { text: "a".into() }, V2::ZERO, v2(200.0, 80.0), Some(wall_id));
    let last = create(&mut ws, board, ItemKind::Note { text: "b".into() }, V2::ZERO, v2(200.0, 80.0), Some(wall_id));
    let outcome = run(&mut ws, next(board, first, Direction::Below, false)).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(wall::children(doc, wall_id), vec![first, outcome.items[0], last]);
}

#[test]
fn next_to_a_board_card_creates_a_new_board() {
    let (mut ws, board) = project();
    let cellar = ws.add_child(board, "Cellar", BoardKind::Folder, V2::ZERO).unwrap();
    let card = ws.board(board).unwrap().doc.items[0].id;
    let outcome = run(&mut ws, next(board, card, Direction::Right, false)).unwrap();
    let new_board = ws.board(outcome.boards[0]).unwrap();
    assert_eq!(new_board.parent, Some(board));
    assert_eq!(new_board.kind, BoardKind::Folder, "same kind as its neighbour");
    assert_ne!(outcome.boards[0], cellar);
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(doc.item(outcome.items[0]).unwrap().kind, ItemKind::BoardRef { board: outcome.boards[0] });
}

#[test]
fn next_refuses_kinds_that_need_outside_content() {
    let (mut ws, board) = project();
    let media = ItemKind::Media { asset: "a.png".into(), media: crate::assets::MediaKind::Image };
    let image = create(&mut ws, board, media, V2::ZERO, v2(100.0, 100.0), None);
    let error = run(&mut ws, next(board, image, Direction::Right, false)).unwrap_err();
    assert!(error.0.contains("duplicate"), "{error}");
    assert!(run(&mut ws, next(board, 999, Direction::Right, false)).is_err());
}

#[test]
fn scale_multiplies_sizes_and_distances_from_the_anchor() {
    let (mut ws, board) = project();
    let left = note(&mut ws, board, v2(100.0, 50.0));
    let label = ItemKind::Text { text: "Boo".into(), font_size: 20.0 };
    let text = create(&mut ws, board, label, v2(400.0, 50.0), v2(60.0, 30.0), None);
    let scale = PlaceScale { board, items: vec![left, text], scale: 2.0, anchor: V2::ZERO };
    run(&mut ws, Command::Place(PlaceCommand::Scale(scale))).unwrap();
    assert_eq!(transform(&ws, board, left).pos, v2(200.0, 100.0));
    assert_eq!(transform(&ws, board, left).size, v2(400.0, 200.0));
    assert_eq!(transform(&ws, board, text).pos, v2(800.0, 100.0));
    let ItemKind::Text { font_size, .. } = ws.board(board).unwrap().doc.item(text).unwrap().kind else { panic!() };
    assert_eq!(font_size, 40.0);
}

#[test]
fn scale_refuses_absurd_factors_and_locked_items() {
    let (mut ws, board) = project();
    let id = note(&mut ws, board, V2::ZERO);
    let scale = |factor| {
        let request = PlaceScale { board, items: vec![id], scale: factor, anchor: V2::ZERO };
        Command::Place(PlaceCommand::Scale(request))
    };
    assert!(run(&mut ws, scale(0.0)).is_err());
    assert!(run(&mut ws, scale(f32::NAN)).is_err());
    let lock = ItemsCommand::Lock(ItemsLock { board, items: vec![id], is_locked: true });
    run(&mut ws, Command::Items(lock)).unwrap();
    let error = run(&mut ws, scale(2.0)).unwrap_err();
    assert!(error.0.contains("locked"), "{error}");
}

fn match_size(board: BoardId, items: Vec<Id>, dimension: Dimension, to: SizeSource) -> Command {
    Command::Place(PlaceCommand::MatchSize(PlaceMatchSize { board, items, dimension, to }))
}

#[test]
fn match_width_takes_the_largest_and_keeps_each_top_left_corner() {
    let (mut ws, board) = project();
    let narrow = create(&mut ws, board, ItemKind::Ellipse, v2(50.0, 50.0), v2(100.0, 100.0), None);
    let wide = create(&mut ws, board, ItemKind::Ellipse, v2(500.0, 50.0), v2(300.0, 40.0), None);
    run(&mut ws, match_size(board, vec![narrow, wide], Dimension::Width, SizeSource::Largest)).unwrap();
    let matched = transform(&ws, board, narrow);
    assert_eq!(matched.size, v2(300.0, 100.0), "height unchanged");
    assert_eq!(matched.pos - matched.size * 0.5, V2::ZERO, "top-left stays");
    assert_eq!(transform(&ws, board, wide).size, v2(300.0, 40.0));
}

#[test]
fn match_size_keeps_an_image_aspect_and_a_note_height() {
    let (mut ws, board) = project();
    let media = ItemKind::Media { asset: "a.png".into(), media: crate::assets::MediaKind::Image };
    let image = create(&mut ws, board, media, V2::ZERO, v2(100.0, 50.0), None);
    let text_note = note(&mut ws, board, v2(500.0, 0.0));
    let first = create(&mut ws, board, ItemKind::Ellipse, v2(900.0, 0.0), v2(400.0, 300.0), None);
    run(&mut ws, match_size(board, vec![first, image, text_note], Dimension::Both, SizeSource::First)).unwrap();
    assert_eq!(transform(&ws, board, image).size, v2(400.0, 200.0), "2:1 kept, width from the first");
    assert_eq!(transform(&ws, board, text_note).size, v2(400.0, 100.0), "a note's height follows its text");
}

#[test]
fn match_size_needs_two_items_outside_walls() {
    let (mut ws, board) = project();
    let wall_id = create(&mut ws, board, ItemKind::Wall { title: "Fog".into() }, V2::ZERO, v2(288.0, 120.0), None);
    let card = create(&mut ws, board, ItemKind::Note { text: "a".into() }, V2::ZERO, v2(200.0, 80.0), Some(wall_id));
    let loose = note(&mut ws, board, v2(900.0, 0.0));
    assert!(run(&mut ws, match_size(board, vec![card, loose], Dimension::Width, SizeSource::Largest)).is_err());
}

#[test]
fn next_stamps_the_new_item_as_created_and_leaves_the_source_unedited() {
    let (mut ws, board) = project();
    let source = note(&mut ws, board, V2::ZERO);
    let later = Stamp::new(Author::User, 9_000);
    let outcome = apply(&mut ws, &next(board, source, Direction::Right, false), &later).unwrap();
    let doc = &ws.board(board).unwrap().doc;
    assert_eq!(doc.item(outcome.items[0]).unwrap().created, Some(later));
    assert_eq!(doc.item(source).unwrap().edited, Some(user()));
}
