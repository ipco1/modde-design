use super::*;
use crate::link::Endpoint;
use crate::math::{v2, V2};
use crate::model::ItemKind;
use crate::query::board_read;
use crate::workspace::{BoardId, Workspace};

/// A project whose board holds `count` notes with ids 1 to `count`.
fn board_with_notes(count: usize) -> (Workspace, BoardId) {
    let mut workspace = Workspace::default();
    let board = workspace.add_project("Manor");
    let doc = &mut workspace.board_mut(board).expect("the project").doc;
    for index in 0..count {
        let text = format!("note {index}");
        doc.add_item(ItemKind::Note { text }, v2(index as f32 * 10.3, 0.1), v2(200.0, 100.0));
    }
    (workspace, board)
}

fn view_of(workspace: &Workspace, board: BoardId) -> BoardView {
    board_read(workspace, board).expect("the board")
}

fn read(view: &BoardView, args: BoardReadArgs) -> Value {
    board_read_answer(view.clone(), &args).expect("an answer")
}

fn args(board: BoardId) -> BoardReadArgs {
    BoardReadArgs { board, ..Default::default() }
}

fn ids_of(answer: &Value) -> Vec<Id> {
    let items = answer["items"].as_array().expect("items");
    items.iter().map(|item| item["id"].as_u64().expect("an id")).collect()
}

fn length(answer: &Value) -> usize {
    answer.to_string().len()
}

/// Reads every page of the board with `first` as the arguments, following `next_after`.
fn read_all_pages(view: &BoardView, first: BoardReadArgs) -> Vec<Value> {
    let mut pages = Vec::new();
    let mut next = first;
    loop {
        let answer = read(view, next.clone());
        let after = answer["next_after"].as_u64();
        let has_more = answer["has_more"].as_bool().unwrap_or(false);
        pages.push(answer);
        assert_eq!(has_more, after.is_some(), "`next_after` is there when, and only when, more follows");
        match after {
            Some(after) => next.after = Some(after),
            None => return pages,
        }
        assert!(pages.len() < 1_000, "paging never ends");
    }
}

#[test]
fn without_paging_arguments_a_small_board_comes_back_whole_and_unmarked() {
    let (workspace, board) = board_with_notes(3);
    let answer = read(&view_of(&workspace, board), args(board));
    assert_eq!(ids_of(&answer), vec![1, 2, 3]);
    for key in ["has_more", "next_after", "item_count", "is_compact"] {
        assert!(answer.get(key).is_none(), "{key} is only there when the answer is paged or compact");
    }
}

#[test]
fn a_limit_makes_a_page_that_says_where_to_continue_and_the_pages_cover_every_item_once() {
    let (workspace, board) = board_with_notes(25);
    let view = view_of(&workspace, board);
    let first_page = BoardReadArgs { limit: Some(10), ..args(board) };
    let pages = read_all_pages(&view, first_page);
    assert_eq!(pages.len(), 3);
    assert_eq!((pages[0]["item_count"].as_u64(), pages[0]["has_more"].as_bool()), (Some(25), Some(true)));
    assert_eq!(pages[0]["next_after"], 10);
    assert_eq!(pages[1]["next_after"], 20);
    assert!(pages[2].get("has_more").is_none() && pages[2].get("next_after").is_none(), "the last page says no more");
    let mut seen: Vec<Id> = pages.iter().flat_map(ids_of).collect();
    seen.sort_unstable();
    assert_eq!(seen, (1..=25).collect::<Vec<Id>>(), "every item once, none twice");
}

#[test]
fn bringing_a_card_forward_between_pages_does_not_move_it_to_another_page() {
    let (mut workspace, board) = board_with_notes(6);
    let doc = &mut workspace.board_mut(board).expect("board").doc;
    // Item 1 goes to the front of the draw order (the end of the list).
    let first = doc.items.remove(0);
    doc.items.push(first);
    let view = view_of(&workspace, board);
    let page = read(&view, BoardReadArgs { limit: Some(3), ..args(board) });
    assert_eq!(ids_of(&page), vec![2, 3, 1], "ids 1 to 3 in the board's draw order, 1 in front");
    let next = read(&view, BoardReadArgs { limit: Some(3), after: Some(3), ..args(board) });
    assert_eq!(ids_of(&next), vec![4, 5, 6]);
}

#[test]
fn each_link_comes_with_the_page_of_its_lower_item_and_is_listed_once() {
    let (mut workspace, board) = board_with_notes(6);
    let doc = &mut workspace.board_mut(board).expect("board").doc;
    let across = doc.add_link(4, 1).expect("link");
    let on_second = doc.add_link(6, 5).expect("link");
    let on_first = doc.add_link(3, 2).expect("link");
    // A line from an item to a free point goes with the item; one with no item at all goes with the first page.
    let to_a_point = doc.add_link(5, 6).expect("link");
    let free = doc.alloc_id();
    let from_point = Endpoint::Point { point: V2::ZERO };
    doc.links.push(crate::link::Link::new(free, from_point, from_point));
    doc.links.iter_mut().find(|link| link.id == to_a_point).expect("link").to = from_point;
    let view = view_of(&workspace, board);

    let pages = read_all_pages(&view, BoardReadArgs { limit: Some(3), ..args(board) });
    let link_ids = |page: &Value| -> Vec<Id> {
        page["links"].as_array().expect("links").iter().map(|link| link["id"].as_u64().expect("id")).collect()
    };
    let mut first = link_ids(&pages[0]);
    first.sort_unstable();
    let mut expected_first = vec![across, on_first, free];
    expected_first.sort_unstable();
    assert_eq!(first, expected_first, "links anchored on items 1 to 3, and the one with no item end");
    let mut second = link_ids(&pages[1]);
    second.sort_unstable();
    let mut expected_second = vec![on_second, to_a_point];
    expected_second.sort_unstable();
    assert_eq!(second, expected_second);
    assert_eq!(pages[1]["link_count"], 5, "the count is the whole board's");
}

#[test]
fn a_compact_answer_too_long_for_one_result_is_cut_to_a_page_with_a_cursor() {
    let (workspace, board) = board_with_notes(1_500);
    let view = view_of(&workspace, board);
    let pages = read_all_pages(&view, BoardReadArgs { compact: Some(true), ..args(board) });
    assert!(pages.len() > 1, "1 500 items don't fit one answer");
    for page in &pages {
        assert!(length(page) <= AUTO_COMPACT_CHARS, "a page is {} characters", length(page));
        assert_eq!(page["is_compact"], true);
        assert_eq!(page["item_count"], 1_500);
    }
    let seen: Vec<Id> = pages.iter().flat_map(ids_of).collect();
    assert_eq!(seen, (1..=1_500).collect::<Vec<Id>>(), "in id order, every item once");
}

#[test]
fn a_board_too_big_for_full_cards_comes_back_as_a_compact_first_page_by_itself() {
    let (workspace, board) = board_with_notes(1_500);
    let answer = read(&view_of(&workspace, board), args(board));
    assert_eq!(answer["is_compact"], true);
    assert_eq!(answer["has_more"], true);
    assert!(length(&answer) <= AUTO_COMPACT_CHARS);
    assert_eq!(answer["next_after"].as_u64(), ids_of(&answer).last().copied());
}

#[test]
fn full_cards_asked_for_by_name_are_cut_to_a_page_that_fits_too() {
    let (mut workspace, board) = board_with_notes(0);
    let doc = &mut workspace.board_mut(board).expect("board").doc;
    for _ in 0..30 {
        doc.add_item(ItemKind::Note { text: "x".repeat(5_000) }, V2::ZERO, v2(200.0, 100.0));
    }
    let view = view_of(&workspace, board);
    let page = read(&view, BoardReadArgs { compact: Some(false), ..args(board) });
    assert!(page.get("is_compact").is_none(), "full cards, as asked");
    assert!(length(&page) <= AUTO_COMPACT_CHARS, "{} characters", length(&page));
    assert_eq!(page["has_more"], true);
    assert!((5..30).contains(&ids_of(&page).len()), "{} cards", ids_of(&page).len());
    let pages = read_all_pages(&view, BoardReadArgs { compact: Some(false), ..args(board) });
    assert_eq!(pages.iter().flat_map(ids_of).count(), 30);
}

#[test]
fn a_limit_is_kept_even_when_the_cards_do_not_fit_and_the_form_turns_compact_by_itself() {
    let (mut workspace, board) = board_with_notes(0);
    let doc = &mut workspace.board_mut(board).expect("board").doc;
    for _ in 0..30 {
        doc.add_item(ItemKind::Note { text: "x".repeat(5_000) }, V2::ZERO, v2(200.0, 100.0));
    }
    let answer = read(&view_of(&workspace, board), BoardReadArgs { limit: Some(30), ..args(board) });
    assert_eq!(answer["is_compact"], true, "30 full cards are 150 KB");
    assert_eq!(ids_of(&answer).len(), 30, "the agent asked for 30");
    assert!(answer.get("has_more").is_none());
}

#[test]
fn a_card_bigger_than_the_whole_budget_still_makes_a_page_so_paging_moves_on() {
    let (mut workspace, board) = board_with_notes(0);
    let doc = &mut workspace.board_mut(board).expect("board").doc;
    doc.add_item(ItemKind::Note { text: "x".repeat(2 * AUTO_COMPACT_CHARS) }, V2::ZERO, v2(200.0, 100.0));
    doc.add_item(ItemKind::Note { text: "small".to_owned() }, V2::ZERO, v2(200.0, 100.0));
    let view = view_of(&workspace, board);
    let first = read(&view, BoardReadArgs { compact: Some(false), ..args(board) });
    assert_eq!(ids_of(&first), vec![1]);
    assert_eq!((first["has_more"].as_bool(), first["next_after"].as_u64()), (Some(true), Some(1)));
    let second = read(&view, BoardReadArgs { compact: Some(false), after: Some(1), ..args(board) });
    assert_eq!(ids_of(&second), vec![2]);
}

#[test]
fn a_limit_of_zero_is_refused_and_a_huge_limit_is_lowered_to_the_most_a_page_holds() {
    let (workspace, board) = board_with_notes(MAX_PAGE_ITEMS + 5);
    let view = view_of(&workspace, board);
    let refusal = board_read_answer(view.clone(), &BoardReadArgs { limit: Some(0), ..args(board) }).unwrap_err();
    assert!(refusal.contains("at least 1"), "{refusal}");
    let huge = BoardReadArgs { limit: Some(usize::MAX), compact: Some(true), ..args(board) };
    let page = read(&view, huge);
    assert_eq!(ids_of(&page).len(), MAX_PAGE_ITEMS);
    assert_eq!(page["has_more"], true);
}

#[test]
fn after_the_last_item_is_an_empty_last_page_and_an_unknown_cursor_is_not_an_error() {
    let (workspace, board) = board_with_notes(4);
    let view = view_of(&workspace, board);
    let past_the_end = read(&view, BoardReadArgs { after: Some(4), ..args(board) });
    assert!(ids_of(&past_the_end).is_empty());
    assert!(past_the_end.get("has_more").is_none());
    let from_far_away = read(&view, BoardReadArgs { after: Some(u64::MAX), compact: Some(true), ..args(board) });
    assert!(ids_of(&from_far_away).is_empty());
    let from_the_middle = read(&view, BoardReadArgs { after: Some(2), ..args(board) });
    assert_eq!(ids_of(&from_the_middle), vec![3, 4]);
    assert_eq!(from_the_middle["item_count"], 4, "the count is the board's, not the page's");
}

#[test]
fn the_filters_apply_before_the_page_so_the_counts_and_the_cursor_follow_the_matches() {
    let (mut workspace, board) = board_with_notes(10);
    let doc = &mut workspace.board_mut(board).expect("board").doc;
    for _ in 0..10 {
        doc.add_item(ItemKind::Rect { radius: 0.0 }, V2::ZERO, v2(50.0, 50.0));
    }
    let view = view_of(&workspace, board);
    let filtered = BoardReadArgs { kinds: Some(vec!["rectangle".to_owned()]), limit: Some(4), ..args(board) };
    let pages = read_all_pages(&view, filtered);
    assert_eq!(pages.len(), 3);
    assert_eq!(pages[0]["item_count"], 10);
    let seen: Vec<Id> = pages.iter().flat_map(ids_of).collect();
    assert_eq!(seen, (11..=20).collect::<Vec<Id>>());
}

#[test]
fn the_first_page_carries_compositions_and_later_pages_do_not() {
    let (workspace, board) = board_with_notes(6);
    let mut view = view_of(&workspace, board);
    let queued = crate::motion::output::RenderItem {
        id: 1,
        composition: 1,
        format: crate::motion::output::ExportFormat::Mp4,
        scale: 1.0,
        range: crate::motion::markers::RenderRange::Whole,
    };
    view.render_queue.push(queued);
    let first = read(&view, BoardReadArgs { limit: Some(3), ..args(board) });
    let later = read(&view, BoardReadArgs { limit: Some(3), after: Some(3), ..args(board) });
    assert_eq!(first["render_queue"].as_array().map(Vec::len), Some(1));
    assert!(later.get("render_queue").is_none(), "{later}");
}
