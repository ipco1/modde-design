use super::*;
use crate::author::Stamp;
use crate::ids::PersonId;
use crate::kinds::CommentCommand;
use crate::kinds::comment::{
    CommentAdd, CommentAttach, CommentReact, CommentResolve, CommentStart, MAX_ATTACHMENTS, NEW_THREAD_SIZE, apply,
};
use crate::math::{V2, v2};

fn user(at_ms: u64) -> Stamp {
    Stamp::new(Author::User, at_ms)
}

fn agent(at_ms: u64) -> Stamp {
    Stamp::new(Author::Agent { client: "kiro".into() }, at_ms)
}

/// A board with a note, a thread by the agent on it and a free thread by the user.
fn board() -> (Document, Id, Id, Id) {
    let mut doc = Document::default();
    let note = doc.add_item(ItemKind::Note { text: "Bat".into() }, V2::ZERO, v2(100.0, 100.0));
    let start = CommentCommand::Start(CommentStart {
        board: 1,
        item: note,
        text: "Too dark?".into(),
        quote: None,
        spot: None,
        time: None,
    });
    let agent_thread = apply_ok(&mut doc, &start, &agent(10)).items[0];
    let free = doc.add_item(
        ItemKind::Comment(CommentThread::default()),
        v2(900.0, 0.0),
        NEW_THREAD_SIZE,
    );
    let add = CommentCommand::Add(CommentAdd {
        board: 1,
        item: free,
        text: "Mine".into(),
        ..Default::default()
    });
    apply_ok(&mut doc, &add, &user(20));
    (doc, note, agent_thread, free)
}

fn apply_ok(doc: &mut Document, command: &CommentCommand, stamp: &Stamp) -> crate::command::Outcome {
    apply(doc, command, stamp).unwrap()
}

fn query(filter: ThreadFilter) -> ThreadQuery {
    ThreadQuery { anchor: None, filter }
}

fn threads_of(doc: &Document, filter: ThreadFilter, reads: &[CommentRead]) -> Vec<Id> {
    list_threads(doc, 1, &query(filter), reads)
        .iter()
        .map(|summary| summary.thread)
        .collect()
}

#[test]
fn a_message_by_someone_else_is_unread_until_the_mark_reaches_it_and_your_own_never_is() {
    let (doc, _, agent_thread, free) = board();
    assert_eq!(threads_of(&doc, ThreadFilter::Unread, &[]), vec![agent_thread]);
    let mut view = PersonView::default();
    let args = CommentsRead {
        board: 1,
        threads: vec![agent_thread],
    };
    assert_eq!(mark_read(&mut view, &doc, &args).unwrap().marked, 1);
    assert!(threads_of(&doc, ThreadFilter::Unread, &view.comment_reads).is_empty());
    assert_eq!(mark_read(&mut view, &doc, &args).unwrap().marked, 0, "already read");
    assert_eq!(unread_count(thread_of(&doc, free), None), 0);
}

fn thread_of(doc: &Document, card: Id) -> &CommentThread {
    match &doc.item(card).unwrap().kind {
        ItemKind::Comment(thread) => thread,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_new_message_makes_a_read_thread_unread_again() {
    let (mut doc, _, agent_thread, _) = board();
    let mut view = PersonView::default();
    mark_read(
        &mut view,
        &doc,
        &CommentsRead {
            board: 1,
            threads: vec![],
        },
    )
    .unwrap();
    let fixed = CommentAdd {
        board: 1,
        item: agent_thread,
        text: "Fixed".into(),
        ..Default::default()
    };
    let reply = CommentCommand::Add(fixed);
    apply_ok(&mut doc, &reply, &agent(30));
    let unread = list_threads(&doc, 1, &query(ThreadFilter::Unread), &view.comment_reads);
    assert_eq!(unread.len(), 1);
    assert_eq!(unread[0].unread_count, 1);
    assert!(unread[0].is_unread);
}

#[test]
fn read_marks_survive_being_saved_and_loaded_as_json() {
    let (doc, _, agent_thread, _) = board();
    let mut state = crate::view_state::ViewState::default();
    let view = state.person_mut(PersonId::LOCAL);
    mark_read(
        view,
        &doc,
        &CommentsRead {
            board: 1,
            threads: vec![],
        },
    )
    .unwrap();
    let json = state.to_json();
    let loaded: crate::view_state::ViewState = serde_json::from_str(&json).unwrap();
    let reads = &loaded.person(PersonId::LOCAL).unwrap().comment_reads;
    assert_eq!(read_up_to(reads, 1, agent_thread), Some(CommentId(1)));
}

#[test]
fn the_read_mark_list_is_capped_and_forgets_the_oldest_first() {
    let mut view = PersonView::default();
    for thread in 0..(crate::view_state::MAX_COMMENT_READS as u64 + 5) {
        view.mark_comment_read(1, thread, CommentId(1));
    }
    assert_eq!(view.comment_reads.len(), crate::view_state::MAX_COMMENT_READS);
    assert_eq!(view.comment_reads[0].thread, 5);
    assert!(!view.mark_comment_read(1, 10, CommentId(1)), "a mark never moves back");
}

#[test]
fn marking_read_refuses_items_that_are_not_threads_and_marks_nothing() {
    let (doc, note, agent_thread, _) = board();
    let mut view = PersonView::default();
    let args = CommentsRead {
        board: 1,
        threads: vec![agent_thread, note],
    };
    assert!(mark_read(&mut view, &doc, &args).is_err());
    assert!(view.comment_reads.is_empty());
    let missing = CommentsRead {
        board: 1,
        threads: vec![999],
    };
    assert!(mark_read(&mut view, &doc, &missing).is_err());
}

#[test]
fn the_tabs_all_open_mine_and_resolved_each_keep_their_threads() {
    let (mut doc, _, agent_thread, free) = board();
    assert_eq!(threads_of(&doc, ThreadFilter::All, &[]), vec![agent_thread, free]);
    assert_eq!(threads_of(&doc, ThreadFilter::Mine, &[]), vec![free]);
    let resolve = CommentCommand::Resolve(CommentResolve {
        board: 1,
        item: agent_thread,
        is_resolved: true,
    });
    apply_ok(&mut doc, &resolve, &user(40));
    assert_eq!(threads_of(&doc, ThreadFilter::Resolved, &[]), vec![agent_thread]);
    assert_eq!(threads_of(&doc, ThreadFilter::Open, &[]), vec![free]);
}

#[test]
fn a_thread_says_when_its_layer_was_deleted_and_links_to_itself() {
    let (mut doc, note, agent_thread, _) = board();
    let summaries = list_threads(&doc, 7, &query(ThreadFilter::All), &[]);
    assert!(!summaries[0].anchor_is_deleted);
    assert_eq!(summaries[0].link, format!("fc://item/7/{agent_thread}"));
    doc.remove(&[note]);
    let summaries = list_threads(&doc, 7, &query(ThreadFilter::All), &[]);
    assert!(summaries[0].anchor_is_deleted, "the anchored layer is gone");
    assert!(!summaries[1].anchor_is_deleted, "a free comment has no layer to lose");
}

#[test]
fn a_message_holds_images_by_asset_id_up_to_the_limit_and_only_its_author_changes_them() {
    let (mut doc, _, _, free) = board();
    let with = |assets: &[&str]| CommentAdd {
        board: 1,
        item: free,
        text: String::new(),
        attachments: assets.iter().map(|asset| (*asset).to_owned()).collect(),
    };
    let image_only = apply_ok(
        &mut doc,
        &CommentCommand::Add(with(&["a.png", "a.png", "b.png"])),
        &user(50),
    );
    let message = CommentId(image_only.parts[0]);
    assert_eq!(
        thread_of(&doc, free).messages[1].attachments,
        vec!["a.png", "b.png"],
        "repeats collapse"
    );
    assert!(apply(&mut doc, &CommentCommand::Add(with(&["../etc/passwd"])), &user(51)).is_err());
    let five = ["1.png", "2.png", "3.png", "4.png", "5.png"];
    assert!(five.len() > MAX_ATTACHMENTS);
    assert!(apply(&mut doc, &CommentCommand::Add(with(&five)), &user(52)).is_err());
    let attach = |remove: &[&str], add: &[&str]| {
        CommentCommand::Attach(CommentAttach {
            board: 1,
            item: free,
            comment: message,
            add: add.iter().map(|asset| (*asset).to_owned()).collect(),
            remove: remove.iter().map(|asset| (*asset).to_owned()).collect(),
        })
    };
    apply_ok(&mut doc, &attach(&["a.png"], &["c.png"]), &user(53));
    assert_eq!(thread_of(&doc, free).messages[1].attachments, vec!["b.png", "c.png"]);
    assert!(
        apply(&mut doc, &attach(&[], &["d.png"]), &agent(54)).is_err(),
        "someone else's message"
    );
    assert!(
        apply(&mut doc, &attach(&["b.png", "c.png"], &[]), &user(55)).is_err(),
        "would leave it empty"
    );
}

#[test]
fn attachments_are_listed_as_the_assets_of_the_comment_card() {
    let (mut doc, _, _, free) = board();
    let add = CommentAdd {
        board: 1,
        item: free,
        attachments: vec!["a.png".into()],
        ..Default::default()
    };
    apply_ok(&mut doc, &CommentCommand::Add(add), &user(60));
    let kind = &doc.item(free).unwrap().kind;
    assert_eq!(crate::kinds::asset_ids(kind), vec!["a.png"]);
}

#[test]
fn reactions_are_per_message_per_person_and_repeating_a_call_changes_nothing() {
    let (mut doc, _, agent_thread, _) = board();
    let react = |emoji: &str, is_on: bool, person: Option<PersonId>| {
        CommentCommand::React(CommentReact {
            board: 1,
            item: agent_thread,
            comment: CommentId(1),
            emoji: emoji.into(),
            is_on,
            person,
        })
    };
    let reply = CommentAdd {
        board: 1,
        item: agent_thread,
        text: "Second".into(),
        ..Default::default()
    };
    apply_ok(&mut doc, &CommentCommand::Add(reply), &user(70));
    apply_ok(&mut doc, &react("👍", true, None), &user(71));
    apply_ok(&mut doc, &react("👍", true, None), &user(72));
    apply_ok(&mut doc, &react("🎃", true, Some(PersonId(4))), &user(73));
    let messages = &thread_of(&doc, agent_thread).messages;
    assert_eq!(messages[0].reactions.len(), 2);
    assert_eq!(messages[0].reactions[0].people, vec![PersonId::LOCAL]);
    assert!(messages[1].reactions.is_empty(), "the other message is untouched");
    apply_ok(&mut doc, &react("👍", false, None), &user(74));
    apply_ok(&mut doc, &react("👍", false, None), &user(75));
    assert_eq!(
        thread_of(&doc, agent_thread).messages[0].reactions.len(),
        1,
        "an emoji nobody uses is dropped"
    );
    assert!(
        apply(&mut doc, &react("a", true, None), &user(76)).is_err(),
        "letters are not reactions"
    );
    let missing = CommentCommand::React(CommentReact {
        comment: CommentId(9),
        ..CommentReact::default()
    });
    assert!(apply(&mut doc, &missing, &user(77)).is_err());
}

#[test]
fn agents_that_wrote_in_a_thread_are_listed_once_and_sorted() {
    let (mut doc, _, agent_thread, _) = board();
    let reply = CommentAdd {
        board: 1,
        item: agent_thread,
        text: "x".into(),
        ..Default::default()
    };
    apply_ok(
        &mut doc,
        &CommentCommand::Add(reply.clone()),
        &Stamp::new(Author::Agent { client: "zed".into() }, 80),
    );
    apply_ok(&mut doc, &CommentCommand::Add(reply), &agent(81));
    let ws = Workspace::default();
    assert_eq!(
        agents_in_comments(&ws, Some(&doc)),
        vec!["kiro".to_owned(), "zed".to_owned()]
    );
    assert!(agents_in_comments(&ws, None).is_empty());
}

#[test]
fn the_project_list_reads_every_board_of_the_project_and_the_open_one_from_its_live_document() {
    use crate::workspace::BoardKind;
    let mut ws = Workspace::default();
    let project = ws.add_project("Brand");
    let first = ws.add_child(project, "Hero", BoardKind::Board, v2(0.0, 0.0)).unwrap();
    let second = ws.add_child(project, "Footer", BoardKind::Board, v2(300.0, 0.0)).unwrap();
    let other = ws.add_project("Other");
    let (doc, _, agent_thread, free) = board();
    // Only the first board has its threads in the workspace; the second is on screen, with a live document.
    ws.board_mut(first).unwrap().doc = doc.clone();
    ws.board_mut(other).unwrap().doc = doc.clone();

    let all = list_project_threads(&ws, Some((second, &doc)), first, &query(ThreadFilter::All), &[]);
    let places: Vec<(BoardId, Id)> = all.iter().map(|found| (found.board, found.thread.thread)).collect();
    assert_eq!(places, vec![(first, agent_thread), (first, free), (second, agent_thread), (second, free)]);
    assert_eq!((all[0].board_name.as_str(), all[2].board_name.as_str()), ("Hero", "Footer"));
    assert_eq!(all[0].thread.link, thread_link(first, agent_thread));
    assert!(places.iter().all(|(board, _)| *board != other), "another project's threads are not listed");

    // Asking from any board of the project gives the same list; read marks are per board.
    let from_second = list_project_threads(&ws, Some((second, &doc)), second, &query(ThreadFilter::All), &[]);
    assert_eq!(from_second, all);
    let mut view = PersonView::default();
    let read = CommentsRead { board: first, threads: vec![agent_thread] };
    mark_read(&mut view, &doc, &read).unwrap();
    let unread = list_project_threads(&ws, Some((second, &doc)), first, &query(ThreadFilter::Unread), &view.comment_reads);
    let unread_places: Vec<(BoardId, Id)> = unread.iter().map(|found| (found.board, found.thread.thread)).collect();
    assert_eq!(unread_places, vec![(second, agent_thread)]);
}

#[test]
fn a_project_thread_is_one_flat_object_with_its_board() {
    let (doc, _, agent_thread, _) = board();
    let summary = list_threads(&doc, 4, &query(ThreadFilter::All), &[]).remove(0);
    let listed = ProjectThread { board: 4, board_name: "Hero".into(), thread: summary };
    let json = serde_json::to_value(&listed).unwrap();
    assert_eq!((json["board"].as_u64(), json["board_name"].as_str()), (Some(4), Some("Hero")));
    assert_eq!(json["thread"].as_u64(), Some(agent_thread), "the thread's own fields sit beside the board");
}
