use super::*;
use crate::author::Stamp;
use crate::command::{Command, ItemCreate, ItemPos, ItemsMove};
use crate::journal::{Journal, TouchedItem, TransactionKey};
use crate::math::{V2, v2};
use crate::model::{Id, ItemKind};
use crate::workspace::Workspace;

fn note(board: BoardId, text: &str) -> Command {
    Command::ItemCreate(ItemCreate {
        board,
        kind: ItemKind::Note { text: text.into() },
        pos: Some(V2::ZERO),
        size: None,
        name: None,
        wall: None,
        index: None,
    })
}

fn move_to(board: BoardId, item: Id, x: f32) -> Command {
    Command::ItemsMove(ItemsMove { board, moves: vec![ItemPos { item, pos: v2(x, 0.0) }], time: 0.0, record: false })
}

fn kiro(at_ms: u64, turn: u64) -> (Stamp, TransactionKey) {
    (Stamp::new(Author::Agent { client: "kiro".into() }, at_ms), TransactionKey::AgentTurn { turn })
}

/// A session: the user adds a note at 1 000, kiro moves it at 5 000. Returns the workspace, board, note, journal.
fn session() -> (Workspace, BoardId, Id, Journal) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Manor");
    let mut journal = Journal::new(&ws);
    let user = Stamp::new(Author::User, 1_000);
    let item = journal.apply(&mut ws, &note(board, "a"), &user, TransactionKey::Gesture).unwrap().items[0];
    journal.settle(&ws);
    let (stamp, turn) = kiro(5_000, 1);
    journal.apply(&mut ws, &move_to(board, item, 40.0), &stamp, turn).unwrap();
    journal.end_turn(&ws);
    (ws, board, item, journal)
}

#[test]
fn closed_transactions_are_saved_with_their_commands_and_load_back_in_a_new_session() {
    let dir = tempfile::tempdir().unwrap();
    let (ws, board, item, mut journal) = session();
    let unsaved = journal.take_unsaved();
    assert_eq!(unsaved.len(), 2);
    assert_eq!(unsaved[0].operations.len(), 1, "the command travels with its transaction");
    assert_eq!(unsaved[1].info.items, vec![TouchedItem { board, item }]);
    assert_eq!(unsaved[1].info.boards, vec![board]);
    append(dir.path(), &unsaved).unwrap();
    assert!(!journal.has_unsaved());

    // A restart: a new journal knows nothing until it loads the record.
    let mut restarted = Journal::new(&ws);
    assert!(restarted.activity(&ActivityFilter::default()).is_empty());
    restarted.load_record(load(dir.path()).unwrap());
    let rows = restarted.activity(&ActivityFilter::default());
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].info.author, Author::Agent { client: "kiro".into() }, "newest first");
    assert!(rows.iter().all(|row| !row.is_undoable), "steps don't survive a restart");

    // New transactions are numbered after the saved ones.
    let user = Stamp::new(Author::User, 9_000);
    let mut ws = ws;
    restarted.apply(&mut ws, &note(board, "b"), &user, TransactionKey::Gesture).unwrap();
    restarted.settle(&ws);
    let newest = restarted.take_unsaved().remove(0).info.transaction;
    assert!(rows.iter().all(|row| row.info.transaction < newest));
}

#[test]
fn the_activity_filters_by_author_kind_period_and_board() {
    let (_, board, _, journal) = session();
    let only = |filter: ActivityFilter| journal.activity(&filter).len();
    assert_eq!(only(ActivityFilter { author: Some(AuthorFilter::User), ..Default::default() }), 1);
    assert_eq!(only(ActivityFilter { author: Some(AuthorFilter::Agents), ..Default::default() }), 1);
    let other_agent = AuthorFilter::Agent { client: "codex".into() };
    assert_eq!(only(ActivityFilter { author: Some(other_agent), ..Default::default() }), 0);
    assert_eq!(only(ActivityFilter { kinds: vec![ChangeKind::Arrange], ..Default::default() }), 1);
    assert_eq!(only(ActivityFilter { kinds: vec![ChangeKind::Create, ChangeKind::Arrange], ..Default::default() }), 2);
    let since = Some(TimePoint { unix_ms: 2_000 });
    assert_eq!(only(ActivityFilter { since, ..Default::default() }), 1);
    let until = Some(TimePoint { unix_ms: 2_000 });
    assert_eq!(only(ActivityFilter { until, ..Default::default() }), 1);
    assert_eq!(only(ActivityFilter { board: Some(board), ..Default::default() }), 2);
    assert_eq!(only(ActivityFilter { board: Some(board + 100), ..Default::default() }), 0);
    assert_eq!(only(ActivityFilter { limit: Some(1), ..Default::default() }), 1);
}

#[test]
fn an_undo_is_recorded_as_a_change_of_its_own() {
    let (mut ws, _, _, mut journal) = session();
    journal.take_unsaved();
    journal.undo_own(&mut ws, &Author::Agent { client: "kiro".into() });
    let saved = journal.take_unsaved();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].info.commands[0].name, crate::journal::UNDO_NAME);
    assert_eq!(saved[0].info.kinds(), BTreeSet::from([ChangeKind::Undo]));
}

#[test]
fn compacting_keeps_the_newest_transactions_and_drops_old_commands_first() {
    let (_, _, _, mut journal) = session();
    let template = journal.take_unsaved().remove(0);
    let mut lines: Vec<SavedLine> = (1..=10)
        .map(|index| {
            let mut entry = template.clone();
            entry.info.transaction = TransactionId(index);
            SavedLine::parse(&serde_json::to_string(&entry).unwrap()).unwrap()
        })
        .collect();
    let bytes = lines[0].command_bytes;
    assert_eq!(bytes, operations_bytes(&template.operations), "the budget counts the commands' JSON");
    trim(&mut lines, 6, bytes * 2);
    let ids: Vec<u64> = lines.iter().map(|line| line.info.transaction.0).collect();
    assert_eq!(ids, vec![5, 6, 7, 8, 9, 10]);
    let with_commands: Vec<bool> = lines.iter().map(|line| line.has_operations).collect();
    assert_eq!(with_commands, vec![false, false, false, false, true, true]);
    let oldest: RecordEntry = serde_json::from_str(&lines[0].text).unwrap();
    assert!(oldest.operations.is_empty() && oldest.are_operations_dropped);
}

#[test]
fn a_broken_last_line_is_skipped_and_compaction_rewrites_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let (_, _, _, mut journal) = session();
    let entries = journal.take_unsaved();
    append(dir.path(), &entries).unwrap();
    let path = record_path(dir.path());
    let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
    file.write_all(b"{\"transaction\": 9, \"aut").unwrap();
    drop(file);
    assert_eq!(read(dir.path()).unwrap().len(), 2);

    // The next append starts on its own line instead of continuing the broken one.
    let mut third = entries[0].clone();
    third.info.transaction = TransactionId(99);
    append(dir.path(), &[third]).unwrap();
    let saved = read(dir.path()).unwrap();
    assert_eq!(saved.len(), 3, "the first transaction after the break is not eaten");
    assert_eq!(saved[2].transaction, TransactionId(99));

    compact(dir.path()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.lines().count(), 3, "the broken line is gone");
    assert!(read(&dir.path().join("missing")).unwrap().is_empty());
}

#[test]
fn a_line_with_a_command_this_version_does_not_know_is_still_read_and_survives_compaction() {
    let dir = tempfile::tempdir().unwrap();
    let (_, _, _, mut journal) = session();
    let entries = journal.take_unsaved();
    let mut future = serde_json::to_value(&entries[0]).unwrap();
    future["operations"][0]["command"] = serde_json::json!({ "type": "a_command_from_the_future", "board": 1 });
    let future_line = future.to_string();
    assert!(serde_json::from_str::<RecordEntry>(&future_line).is_err(), "a whole-entry parse would lose the line");
    let path = record_path(dir.path());
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let second = serde_json::to_string(&entries[1]).unwrap();
    std::fs::write(&path, format!("{future_line}\n{second}\n")).unwrap();

    assert_eq!(read(dir.path()).unwrap().len(), 2);
    compact(dir.path()).unwrap();
    assert_eq!(read(dir.path()).unwrap().len(), 2, "the history survives a compaction");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("a_command_from_the_future"), "its commands are kept as they were");
}

#[test]
fn a_transaction_saved_twice_shows_once_and_the_same_id_from_another_author_stays() {
    let (_, _, _, mut journal) = session();
    let infos: Vec<TransactionInfo> = journal.take_unsaved().into_iter().map(|entry| entry.info).collect();
    let twice: Vec<TransactionInfo> = infos.iter().chain(infos.iter()).cloned().collect();
    let everything = ActivityFilter::default();
    assert_eq!(activity(Vec::new(), twice.iter(), &everything).len(), 2);

    let mut other_agent = infos[0].clone();
    other_agent.author = Author::Agent { client: "codex".into() };
    let with_other_agent: Vec<TransactionInfo> = infos.iter().cloned().chain([other_agent]).collect();
    assert_eq!(activity(Vec::new(), with_other_agent.iter(), &everything).len(), 3);

    let mut restarted = Journal::new(&Workspace::default());
    restarted.load_record(twice);
    assert_eq!(restarted.activity(&everything).len(), 2);
}
/// A saved transaction for the activity tests: by the user when `id` is a multiple of 3, else by kiro.
fn saved_info(id: u64) -> TransactionInfo {
    let author = if id.is_multiple_of(3) { Author::User } else { Author::Agent { client: "kiro".into() } };
    TransactionInfo {
        transaction: TransactionId(id),
        author,
        started_ms: id * 1_000,
        ended_ms: id * 1_000 + 10,
        ..Default::default()
    }
}

#[test]
fn a_long_record_answers_with_the_newest_matching_rows_up_to_the_limit() {
    let saved: Vec<TransactionInfo> = (1..=300).map(saved_info).collect();
    let by_user = ActivityFilter { author: Some(AuthorFilter::User), limit: Some(4), ..Default::default() };
    let ids = |rows: Vec<crate::journal::HistoryRow>| rows.iter().map(|row| row.info.transaction.0).collect::<Vec<_>>();
    assert_eq!(ids(activity(Vec::new(), saved.iter(), &by_user)), vec![300, 297, 294, 291]);

    // `since` cuts by when a transaction ended.
    let recent = ActivityFilter { since: Some(TimePoint { unix_ms: 298_000 }), ..Default::default() };
    assert_eq!(ids(activity(Vec::new(), saved.iter(), &recent)), vec![300, 299, 298]);

    // This session's rows and the saved ones are one list in time order, and the limit cuts the merged list.
    let (_, _, _, journal) = session();
    let session_rows = journal.history();
    assert_eq!(session_rows.len(), 2);
    let mut earlier_session = saved_info(7);
    earlier_session.ended_ms = 3_000;
    let two_rows = ActivityFilter { limit: Some(2), ..Default::default() };
    let merged = activity(session_rows, [earlier_session].iter(), &two_rows);
    let ended: Vec<u64> = merged.iter().map(|row| row.info.ended_ms).collect();
    assert_eq!(ended, vec![5_000, 3_000], "kiro's move at 5 000, then the saved one; the user's note at 1 000 is cut");
}

#[test]
fn compacting_replaces_the_record_whole_and_a_temporary_file_left_by_a_crash_does_not_matter() {
    let dir = tempfile::tempdir().unwrap();
    let (_, _, _, mut journal) = session();
    append(dir.path(), &journal.take_unsaved()).unwrap();
    // A crash in an earlier compaction left its temporary file behind, half written.
    let leftover = record_path(dir.path()).with_extension("jsonl.tmp");
    std::fs::write(&leftover, "{\"transaction\": 5, \"half").unwrap();
    assert_eq!(read(dir.path()).unwrap().len(), 2, "the record is only the record file");

    compact(dir.path()).unwrap();

    assert_eq!(read(dir.path()).unwrap().len(), 2);
    assert!(!leftover.exists(), "the compaction's own rename took the temporary file's place");
}

#[test]
fn times_are_milliseconds_or_utc_dates() {
    let parse = |json: serde_json::Value| serde_json::from_value::<TimePoint>(json).map(|point| point.unix_ms);
    assert_eq!(parse(serde_json::json!(1_000)).unwrap(), 1_000);
    assert_eq!(parse(serde_json::json!("1970-01-02")).unwrap(), 86_400_000);
    assert_eq!(parse(serde_json::json!("2026-12-01T14:30Z")).unwrap(), 1_796_135_400_000);
    assert!(parse(serde_json::json!("yesterday")).is_err());
    assert!(parse(serde_json::json!("2026-12-01T25:00")).is_err());
}

#[test]
fn command_names_map_to_kinds_of_change() {
    assert_eq!(ChangeKind::of("item_create"), ChangeKind::Create);
    assert_eq!(ChangeKind::of("items_duplicate"), ChangeKind::Create);
    assert_eq!(ChangeKind::of("items_move"), ChangeKind::Arrange);
    assert_eq!(ChangeKind::of("item_style"), ChangeKind::Style);
    assert_eq!(ChangeKind::of("items_delete"), ChangeKind::Delete);
    assert_eq!(ChangeKind::of("comment_add"), ChangeKind::Comment);
    assert_eq!(ChangeKind::of("board_move_items"), ChangeKind::Board);
    assert_eq!(ChangeKind::of("history_undo"), ChangeKind::Undo);
    assert_eq!(ChangeKind::of("version_restore"), ChangeKind::Undo);
    assert_eq!(ChangeKind::of("item_update"), ChangeKind::Edit);
}
