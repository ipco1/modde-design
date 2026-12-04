//! The files of a room travel by content hash, never by path (collab-server.md §8).
//!
//! - **Upload before the change that names it:** a change that names a file the server may not have waits in the
//!   queue ([`Assets::ready_to_send`]) until the file is up. The server refuses a change that names an unknown file.
//! - **Download in the background:** a file an operation or a snapshot names and this device lacks is fetched, and
//!   the card shows its skeleton until it lands. One transfer at a time.
//! - A downloaded file is hashed while it streams in and kept only if it is the file its name says. Nothing a
//!   server says is used as a path: names go through `fc_core::assets::asset_path`.
//!
//! The name of a file is its asset id (`<32 hex digits>[.ext]`), which is also its place in `assets/` and in
//! `PUT` and `GET /rooms/<room>/assets/<id>`; both ends check the hash it carries.

use super::shared::{Shared, lock};
use fc_core::command::Command;
use fc_core::workspace::Workspace;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long a failed transfer waits before it is tried again.
const RETRY_AFTER: Duration = Duration::from_secs(3);

/// What the engine asks of the file side. Tests use [`NoAssets`].
pub trait Assets: Send + Sync {
    /// Whether every file `command` names is on the server. Starts the uploads of the ones that aren't.
    fn ready_to_send(&self, command: &Command) -> bool;
    /// Files named by operations or a snapshot, so the server has them: downloads the ones this device lacks, and
    /// never uploads any of them.
    fn want(&self, ids: BTreeSet<String>);
    /// Transfers not finished yet.
    fn waiting(&self) -> usize;
}

/// Files that are always ready: for tests that have none.
#[cfg(test)]
pub struct NoAssets;

#[cfg(test)]
impl Assets for NoAssets {
    fn ready_to_send(&self, _: &Command) -> bool {
        true
    }
    fn want(&self, _: BTreeSet<String>) {}
    fn waiting(&self) -> usize {
        0
    }
}

/// `<32 hex digits>` or `<32 hex digits>.<extension>`: the ids `fc_core::assets` writes.
pub fn looks_like_asset_id(text: &str) -> bool {
    let (stem, ext) = text.split_once('.').map_or((text, ""), |(stem, ext)| (stem, ext));
    stem.len() == 32
        && stem.bytes().all(|byte| byte.is_ascii_hexdigit())
        && ext.len() <= 16
        && ext.bytes().all(|byte| byte.is_ascii_alphanumeric())
        && (text.len() == 32 || !ext.is_empty())
}

fn collect(value: &serde_json::Value, found: &mut BTreeSet<String>) {
    match value {
        serde_json::Value::String(text) if looks_like_asset_id(text) => {
            found.insert(text.clone());
        }
        serde_json::Value::Array(list) => list.iter().for_each(|child| collect(child, found)),
        serde_json::Value::Object(fields) => fields.values().for_each(|child| collect(child, found)),
        _ => {}
    }
}

/// Every file a Command names. Any string that looks like an asset id counts, so a kind added later is covered.
pub fn ids_in_command(command: &Command) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    if let Ok(value) = serde_json::to_value(command) {
        collect(&value, &mut found);
    }
    found
}

/// Every file a workspace names.
pub fn ids_in_workspace(ws: &Workspace) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    if let Ok(value) = serde_json::to_value(ws) {
        collect(&value, &mut found);
    }
    found
}

/// Where the files of a room are, and the key to them.
#[derive(Clone, Debug)]
pub struct Endpoint {
    /// `http(s)://host[:port]`.
    pub server: String,
    pub room: String,
    /// The member token.
    pub token: String,
}

impl Endpoint {
    pub fn asset_url(&self, id: &str) -> String {
        format!("{}/rooms/{}/assets/{id}", self.server.trim_end_matches('/'), self.room)
    }
}

pub fn http_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build()
        .into()
}

/// Uploads the file `id` of `dir` (`PUT`). The file streams from disk.
pub fn upload(agent: &ureq::Agent, endpoint: &Endpoint, dir: &std::path::Path, id: &str) -> Result<(), String> {
    let path = fc_core::assets::asset_path(dir, id);
    let mut file = std::fs::File::open(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let length = file.metadata().map_err(|error| error.to_string())?.len();
    agent
        .put(endpoint.asset_url(id))
        .header("Authorization", format!("Bearer {}", endpoint.token))
        .header("Content-Length", length.to_string())
        .send(ureq::SendBody::from_reader(&mut file))
        .map(|_| ())
        .map_err(|error| format!("upload of {id}: {error}"))
}

/// Downloads the file `id` into `dir` (`GET`), keeping it only if its hash is the one its name carries.
pub fn download(agent: &ureq::Agent, endpoint: &Endpoint, dir: &std::path::Path, id: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let target = fc_core::assets::asset_path(dir, id);
    let part = dir.join(format!(".{id}.part"));
    let mut response = agent
        .get(endpoint.asset_url(id))
        .header("Authorization", format!("Bearer {}", endpoint.token))
        .call()
        .map_err(|error| format!("download of {id}: {error}"))?;
    let result = (|| {
        let mut file = std::fs::File::create(&part).map_err(|error| error.to_string())?;
        let mut hasher = blake3::Hasher::new();
        let mut reader = response.body_mut().as_reader();
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let read = reader.read(&mut buffer).map_err(|error| error.to_string())?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            file.write_all(&buffer[..read]).map_err(|error| error.to_string())?;
        }
        file.sync_all().map_err(|error| error.to_string())?;
        let hex = hasher.finalize().to_hex();
        if !id.starts_with(&hex.as_str()[..32]) {
            return Err(format!("{id} came with the wrong content"));
        }
        std::fs::rename(&part, &target).map_err(|error| error.to_string())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

enum Job {
    Up(String),
    Down(String),
}

#[derive(Default)]
struct State {
    /// Files known to be on the server.
    on_server: HashSet<String>,
    /// Files queued or in flight.
    queued: HashSet<String>,
    retry_at: HashMap<String, Instant>,
}

/// The real [`Assets`]: one thread that transfers one file at a time.
pub struct AssetSync {
    jobs: Sender<Job>,
    state: Arc<Mutex<State>>,
    dir: PathBuf,
}

impl AssetSync {
    pub fn start(endpoint: Endpoint, dir: PathBuf, shared: Arc<Shared>) -> Arc<AssetSync> {
        let (jobs, inbox) = channel();
        let state = Arc::new(Mutex::new(State::default()));
        let sync = Arc::new(AssetSync { jobs, state: state.clone(), dir: dir.clone() });
        std::thread::Builder::new()
            .name("modde-assets".into())
            .spawn(move || transfers(&endpoint, &dir, &inbox, &state, &shared))
            .map_err(|error| eprintln!("modde: could not start the file transfers: {error}"))
            .ok();
        sync
    }

    fn is_due(state: &State, id: &str, now: Instant) -> bool {
        !state.queued.contains(id) && state.retry_at.get(id).is_none_or(|at| *at <= now)
    }
}

impl Assets for AssetSync {
    fn ready_to_send(&self, command: &Command) -> bool {
        let ids = ids_in_command(command);
        if ids.is_empty() {
            return true;
        }
        let now = Instant::now();
        let mut state = lock(&self.state);
        let mut ready = true;
        for id in ids {
            if state.on_server.contains(&id) || !fc_core::assets::asset_path(&self.dir, &id).is_file() {
                // On the server already, or not ours to upload (it came from the room).
                continue;
            }
            ready = false;
            if Self::is_due(&state, &id, now) {
                state.queued.insert(id.clone());
                let _ = self.jobs.send(Job::Up(id));
            }
        }
        ready
    }

    fn want(&self, ids: BTreeSet<String>) {
        let now = Instant::now();
        let mut state = lock(&self.state);
        state.on_server.extend(ids.iter().cloned());
        for id in ids {
            if fc_core::assets::asset_path(&self.dir, &id).is_file() {
                continue;
            }
            if Self::is_due(&state, &id, now) {
                state.queued.insert(id.clone());
                let _ = self.jobs.send(Job::Down(id));
            }
        }
    }

    fn waiting(&self) -> usize {
        lock(&self.state).queued.len()
    }
}

fn transfers(endpoint: &Endpoint, dir: &std::path::Path, inbox: &Receiver<Job>, state: &Mutex<State>, shared: &Shared) {
    let agent = http_agent();
    while let Ok(job) = inbox.recv() {
        if shared.is_stopped() {
            return;
        }
        let (id, result) = match job {
            Job::Up(id) => {
                let result = upload(&agent, endpoint, dir, &id);
                (id, result)
            }
            Job::Down(id) => {
                let result = download(&agent, endpoint, dir, &id);
                (id, result)
            }
        };
        let mut state = lock(state);
        state.queued.remove(&id);
        match result {
            Ok(()) => {
                state.on_server.insert(id);
                shared.files_revision.fetch_add(1, std::sync::atomic::Ordering::Release);
            }
            Err(error) => {
                eprintln!("modde: {error}");
                state.retry_at.insert(id, Instant::now() + RETRY_AFTER);
            }
        }
        drop(state);
        shared.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_content_hash_names_count_as_files() {
        let stem = "0123456789abcdef0123456789ABCDEF";
        assert!(looks_like_asset_id(stem));
        assert!(looks_like_asset_id(&format!("{stem}.png")));
        for text in ["", "short.png", &format!("{stem}."), &format!("{stem}.p/g"), &format!("{stem}x"), "../../etc/passwd"] {
            assert!(!looks_like_asset_id(text), "{text:?}");
        }
    }

    #[test]
    fn a_command_names_the_files_inside_it() {
        let id = "0123456789abcdef0123456789abcdef.pdf";
        let rename = |name: &str| Command::BoardRename(fc_core::command::BoardRename { board: 1, name: name.into() });
        assert_eq!(ids_in_command(&rename(id)).into_iter().collect::<Vec<_>>(), vec![id.to_owned()]);
        assert!(ids_in_command(&rename("Act II")).is_empty());
    }

    #[test]
    fn upload_and_download_urls_name_the_room_and_the_file() {
        let endpoint = Endpoint { server: "http://127.0.0.1:9/".into(), room: "r1".into(), token: "t".into() };
        assert_eq!(endpoint.asset_url("abc.png"), "http://127.0.0.1:9/rooms/r1/assets/abc.png");
    }
}
