//! One running app per project folder, and handing a second launch's link to it (DR2.3.5).
//!
//! Two processes on one project would overwrite each other's saves, and the operating system starts a new process
//! for every `fc://` link the user clicks. So the first app holds an exclusive lock on `<project>/.frankencanvas.lock`
//! for as long as it runs. A launch that can't take the lock is a second one: it drops its link in the first app's
//! inbox and exits, and the first app opens it, in its own window. If the first app doesn't take the file within
//! [`HANDOVER_WAIT`] (it hangs, or it is stopped in a debugger), the launch takes its file back and says so instead
//! of exiting as if the link had arrived.
//!
//! The inbox is the folder `<project>/.frankencanvas.links/`. A launch writes one file there (`<id>.link`, written
//! under another name first and renamed, so a half-written file is never read); a thread of the running app looks
//! at the folder every [`POLL_INTERVAL`], reads each file, deletes it and sends what it said to the UI thread. This
//! works the same on Windows, Linux and macOS (no socket or named pipe), and costs the idle app one `read_dir` every
//! 400 ms on a thread that never touches the UI.
//!
//! What arrives is hostile like any outside input: a file is read up to [`MAX_FILE_BYTES`], parsed by
//! `fc_core::deep_link` into a typed link, and at most [`MAX_PER_POLL`] files are taken per look; the rest are
//! deleted unread. A link can only open things in the app.

use eframe::egui;
use fc_core::deep_link::{DeepLink, MAX_LINK_BYTES};
use std::fs::{self, File, TryLockError};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

/// Held for as long as the app runs.
const LOCK_FILE: &str = ".frankencanvas.lock";
const INBOX_DIR: &str = ".frankencanvas.links";
const LINK_EXTENSION: &str = "link";
/// What a launch without a link leaves: it only asks the running app to come to the front.
const FOCUS_REQUEST: &str = "focus";
/// How often the running app looks at its inbox.
const POLL_INTERVAL: Duration = Duration::from_millis(400);
/// Files read per look; a flood of launches can't keep the thread busy.
const MAX_PER_POLL: usize = 16;
/// How long a second launch waits for the first app to take its file. The app looks every [`POLL_INTERVAL`], so a
/// healthy one answers in under half a second; 3 s leaves room for a busy frame.
const HANDOVER_WAIT: Duration = Duration::from_secs(3);
/// How often the second launch looks whether its file was taken.
const WAIT_STEP: Duration = Duration::from_millis(50);
/// A link file is a link and a newline; anything longer is not one.
const MAX_FILE_BYTES: u64 = MAX_LINK_BYTES as u64 + 16;

/// What a launch found out about the project folder.
pub enum Launch {
    /// This process is the app for the folder; keep the guard alive until the app exits.
    First(Guard),
    /// Another app has the folder open and has been told. Exit.
    HandedOver,
    /// Another app holds the folder but did not read the message in time. Tell the user, then exit.
    NotResponding,
}

/// The lock on the project folder, released when the process ends.
pub struct Guard {
    // Dropping the file releases the lock; nothing reads it.
    _lock: Option<File>,
}

/// What the running app reads from its inbox.
#[derive(Clone, Debug, PartialEq)]
pub enum Handoff {
    Link(DeepLink),
    /// A launch without a link: bring the window to the front.
    Focus,
}

/// Takes the folder's lock, or hands `link` to the app that has it. A folder that can't hold a lock (read-only, a
/// network share without locking) gives a guard without one: the app starts as it always did.
pub fn start(root: &Path, link: Option<&DeepLink>) -> Launch {
    start_waiting(root, link, HANDOVER_WAIT)
}

/// [`start`] with the time it waits for the first app to take the message.
fn start_waiting(root: &Path, link: Option<&DeepLink>, wait: Duration) -> Launch {
    if fs::create_dir_all(root).is_err() {
        return Launch::First(Guard { _lock: None });
    }
    let Ok(file) = File::options().create(true).truncate(false).write(true).open(root.join(LOCK_FILE)) else {
        return Launch::First(Guard { _lock: None });
    };
    match file.try_lock() {
        Ok(()) => {
            clear_inbox(root);
            Launch::First(Guard { _lock: Some(file) })
        }
        Err(TryLockError::WouldBlock) => match hand_over(root, link) {
            Ok(message) => wait_until_taken(&message, wait),
            // The folder can't take a file, so the running app can't be told: start normally rather than do nothing.
            Err(_) => Launch::First(Guard { _lock: None }),
        },
        Err(TryLockError::Error(_)) => Launch::First(Guard { _lock: None }),
    }
}

impl Guard {
    /// Whether this app holds the folder's lock, so a later launch can hand it a link.
    pub fn holds_lock(&self) -> bool {
        self._lock.is_some()
    }
}

/// Starts the thread that watches `root`'s inbox. The UI thread drains the returned receiver once per frame; the
/// thread asks for a repaint when something arrives, so an idle app still wakes for a link. Call it only when
/// [`Guard::holds_lock`], since only then do later launches hand anything over.
pub fn watch_inbox(root: &Path, ctx: &egui::Context) -> Option<Receiver<Handoff>> {
    let (sender, receiver) = channel();
    let dir = inbox_dir(root);
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new().name("fc-link-inbox".into()).spawn(move || watch(&dir, &sender, &ctx));
    spawned.ok().map(|_| receiver)
}

/// Waits until the running app has read and deleted `message`. If it is still there after `wait`, the message is
/// taken back so a hung app doesn't open an old link whenever it wakes up.
fn wait_until_taken(message: &Path, wait: Duration) -> Launch {
    let mut waited = Duration::ZERO;
    while message.exists() {
        if waited >= wait {
            // If the file can't be removed the app reads it late; the user is told either way.
            let _ = fs::remove_file(message);
            return Launch::NotResponding;
        }
        std::thread::sleep(WAIT_STEP);
        waited += WAIT_STEP;
    }
    Launch::HandedOver
}

/// Writes the launch's link (or a focus request) into the running app's inbox and returns the file's path.
fn hand_over(root: &Path, link: Option<&DeepLink>) -> std::io::Result<PathBuf> {
    let dir = inbox_dir(root);
    fs::create_dir_all(&dir)?;
    let text = link.map_or_else(|| FOCUS_REQUEST.to_owned(), DeepLink::to_link);
    let name = format!("{}-{}", std::process::id(), nanos_since_epoch());
    let temporary = dir.join(format!("{name}.tmp"));
    fs::write(&temporary, format!("{text}\n"))?;
    let message = dir.join(format!("{name}.{LINK_EXTENSION}"));
    fs::rename(&temporary, &message)?;
    Ok(message)
}

fn inbox_dir(root: &Path) -> PathBuf {
    root.join(INBOX_DIR)
}

/// A name that differs between launches that start in the same millisecond.
fn nanos_since_epoch() -> u128 {
    // A clock before 1970 gives 0, and the process id still tells launches apart.
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_nanos())
}

/// What an earlier run left unread is stale: the user clicked it long ago.
fn clear_inbox(root: &Path) {
    let Ok(entries) = fs::read_dir(inbox_dir(root)) else { return };
    for entry in entries.flatten() {
        // A file that can't be removed is read and removed by the first look instead.
        let _ = fs::remove_file(entry.path());
    }
}

fn watch(dir: &Path, sender: &Sender<Handoff>, ctx: &egui::Context) {
    loop {
        std::thread::sleep(POLL_INTERVAL);
        let handoffs = take_inbox(dir);
        if handoffs.is_empty() {
            continue;
        }
        for handoff in handoffs {
            if sender.send(handoff).is_err() {
                return; // the app closed
            }
        }
        ctx.request_repaint();
    }
}

/// Reads and deletes the inbox's files, oldest names first, up to [`MAX_PER_POLL`]. Files that aren't links are
/// deleted too.
fn take_inbox(dir: &Path) -> Vec<Handoff> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == LINK_EXTENSION))
        .collect();
    files.sort();
    let mut handoffs = Vec::new();
    for (index, path) in files.iter().enumerate() {
        if index < MAX_PER_POLL {
            handoffs.extend(read_handoff(path));
        }
        // A file that can't be removed would be read again; the next look tries once more.
        let _ = fs::remove_file(path);
    }
    handoffs
}

fn read_handoff(path: &Path) -> Option<Handoff> {
    let mut text = String::new();
    File::open(path).ok()?.take(MAX_FILE_BYTES).read_to_string(&mut text).ok()?;
    parse_handoff(&text)
}

fn parse_handoff(text: &str) -> Option<Handoff> {
    let line = text.lines().next()?.trim();
    if line == FOCUS_REQUEST {
        return Some(Handoff::Focus);
    }
    DeepLink::parse(line).map(Handoff::Link)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fc-instance-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// Stands in for the running app: reads the inbox the way its thread does, until something arrives.
    fn answer_like_the_app(dir: &Path) -> std::thread::JoinHandle<Vec<Handoff>> {
        let inbox = inbox_dir(dir);
        std::thread::spawn(move || {
            for _ in 0..200 {
                let received = take_inbox(&inbox);
                if !received.is_empty() {
                    return received;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            Vec::new()
        })
    }

    #[test]
    fn the_second_launch_hands_its_link_to_the_first_and_the_first_reads_it_once() {
        let dir = folder("handoff");
        let Launch::First(first) = start(&dir, None) else { panic!("the first launch holds the folder") };
        let link = DeepLink::Page { board: Some(4), item: 9 };
        let app = answer_like_the_app(&dir);
        assert!(matches!(start(&dir, Some(&link)), Launch::HandedOver));
        assert_eq!(app.join().unwrap(), vec![Handoff::Link(link)]);
        assert!(take_inbox(&inbox_dir(&dir)).is_empty(), "the file was deleted when it was read");
        drop(first);
        assert!(matches!(start(&dir, None), Launch::First(_)), "closing the app frees the folder");
    }

    #[test]
    fn a_launch_without_a_link_asks_the_first_app_to_come_to_the_front() {
        let dir = folder("focus");
        let Launch::First(_first) = start(&dir, None) else { panic!("the first launch holds the folder") };
        let app = answer_like_the_app(&dir);
        assert!(matches!(start(&dir, None), Launch::HandedOver));
        assert_eq!(app.join().unwrap(), vec![Handoff::Focus]);
    }

    #[test]
    fn a_first_app_that_never_reads_its_inbox_is_reported_and_the_message_is_taken_back() {
        let dir = folder("hung");
        let Launch::First(_first) = start(&dir, None) else { panic!("the first launch holds the folder") };
        let link = DeepLink::Board { board: 3 };
        let launch = start_waiting(&dir, Some(&link), Duration::from_millis(200));
        assert!(matches!(launch, Launch::NotResponding));
        assert!(take_inbox(&inbox_dir(&dir)).is_empty(), "a hung app must not open the link when it wakes up");
    }

    #[test]
    fn a_link_left_by_a_run_that_crashed_is_dropped_when_the_next_app_starts() {
        let dir = folder("stale");
        let inbox = inbox_dir(&dir);
        fs::create_dir_all(&inbox).unwrap();
        fs::write(inbox.join("1-1.link"), "fc://board/3\n").unwrap();
        let Launch::First(_first) = start(&dir, None) else { panic!("nobody else holds the folder") };
        assert!(take_inbox(&inbox).is_empty());
    }

    #[test]
    fn hostile_files_in_the_inbox_are_dropped_without_a_panic() {
        let dir = folder("hostile");
        let inbox = inbox_dir(&dir);
        fs::create_dir_all(&inbox).unwrap();
        fs::write(inbox.join("a.link"), "https://example.com\n").unwrap();
        fs::write(inbox.join("b.link"), vec![0xff, 0xfe, 0x00, 0x41]).unwrap();
        fs::write(inbox.join("c.link"), "x".repeat(100_000)).unwrap();
        fs::write(inbox.join("d.link"), "").unwrap();
        fs::write(inbox.join("e.link"), "fc://board/5\nfc://board/6\n").unwrap();
        fs::write(inbox.join("not-a-link.txt"), "fc://board/7").unwrap();
        assert_eq!(take_inbox(&inbox), vec![Handoff::Link(DeepLink::Board { board: 5 })], "only the first line counts");
        assert!(inbox.join("not-a-link.txt").exists(), "files of another kind are left alone");
    }

    #[test]
    fn a_flood_of_launches_is_read_in_small_steps_and_the_rest_dropped() {
        let dir = folder("flood");
        let inbox = inbox_dir(&dir);
        fs::create_dir_all(&inbox).unwrap();
        for index in 0..(MAX_PER_POLL + 10) {
            fs::write(inbox.join(format!("{index:03}.link")), format!("fc://board/{index}\n")).unwrap();
        }
        assert_eq!(take_inbox(&inbox).len(), MAX_PER_POLL);
        assert!(take_inbox(&inbox).is_empty(), "the extra files were deleted unread");
    }

    #[test]
    fn a_folder_that_cannot_be_created_does_not_stop_the_app_from_starting() {
        let file = std::env::temp_dir().join(format!("fc-instance-notadir-{}", std::process::id()));
        fs::write(&file, "a file, not a folder").unwrap();
        assert!(matches!(start(&file.join("project"), None), Launch::First(_)));
    }
}
