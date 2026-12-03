//! Second-launch link handover on Linux and macOS (DR2.3.5): `frankencanvas fc://board/3` started while a window
//! already has the project open hands its link to that window and exits.
//!
//! The running app owns a Unix socket, `<project>/.frankencanvas-link.sock`, mode 0600, which is not the agents'
//! live socket (`.frankencanvas.sock`): a user's click is not an agent request, so "Server for agents stopped" in
//! Settings must not block it. The protocol is one line each way:
//!
//! - the client writes the link and a line end, which [`fc_core::deep_link::read_handover`] reads with the strict
//!   grammar of the command line;
//! - the server answers `ok\n`, or `error: <reason>\n`, once the UI thread opened the link (or refused it).
//!
//! The listener is one thread with a budget: [`MAX_LINE_BYTES`] per line, [`READ_TIMEOUT`] for a client that
//! says nothing, and [`UI_TIMEOUT`] for the UI thread to answer, so a stuck client holds the thread for 2 s and a
//! stuck window for 10 s, and the connections behind it wait. The Windows twin is `local_pipe`.

use fc_core::board_info::LinkOpen;
use fc_core::deep_link::{MAX_LINK_BYTES, read_handover};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The handover socket inside the project folder.
pub const LINK_SOCKET_FILE: &str = ".frankencanvas-link.sock";
/// The longest line read: a link, its line end and one byte more, so an oversized line is told from a full one.
const MAX_LINE_BYTES: u64 = MAX_LINK_BYTES as u64 + 3;
/// How long a connected client may stay silent.
const READ_TIMEOUT: Duration = Duration::from_secs(2);
/// How long the UI thread has to open a link. A minimized or busy window answers late.
pub const UI_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a second launch waits for the answer: the UI's time and a little for the socket.
const CLIENT_TIMEOUT: Duration = Duration::from_secs(12);

/// The socket of the project in `root`.
pub fn socket_path(root: &Path) -> PathBuf {
    root.join(LINK_SOCKET_FILE)
}

/// What came of handing a link to the window that has the project open.
#[derive(Debug, PartialEq, Eq)]
pub enum Handover {
    /// The window opened the link; this process has nothing left to do.
    Delivered,
    /// The window answered that it could not open the link; the reason is for the person who clicked it.
    Refused(String),
    /// No window has this project open: start the app as usual.
    NoWindow,
}

/// Hands `link` to the window that has the project in `root` open.
///
/// A socket that nobody listens on (a crashed window left it) is [`Handover::NoWindow`]. Any other failure is an
/// error, since a window is there but did not take the link.
pub fn send(root: &Path, link: &LinkOpen) -> io::Result<Handover> {
    let stream = match UnixStream::connect(socket_path(root)) {
        Ok(stream) => stream,
        Err(error) if is_nobody_listening(&error) => return Ok(Handover::NoWindow),
        Err(error) => return Err(error),
    };
    stream.set_read_timeout(Some(CLIENT_TIMEOUT))?;
    stream.set_write_timeout(Some(READ_TIMEOUT))?;
    let mut writer = &stream;
    writer.write_all(link.url.as_bytes())?;
    writer.write_all(b"\n")?;
    let mut reply = String::new();
    BufReader::new(&stream).take(MAX_LINE_BYTES).read_line(&mut reply)?;
    match reply.trim_end() {
        "ok" => Ok(Handover::Delivered),
        refusal => match refusal.strip_prefix("error: ") {
            Some(reason) => Ok(Handover::Refused(reason.to_owned())),
            None => Err(io::Error::other("the open window sent a reply this version does not know")),
        },
    }
}

/// A missing socket file, a refused connection, or a path too long for a socket (the project is then never
/// reachable this way, so starting normally is all that is left).
fn is_nobody_listening(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused | io::ErrorKind::InvalidInput)
}

/// A link that came in, waiting for the UI thread.
pub struct Incoming {
    pub link: LinkOpen,
    reply: Sender<Result<(), String>>,
    /// After this the client was told "timed out", so the link is dropped unopened.
    deadline: Instant,
}

impl Incoming {
    /// Whether the client still waits for an answer.
    pub fn is_expired(&self) -> bool {
        Instant::now() >= self.deadline
    }

    /// Tells the second launch what became of its link.
    pub fn answer(self, result: Result<(), String>) {
        // A client that hung up only means nobody reads the answer.
        let _ = self.reply.send(result);
    }
}

/// The socket this window owns. Dropping it stops the listener and removes the file.
pub struct Listener {
    incoming: Receiver<Incoming>,
    path: PathBuf,
    /// (device, inode) of the socket this window created, so it never removes another window's.
    file: (u64, u64),
    stop: Arc<AtomicBool>,
}

impl Listener {
    /// The links that arrived since the last call, without waiting. `wake` was called when each came in.
    pub fn take(&self) -> Vec<Incoming> {
        self.incoming.try_iter().collect()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the listener thread so it sees `stop` and ends. It may already be gone.
        let _ = UnixStream::connect(&self.path);
        if std::fs::symlink_metadata(&self.path).is_ok_and(|meta| (meta.dev(), meta.ino()) == self.file) {
            // The file may have been removed by hand already; the next start replaces a stale one anyway.
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Starts listening for second launches of the project in `root`. `wake` asks the UI thread for a frame when a
/// link arrives (`ctx.request_repaint()`).
///
/// Fails, with a sentence for the status line, when another window already listens or the socket can't be made;
/// handover is then off in this window and a second launch starts normally.
pub fn listen(root: &Path, wake: impl Fn() + Send + 'static) -> Result<Listener, String> {
    let off = |reason: &dyn std::fmt::Display| format!("Opening links from other apps is off: {reason}");
    let path = socket_path(root);
    std::fs::create_dir_all(root).map_err(|error| off(&error))?;
    remove_stale_socket(&path).map_err(|reason| off(&reason))?;
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        // Another window bound it between the check and the bind.
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => return Err(off(&"another window has this project")),
        Err(error) => return Err(off(&error)),
    };
    let meta = std::fs::symlink_metadata(&path).map_err(|error| off(&error))?;
    let stop = Arc::new(AtomicBool::new(false));
    let (sender, incoming) = mpsc::channel();
    // From here on, dropping `bound` cleans up the file on every error path.
    let bound = Listener { incoming, path: path.clone(), file: (meta.dev(), meta.ino()), stop: stop.clone() };
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|error| off(&error))?;
    std::thread::Builder::new()
        .name("fc-link-handover".into())
        .spawn(move || accept_loop(&listener, &sender, &stop, &wake))
        .map_err(|error| off(&error))?;
    Ok(bound)
}

/// Clears the way for a new socket: a live one means another window owns the project, a dead one is a crash's.
fn remove_stale_socket(path: &Path) -> Result<(), String> {
    let Ok(meta) = std::fs::symlink_metadata(path) else { return Ok(()) };
    if !meta.file_type().is_socket() {
        return Err(format!("{} exists and is not a socket", path.display()));
    }
    if UnixStream::connect(path).is_ok() {
        return Err("another window has this project".to_owned());
    }
    std::fs::remove_file(path).map_err(|error| error.to_string())
}

fn accept_loop(listener: &UnixListener, sender: &Sender<Incoming>, stop: &AtomicBool, wake: &dyn Fn()) {
    for connection in listener.incoming() {
        if stop.load(Ordering::SeqCst) {
            return;
        }
        match connection {
            Ok(stream) => serve(stream, sender, wake),
            // E.g. out of file descriptors: back off instead of spinning.
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Reads one link from `stream`, waits for the UI thread to open it, and answers.
fn serve(stream: UnixStream, sender: &Sender<Incoming>, wake: &dyn Fn()) {
    let outcome = read_link(&stream).and_then(|link| ask_ui(link, sender, wake));
    let line = match outcome {
        Ok(()) => "ok\n".to_owned(),
        // One line each way: a reason never carries a line break.
        Err(reason) => format!("error: {}\n", reason.replace(['\n', '\r'], " ")),
    };
    // A client that hung up only means nobody reads the answer.
    let _ = (&stream).write_all(line.as_bytes());
}

fn read_link(stream: &UnixStream) -> Result<LinkOpen, String> {
    stream.set_read_timeout(Some(READ_TIMEOUT)).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    let mut reader = BufReader::new(stream).take(MAX_LINE_BYTES);
    reader.read_until(b'\n', &mut bytes).map_err(|error| format!("no link arrived: {error}"))?;
    // One link per connection: more text that already came in after the line is refused, not ignored.
    if !reader.get_ref().buffer().is_empty() {
        return Err("Expected exactly one Modde link".to_owned());
    }
    let line = String::from_utf8(bytes).map_err(|_| "the link is not text".to_owned())?;
    read_handover(&line)
}

fn ask_ui(link: LinkOpen, sender: &Sender<Incoming>, wake: &dyn Fn()) -> Result<(), String> {
    let (reply, answer) = mpsc::channel();
    let incoming = Incoming { link, reply, deadline: Instant::now() + UI_TIMEOUT };
    sender.send(incoming).map_err(|_| "the window is closing".to_owned())?;
    wake();
    match answer.recv_timeout(UI_TIMEOUT) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => Err("the window did not answer in time (is it minimized?)".to_owned()),
        Err(RecvTimeoutError::Disconnected) => Err("the window is closing".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    fn project(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
        let dir = std::env::temp_dir().join(format!("fc-link-{tag}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn link(url: &str) -> LinkOpen {
        LinkOpen { url: url.to_owned() }
    }

    /// Plays the UI thread: answers every incoming link with `result(link)` until `stop` is set.
    fn answer_all(listener: Listener, result: fn(&str) -> Result<(), String>) -> (Arc<AtomicBool>, std::thread::JoinHandle<Vec<String>>) {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let thread = std::thread::spawn(move || {
            let mut seen = Vec::new();
            while !flag.load(Ordering::SeqCst) {
                for incoming in listener.take() {
                    seen.push(incoming.link.url.clone());
                    let outcome = result(&incoming.link.url);
                    incoming.answer(outcome);
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            seen
        });
        (stop, thread)
    }

    #[test]
    fn a_second_launch_hands_its_link_to_the_window_and_gets_the_windows_answer() {
        let root = project("deliver");
        let wakes = Arc::new(AtomicUsize::new(0));
        let counted = wakes.clone();
        let listener = listen(&root, move || {
            counted.fetch_add(1, Ordering::SeqCst);
        })
        .unwrap();
        let (stop, window) = answer_all(listener, |url| {
            if url.contains("board/9") { Err("board 9 does not exist in this workspace".to_owned()) } else { Ok(()) }
        });
        assert_eq!(send(&root, &link("fc://item/3/7")).unwrap(), Handover::Delivered);
        assert_eq!(send(&root, &link("fc://search?q=fog")).unwrap(), Handover::Delivered);
        let refused = send(&root, &link("fc://board/9")).unwrap();
        assert_eq!(refused, Handover::Refused("board 9 does not exist in this workspace".to_owned()));
        stop.store(true, Ordering::SeqCst);
        let seen = window.join().unwrap();
        assert_eq!(seen, ["fc://item/3/7", "fc://search?q=fog", "fc://board/9"]);
        assert_eq!(wakes.load(Ordering::SeqCst), 3, "the UI thread is woken once per link");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn without_a_window_the_second_launch_starts_normally() {
        let root = project("nobody");
        assert_eq!(send(&root, &link("fc://board/3")).unwrap(), Handover::NoWindow);
        // A socket file a crashed window left behind answers nobody.
        drop(UnixListener::bind(socket_path(&root)).unwrap());
        assert_eq!(send(&root, &link("fc://board/3")).unwrap(), Handover::NoWindow);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn the_socket_is_private_to_the_user_and_removed_when_the_window_closes() {
        let root = project("private");
        let listener = listen(&root, || {}).unwrap();
        let mode = std::fs::metadata(socket_path(&root)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        drop(listener);
        assert!(!socket_path(&root).exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_second_window_does_not_take_the_socket_and_a_crashed_ones_is_replaced() {
        let root = project("owner");
        let first = listen(&root, || {}).unwrap();
        let error = listen(&root, || {}).err().unwrap();
        assert!(error.contains("another window"), "{error}");
        assert!(socket_path(&root).exists(), "the owner's socket stays");
        drop(first);
        drop(UnixListener::bind(socket_path(&root)).unwrap());
        let replaced = listen(&root, || {});
        assert!(replaced.is_ok(), "a socket nobody listens on is stale");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_file_that_is_not_a_socket_is_never_removed() {
        let root = project("file");
        std::fs::write(socket_path(&root), "mine").unwrap();
        assert!(listen(&root, || {}).is_err());
        assert_eq!(std::fs::read_to_string(socket_path(&root)).unwrap(), "mine");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn anything_that_is_not_one_link_is_answered_with_an_error_and_never_reaches_the_window() {
        let root = project("hostile");
        let listener = listen(&root, || {}).unwrap();
        let oversized = vec![b'a'; MAX_LINE_BYTES as usize + 100];
        let lines: [&[u8]; 6] = [b"/tmp/other-project\n", b"fc://x\n", b"\xff\xfe\n", b"\n", b"fc://board/1\nfc://board/2\n", &oversized];
        for line in lines {
            let mut stream = UnixStream::connect(socket_path(&root)).unwrap();
            // The server may answer and close before an oversized line is written out.
            let _ = stream.write_all(line);
            let mut reply = String::new();
            let _ = BufReader::new(&stream).read_line(&mut reply);
            assert!(reply.starts_with("error: "), "{:?} gave {reply:?}", String::from_utf8_lossy(&line[..line.len().min(30)]));
        }
        assert!(listener.take().is_empty(), "nothing reached the UI thread");
        drop(listener);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_client_that_says_nothing_does_not_hold_the_listener_longer_than_the_read_timeout() {
        let root = project("silent");
        let listener = listen(&root, || {}).unwrap();
        let silent = UnixStream::connect(socket_path(&root)).unwrap();
        let started = Instant::now();
        let (stop, window) = answer_all(listener, |_| Ok(()));
        assert_eq!(send(&root, &link("fc://board/3")).unwrap(), Handover::Delivered);
        assert!(started.elapsed() < READ_TIMEOUT + Duration::from_secs(2), "{:?}", started.elapsed());
        drop(silent);
        stop.store(true, Ordering::SeqCst);
        window.join().unwrap();
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_window_that_closes_without_answering_is_reported_to_the_second_launch_and_not_waited_for() {
        // The window closing drops the waiting link; the second launch hears so at once, not after the 10 s timeout.
        let (sender, incoming) = mpsc::channel();
        let outcome = std::thread::spawn(move || ask_ui(link("fc://board/3"), &sender, &|| {}));
        let queued = incoming.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(!queued.is_expired());
        drop(queued); // the window closed without answering
        assert_eq!(outcome.join().unwrap(), Err("the window is closing".to_owned()));
    }
}
