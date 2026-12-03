use super::*;
use crate::author::{Author, Stamp};
use crate::board::{BoardCommand, BoardMoveItems};
use crate::command::{self, Command, ItemCreate, LinkCreate};
use crate::workspace::BoardKind;

fn user() -> Stamp {
    Stamp::new(Author::User, 1)
}

fn run(ws: &mut Workspace, cmd: Command) -> Result<Outcome, CommandError> {
    command::apply(ws, &cmd, &user())
}

fn create(ws: &mut Workspace, board: BoardId, kind: ItemKind, pos: V2, wall: Option<Id>) -> Id {
    let create = ItemCreate { board, kind, pos: Some(pos), size: None, name: None, wall, index: None };
    run(ws, Command::ItemCreate(create)).unwrap().items[0]
}

fn note(ws: &mut Workspace, board: BoardId, pos: V2) -> Id {
    create(ws, board, ItemKind::Note { text: "fog".into() }, pos, None)
}

fn send(board: BoardId, items: Vec<Id>) -> Command {
    Command::Tray(TrayCommand::Send(TraySend { board, items }))
}

fn place(board: BoardId, items: Vec<Id>, at: Option<V2>) -> Command {
    Command::Tray(TrayCommand::Place(TrayPlace { board, items, at }))
}

fn doc(ws: &Workspace, board: BoardId) -> &Document {
    &ws.board(board).unwrap().doc
}

#[test]
fn a_sent_item_leaves_the_canvas_with_its_links_and_comes_back_with_them_when_placed() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let sent = note(&mut ws, board, V2::ZERO);
    let stays = note(&mut ws, board, v2(400.0, 0.0));
    run(&mut ws, Command::LinkCreate(LinkCreate { board, from: sent, to: stays, label: None })).unwrap();

    run(&mut ws, send(board, vec![sent])).unwrap();

    assert!(doc(&ws, board).item(sent).is_none());
    assert!(doc(&ws, board).links.is_empty());
    assert_eq!(doc(&ws, board).tray.count(), 1);
    assert_eq!(doc(&ws, board).tray.links.len(), 1);

    let placed = run(&mut ws, place(board, vec![sent], Some(v2(100.0, 900.0)))).unwrap().items;

    assert_eq!(placed, vec![sent], "it keeps its id");
    assert_eq!(doc(&ws, board).item(sent).unwrap().transform.pos, v2(100.0, 900.0));
    assert_eq!(doc(&ws, board).links.len(), 1);
    assert!(doc(&ws, board).tray.is_empty());
}

#[test]
fn a_wall_goes_to_the_tray_with_its_cards_and_counts_once() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let wall = create(&mut ws, board, ItemKind::Wall { title: "Fog".into() }, V2::ZERO, None);
    let card = create(&mut ws, board, ItemKind::Note { text: "a".into() }, V2::ZERO, Some(wall));
    run(&mut ws, send(board, vec![wall])).unwrap();
    let tray = &doc(&ws, board).tray;
    assert_eq!((tray.items.len(), tray.count()), (2, 1));

    run(&mut ws, place(board, vec![wall], Some(v2(500.0, 500.0)))).unwrap();

    assert_eq!(wall::children(doc(&ws, board), wall), vec![card], "the card is stacked in its wall again");
}

#[test]
fn a_card_sent_without_its_wall_leaves_the_wall() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let wall = create(&mut ws, board, ItemKind::Wall { title: "Fog".into() }, V2::ZERO, None);
    let card = create(&mut ws, board, ItemKind::Note { text: "a".into() }, V2::ZERO, Some(wall));
    run(&mut ws, send(board, vec![card])).unwrap();
    run(&mut ws, place(board, vec![card], Some(v2(900.0, 0.0)))).unwrap();
    assert_eq!(doc(&ws, board).item(card).unwrap().parent, None);
    assert!(wall::children(doc(&ws, board), wall).is_empty());
}

#[test]
fn several_placed_items_land_side_by_side_from_the_point() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let first = note(&mut ws, board, V2::ZERO);
    let second = note(&mut ws, board, v2(0.0, 600.0));
    run(&mut ws, send(board, vec![first, second])).unwrap();
    run(&mut ws, place(board, vec![second, first], Some(v2(0.0, 0.0)))).unwrap();
    let second_item = doc(&ws, board).item(second).unwrap().transform;
    let first_item = doc(&ws, board).item(first).unwrap().transform;
    assert_eq!(second_item.pos, V2::ZERO);
    assert_eq!(first_item.pos.y, 0.0);
    let gap = (first_item.pos.x - first_item.size.x * 0.5) - (second_item.pos.x + second_item.size.x * 0.5);
    assert_eq!(gap, PLACE_GAP);
}

#[test]
fn locked_items_board_cards_and_strangers_are_refused() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    ws.add_child(board, "Cellar", BoardKind::Board, V2::ZERO).unwrap();
    let card = doc(&ws, board).items[0].id;
    assert!(run(&mut ws, send(board, vec![card])).is_err(), "a board card");
    let locked = note(&mut ws, board, V2::ZERO);
    let lock = crate::items::ItemsLock { board, items: vec![locked], is_locked: true };
    run(&mut ws, Command::Items(crate::items::ItemsCommand::Lock(lock))).unwrap();
    assert!(run(&mut ws, send(board, vec![locked])).is_err());
    assert!(run(&mut ws, send(board, vec![999])).is_err());
    assert!(run(&mut ws, place(board, vec![locked], None)).is_err(), "not in the tray");
    assert!(doc(&ws, board).tray.is_empty());
}

#[test]
fn items_moved_to_a_board_without_a_point_wait_in_its_tray_but_board_cards_land_on_it() {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    let cellar = ws.add_child(project, "Cellar", BoardKind::Board, v2(-600.0, 0.0)).unwrap();
    let attic = ws.add_child(project, "Attic", BoardKind::Board, v2(-900.0, 0.0)).unwrap();
    let is_attic_card = |item: &&Item| item.kind == ItemKind::BoardRef { board: attic };
    let attic_card = doc(&ws, project).items.iter().find(is_attic_card).unwrap().id;
    let first = note(&mut ws, project, V2::ZERO);
    let second = note(&mut ws, project, v2(300.0, 0.0));
    run(&mut ws, Command::LinkCreate(LinkCreate { board: project, from: first, to: second, label: None })).unwrap();
    let request = BoardMoveItems { from: project, items: vec![first, second, attic_card], to: cellar, at: None };

    let moved = run(&mut ws, Command::Board(BoardCommand::MoveItems(request))).unwrap().items;

    let target = doc(&ws, cellar);
    assert_eq!(target.tray.count(), 2);
    assert_eq!(target.tray.links.len(), 1, "the link between them waits with them");
    assert_eq!(target.items.len(), 1, "only the board card is on the canvas");
    assert_eq!(ws.children(cellar), vec![attic]);
    let placed = run(&mut ws, place(cellar, moved[..2].to_vec(), Some(V2::ZERO))).unwrap().items;
    assert_eq!(placed.len(), 2);
    assert_eq!(doc(&ws, cellar).links.len(), 1);
}

#[test]
fn placing_without_a_point_goes_right_of_the_content_and_undo_brings_the_tray_back() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let item = note(&mut ws, board, V2::ZERO);
    let other = note(&mut ws, board, v2(1000.0, 0.0));
    run(&mut ws, send(board, vec![item])).unwrap();
    let mut journal = crate::journal::Journal::new(&ws);
    let key = crate::journal::TransactionKey::Gesture;
    journal.apply(&mut ws, &place(board, vec![item], None), &user(), key).unwrap();
    journal.settle(&ws);
    let placed = doc(&ws, board).item(item).unwrap().transform.aabb();
    let content = doc(&ws, board).item(other).unwrap().transform.aabb();
    assert!(placed.min.x > content.max.x);
    journal.undo(&mut ws);
    assert_eq!(doc(&ws, board).tray.count(), 1);
}

#[test]
fn a_clip_added_to_the_tray_gets_fresh_ids() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let item = note(&mut ws, board, V2::ZERO);
    let clip = Clip::copy(doc(&ws, board), &[item]);
    let added = add_clip(&mut ws.board_mut(board).unwrap().doc, &clip);
    assert_eq!(added.len(), 1);
    assert_ne!(added[0], item);
    assert_eq!(doc(&ws, board).tray.items[0].id, added[0]);
}

#[test]
fn old_board_files_load_with_an_empty_tray_and_an_empty_tray_is_not_written() {
    let doc = Document::default();
    let json = doc.to_json();
    assert!(!json.contains("tray"));
    assert!(Document::from_json(&json).unwrap().tray.is_empty());
}

// ---------------------------------------------------------------------------------------------
// Clips from the browser (DR15.1)

fn add(board: BoardId, items: Vec<TrayNewItem>) -> Command {
    Command::Tray(TrayCommand::Add(TrayAdd { board, items }))
}

fn new_item(kind: ItemKind) -> TrayNewItem {
    TrayNewItem { kind, name: None, size: None, origin: None }
}

fn clipped_note(text: &str) -> TrayNewItem {
    new_item(ItemKind::Note { text: text.into() })
}

#[test]
fn added_items_arrive_in_the_tray_in_order_and_never_touch_the_canvas() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let page = new_item(ItemKind::Bookmark(crate::kinds::Bookmark::of_url("https://example.com/post")));
    let image = new_item(ItemKind::Media { asset: "c0ffee.png".into(), media: crate::MediaKind::Image });

    let added = run(&mut ws, add(board, vec![clipped_note("Fog rolls in"), page, image])).unwrap().items;

    assert_eq!(added.len(), 3);
    assert!(doc(&ws, board).items.is_empty(), "the canvas never held them");
    let in_tray: Vec<Id> = doc(&ws, board).tray.entries().map(|item| item.id).collect();
    assert_eq!(in_tray, added, "the tray lists them as they were given");
    assert!(matches!(doc(&ws, board).tray.items[1].kind, ItemKind::Bookmark(_)));
    let lefts: Vec<f32> = doc(&ws, board).tray.items.iter().map(|item| item.transform.aabb().min.x).collect();
    assert!(lefts.windows(2).all(|pair| pair[1] > pair[0]), "one row, left to right: {lefts:?}");
}

#[test]
fn an_added_item_keeps_its_name_and_credit_and_is_stamped_by_its_author() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let origin = Origin { url: "https://example.com/post".into(), site: "example.com".into(), ..Default::default() };
    let clip = TrayNewItem {
        name: Some("  Fog notes  ".into()),
        origin: Some(origin.clone()),
        ..clipped_note("Fog rolls in")
    };
    let id = run(&mut ws, add(board, vec![clip])).unwrap().items[0];
    let item = doc(&ws, board).tray.items.iter().find(|item| item.id == id).unwrap();
    assert_eq!(item.name, "Fog notes");
    assert_eq!(item.origin, Some(origin));
    assert_eq!(item.created, Some(user()));
    assert_eq!(item.edited, Some(user()));
}

#[test]
fn an_added_item_is_placed_on_the_canvas_like_any_tray_item_and_keeps_its_credit() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let origin = Origin::of_url("https://example.com/post");
    let id = run(&mut ws, add(board, vec![TrayNewItem { origin: Some(origin.clone()), ..clipped_note("Fog") }]))
        .unwrap()
        .items[0];
    run(&mut ws, place(board, vec![id], Some(v2(500.0, 500.0)))).unwrap();
    let item = doc(&ws, board).item(id).unwrap();
    assert_eq!(item.transform.pos, v2(500.0, 500.0));
    assert_eq!(item.origin, Some(origin));
    assert!(doc(&ws, board).tray.is_empty());
}

#[test]
fn one_bad_item_adds_none_and_says_which() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let good = clipped_note("Fog");
    let bad_asset = new_item(ItemKind::Media { asset: "../../workspace.json".into(), media: crate::MediaKind::Image });
    let error = run(&mut ws, add(board, vec![good.clone(), bad_asset])).unwrap_err();
    assert!(error.0.starts_with("item 2: "), "{error}");
    assert!(error.0.contains("not an asset id"), "{error}");
    assert!(doc(&ws, board).tray.is_empty(), "the good one wasn't added either");

    let refused = |item: TrayNewItem| run(&mut ws.clone(), add(board, vec![item])).unwrap_err().0;
    assert!(refused(new_item(ItemKind::Wall { title: "Mood".into() })).contains("can't be made in the tray"));
    assert!(refused(new_item(ItemKind::BoardRef { board })).contains("can't be made in the tray"));
    assert!(refused(clipped_note(&"x".repeat(MAX_NOTE_CHARS + 1))).contains("make a page"));
    let bad_origin = Origin { url: "javascript:alert(1)".into(), ..Default::default() };
    assert!(refused(TrayNewItem { origin: Some(bad_origin), ..good.clone() }).contains("not an http or https URL"));
    for size in [v2(0.0, 10.0), v2(f32::NAN, 10.0), v2(10.0, f32::INFINITY), v2(-1.0, 5.0)] {
        let sized = TrayNewItem { size: Some(size), ..good.clone() };
        assert!(refused(sized).contains("size must be positive"), "{size:?}");
    }
    let bad_url = new_item(ItemKind::Bookmark(crate::kinds::Bookmark::of_url("ftp://example.com")));
    assert!(!refused(bad_url).is_empty());
}

#[test]
fn nothing_too_few_too_many_or_for_another_board_is_added() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    assert!(run(&mut ws, add(board, Vec::new())).unwrap_err().0.contains("no items"));
    let many = vec![clipped_note("x"); MAX_ADD_ITEMS + 1];
    assert!(run(&mut ws, add(board, many)).unwrap_err().0.contains("at most"));
    assert!(run(&mut ws, add(board + 99, vec![clipped_note("x")])).unwrap_err().0.contains("does not exist"));
    let limit = vec![clipped_note("x"); MAX_ADD_ITEMS];
    assert_eq!(run(&mut ws, add(board, limit)).unwrap().items.len(), MAX_ADD_ITEMS);
}

#[test]
fn adding_to_the_tray_undoes_as_one_step() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let mut journal = crate::journal::Journal::new(&ws);
    let key = crate::journal::TransactionKey::Gesture;
    journal.apply(&mut ws, &add(board, vec![clipped_note("a"), clipped_note("b")]), &user(), key).unwrap();
    journal.settle(&ws);
    assert_eq!(doc(&ws, board).tray.count(), 2);
    journal.undo(&mut ws);
    assert!(doc(&ws, board).tray.is_empty());
}

#[test]
fn an_add_command_round_trips_through_json_as_a_tray_op() {
    let command = add(7, vec![clipped_note("Fog")]);
    let json = serde_json::to_value(&command).unwrap();
    assert_eq!(json["type"], "tray");
    assert_eq!(json["op"], "add");
    assert_eq!(serde_json::from_value::<Command>(json).unwrap(), command);
}
