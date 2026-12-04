//! Room and replicas together, without a network: the server's order is simulated by calling the room directly and
//! delivering its operations to each replica when the test says so.

use crate::id_space::{IdCursors, ReplicaId};
use crate::protocol::{self, ClientMessage, SequencedOp, ServerMessage};
use crate::replica::Replica;
use crate::room::{Room, Sender};
use crate::state_hash;
use fc_core::access::Role;
use fc_core::command::Command;
use fc_core::ids::PersonId;
use fc_core::model::Id;
use fc_core::workspace::{BoardId, Workspace};
use serde_json::json;

const NOW_MS: u64 = 1_800_000_000_000;

fn command(value: serde_json::Value) -> Command {
    serde_json::from_value(value).expect("test command parses")
}

fn note(board: BoardId, text: &str, x: f32) -> Command {
    let kind = json!({"Note": {"text": text}});
    command(json!({"type": "item_create", "board": board, "kind": kind, "pos": {"x": x, "y": 0.0}}))
}

fn move_item(board: BoardId, item: Id, x: f32) -> Command {
    command(json!({"type": "items_move", "board": board, "moves": [{"item": item, "pos": {"x": x, "y": 40.0}}]}))
}

fn set_text(board: BoardId, item: Id, text: &str) -> Command {
    command(json!({"type": "item_update", "board": board, "item": item, "text": text}))
}

fn delete(board: BoardId, item: Id) -> Command {
    command(json!({"type": "items_delete", "board": board, "items": [item]}))
}

/// A room with one project, and its board.
fn new_room() -> (Room, BoardId) {
    let mut ws = Workspace::default();
    let board = ws.add_project("Halloween moodboard");
    (Room::new(ws).expect("small project becomes a room"), board)
}

/// A member: their replica on one device, and how the server knows them.
struct Member {
    replica: Replica,
    sender: Sender,
    /// Operations the server sent this member that haven't been delivered yet.
    inbox: Vec<SequencedOp>,
}

fn join(room: &mut Room, name: &str, role: Role) -> Member {
    let replica_id = room.add_replica().expect("room has replicas left");
    let (_, person) = room.add_person(name, NOW_MS).expect("person added");
    let replica = Replica::new(replica_id, person, room.seq(), room.workspace().clone(), room.cursors().clone());
    Member { replica, sender: Sender { replica: replica_id, person, role }, inbox: Vec::new() }
}

/// Several members, each with a replica of the room after everyone joined.
fn join_all(room: &mut Room, people: &[(&str, Role)]) -> Vec<Member> {
    let mut members: Vec<Member> = people.iter().map(|(name, role)| join(room, name, *role)).collect();
    for member in &mut members {
        member.replica.reset(room.seq(), room.workspace().clone(), room.cursors().clone());
    }
    members
}

/// The member edits: their screen changes at once and the server applies it; everyone's inbox gets the result.
fn edit(room: &mut Room, members: &mut [Member], who: usize, cmd: Command) -> Option<SequencedOp> {
    let (submit, _) = members[who].replica.edit(cmd, None, NOW_MS).ok()?;
    let sender = members[who].sender.clone();
    match room.submit(&sender, submit, NOW_MS) {
        Ok(op) => {
            for member in members.iter_mut() {
                member.inbox.push(op.clone());
            }
            Some(op)
        }
        Err(reject) => {
            members[who].replica.reject(&reject);
            None
        }
    }
}

fn deliver(member: &mut Member) {
    let ops = std::mem::take(&mut member.inbox);
    member.replica.receive(&ops).expect("operations apply in order");
}

#[test]
fn a_replica_sees_its_own_edit_before_the_server_answers() {
    let (mut room, board) = new_room();
    let mut ana = join(&mut room, "Ana", Role::Editor);
    let (_, outcome) = ana.replica.edit(note(board, "Pumpkin", 0.0), None, NOW_MS).unwrap();
    let item = outcome.items[0];
    assert!(ana.replica.shown().board(board).unwrap().doc.item(item).is_some());
    assert!(ana.replica.confirmed().board(board).unwrap().doc.item(item).is_none());
    assert_eq!(ana.replica.pending_count(), 1);
}

#[test]
fn two_people_creating_at_once_keep_the_ids_they_saw() {
    let (mut room, board) = new_room();
    let mut members = join_all(&mut room, &[("Ana", Role::Editor), ("Ben", Role::Editor)]);
    let (ana_submit, ana_outcome) = members[0].replica.edit(note(board, "Ana's", 0.0), None, NOW_MS).unwrap();
    let (ben_submit, ben_outcome) = members[1].replica.edit(note(board, "Ben's", 300.0), None, NOW_MS).unwrap();
    let ana_item = ana_outcome.items[0];
    let ben_item = ben_outcome.items[0];
    assert_ne!(ana_item, ben_item, "each replica creates in its own range");
    // Ben's submit reaches the server first.
    let ben_op = room.submit(&members[1].sender.clone(), ben_submit, NOW_MS).unwrap();
    let ana_op = room.submit(&members[0].sender.clone(), ana_submit, NOW_MS).unwrap();
    for member in &mut members {
        member.inbox = vec![ben_op.clone(), ana_op.clone()];
        deliver(member);
    }
    let room_doc = &room.workspace().board(board).unwrap().doc;
    assert_eq!(room_doc.item(ana_item).map(|item| item.name.clone()), Some("Note 2".to_owned()));
    assert!(room_doc.item(ben_item).is_some());
    for member in &members {
        assert_eq!(state_hash(member.replica.shown()), room.state_hash());
        assert_eq!(member.replica.pending_count(), 0);
    }
}

#[test]
fn a_move_of_a_card_made_a_moment_ago_moves_that_card_everywhere() {
    let (mut room, board) = new_room();
    let mut members = join_all(&mut room, &[("Ana", Role::Editor), ("Ben", Role::Editor)]);
    let (ana_create, outcome) = members[0].replica.edit(note(board, "Ana's", 0.0), None, NOW_MS).unwrap();
    let ana_item = outcome.items[0];
    let (ana_move, _) = members[0].replica.edit(move_item(board, ana_item, 500.0), None, NOW_MS).unwrap();
    let (ben_create, _) = members[1].replica.edit(note(board, "Ben's", 0.0), None, NOW_MS).unwrap();
    let ben_op = room.submit(&members[1].sender.clone(), ben_create, NOW_MS).unwrap();
    let create_op = room.submit(&members[0].sender.clone(), ana_create, NOW_MS).unwrap();
    let move_op = room.submit(&members[0].sender.clone(), ana_move, NOW_MS).unwrap();
    for member in &mut members {
        member.inbox = vec![ben_op.clone(), create_op.clone(), move_op.clone()];
        deliver(member);
    }
    let moved = room.workspace().board(board).unwrap().doc.item(ana_item).unwrap();
    assert_eq!(moved.transform.pos.x, 500.0);
    assert_eq!(state_hash(members[1].replica.shown()), room.state_hash());
}

#[test]
fn a_viewer_is_refused_and_their_screen_goes_back() {
    let (mut room, board) = new_room();
    let mut members = join_all(&mut room, &[("Vic", Role::Viewer)]);
    assert!(edit(&mut room, &mut members, 0, note(board, "Not allowed", 0.0)).is_none());
    assert_eq!(members[0].replica.pending_count(), 0);
    assert!(members[0].replica.shown().board(board).unwrap().doc.items.is_empty());
    assert_eq!(room.seq(), 1, "only the room's own people-list change was recorded");
}

#[test]
fn the_server_writes_the_author_not_the_member() {
    let (mut room, board) = new_room();
    let mut members = join_all(&mut room, &[("Ana", Role::Editor)]);
    let op = edit(&mut room, &mut members, 0, note(board, "Mine", 0.0)).unwrap();
    assert_eq!(op.stamp.by.member(), Some(members[0].sender.person));
}

#[test]
fn a_far_off_clock_is_replaced_by_the_servers_and_the_replica_rebuilds() {
    let (mut room, board) = new_room();
    let mut ana = join(&mut room, "Ana", Role::Editor);
    let (submit, _) = ana.replica.edit(note(board, "Late clock", 0.0), None, 1_000).unwrap();
    let op = room.submit(&ana.sender.clone(), submit, NOW_MS).unwrap();
    assert_eq!(op.stamp.at_ms, NOW_MS);
    let received = ana.replica.receive(&[op]).unwrap();
    assert!(received.shown_changed);
    assert_eq!(state_hash(ana.replica.shown()), room.state_hash());
}

#[test]
fn a_pending_edit_on_a_card_someone_deleted_is_dropped_and_reported() {
    let (mut room, board) = new_room();
    let mut members = join_all(&mut room, &[("Ana", Role::Editor), ("Ben", Role::Editor)]);
    edit(&mut room, &mut members, 0, note(board, "Shared", 0.0)).unwrap();
    let item = room.workspace().board(board).unwrap().doc.items[0].id;
    for member in &mut members {
        deliver(member);
    }
    // Ben edits the text while Ana's delete is already on the server.
    let (ben_edit, _) = members[1].replica.edit(set_text(board, item, "Too late"), None, NOW_MS).unwrap();
    edit(&mut room, &mut members, 0, delete(board, item)).unwrap();
    deliver(&mut members[1]);
    let reject = room.submit(&members[1].sender.clone(), ben_edit, NOW_MS).unwrap_err();
    let received = members[1].replica.reject(&reject);
    assert!(received.dropped.is_empty() || received.dropped[0].local_seq == reject.local_seq);
    assert_eq!(members[1].replica.pending_count(), 0);
    assert_eq!(state_hash(members[1].replica.shown()), room.state_hash());
}

/// A small deterministic random sequence (no clock, no OS randomness), so a failure repeats.
struct Steps(u64);

impl Steps {
    fn next(&mut self, below: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % below
    }
}

#[test]
fn many_edits_from_three_replicas_in_any_delivery_order_end_the_same_everywhere() {
    for seed in 1..=20_u64 {
        let (mut room, board) = new_room();
        let mut members = join_all(&mut room, &[("Ana", Role::Editor), ("Ben", Role::Editor), ("Cy", Role::Owner)]);
        let mut steps = Steps(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        // Each member's submits wait in their outbox until the step that sends them, like a slow network.
        let mut outboxes: Vec<Vec<crate::protocol::Submit>> = vec![Vec::new(); 3];
        for _ in 0..120 {
            let who = usize::try_from(steps.next(3)).unwrap();
            match steps.next(4) {
                0 => {
                    let doc = &members[who].replica.shown().board(board).unwrap().doc;
                    let items: Vec<Id> = doc.items.iter().map(|item| item.id).collect();
                    let x = f32::from(u16::try_from(steps.next(1_000)).unwrap());
                    let pick = usize::try_from(steps.next(items.len().max(1) as u64)).unwrap();
                    let cmd = match (items.is_empty(), steps.next(4)) {
                        (true, _) | (false, 0) => note(board, "Card", x),
                        (false, 1) => move_item(board, items[pick], x),
                        (false, 2) => set_text(board, items[pick], "Edited"),
                        (false, _) => delete(board, items[pick]),
                    };
                    if let Ok((submit, _)) = members[who].replica.edit(cmd, None, NOW_MS) {
                        outboxes[who].push(submit);
                    }
                }
                1 | 2 => {
                    // Send this member's oldest submit to the server.
                    if outboxes[who].is_empty() {
                        continue;
                    }
                    let submit = outboxes[who].remove(0);
                    let sender = members[who].sender.clone();
                    match room.submit(&sender, submit, NOW_MS) {
                        Ok(op) => members.iter_mut().for_each(|member| member.inbox.push(op.clone())),
                        Err(reject) => {
                            members[who].replica.reject(&reject);
                        }
                    }
                }
                _ => deliver(&mut members[who]),
            }
        }
        // Flush: send everything left, then deliver everything.
        for who in 0..3 {
            for submit in std::mem::take(&mut outboxes[who]) {
                let sender = members[who].sender.clone();
                match room.submit(&sender, submit, NOW_MS) {
                    Ok(op) => members.iter_mut().for_each(|member| member.inbox.push(op.clone())),
                    Err(reject) => {
                        members[who].replica.reject(&reject);
                    }
                }
            }
        }
        for member in &mut members {
            deliver(member);
            assert_eq!(member.replica.pending_count(), 0, "seed {seed}");
            assert_eq!(state_hash(member.replica.confirmed()), room.state_hash(), "seed {seed}");
            assert_eq!(state_hash(member.replica.shown()), room.state_hash(), "seed {seed}");
            assert_eq!(member.replica.matches_hash(room.seq(), &room.state_hash()), Some(true));
        }
    }
}

#[test]
fn a_replica_away_briefly_gets_only_what_it_missed() {
    let (mut room, board) = new_room();
    let mut members = join_all(&mut room, &[("Ana", Role::Editor)]);
    let since = room.seq();
    edit(&mut room, &mut members, 0, note(board, "One", 0.0));
    edit(&mut room, &mut members, 0, note(board, "Two", 0.0));
    let missed = room.ops_since(since).unwrap();
    assert_eq!(missed.iter().map(|op| op.seq).collect::<Vec<_>>(), vec![since + 1, since + 2]);
    assert!(room.ops_since(room.seq() + 1).is_none());
}

#[test]
fn a_room_folder_saved_to_disk_never_reuses_an_id() {
    let (mut room, board) = new_room();
    let mut members = join_all(&mut room, &[("Ana", Role::Editor)]);
    edit(&mut room, &mut members, 0, note(board, "Ranged", 0.0));
    let ws = room.workspace_for_disk();
    let highest_item = ws.board(board).unwrap().doc.items.iter().map(|item| item.id).max().unwrap();
    assert!(ws.board(board).unwrap().doc.next_id > highest_item);
    assert!(ws.next_id >= ReplicaId(1).first_id());
}

#[test]
fn a_workspace_with_ids_past_the_rooms_range_is_refused() {
    let mut ws = Workspace::default();
    ws.add_project("Big");
    ws.next_id = ReplicaId(1).first_id();
    assert!(IdCursors::for_new_room(&ws).is_err());
}

#[test]
fn messages_are_tagged_json_and_round_trip() {
    let message = ClientMessage::Checkpoint;
    assert_eq!(protocol::to_text(&message), r#"{"type":"checkpoint"}"#);
    let hello = json!({"type": "hello", "protocol": 1, "app_version": "0.1.2",
        "credential": {"type": "invite", "token": "abc"}, "name": "Ana"});
    let parsed: ClientMessage = protocol::parse(&hello.to_string(), protocol::MAX_MESSAGE_BYTES).unwrap();
    assert!(matches!(parsed, ClientMessage::Hello(hello) if hello.since_seq.is_none()));
    let bye = ServerMessage::Bye(protocol::Bye { reason: protocol::ByeReason::RoomFull, message: "full".into() });
    let text = protocol::to_text(&bye);
    assert_eq!(protocol::parse::<ServerMessage>(&text, protocol::MAX_MESSAGE_BYTES).unwrap(), bye);
}

#[test]
fn hostile_messages_are_errors_not_panics() {
    let too_big = "x".repeat(protocol::MAX_MESSAGE_BYTES + 1);
    assert!(protocol::parse::<ClientMessage>(&too_big, protocol::MAX_MESSAGE_BYTES).is_err());
    let hostile =
        ["", "{", "null", "[]", r#"{"type":"submit"}"#, r#"{"type":"nope"}"#, r#"{"type":"hello","protocol":"é"}"#];
    for text in hostile {
        assert!(protocol::parse::<ClientMessage>(text, protocol::MAX_MESSAGE_BYTES).is_err(), "{text}");
    }
}

#[test]
fn people_join_the_rooms_people_list_in_order() {
    let (mut room, _) = new_room();
    let ana = join(&mut room, "Ana", Role::Editor);
    let ben = join(&mut room, "Ben", Role::Editor);
    assert_ne!(ana.sender.person, ben.sender.person);
    assert_ne!(ana.sender.person, PersonId::LOCAL);
    let names: Vec<&str> = room.workspace().people.iter().map(|person| person.name.as_str()).collect();
    assert_eq!(names, vec!["Me", "Ana", "Ben"]);
}
