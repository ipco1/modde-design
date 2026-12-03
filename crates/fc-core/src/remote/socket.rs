//! Opening the live socket of a project, however deep its folder is.
//!
//! The socket file is `<project>/.frankencanvas.sock`. A Unix socket address holds about a hundred bytes (107 on
//! Linux, 103 on macOS), and a project in a deep folder passes that: the file system takes the path, but `bind` and
//! `connect` refuse it. `bind_socket` and `connect_socket` are the one way in for the app and `fc-mcp`, so both
//! reach the same file whatever the length of the path:
//!
//! - A path that fits is used as it is.
//! - On Linux a longer one goes through the project folder opened as a file descriptor: the address becomes
//!   `/proc/self/fd/<n>/.frankencanvas.sock`, short and resolved by the kernel to the same file. It depends on
//!   nothing but the project path (not on the environment or a temporary folder), so the app and an agent
//!   launched with a bare environment still agree.
//! - Elsewhere it is an error that says how long the path may be. ponytail: macOS has no such address, and a
//!   shared temporary folder would let another user stand in for the app; ask for a shorter project folder until a
//!   per-user location is chosen.

use super::socket_path;
use std::io;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::path::Path;

/// Binds the project's live socket (the app).
pub fn bind_socket(root: &Path) -> io::Result<UnixListener> {
    with_address(root, |address| UnixListener::bind(address))
}

/// Connects to the project's live socket (`fc-mcp`, and the app checking whether another window owns it).
pub fn connect_socket(root: &Path) -> io::Result<UnixStream> {
    with_address(root, |address| UnixStream::connect(address))
}

/// Runs `open` with an address of the project's socket that a Unix socket accepts.
fn with_address<T>(root: &Path, open: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    let file = socket_path(root);
    if SocketAddr::from_pathname(&file).is_ok() {
        return open(&file);
    }
    through_directory(root, open)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
fn through_directory<T>(root: &Path, open: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    use std::os::fd::AsRawFd;
    // The directory stays open until `open` returns: the address is only good while the descriptor is.
    let directory = std::fs::File::open(root)?;
    let address = Path::new("/proc/self/fd").join(directory.as_raw_fd().to_string()).join(super::SOCKET_FILE);
    open(&address)
}

#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn through_directory<T>(root: &Path, _open: impl FnOnce(&Path) -> io::Result<T>) -> io::Result<T> {
    let message = format!(
        "the project folder's path is too long for a Unix socket ({} bytes); keep it under about 100 bytes",
        socket_path(root).as_os_str().len()
    );
    Err(io::Error::new(io::ErrorKind::InvalidInput, message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    /// A project folder whose socket path is longer than any Unix socket address.
    fn deep_project(parent: &Path) -> std::path::PathBuf {
        let mut root = parent.to_path_buf();
        while socket_path(&root).as_os_str().len() <= 140 {
            root.push("a-folder-name-with-twenty-chars");
        }
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    /// Serves one line on `listener` and hands it back through the thread's result.
    fn echo_once(listener: UnixListener) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            BufReader::new(&stream).read_line(&mut line).unwrap();
            stream.write_all(b"pong\n").unwrap();
            line
        })
    }

    fn ping(root: &Path) -> io::Result<String> {
        let mut stream = connect_socket(root)?;
        stream.write_all(b"ping\n")?;
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer)?;
        Ok(answer)
    }

    #[test]
    fn a_project_path_that_fits_is_bound_and_connected_where_socket_path_says() {
        let dir = tempfile::tempdir().unwrap();
        let listener = bind_socket(dir.path()).unwrap();
        assert!(socket_path(dir.path()).exists());
        let server = echo_once(listener);
        assert_eq!(ping(dir.path()).unwrap(), "pong\n");
        assert_eq!(server.join().unwrap(), "ping\n");
    }

    #[test]
    fn connecting_where_nothing_listens_is_not_found_or_refused_so_the_agent_goes_offline() {
        let dir = tempfile::tempdir().unwrap();
        let error = connect_socket(dir.path()).unwrap_err();
        assert!(matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused), "{error}");
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn a_project_path_over_the_socket_limit_binds_and_connects_through_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = deep_project(dir.path());
        assert!(SocketAddr::from_pathname(socket_path(&root)).is_err(), "the path is too long for an address");
        let listener = bind_socket(&root).unwrap();
        assert!(socket_path(&root).exists(), "the socket file is where `socket_path` says, in the project folder");
        let server = echo_once(listener);
        assert_eq!(ping(&root).unwrap(), "pong\n");
        assert_eq!(server.join().unwrap(), "ping\n");
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn a_deep_project_with_no_app_is_not_found_and_a_missing_folder_is_not_found_too() {
        let dir = tempfile::tempdir().unwrap();
        let root = deep_project(dir.path());
        assert_eq!(connect_socket(&root).unwrap_err().kind(), io::ErrorKind::NotFound);
        let gone = root.join("never-made");
        assert_eq!(connect_socket(&gone).unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    #[test]
    fn a_project_path_over_the_socket_limit_is_an_error_that_names_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let root = deep_project(dir.path());
        let error = bind_socket(&root).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("too long for a Unix socket"), "{error}");
    }
}
