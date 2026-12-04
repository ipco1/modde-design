//! Where rooms live (collab-server.md §3 and §12): the `RoomStore` plug-in.
//!
//! A store keeps, per room, the last snapshot ([`RoomState`]), the operations since it and the member list. The
//! rule that matters: [`RoomStore::append`] returns only after the operation is on disk, and the room sends the echo
//! after that, so an edit anyone was told about survives a crash.

use fc_core::access::Role;
use fc_core::ids::PersonId;
use fc_core::workspace::Workspace;
use fc_sync::id_space::{IdCursors, ReplicaId};
use fc_sync::protocol::SequencedOp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Everything a room is, as of operation `seq`: what [`fc_sync::room::Room::restore`] takes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RoomState {
    pub seq: u64,
    pub next_replica: u32,
    pub cursors: IdCursors,
    /// The last `local_seq` applied for each replica.
    #[serde(default)]
    pub applied: BTreeMap<ReplicaId, u64>,
    /// The room's workspace exactly as the replicas hold it, counters included (the state hash covers them).
    pub workspace: Workspace,
}

/// One member: a person, on one device.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberRecord {
    pub person: PersonId,
    pub replica: ReplicaId,
    pub name: String,
    pub role: Role,
    /// What `Auth` knows the member by (a hash of their token, or an account id).
    pub key: String,
}

/// A room read back from the store.
pub struct LoadedRoom {
    pub state: RoomState,
    /// Operations after `state.seq`, in order.
    pub ops: Vec<SequencedOp>,
    pub members: Vec<MemberRecord>,
}

pub trait RoomStore: Send + Sync + 'static {
    fn list(&self) -> io::Result<Vec<String>>;
    /// Makes a new room. Fails if the id is taken.
    fn create(&self, room: &str, state: &RoomState, members: &[MemberRecord]) -> io::Result<()>;
    fn load(&self, room: &str) -> io::Result<Option<LoadedRoom>>;
    /// Keeps `op` durably before returning.
    fn append(&self, room: &str, op: &SequencedOp) -> io::Result<()>;
    /// Replaces the snapshot and forgets the operations before it. `project` is the same room as a plain project
    /// (counters above every id), for stores that keep one a person can open in the app.
    fn snapshot(&self, room: &str, state: &RoomState, project: &Workspace) -> io::Result<()>;
    fn save_members(&self, room: &str, members: &[MemberRecord]) -> io::Result<()>;
    fn delete(&self, room: &str) -> io::Result<()>;
}

/// A folder per room under `<data>/rooms/<room>/`:
///
/// ```text
/// state.json      the snapshot (RoomState)
/// ops.jsonl       one SequencedOp per line since the snapshot; each line is fsynced before its echo
/// members.json    the member list
/// workspace.json  the room as a normal project folder, refreshed with each snapshot (not read back)
/// assets/         the room's files (FolderAssets)
/// ```
pub struct FolderStore {
    rooms_dir: PathBuf,
}

const STATE_FILE: &str = "state.json";
const OPS_FILE: &str = "ops.jsonl";
const MEMBERS_FILE: &str = "members.json";

impl FolderStore {
    pub fn open(data_dir: &Path) -> io::Result<FolderStore> {
        let rooms_dir = data_dir.join("rooms");
        std::fs::create_dir_all(&rooms_dir)?;
        Ok(FolderStore { rooms_dir })
    }

    fn dir(&self, room: &str) -> io::Result<PathBuf> {
        if !valid_room_id(room) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad room id"));
        }
        Ok(self.rooms_dir.join(room))
    }
}

/// A room id names a folder, so it is a short plain file name.
pub fn valid_room_id(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

/// Writes `bytes` to `path` so a reader sees the old file or the new one, never half of it.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&tmp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&tmp, path)
}

fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

impl RoomStore for FolderStore {
    fn list(&self) -> io::Result<Vec<String>> {
        let mut rooms = Vec::new();
        for entry in std::fs::read_dir(&self.rooms_dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if valid_room_id(&name) && entry.path().join(STATE_FILE).is_file() {
                rooms.push(name);
            }
        }
        rooms.sort();
        Ok(rooms)
    }

    fn create(&self, room: &str, state: &RoomState, members: &[MemberRecord]) -> io::Result<()> {
        let dir = self.dir(room)?;
        std::fs::create_dir(&dir)?;
        write_atomic(&dir.join(STATE_FILE), &serde_json::to_vec(state).map_err(invalid)?)?;
        write_atomic(&dir.join(MEMBERS_FILE), &serde_json::to_vec_pretty(members).map_err(invalid)?)?;
        std::fs::File::create(dir.join(OPS_FILE))?.sync_all()?;
        let mut project = state.workspace.clone();
        fc_sync::id_space::set_counters(&mut project, state.cursors.above_all());
        // The project copy is for people; a failure here must not lose the room.
        let _ = fc_core::project::save(&dir, &project);
        Ok(())
    }

    fn load(&self, room: &str) -> io::Result<Option<LoadedRoom>> {
        let dir = self.dir(room)?;
        let state_text = match std::fs::read_to_string(dir.join(STATE_FILE)) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let state: RoomState = serde_json::from_str(&state_text).map_err(|error| invalid(format!("{room}/{STATE_FILE}: {error}")))?;
        let members_text = std::fs::read_to_string(dir.join(MEMBERS_FILE))?;
        let members = serde_json::from_str(&members_text).map_err(|error| invalid(format!("{room}/{MEMBERS_FILE}: {error}")))?;
        let ops = read_ops(&dir.join(OPS_FILE), state.seq)?;
        Ok(Some(LoadedRoom { state, ops, members }))
    }

    fn append(&self, room: &str, op: &SequencedOp) -> io::Result<()> {
        let mut line = serde_json::to_vec(op).map_err(invalid)?;
        line.push(b'\n');
        let mut file = std::fs::OpenOptions::new().append(true).create(true).open(self.dir(room)?.join(OPS_FILE))?;
        file.write_all(&line)?;
        file.sync_data()
    }

    fn snapshot(&self, room: &str, state: &RoomState, project: &Workspace) -> io::Result<()> {
        let dir = self.dir(room)?;
        write_atomic(&dir.join(STATE_FILE), &serde_json::to_vec(state).map_err(invalid)?)?;
        // A crash after this line leaves old operations in the log; `read_ops` skips those at or before the snapshot.
        let log = std::fs::OpenOptions::new().write(true).truncate(true).open(dir.join(OPS_FILE))?;
        log.sync_all()?;
        let _ = fc_core::project::save(&dir, project);
        Ok(())
    }

    fn save_members(&self, room: &str, members: &[MemberRecord]) -> io::Result<()> {
        write_atomic(&self.dir(room)?.join(MEMBERS_FILE), &serde_json::to_vec_pretty(members).map_err(invalid)?)
    }

    fn delete(&self, room: &str) -> io::Result<()> {
        std::fs::remove_dir_all(self.dir(room)?)
    }
}

/// The operations in the log after `after_seq`. A last line cut short by a crash is dropped (it was never echoed,
/// because the echo waits for the write), and the file is trimmed to what is good.
fn read_ops(path: &Path, after_seq: u64) -> io::Result<Vec<SequencedOp>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let complete = text.rfind('\n').map_or(0, |end| end + 1);
    if complete < text.len() {
        std::fs::OpenOptions::new().write(true).open(path)?.set_len(complete as u64)?;
    }
    let mut ops = Vec::new();
    for line in text[..complete].lines().filter(|line| !line.is_empty()) {
        let op: SequencedOp = serde_json::from_str(line).map_err(|error| invalid(format!("{}: {error}", path.display())))?;
        if op.seq > after_seq {
            ops.push(op);
        }
    }
    Ok(ops)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fc_sync::room::Room;

    fn state_of(room: &Room) -> RoomState {
        RoomState {
            seq: room.seq(),
            next_replica: room.next_replica(),
            cursors: room.cursors().clone(),
            applied: room.applied().clone(),
            workspace: room.workspace().clone(),
        }
    }

    fn new_room() -> Room {
        let mut ws = Workspace::default();
        ws.add_project("Moodboard");
        Room::new(ws).unwrap()
    }

    #[test]
    fn room_ids_are_plain_file_names() {
        assert!(valid_room_id("a1B-_"));
        for bad in ["", "..", "a/b", "a.b", &"x".repeat(65), "é"] {
            assert!(!valid_room_id(bad), "{bad}");
        }
    }

    #[test]
    fn a_created_room_loads_back_and_ops_since_the_snapshot_are_replayed_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let store = FolderStore::open(dir.path()).unwrap();
        let mut room = new_room();
        let (op, person) = room.add_person("Ana", 1).unwrap();
        let members = [MemberRecord { person, replica: ReplicaId(1), name: "Ana".into(), role: Role::Owner, key: "k".into() }];
        store.create("r1", &state_of(&new_room()), &members).unwrap();
        assert!(store.create("r1", &state_of(&room), &members).is_err(), "the id is taken");
        store.append("r1", &op).unwrap();
        let loaded = store.load("r1").unwrap().unwrap();
        assert_eq!(loaded.ops, vec![op]);
        assert_eq!(loaded.members, members);
        assert_eq!(store.list().unwrap(), vec!["r1".to_owned()]);
        assert!(store.load("r2").unwrap().is_none());
    }

    #[test]
    fn a_snapshot_forgets_older_ops_and_a_torn_last_line_is_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let store = FolderStore::open(dir.path()).unwrap();
        let mut room = new_room();
        store.create("r1", &state_of(&room), &[]).unwrap();
        let (first, _) = room.add_person("Ana", 1).unwrap();
        store.append("r1", &first).unwrap();
        store.snapshot("r1", &state_of(&room), &room.workspace_for_disk()).unwrap();
        assert!(store.load("r1").unwrap().unwrap().ops.is_empty());
        let (second, _) = room.add_person("Ben", 2).unwrap();
        store.append("r1", &second).unwrap();
        let log = dir.path().join("rooms/r1/ops.jsonl");
        std::fs::OpenOptions::new().append(true).open(&log).unwrap().write_all(b"{\"seq\":3,\"repl").unwrap();
        let loaded = store.load("r1").unwrap().unwrap();
        assert_eq!(loaded.ops, vec![second]);
        assert!(std::fs::read_to_string(&log).unwrap().ends_with('\n'), "the log was trimmed to whole lines");
        assert!(dir.path().join("rooms/r1/workspace.json").is_file(), "the room is also a project folder");
    }

    #[test]
    fn a_log_that_a_crash_left_behind_a_newer_snapshot_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let store = FolderStore::open(dir.path()).unwrap();
        let mut room = new_room();
        store.create("r1", &state_of(&room), &[]).unwrap();
        let (op, _) = room.add_person("Ana", 1).unwrap();
        store.append("r1", &op).unwrap();
        // The snapshot was written but the log was not truncated yet.
        write_atomic(&dir.path().join("rooms/r1/state.json"), &serde_json::to_vec(&state_of(&room)).unwrap()).unwrap();
        assert!(store.load("r1").unwrap().unwrap().ops.is_empty());
    }
}
