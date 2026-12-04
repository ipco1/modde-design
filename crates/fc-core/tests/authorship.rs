//! `command::apply` stamps who created and edited items and boards, and when (spec §1.2, §0.4).
//! Also the line commands of DR5.16 and the common item fields.

use fc_core::author::{Author, Stamp};
use fc_core::command::{
    self, BoardCreate, BoardDelete, BoardMove, Command, ItemCreate, ItemPos, ItemUpdate, ItemsDelete, ItemsMove,
    LineCreate, LinkStyle,
};
use fc_core::kinds::{Drawing, drawing};
use fc_core::link::{Anchor, Arrowhead, Endpoint, LineStyle};
use fc_core::project_info::{ProjectColorCreate, ProjectColorUpdate, ProjectCommand};
use fc_core::{BoardId, BoardKind, Id, ItemKind, V2, Workspace, v2};

fn at(by: Author, at_ms: u64) -> Stamp {
    Stamp::new(by, at_ms)
}

fn kiro() -> Author {
    Author::Agent { client: "kiro".into() }
}

fn note(board: BoardId) -> Command {
    Command::ItemCreate(ItemCreate {
        board,
        kind: ItemKind::Note { text: "boo".into() },
        pos: Some(V2::ZERO),
        size: None,
        name: None,
        wall: None,
        index: None,
    })
}

fn apply(ws: &mut Workspace, cmd: Command, stamp: &Stamp) -> command::Outcome {
    command::apply(ws, &cmd, stamp).unwrap_or_else(|e| panic!("{cmd:?}: {e}"))
}

#[test]
fn creating_stamps_created_and_editing_stamps_only_edited() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let item = apply(&mut ws, note(board), &at(Author::User, 10)).items[0];
    let update = ItemUpdate { board, item, text: Some("BOO".into()), ..Default::default() };
    apply(&mut ws, Command::ItemUpdate(update), &at(kiro(), 20));
    let found = ws.board(board).unwrap().doc.item(item).unwrap();
    assert_eq!(found.created, Some(at(Author::User, 10)));
    assert_eq!(found.edited, Some(at(kiro(), 20)));
}

#[test]
fn moving_several_items_stamps_each_of_them_and_no_other() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let first = apply(&mut ws, note(board), &at(Author::User, 1)).items[0];
    let second = apply(&mut ws, note(board), &at(Author::User, 1)).items[0];
    let untouched = apply(&mut ws, note(board), &at(Author::User, 1)).items[0];
    let moves = vec![ItemPos { item: first, pos: v2(10.0, 0.0) }, ItemPos { item: second, pos: v2(20.0, 0.0) }];
    apply(&mut ws, Command::ItemsMove(ItemsMove { board, moves, time: 0.0, record: false }), &at(kiro(), 5));
    let edited = |id: Id| ws.board(board).unwrap().doc.item(id).unwrap().edited.clone();
    assert_eq!(edited(first), Some(at(kiro(), 5)));
    assert_eq!(edited(second), Some(at(kiro(), 5)));
    assert_eq!(edited(untouched), Some(at(Author::User, 1)));
}

#[test]
fn a_change_inside_a_project_marks_the_board_and_the_project_changed() {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    let create = command::BoardCreate { parent: project, name: "Cellar".into(), kind: BoardKind::Board, at: None, wall: None, index: None };
    let cellar = apply(&mut ws, Command::BoardCreate(create), &at(Author::User, 1)).boards[0];
    assert_eq!(ws.board(cellar).unwrap().created, Some(at(Author::User, 1)));
    apply(&mut ws, note(cellar), &at(kiro(), 9));
    assert_eq!(ws.board(cellar).unwrap().changed, Some(at(kiro(), 9)));
    assert_eq!(ws.board(project).unwrap().changed, Some(at(kiro(), 9)));
}

/// A board named `name` inside `parent`, made by the user at time 1.
fn board_in(ws: &mut Workspace, parent: BoardId, name: &str) -> BoardId {
    let create = BoardCreate { parent, name: name.into(), kind: BoardKind::Board, at: None, wall: None, index: None };
    apply(ws, Command::BoardCreate(create), &at(Author::User, 1)).boards[0]
}

#[test]
fn deleting_a_board_marks_the_parent_and_the_project_it_leaves_changed() {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    let other_project = ws.add_project("Garden");
    let cellar = board_in(&mut ws, project, "Cellar");
    let attic = board_in(&mut ws, cellar, "Attic");
    apply(&mut ws, Command::BoardDelete(BoardDelete { board: attic }), &at(kiro(), 50));
    assert!(ws.board(attic).is_none(), "the board went to the trash");
    assert_eq!(ws.board(cellar).unwrap().changed, Some(at(kiro(), 50)), "its card left this board");
    assert_eq!(ws.board(project).unwrap().changed, Some(at(kiro(), 50)));
    assert_eq!(ws.board(other_project).unwrap().changed, None, "other projects are not touched");
}

#[test]
fn deleting_a_project_has_no_parent_to_mark() {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    let other_project = ws.add_project("Garden");
    apply(&mut ws, Command::BoardDelete(BoardDelete { board: project }), &at(kiro(), 50));
    assert!(ws.board(project).is_none());
    assert_eq!(ws.board(other_project).unwrap().changed, None);
}

#[test]
fn moving_a_board_marks_the_boards_it_leaves_and_the_one_it_lands_in_changed() {
    let mut ws = Workspace::default();
    let manor = ws.add_project("Manor");
    let garden = ws.add_project("Garden");
    let cellar = board_in(&mut ws, manor, "Cellar");
    let attic = board_in(&mut ws, cellar, "Attic");
    let shed = board_in(&mut ws, garden, "Shed");
    let untouched = board_in(&mut ws, manor, "Study");
    let stamped = |ws: &Workspace, board: BoardId| ws.board(board).unwrap().changed.clone();
    let before_untouched = stamped(&ws, untouched);
    let moved = BoardMove { board: attic, parent: Some(shed), at: None };
    apply(&mut ws, Command::BoardMove(moved), &at(kiro(), 60));
    for board in [cellar, manor, shed, garden, attic] {
        assert_eq!(stamped(&ws, board), Some(at(kiro(), 60)), "board {board}");
    }
    assert_eq!(stamped(&ws, untouched), before_untouched, "a board that stays where it is is not marked");
}

#[test]
fn moving_a_board_to_the_top_level_marks_the_project_it_leaves_changed() {
    let mut ws = Workspace::default();
    let manor = ws.add_project("Manor");
    let cellar = board_in(&mut ws, manor, "Cellar");
    let moved = BoardMove { board: cellar, parent: None, at: None };
    apply(&mut ws, Command::BoardMove(moved), &at(kiro(), 60));
    assert_eq!(ws.board(manor).unwrap().changed, Some(at(kiro(), 60)));
    assert_eq!(ws.board(cellar).unwrap().changed, Some(at(kiro(), 60)));
}

#[test]
fn editing_a_project_colour_marks_the_project_that_holds_it_changed() {
    let mut ws = Workspace::default();
    let manor = ws.add_project("Manor");
    let garden = ws.add_project("Garden");
    let create = ProjectColorCreate { project: manor, hex: "#112233".into(), name: None, is_in_palette: false };
    let color = apply(&mut ws, Command::Project(ProjectCommand::ColorCreate(create)), &at(Author::User, 1)).colors[0];
    let rename = ProjectColorUpdate { color, name: Some("Blood".into()), hex: None, is_in_palette: None };
    apply(&mut ws, Command::Project(ProjectCommand::ColorUpdate(rename)), &at(kiro(), 70));
    assert_eq!(ws.board(manor).unwrap().changed, Some(at(kiro(), 70)));
    assert_eq!(ws.board(garden).unwrap().changed, None, "only the project that holds the colour");
}

#[test]
fn free_lines_and_their_style() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let item = apply(&mut ws, note(board), &at(Author::User, 1)).items[0];
    let line = LineCreate {
        board,
        from: Endpoint::Point { point: v2(-100.0, 0.0) },
        to: Endpoint::Item { item, anchor: Anchor::Left },
        label: Some("look".into()),
    };
    let link = apply(&mut ws, Command::LineCreate(line), &at(Author::User, 2)).links[0];
    let style = LinkStyle {
        board,
        link,
        style: Some(LineStyle::Dashed),
        start_head: Some(Arrowhead::Dot),
        from_point: Some(v2(-200.0, 50.0)),
        to_anchor: Some(Anchor::Top),
        ..Default::default()
    };
    apply(&mut ws, Command::LinkStyle(style), &at(Author::User, 3));
    let found = &ws.board(board).unwrap().doc.links[0];
    assert_eq!(found.from, Endpoint::Point { point: v2(-200.0, 50.0) });
    assert_eq!(found.to, Endpoint::Item { item, anchor: Anchor::Top });
    assert_eq!((found.style, found.start_head), (LineStyle::Dashed, Arrowhead::Dot));

    let wrong_end = LinkStyle { board, link, to_point: Some(V2::ZERO), ..Default::default() };
    assert!(command::apply(&mut ws, &Command::LinkStyle(wrong_end), &at(Author::User, 4)).is_err());
    let to_nothing = LineCreate { board, from: Endpoint::item(item), to: Endpoint::item(item), label: None };
    assert!(command::apply(&mut ws, &Command::LineCreate(to_nothing), &at(Author::User, 4)).is_err());

    apply(&mut ws, Command::ItemsDelete(ItemsDelete { board, items: vec![item] }), &at(Author::User, 5));
    assert!(ws.board(board).unwrap().doc.links.is_empty(), "a line goes with its item");
}

#[test]
fn deleting_an_item_deletes_the_drawings_stuck_to_it() {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let card = apply(&mut ws, note(board), &at(Author::User, 1)).items[0];
    let sketch = Command::ItemCreate(ItemCreate {
        board,
        kind: ItemKind::Drawing(Drawing { strokes: Vec::new(), attached_to: None, has_frame: false }),
        pos: Some(V2::ZERO),
        size: None,
        name: None,
        wall: None,
        index: None,
    });
    let drawing_id = apply(&mut ws, sketch, &at(Author::User, 1)).items[0];
    let stick = drawing::DrawingUpdate { board, item: drawing_id, attached_to: Some(Some(card)), is_hidden: None };
    apply(&mut ws, Command::Drawing(fc_core::kinds::DrawingCommand::Update(stick)), &at(Author::User, 2));
    apply(&mut ws, Command::ItemsDelete(ItemsDelete { board, items: vec![card] }), &at(Author::User, 3));
    assert!(ws.board(board).unwrap().doc.items.is_empty());
}
