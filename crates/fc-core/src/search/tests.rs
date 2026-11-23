//! Search over a small workspace: matching, filters, sort, snippets, recents and descriptions.

use super::*;
use crate::assets::MediaKind;
use crate::author::{Author, Stamp};
use crate::command::{self, Command, ItemCreate};
use crate::ids::{LabelId, PersonId};
use crate::kinds::{Kanban, KanbanColumn, Ticket};
use crate::math::v2;
use crate::model::ItemKind;
use crate::project_info::Label;
use crate::view_state::Recent;
use crate::workspace::BoardKind;

struct Manor {
    ws: Workspace,
    project: BoardId,
    cellar: BoardId,
    note: Id,
    photo: Id,
}

const USER_AT_MS: u64 = 1_000;
const AGENT_AT_MS: u64 = 2_000;

fn create(ws: &mut Workspace, board: BoardId, kind: ItemKind, stamp: &Stamp) -> Id {
    let create = ItemCreate { board, kind, pos: Some(v2(0.0, 0.0)), size: None, name: None, wall: None, index: None };
    let outcome = command::apply(ws, &Command::ItemCreate(create), stamp).unwrap();
    outcome.items[0]
}

/// A project "Manor" with a board "Cellar" holding a note by the user and a photo added by an agent.
fn manor() -> Manor {
    let mut ws = Workspace::default();
    let project = ws.add_project("Manor");
    let cellar = ws.add_child(project, "Cellar", BoardKind::Board, v2(0.0, 0.0)).unwrap();
    let user = Stamp::new(Author::User, USER_AT_MS);
    let agent = Stamp::new(Author::Agent { client: "kiro".into() }, AGENT_AT_MS);
    let note = create(&mut ws, cellar, ItemKind::Note { text: "The **fog machine** hums in the cellar".into() }, &user);
    let media = ItemKind::Media { asset: "abc.jpg".into(), media: MediaKind::Image };
    let photo = create(&mut ws, cellar, media, &agent);
    Manor { ws, project, cellar, note, photo }
}

fn hits_of(results: &SearchResults) -> Vec<(BoardId, Option<Id>)> {
    results.hits.iter().map(|hit| (hit.board, hit.item)).collect()
}

fn find(ws: &Workspace, args: SearchArgs) -> SearchResults {
    search(ws, &args, &LastSeen::default())
}

#[test]
fn every_word_must_match_ignoring_case_markup_and_accents() {
    let manor = manor();
    let results = find(&manor.ws, SearchArgs::words("MACHINE fóg"));
    assert_eq!(hits_of(&results), vec![(manor.cellar, Some(manor.note))]);
    assert!(find(&manor.ws, SearchArgs::words("fog piano")).hits.is_empty());
}

#[test]
fn a_hit_has_the_board_path_the_kind_and_a_marked_snippet() {
    let manor = manor();
    let hit = find(&manor.ws, SearchArgs::words("machine")).hits.remove(0);
    let path: Vec<&str> = hit.path.iter().map(|crumb| crumb.name.as_str()).collect();
    assert_eq!(path, vec!["Manor", "Cellar"]);
    assert_eq!(hit.kind, "Note");
    assert_eq!(hit.field, Some(FieldKind::Text));
    assert_eq!(hit.snippet, "The fog machine hums in the cellar");
    let marked: Vec<&str> = hit.highlights.iter().map(|range| &hit.snippet[range.start..range.end]).collect();
    assert_eq!(marked, vec!["machine"]);
    assert_eq!(hit.link, format!("fc://item/{}/{}", manor.cellar, manor.note));
}

#[test]
fn board_names_match_and_rank_above_body_text() {
    let manor = manor();
    let results = find(&manor.ws, SearchArgs::words("cellar"));
    assert_eq!(hits_of(&results), vec![(manor.cellar, None), (manor.cellar, Some(manor.note))]);
    assert_eq!(results.hits[0].kind, "Board");
}

#[test]
fn a_long_text_is_cut_around_the_match() {
    let mut manor = manor();
    let text = format!("{} needle {}", "hay ".repeat(100), "straw ".repeat(100));
    let user = Stamp::new(Author::User, USER_AT_MS);
    create(&mut manor.ws, manor.cellar, ItemKind::Note { text }, &user);
    let hit = find(&manor.ws, SearchArgs::words("needle")).hits.remove(0);
    assert!(hit.snippet.starts_with('…') && hit.snippet.ends_with('…'), "{}", hit.snippet);
    assert!(hit.snippet.chars().count() <= 142);
    let range = hit.highlights[0];
    assert_eq!(&hit.snippet[range.start..range.end], "needle");
}

#[test]
fn kind_filters_match_the_app_names_without_case() {
    let manor = manor();
    let args = SearchArgs { query: "cellar".into(), kinds: vec!["note".into()], ..Default::default() };
    assert_eq!(hits_of(&find(&manor.ws, args)), vec![(manor.cellar, Some(manor.note))]);
    let args = SearchArgs { kinds: vec!["Image".into()], ..Default::default() };
    assert_eq!(hits_of(&find(&manor.ws, args)), vec![(manor.cellar, Some(manor.photo))]);
}

#[test]
fn the_person_filter_keeps_what_they_changed() {
    let manor = manor();
    let by_agent = Some(PersonFilter::ChangedBy { author: Author::Agent { client: "kiro".into() } });
    let args = SearchArgs { person: by_agent, ..Default::default() };
    assert_eq!(hits_of(&find(&manor.ws, args)), vec![(manor.cellar, Some(manor.photo))]);
}

#[test]
fn the_date_filter_keeps_what_changed_in_the_range() {
    let manor = manor();
    let args = SearchArgs { changed_after_ms: Some(1_500), kinds: vec!["Note".into(), "Image".into()], ..Default::default() };
    assert_eq!(hits_of(&find(&manor.ws, args)), vec![(manor.cellar, Some(manor.photo))]);
    let args = SearchArgs { changed_before_ms: Some(1_500), kinds: vec!["Note".into()], ..Default::default() };
    assert_eq!(hits_of(&find(&manor.ws, args)), vec![(manor.cellar, Some(manor.note))]);
}

#[test]
fn label_and_assignee_filters_look_inside_tickets() {
    let mut manor = manor();
    let label = LabelId(900);
    let info = manor.ws.project_info_mut(manor.project).unwrap();
    info.labels.push(Label { id: label, name: "Urgent".into(), color: crate::color::ColorRef::parse("red").unwrap() });
    let ticket = Ticket { title: "Rig the lights".into(), labels: vec![label], assignees: vec![PersonId::LOCAL], ..Default::default() };
    let column = KanbanColumn { id: Default::default(), name: "To do".into(), color: None };
    let kanban = Kanban { title: "Crew".into(), columns: vec![column], tickets: vec![ticket] };
    let user = Stamp::new(Author::User, USER_AT_MS);
    let board_item = create(&mut manor.ws, manor.cellar, ItemKind::Kanban(kanban), &user);
    let by_label = SearchArgs { labels: vec![label], ..Default::default() };
    assert_eq!(hits_of(&find(&manor.ws, by_label)), vec![(manor.cellar, Some(board_item))]);
    let assigned = Some(PersonFilter::AssignedTo { person: PersonId::LOCAL });
    let by_person = SearchArgs { person: assigned, ..Default::default() };
    assert_eq!(hits_of(&find(&manor.ws, by_person)), vec![(manor.cellar, Some(board_item))]);
    let hit = find(&manor.ws, SearchArgs::words("urgent")).hits.remove(0);
    assert_eq!(hit.field, Some(FieldKind::Label));
}

#[test]
fn project_and_board_filters_limit_where_it_looks() {
    let mut manor = manor();
    let other = manor.ws.add_project("Lighthouse");
    let user = Stamp::new(Author::User, USER_AT_MS);
    let far = create(&mut manor.ws, other, ItemKind::Note { text: "fog horn".into() }, &user);
    assert_eq!(find(&manor.ws, SearchArgs::words("fog")).total, 2);
    let in_lighthouse = SearchArgs { query: "fog".into(), project: Some(other), ..Default::default() };
    assert_eq!(hits_of(&find(&manor.ws, in_lighthouse)), vec![(other, Some(far))]);
    let in_cellar = SearchArgs { query: "cellar".into(), board: Some(manor.cellar), ..Default::default() };
    assert_eq!(hits_of(&find(&manor.ws, in_cellar)), vec![(manor.cellar, Some(manor.note))], "no board-name hit");
}

#[test]
fn described_images_are_found_by_their_description_and_tags() {
    let mut manor = manor();
    let describe = ItemDescribe {
        board: manor.cellar,
        item: manor.photo,
        text: "Two children on a beach at sunset".into(),
        tags: vec!["film grain".into()],
    };
    let agent = Stamp::new(Author::Agent { client: "kiro".into() }, AGENT_AT_MS);
    command::apply(&mut manor.ws, &Command::ItemDescribe(describe), &agent).unwrap();
    let hit = find(&manor.ws, SearchArgs::words("sunset beach")).hits.remove(0);
    assert_eq!((hit.item, hit.field), (Some(manor.photo), Some(FieldKind::Description)));
    let by_tag = find(&manor.ws, SearchArgs::words("grain")).hits.remove(0);
    assert_eq!(by_tag.field, Some(FieldKind::Tag));
    assert_eq!(by_tag.snippet, "Two children on a beach at sunset", "a tag hit shows the description");
    let to_describe = SearchArgs { kinds: vec!["Image".into()], is_described: Some(false), ..Default::default() };
    assert!(find(&manor.ws, to_describe).hits.is_empty());
}

#[test]
fn an_empty_search_lists_what_was_opened_lately() {
    let manor = manor();
    let recent = vec![
        Recent { target: RecentTarget::Board { board: manor.cellar }, at_ms: 20 },
        Recent { target: RecentTarget::Board { board: manor.project }, at_ms: 10 },
        Recent { target: RecentTarget::Board { board: 4_242 }, at_ms: 5 },
    ];
    let view = PersonView { recent, ..Default::default() };
    let results = search(&manor.ws, &SearchArgs::default(), &LastSeen::of(Some(&view)));
    assert!(results.is_recent);
    assert_eq!(hits_of(&results), vec![(manor.cellar, None), (manor.project, None)]);
}

#[test]
fn last_seen_sorts_by_when_the_board_was_opened() {
    let mut manor = manor();
    let attic = manor.ws.add_child(manor.project, "Attic", BoardKind::Board, v2(0.0, 0.0)).unwrap();
    let user = Stamp::new(Author::User, USER_AT_MS);
    let upstairs = create(&mut manor.ws, attic, ItemKind::Note { text: "fog upstairs".into() }, &user);
    let recent = vec![Recent { target: RecentTarget::Board { board: attic }, at_ms: 50 }];
    let seen = LastSeen::of(Some(&PersonView { recent, ..Default::default() }));
    let args = SearchArgs { query: "fog".into(), sort: SearchSort::LastSeen, ..Default::default() };
    let results = search(&manor.ws, &args, &seen);
    assert_eq!(hits_of(&results), vec![(attic, Some(upstairs)), (manor.cellar, Some(manor.note))]);
}

#[test]
fn the_limit_cuts_the_list_but_total_counts_everything() {
    let mut manor = manor();
    let user = Stamp::new(Author::User, USER_AT_MS);
    for index in 0..10 {
        create(&mut manor.ws, manor.cellar, ItemKind::Note { text: format!("ghost {index}") }, &user);
    }
    let args = SearchArgs { query: "ghost".into(), limit: Some(3), ..Default::default() };
    let results = find(&manor.ws, args);
    assert_eq!((results.hits.len(), results.total), (3, 10));
    assert!(results.link.starts_with("fc://search?q=ghost"));
}

#[test]
fn search_args_serialize_with_the_tool_field_names() {
    let json = serde_json::json!({
        "query": "fog",
        "kinds": ["Note"],
        "person": { "type": "changed_by", "author": { "type": "user" } },
        "sort": "last_changed",
    });
    let args: SearchArgs = serde_json::from_value(json).unwrap();
    assert_eq!(args.sort, SearchSort::LastChanged);
    assert_eq!(args.person, Some(PersonFilter::ChangedBy { author: Author::User }));
}

/// Index and query times on a heavy workspace: 20 boards of 500 rich notes (~300 bytes each) and 100 images.
/// `cargo test -p fc-core --lib search::tests::heavy -- --ignored --nocapture`.
#[test]
#[ignore = "timing measurement, run by hand"]
fn heavy_workspace_timings() {
    let mut ws = Workspace::default();
    let project = ws.add_project("Heavy");
    let words = "**fog** and *mist* over the [moor](https://example.com) while the - lantern swings, ";
    for board_index in 0..20 {
        let board = ws.add_child(project, &format!("Board {board_index}"), BoardKind::Board, v2(0.0, 0.0)).unwrap();
        let doc = &mut ws.board_mut(board).unwrap().doc;
        for note_index in 0..500 {
            let text = format!("{} card {board_index}-{note_index}", words.repeat(3));
            doc.add_item(ItemKind::Note { text }, v2(0.0, 0.0), v2(100.0, 100.0));
        }
        for _ in 0..100 {
            let media = ItemKind::Media { asset: "abc.jpg".into(), media: MediaKind::Image };
            doc.add_item(media, v2(0.0, 0.0), v2(100.0, 100.0));
        }
    }
    let started = std::time::Instant::now();
    let mut index = SearchIndex::build(&ws, None);
    let build = started.elapsed();
    let started = std::time::Instant::now();
    index.refresh(&ws, None);
    let refresh = started.elapsed();
    let started = std::time::Instant::now();
    let results = run(&index, &SearchArgs::words("lantern 7-49"), &LastSeen::default());
    let query = started.elapsed();
    println!(
        "items {}, text {} KB: build {build:?}, refresh unchanged {refresh:?}, query {query:?} ({} hits)",
        index.item_count(),
        index.text_bytes() / 1024,
        results.total
    );
}
