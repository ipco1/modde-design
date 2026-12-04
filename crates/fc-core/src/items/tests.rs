use super::*;
use crate::author::{Author, Stamp};
use crate::command::{
    self, ItemCreate, ItemPos, ItemTransform, ItemUpdate, ItemsDelete, ItemsMove, LinkCreate, WallInsert, apply,
};
use crate::color::ColorRef;
use crate::ids::{LabelId, SyncGroupId};
use crate::kinds::{Drawing, TodoCommand};
use crate::math::{V2, v2};
use crate::model::{ItemKind, Rgba};
use crate::project_info::Label;
use crate::workspace::BoardKind;

fn user() -> Stamp {
    Stamp::new(Author::User, 1_000)
}

fn run(ws: &mut Workspace, cmd: Command) -> Outcome {
    apply(ws, &cmd, &user()).unwrap_or_else(|error| panic!("{cmd:?}: {error}"))
}

fn create(ws: &mut Workspace, board: BoardId, kind: ItemKind, pos: V2, wall: Option<Id>) -> Id {
    let create = ItemCreate { board, kind, pos: Some(pos), size: None, name: None, wall, index: None };
    run(ws, Command::ItemCreate(create)).items[0]
}

fn note(text: &str) -> ItemKind {
    ItemKind::Note { text: text.into() }
}

fn item(ws: &Workspace, board: BoardId, id: Id) -> &crate::model::Item {
    ws.board(board).unwrap().doc.item(id).unwrap()
}

/// A project with a child board.
fn two_boards() -> (Workspace, BoardId, BoardId) {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    let cellar = ws.add_child(project, "Cellar", BoardKind::Board, v2(-500.0, 0.0)).unwrap();
    (ws, project, cellar)
}

fn locked_note() -> (Workspace, BoardId, Id) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let note = create(&mut ws, board, note("fixed"), V2::ZERO, None);
    let lock = ItemsCommand::Lock(ItemsLock { board, items: vec![note], is_locked: true });
    run(&mut ws, Command::Items(lock));
    (ws, board, note)
}

// ------------------------------------------------------------------ lock

#[test]
fn a_locked_item_cant_be_moved_resized_or_deleted_but_its_text_changes() {
    let (mut ws, board, note) = locked_note();
    assert!(item(&ws, board, note).is_locked);
    let moves = vec![ItemPos { item: note, pos: v2(50.0, 0.0) }];
    let refused = [
        Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false }),
        Command::ItemTransform(ItemTransform { board, item: note, size: Some(v2(10.0, 10.0)), ..Default::default() }),
        Command::ItemsDelete(ItemsDelete { board, items: vec![note] }),
    ];
    for cmd in refused {
        let error = apply(&mut ws, &cmd, &user()).unwrap_err();
        assert!(error.0.contains("locked"), "{cmd:?}: {error}");
    }
    let edit = ItemUpdate { board, item: note, text: Some("still editable".into()), ..Default::default() };
    run(&mut ws, Command::ItemUpdate(edit));
}

#[test]
fn an_unlocked_item_moves_again_and_locking_a_missing_item_is_refused() {
    let (mut ws, board, note) = locked_note();
    let unlock = ItemsCommand::Lock(ItemsLock { board, items: vec![note], is_locked: false });
    run(&mut ws, Command::Items(unlock));
    let moves = vec![ItemPos { item: note, pos: v2(50.0, 0.0) }];
    run(&mut ws, Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false }));
    let missing = ItemsCommand::Lock(ItemsLock { board, items: vec![999], is_locked: true });
    assert!(apply(&mut ws, &Command::Items(missing), &user()).is_err());
}

#[test]
fn locking_stamps_the_items_as_edited() {
    let (ws, board, note) = locked_note();
    assert_eq!(item(&ws, board, note).edited, Some(user()));
}

#[test]
fn a_wall_holding_a_locked_card_cant_be_deleted() {
    let (mut ws, board, _) = locked_note();
    let wall = create(&mut ws, board, ItemKind::Wall { title: "Fog".into() }, v2(600.0, 0.0), None);
    let card = create(&mut ws, board, note("pinned"), V2::ZERO, Some(wall));
    run(&mut ws, Command::Items(ItemsCommand::Lock(ItemsLock { board, items: vec![card], is_locked: true })));
    let error = apply(&mut ws, &Command::ItemsDelete(ItemsDelete { board, items: vec![wall] }), &user()).unwrap_err();
    assert!(error.0.contains("locked"), "{error}");
}

#[test]
fn a_locked_image_cant_be_stacked_and_a_locked_stack_cant_be_split() {
    use crate::assets::MediaKind;
    use crate::kinds::image_stack::{ImageStackCreate, ImageStackSplit};
    let (mut ws, board, _) = two_boards();
    let image = |asset: &str| ItemKind::Media { asset: asset.into(), media: MediaKind::Image };
    let first = create(&mut ws, board, image("a.png"), V2::ZERO, None);
    let second = create(&mut ws, board, image("b.png"), v2(400.0, 0.0), None);
    let lock = |items| Command::Items(ItemsCommand::Lock(ItemsLock { board, items, is_locked: true }));
    run(&mut ws, lock(vec![first]));
    let stack = Command::ImageStackCreate(ImageStackCreate { board, items: vec![first, second] });
    assert!(apply(&mut ws, &stack, &user()).unwrap_err().0.contains("locked"));

    run(&mut ws, Command::Items(ItemsCommand::Lock(ItemsLock { board, items: vec![first], is_locked: false })));
    let stacked = run(&mut ws, stack).items[0];
    run(&mut ws, lock(vec![stacked]));
    let split = Command::ImageStackSplit(ImageStackSplit { board, item: stacked });
    assert!(apply(&mut ws, &split, &user()).unwrap_err().0.contains("locked"));
}

#[test]
fn a_board_whose_card_is_locked_cant_be_deleted_or_moved() {
    let (mut ws, project, cellar) = two_boards();
    let attic = ws.add_child(project, "Attic", BoardKind::Board, v2(500.0, 0.0)).unwrap();
    let is_cellar_card = |item: &&crate::model::Item| item.kind == (ItemKind::BoardRef { board: cellar });
    let card = ws.board(project).unwrap().doc.items.iter().find(is_cellar_card).unwrap().id;
    run(&mut ws, Command::Items(ItemsCommand::Lock(ItemsLock { board: project, items: vec![card], is_locked: true })));
    let delete = Command::BoardDelete(command::BoardDelete { board: cellar });
    let move_into = Command::BoardMove(command::BoardMove { board: cellar, parent: Some(attic), at: None });
    for refused in [delete, move_into] {
        assert!(apply(&mut ws, &refused, &user()).unwrap_err().0.contains("locked"), "{refused:?}");
    }
    assert!(ws.board(cellar).is_some());
}

// ------------------------------------------------------------------ delete and duplicate

#[test]
fn deleting_a_wall_deletes_its_cards() {
    let (mut ws, board, _) = two_boards();
    let wall = create(&mut ws, board, ItemKind::Wall { title: "Fog".into() }, V2::ZERO, None);
    let card = create(&mut ws, board, note("in wall"), V2::ZERO, Some(wall));
    let loose = create(&mut ws, board, note("loose"), v2(800.0, 0.0), None);
    run(&mut ws, Command::ItemsDelete(ItemsDelete { board, items: vec![wall] }));
    let doc = &ws.board(board).unwrap().doc;
    assert!(doc.item(wall).is_none() && doc.item(card).is_none());
    assert!(doc.item(loose).is_some());
}

#[test]
fn duplicating_a_wall_duplicates_its_cards_and_the_links_between_them() {
    let (mut ws, board, _) = two_boards();
    let wall = create(&mut ws, board, ItemKind::Wall { title: "Fog".into() }, V2::ZERO, None);
    let first = create(&mut ws, board, note("a"), V2::ZERO, Some(wall));
    let second = create(&mut ws, board, note("b"), V2::ZERO, Some(wall));
    run(&mut ws, Command::LinkCreate(LinkCreate { board, from: first, to: second, label: None }));
    let duplicate = ItemsDuplicate { board, items: vec![wall], offset: None };
    let outcome = run(&mut ws, Command::ItemsDuplicate(duplicate));
    assert_eq!(outcome.items.len(), 3, "the wall and its two cards");
    assert_eq!(outcome.links.len(), 1);
    let doc = &ws.board(board).unwrap().doc;
    let copy = outcome.items[0];
    assert_eq!(wall::children(doc, copy), outcome.items[1..].to_vec());
    assert_eq!(wall::children(doc, wall), vec![first, second], "the original keeps its cards");
}

#[test]
fn a_duplicated_card_stays_in_its_wall_and_keeps_labels_but_not_reactions() {
    let (mut ws, board, _) = two_boards();
    let wall = create(&mut ws, board, ItemKind::Wall { title: "Fog".into() }, V2::ZERO, None);
    let card = create(&mut ws, board, note("a"), V2::ZERO, Some(wall));
    let original = ws.board_mut(board).unwrap().doc.item_mut(card).unwrap();
    original.labels = vec![LabelId(7)];
    original.reactions = vec![crate::model::Reaction { emoji: "👻".into(), people: vec![] }];
    original.synced = Some(SyncGroupId(3));
    let copy = run(&mut ws, Command::ItemsDuplicate(ItemsDuplicate { board, items: vec![card], offset: None })).items[0];
    let copied = item(&ws, board, copy);
    assert_eq!(copied.parent, Some(wall));
    assert_eq!(copied.labels, vec![LabelId(7)]);
    assert!(copied.reactions.is_empty() && copied.synced.is_none());
}

// ------------------------------------------------------------------ copy and paste

#[test]
fn pasting_on_another_board_keeps_relative_positions_and_links_and_gives_new_ids() {
    let (mut ws, project, cellar) = two_boards();
    let left = create(&mut ws, project, note("left"), v2(0.0, 0.0), None);
    let right = create(&mut ws, project, note("right"), v2(300.0, 100.0), None);
    run(&mut ws, Command::LinkCreate(LinkCreate { board: project, from: left, to: right, label: Some("to".into()) }));
    let clip = Clip::copy(&ws.board(project).unwrap().doc, &[left, right]);
    assert_eq!(clip.links.len(), 1);

    let at = v2(1000.0, 1000.0);
    let paste = ItemsPaste { board: cellar, clip, at: Some(at) };
    let outcome = run(&mut ws, Command::Items(ItemsCommand::Paste(paste)));

    assert_eq!(outcome.items.len(), 2);
    let (new_left, new_right) = (item(&ws, cellar, outcome.items[0]), item(&ws, cellar, outcome.items[1]));
    assert_eq!(new_right.transform.pos - new_left.transform.pos, v2(300.0, 100.0));
    let center = (new_left.transform.aabb().min + new_right.transform.aabb().max) * 0.5;
    assert_eq!(center, at);
    let link = &ws.board(cellar).unwrap().doc.links[0];
    assert_eq!((link.from.item_id(), link.to.item_id()), (Some(new_left.id), Some(new_right.id)));
    assert_eq!(new_left.created, Some(user()), "a pasted item is new");
    assert!(item(&ws, project, left).transform.pos == V2::ZERO, "the original stays");
}

#[test]
fn a_pasted_card_whose_wall_stayed_behind_lands_loose() {
    let (mut ws, project, cellar) = two_boards();
    let wall = create(&mut ws, project, ItemKind::Wall { title: "Fog".into() }, V2::ZERO, None);
    let card = create(&mut ws, project, note("in wall"), V2::ZERO, Some(wall));
    let clip = Clip::copy(&ws.board(project).unwrap().doc, &[card]);
    let paste = ItemsPaste { board: project, clip, at: Some(v2(900.0, 0.0)) };
    let pasted = run(&mut ws, Command::Items(ItemsCommand::Paste(paste))).items[0];
    assert_eq!(item(&ws, project, pasted).parent, None);
    let clip = Clip::copy(&ws.board(project).unwrap().doc, &[wall]);
    assert_eq!(clip.items.len(), 2, "a copied wall takes its cards");
    let outcome = run(&mut ws, Command::Items(ItemsCommand::Paste(ItemsPaste { board: cellar, clip, at: None })));
    assert_eq!(item(&ws, cellar, outcome.items[1]).parent, Some(outcome.items[0]));
}

#[test]
fn a_clip_leaves_out_board_cards_and_a_paste_drops_labels_the_project_lacks() {
    let mut ws = Workspace::default();
    let manor = ws.add_project("Manor");
    let crypt = ws.add_project("Crypt");
    let child = ws.add_child(manor, "Attic", BoardKind::Board, V2::ZERO).unwrap();
    let card = ws.board(manor).unwrap().doc.items.iter().find(|i| i.kind == ItemKind::BoardRef { board: child });
    let card = card.unwrap().id;
    let note_id = create(&mut ws, manor, note("tagged"), v2(500.0, 0.0), None);
    let fog = Label { id: LabelId(40), name: "fog".into(), color: ColorRef::Custom { rgba: Rgba::rgb(1, 2, 3) } };
    ws.project_info_mut(manor).unwrap().labels.push(fog);
    ws.board_mut(manor).unwrap().doc.item_mut(note_id).unwrap().labels = vec![LabelId(40)];

    let clip = Clip::copy(&ws.board(manor).unwrap().doc, &[card, note_id]);
    assert_eq!(clip.items.len(), 1, "no board card");
    let pasted = run(&mut ws, Command::Items(ItemsCommand::Paste(ItemsPaste { board: crypt, clip, at: None }))).items[0];
    assert!(item(&ws, crypt, pasted).labels.is_empty());
}

#[test]
fn a_paste_refuses_a_clip_with_a_repeated_id_or_a_bad_size_and_an_empty_clip() {
    let (mut ws, project, _) = two_boards();
    let note_id = create(&mut ws, project, note("a"), V2::ZERO, None);
    let mut clip = Clip::copy(&ws.board(project).unwrap().doc, &[note_id]);
    clip.items.push(clip.items[0].clone());
    let paste = |clip: Clip| Command::Items(ItemsCommand::Paste(ItemsPaste { board: project, clip, at: None }));
    assert!(apply(&mut ws, &paste(clip.clone()), &user()).unwrap_err().0.contains("twice"));
    clip.items.pop();
    clip.items[0].transform.size = v2(0.0, 10.0);
    assert!(apply(&mut ws, &paste(clip), &user()).unwrap_err().0.contains("positive size"));
    assert!(apply(&mut ws, &paste(Clip::default()), &user()).is_err());
}

#[test]
fn a_cut_is_a_copy_then_a_delete_and_pasting_it_brings_the_items_back() {
    let (mut ws, project, cellar) = two_boards();
    let note_id = create(&mut ws, project, note("moving out"), V2::ZERO, None);
    let clip = Clip::copy(&ws.board(project).unwrap().doc, &[note_id]);
    run(&mut ws, Command::ItemsDelete(ItemsDelete { board: project, items: vec![note_id] }));
    let pasted = run(&mut ws, Command::Items(ItemsCommand::Paste(ItemsPaste { board: cellar, clip, at: None }))).items[0];
    assert!(matches!(&item(&ws, cellar, pasted).kind, ItemKind::Note { text } if text == "moving out"));
}

#[test]
fn clip_plain_text_joins_the_words_of_its_items() {
    let (mut ws, project, _) = two_boards();
    let first = create(&mut ws, project, note("**Fog** rolls in"), V2::ZERO, None);
    let shape = create(&mut ws, project, ItemKind::Ellipse, v2(300.0, 0.0), None);
    let clip = Clip::copy(&ws.board(project).unwrap().doc, &[first, shape]);
    assert_eq!(clip.plain_text(), "Fog rolls in");
}

#[test]
fn pasting_text_creates_the_item_it_reads_as() {
    let (mut ws, project, _) = two_boards();
    let paste = |text: &str| {
        let paste = ItemsPasteText { board: project, text: text.into(), at: Some(v2(10.0, 20.0)) };
        Command::Items(ItemsCommand::PasteText(paste))
    };
    let note_id = run(&mut ws, paste("buy candles")).items[0];
    assert_eq!(item(&ws, project, note_id).transform.pos, v2(10.0, 20.0));
    let link = run(&mut ws, paste("https://vimeo.com/76979871")).items[0];
    assert!(matches!(&item(&ws, project, link).kind, ItemKind::Bookmark(bookmark) if bookmark.embed.is_some()));
    assert!(apply(&mut ws, &paste("  \n"), &user()).is_err());
}

#[test]
fn pasting_a_style_gives_every_item_the_copied_style() {
    let (mut ws, project, _) = two_boards();
    let first = create(&mut ws, project, note("a"), V2::ZERO, None);
    let second = create(&mut ws, project, ItemKind::Rect { radius: 4.0 }, v2(300.0, 0.0), None);
    let mut style = item(&ws, project, first).style.clone();
    style.fill = Rgba::rgb(200, 30, 30);
    style.stroke_width = 9_999.0;
    let paste = ItemsPasteStyle { board: project, items: vec![first, second], style };
    run(&mut ws, Command::Items(ItemsCommand::PasteStyle(paste)));
    for id in [first, second] {
        assert_eq!(item(&ws, project, id).style.fill, Rgba::rgb(200, 30, 30));
        assert_eq!(item(&ws, project, id).style.stroke_width, MAX_STROKE_WIDTH, "clamped like item_style");
    }
}

// ------------------------------------------------------------------ synced copies

fn synced_copy(ws: &mut Workspace, board: BoardId, items: Vec<Id>, to: Option<BoardId>) -> Outcome {
    run(ws, Command::Items(ItemsCommand::SyncedCopy(ItemsSyncedCopy { board, items, to, at: None })))
}

fn note_text(ws: &Workspace, board: BoardId, id: Id) -> String {
    match &item(ws, board, id).kind {
        ItemKind::Note { text } => text.clone(),
        other => panic!("not a note: {other:?}"),
    }
}

#[test]
fn editing_a_synced_copy_updates_the_original_on_another_board_but_not_its_place() {
    let (mut ws, project, cellar) = two_boards();
    let original = create(&mut ws, project, note("first draft"), V2::ZERO, None);
    let copy = synced_copy(&mut ws, project, vec![original], Some(cellar)).items[0];
    assert_eq!(item(&ws, project, original).synced, item(&ws, cellar, copy).synced);
    assert!(item(&ws, cellar, copy).synced.is_some());

    let edit = ItemUpdate { board: cellar, item: copy, text: Some("final".into()), ..Default::default() };
    let later = Stamp::new(Author::Agent { client: "kiro".into() }, 2_000);
    apply(&mut ws, &Command::ItemUpdate(edit), &later).unwrap();
    assert_eq!(ws.board(project).unwrap().changed, Some(later.clone()));
    let moves = vec![ItemPos { item: copy, pos: v2(777.0, 0.0) }];
    run(&mut ws, Command::ItemsMove(ItemsMove { board: cellar, moves, time: 0.0, record: false }));

    assert_eq!(note_text(&ws, project, original), "final");
    assert_eq!(item(&ws, project, original).edited, Some(later), "the original is stamped by the editor");
    assert_eq!(item(&ws, project, original).transform.pos, V2::ZERO, "the position is each copy's own");
}

#[test]
fn a_kind_edit_and_a_style_reach_every_synced_copy() {
    let (mut ws, project, _) = two_boards();
    let list = crate::kinds::TodoList { title: "Rituals".into(), ..Default::default() };
    let original = create(&mut ws, project, ItemKind::Todo(list), V2::ZERO, None);
    let copies = synced_copy(&mut ws, project, vec![original], None).items;
    let second = synced_copy(&mut ws, project, copies.clone(), None).items;
    let update = crate::kinds::todo::TodoUpdate { board: project, item: second[0], title: "Rites".into() };
    run(&mut ws, Command::Todo(TodoCommand::Update(update)));
    for id in [original, copies[0], second[0]] {
        assert!(matches!(&item(&ws, project, id).kind, ItemKind::Todo(list) if list.title == "Rites"), "{id}");
    }
}

#[test]
fn breaking_the_sync_frees_the_copy_and_a_lone_original_too() {
    let (mut ws, project, cellar) = two_boards();
    let original = create(&mut ws, project, note("shared"), V2::ZERO, None);
    let copy = synced_copy(&mut ws, project, vec![original], Some(cellar)).items[0];
    run(&mut ws, Command::Items(ItemsCommand::Unsync(ItemsUnsync { board: cellar, items: vec![copy] })));
    assert!(item(&ws, cellar, copy).synced.is_none());
    assert!(item(&ws, project, original).synced.is_none(), "a group of one is no sync");
    let edit = ItemUpdate { board: cellar, item: copy, text: Some("mine now".into()), ..Default::default() };
    run(&mut ws, Command::ItemUpdate(edit));
    assert_eq!(note_text(&ws, project, original), "shared");
}

fn send_to_tray(ws: &mut Workspace, board: BoardId, items: Vec<Id>) {
    let send = crate::tray::TraySend { board, items };
    run(ws, Command::Tray(crate::tray::TrayCommand::Send(send)));
}

#[test]
fn a_synced_copy_waiting_in_the_tray_follows_its_group_so_placing_it_brings_no_stale_text() {
    let (mut ws, project, cellar) = two_boards();
    let original = create(&mut ws, project, note("first draft"), V2::ZERO, None);
    let copy = synced_copy(&mut ws, project, vec![original], Some(cellar)).items[0];
    send_to_tray(&mut ws, cellar, vec![copy]);

    let edit = ItemUpdate { board: project, item: original, text: Some("final".into()), ..Default::default() };
    let later = Stamp::new(Author::Agent { client: "kiro".into() }, 2_000);
    apply(&mut ws, &Command::ItemUpdate(edit), &later).unwrap();

    let waiting = &ws.board(cellar).unwrap().doc.tray.items[0];
    assert!(matches!(&waiting.kind, ItemKind::Note { text } if text == "final"));
    assert_eq!(waiting.edited, Some(later.clone()));
    assert_eq!(ws.board(cellar).unwrap().changed, Some(later), "the tray's board is stamped as edited");
    let place = crate::tray::TrayPlace { board: cellar, items: vec![copy], at: Some(V2::ZERO) };
    run(&mut ws, Command::Tray(crate::tray::TrayCommand::Place(place)));
    assert_eq!(note_text(&ws, cellar, copy), "final");
}

#[test]
fn an_edit_made_after_a_copy_was_placed_still_reaches_the_copy_that_stays_in_the_tray() {
    let (mut ws, project, _) = two_boards();
    let original = create(&mut ws, project, note("one"), V2::ZERO, None);
    let copies = synced_copy(&mut ws, project, vec![original], None).items;
    send_to_tray(&mut ws, project, copies.clone());

    let edit = ItemUpdate { board: project, item: original, text: Some("two".into()), ..Default::default() };
    run(&mut ws, Command::ItemUpdate(edit));

    let waiting = &ws.board(project).unwrap().doc.tray.items[0];
    assert!(matches!(&waiting.kind, ItemKind::Note { text } if text == "two"));
}

#[test]
fn a_member_waiting_in_the_tray_keeps_a_group_alive_when_another_copy_leaves_it() {
    let (mut ws, project, cellar) = two_boards();
    let original = create(&mut ws, project, note("shared"), V2::ZERO, None);
    let on_canvas = synced_copy(&mut ws, project, vec![original], Some(cellar)).items[0];
    let waiting = synced_copy(&mut ws, project, vec![original], Some(cellar)).items[0];
    send_to_tray(&mut ws, cellar, vec![waiting]);

    run(&mut ws, Command::Items(ItemsCommand::Unsync(ItemsUnsync { board: cellar, items: vec![on_canvas] })));

    assert!(item(&ws, cellar, on_canvas).synced.is_none());
    let group = item(&ws, project, original).synced;
    assert!(group.is_some(), "the original and the copy in the tray are still two members");
    assert_eq!(ws.board(cellar).unwrap().doc.tray.items[0].synced, group);
}

#[test]
fn duplicating_a_board_gives_the_items_in_its_tray_the_copys_own_groups() {
    let (mut ws, _, cellar) = two_boards();
    let original = create(&mut ws, cellar, note("shared"), V2::ZERO, None);
    let twin = synced_copy(&mut ws, cellar, vec![original], None).items[0];
    send_to_tray(&mut ws, cellar, vec![twin]);
    let group = item(&ws, cellar, original).synced;

    let request = crate::board::BoardDuplicate { board: cellar, at: None };
    let outcome = run(&mut ws, Command::Board(crate::board::BoardCommand::Duplicate(request)));

    let copied = &ws.board(outcome.boards[0]).unwrap().doc;
    assert_ne!(copied.items[0].synced, group, "not synced with the original board");
    assert_eq!(copied.tray.items[0].synced, copied.items[0].synced, "the copy's two members still share a group");
}

#[test]
fn syncing_a_duplicate_with_its_original_makes_them_one_group_and_edits_travel() {
    let (mut ws, project, _) = two_boards();
    let original = create(&mut ws, project, note("first draft"), V2::ZERO, None);
    let duplicate = create(&mut ws, project, note("first draft"), v2(40.0, 40.0), None);
    let sync = ItemsSync { board: project, items: vec![duplicate], with: vec![original] };
    run(&mut ws, Command::Items(ItemsCommand::Sync(sync)));
    let group = item(&ws, project, original).synced;
    assert!(group.is_some());
    assert_eq!(item(&ws, project, duplicate).synced, group);
    assert_eq!(item(&ws, project, duplicate).transform.pos, v2(40.0, 40.0), "the duplicate keeps its place");

    let edit = ItemUpdate { board: project, item: duplicate, text: Some("final".into()), ..Default::default() };
    run(&mut ws, Command::ItemUpdate(edit));
    assert_eq!(note_text(&ws, project, original), "final");
}

#[test]
fn syncing_takes_the_originals_content_and_leaves_an_old_group_without_stranding_its_member() {
    let (mut ws, project, _) = two_boards();
    let first = create(&mut ws, project, note("one"), V2::ZERO, None);
    let second = create(&mut ws, project, note("two"), v2(300.0, 0.0), None);
    let copy_of_first = synced_copy(&mut ws, project, vec![first], None).items[0];
    let sync = ItemsSync { board: project, items: vec![copy_of_first], with: vec![second] };
    run(&mut ws, Command::Items(ItemsCommand::Sync(sync)));
    assert_eq!(note_text(&ws, project, copy_of_first), "two", "the original's content wins");
    assert_eq!(item(&ws, project, copy_of_first).synced, item(&ws, project, second).synced);
    assert!(item(&ws, project, first).synced.is_none(), "a group of one is no sync");
}

#[test]
fn a_refused_sync_changes_nothing() {
    let (mut ws, project, cellar) = two_boards();
    let original = create(&mut ws, project, note("a"), V2::ZERO, None);
    let other = create(&mut ws, project, note("b"), v2(300.0, 0.0), None);
    let card = ws.board(project).unwrap().doc.items.iter().find(|i| i.kind == ItemKind::BoardRef { board: cellar });
    let card = card.unwrap().id;
    let before = ws.clone();
    let refused = [
        ItemsSync { board: project, items: vec![], with: vec![] },
        ItemsSync { board: project, items: vec![other], with: vec![] },
        ItemsSync { board: project, items: vec![other, other], with: vec![original, original] },
        ItemsSync { board: project, items: vec![original], with: vec![original] },
        ItemsSync { board: project, items: vec![other], with: vec![card] },
        ItemsSync { board: project, items: vec![other], with: vec![9_999] },
    ];
    for sync in refused {
        assert!(apply(&mut ws, &Command::Items(ItemsCommand::Sync(sync.clone())), &user()).is_err(), "{sync:?}");
    }
    assert_eq!(ws, before);
}

#[test]
fn syncing_refuses_items_of_different_kinds_and_changes_nothing() {
    let (mut ws, project, _) = two_boards();
    let text = create(&mut ws, project, note("words"), V2::ZERO, None);
    let list = create(&mut ws, project, ItemKind::Todo(crate::kinds::TodoList::default()), v2(300.0, 0.0), None);
    let before = ws.clone();
    let sync = ItemsSync { board: project, items: vec![text], with: vec![list] };
    let error = apply(&mut ws, &Command::Items(ItemsCommand::Sync(sync)), &user()).unwrap_err();
    assert!(error.0.contains("same kind"), "{error}");
    assert_eq!(ws, before);
}

/// An item of a kind the board owns the structure of; a group needs a member, and is made by `group_create`.
fn structured_item(ws: &mut Workspace, board: BoardId, kind: &ItemKind, pos: V2) -> Id {
    if !matches!(kind, ItemKind::Group(_)) {
        return create(ws, board, kind.clone(), pos, None);
    }
    let member = create(ws, board, ItemKind::Rect { radius: 0.0 }, pos, None);
    let group = crate::kinds::group::GroupCreate { board, items: vec![member], name: None, is_mask: false };
    run(ws, Command::Group(crate::kinds::GroupCommand::Create(group))).items[0]
}

#[test]
fn frames_groups_zones_and_free_walls_cant_be_synced_or_have_synced_copies() {
    use crate::kinds::{Frame, FreeWall, Group, Zone};
    let (mut ws, project, _) = two_boards();
    let structured = [
        ItemKind::Frame(Frame::default()),
        ItemKind::Group(Group::default()),
        ItemKind::Zone(Zone::default()),
        ItemKind::FreeWall(FreeWall::default()),
    ];
    for kind in structured {
        let label = kind.label();
        let first = structured_item(&mut ws, project, &kind, V2::ZERO);
        let second = structured_item(&mut ws, project, &kind, v2(2_000.0, 0.0));
        let before = ws.clone();
        let sync = ItemsSync { board: project, items: vec![second], with: vec![first] };
        assert!(apply(&mut ws, &Command::Items(ItemsCommand::Sync(sync)), &user()).is_err(), "sync of a {label}");
        let copy = ItemsSyncedCopy { board: project, items: vec![first], to: None, at: None };
        assert!(apply(&mut ws, &Command::Items(ItemsCommand::SyncedCopy(copy)), &user()).is_err(), "copy of a {label}");
        assert_eq!(ws, before, "{label}");
    }
}

#[test]
fn board_cards_and_drawings_cant_have_synced_copies() {
    let (mut ws, project, cellar) = two_boards();
    let card = ws.board(project).unwrap().doc.items.iter().find(|i| i.kind == ItemKind::BoardRef { board: cellar });
    let card = card.unwrap().id;
    let drawing = create(&mut ws, project, ItemKind::Drawing(Drawing::default()), V2::ZERO, None);
    for refused in [card, drawing] {
        let copy = ItemsSyncedCopy { board: project, items: vec![refused], to: None, at: None };
        assert!(apply(&mut ws, &Command::Items(ItemsCommand::SyncedCopy(copy)), &user()).is_err());
    }
}

#[test]
fn a_synced_wall_syncs_each_of_its_cards() {
    let (mut ws, project, _) = two_boards();
    let wall = create(&mut ws, project, ItemKind::Wall { title: "Fog".into() }, V2::ZERO, None);
    let card = create(&mut ws, project, note("a"), V2::ZERO, Some(wall));
    let copies = synced_copy(&mut ws, project, vec![wall], None).items;
    assert_eq!(copies.len(), 2);
    let edit = ItemUpdate { board: project, item: card, text: Some("b".into()), ..Default::default() };
    run(&mut ws, Command::ItemUpdate(edit));
    assert_eq!(note_text(&ws, project, copies[1]), "b");
    let insert = WallInsert { board: project, wall, items: vec![copies[1]], index: None };
    run(&mut ws, Command::WallInsert(insert));
    assert_eq!(note_text(&ws, project, card), "b", "moving a copy changes nothing else");
}

// ------------------------------------------------------------------ anchored comments

/// A thread started on `target`.
fn thread_on(ws: &mut Workspace, board: BoardId, target: Id) -> Id {
    let start = crate::kinds::comment::CommentStart {
        board,
        item: Some(target),
        text: "Darker?".into(),
        ..Default::default()
    };
    run(ws, Command::Comment(crate::kinds::CommentCommand::Start(start))).items[0]
}

fn anchor_of(ws: &Workspace, board: BoardId, thread: Id) -> Option<Id> {
    match &item(ws, board, thread).kind {
        ItemKind::Comment(thread) => thread.anchor,
        other => panic!("not a thread: {other:?}"),
    }
}

#[test]
fn duplicating_an_item_duplicates_its_threads_anchored_to_the_copy() {
    let (mut ws, board, _) = two_boards();
    let target = create(&mut ws, board, note("Bat"), v2(100.0, 100.0), None);
    let thread = thread_on(&mut ws, board, target);
    let duplicate = ItemsDuplicate { board, items: vec![target], offset: Some(v2(0.0, 300.0)) };
    let copies = run(&mut ws, Command::ItemsDuplicate(duplicate)).items;
    assert_eq!(copies.len(), 2, "the note and its thread");
    assert_eq!(anchor_of(&ws, board, copies[1]), Some(copies[0]), "the copy of the thread is about the copy");
    assert_eq!(anchor_of(&ws, board, thread), Some(target), "the original thread keeps its item");
    let copy_top = item(&ws, board, copies[0]).transform.aabb().min.y;
    let thread_top = item(&ws, board, copies[1]).transform.aabb().min.y;
    assert_eq!(thread_top, copy_top, "the copied thread sits next to the copied note");
}

#[test]
fn duplicating_a_thread_alone_makes_a_free_comment() {
    let (mut ws, board, _) = two_boards();
    let target = create(&mut ws, board, note("Bat"), v2(100.0, 100.0), None);
    let thread = thread_on(&mut ws, board, target);
    let duplicate = ItemsDuplicate { board, items: vec![thread], offset: None };
    let copy = run(&mut ws, Command::ItemsDuplicate(duplicate)).items[0];
    assert_eq!(anchor_of(&ws, board, copy), None, "a copy must not claim the old item");
    assert_eq!(anchor_of(&ws, board, thread), Some(target));
}

/// A thread about the words `words` (or the place `spot`) of `target`.
fn focused_thread_on(
    ws: &mut Workspace,
    board: BoardId,
    target: Id,
    words: Option<&str>,
    spot: Option<crate::kinds::comment::Spot>,
) -> Id {
    let quote = words.map(|text| crate::kinds::comment::TextQuote { text: text.into(), start: 0 });
    let start = crate::kinds::comment::CommentStart { board, item: Some(target), quote, spot, ..Default::default() };
    run(ws, Command::Comment(crate::kinds::CommentCommand::Start(start))).items[0]
}

fn thread_data(ws: &Workspace, board: BoardId, thread: Id) -> crate::kinds::comment::CommentThread {
    match &item(ws, board, thread).kind {
        ItemKind::Comment(thread) => thread.clone(),
        other => panic!("not a thread: {other:?}"),
    }
}

#[test]
fn a_copied_item_takes_its_threads_with_the_words_and_the_place_they_are_about() {
    use crate::kinds::comment::Spot;
    let (mut ws, board, _) = two_boards();
    let target = create(&mut ws, board, note("too dark"), v2(100.0, 100.0), None);
    let about_words = focused_thread_on(&mut ws, board, target, Some("dark"), None);
    let about_place = focused_thread_on(&mut ws, board, target, None, Some(Spot { x: 0.2, y: 0.8 }));
    let duplicate = ItemsDuplicate { board, items: vec![target], offset: Some(v2(0.0, 300.0)) };
    let copies = run(&mut ws, Command::ItemsDuplicate(duplicate)).items;
    assert_eq!(copies.len(), 3, "the note and its two threads");
    let copied_words = thread_data(&ws, board, copies[1]);
    assert_eq!(copied_words.anchor, Some(copies[0]));
    assert_eq!(copied_words.quote.map(|quote| quote.text), Some("dark".to_owned()), "about the same words");
    assert_eq!(thread_data(&ws, board, copies[2]).spot, Some(Spot { x: 0.2, y: 0.8 }), "about the same place");
    let original = thread_data(&ws, board, about_words);
    assert_eq!((original.anchor, original.quote.is_some()), (Some(target), true), "the original is untouched");
    assert!(thread_data(&ws, board, about_place).spot.is_some());
}

#[test]
fn a_thread_pasted_without_its_item_forgets_the_words_and_the_place() {
    use crate::kinds::comment::Spot;
    let (mut ws, project, cellar) = two_boards();
    let target = create(&mut ws, project, note("too dark"), v2(100.0, 100.0), None);
    let about_words = focused_thread_on(&mut ws, project, target, Some("dark"), None);
    let about_place = focused_thread_on(&mut ws, project, target, None, Some(Spot { x: 0.5, y: 0.5 }));
    let clip = Clip::copy(&ws.board(project).unwrap().doc, &[about_words, about_place]);
    let paste = ItemsPaste { board: cellar, clip, at: Some(V2::ZERO) };
    let pasted = run(&mut ws, Command::Items(ItemsCommand::Paste(paste))).items;
    for thread in pasted {
        let data = thread_data(&ws, cellar, thread);
        assert_eq!((data.anchor, data.quote, data.spot), (None, None, None), "a free comment is about no item");
    }
}

#[test]
fn pasting_a_thread_on_another_board_does_not_keep_an_anchor_that_means_something_else_there() {
    let (mut ws, project, cellar) = two_boards();
    let target = create(&mut ws, project, note("Bat"), v2(100.0, 100.0), None);
    let thread = thread_on(&mut ws, project, target);
    let clip = Clip::copy(&ws.board(project).unwrap().doc, &[target, thread]);
    let pasted = run(&mut ws, Command::Items(ItemsCommand::Paste(ItemsPaste { board: cellar, clip, at: Some(V2::ZERO) })));
    assert_eq!(anchor_of(&ws, cellar, pasted.items[1]), Some(pasted.items[0]));
}