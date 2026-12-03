//! Closing the window cleanly when the system asks the app to stop.
//!
//! SIGTERM (the system shutting down, `kill`, a service manager), SIGHUP (the terminal the app was started from
//! closed) and SIGINT (Ctrl+C there) used to end the process on the spot: no final save, and the live socket's
//! file stayed behind until the next start found it dead and replaced it.
//!
//! [`close_on_signal`] turns the first of them into a normal close of the window, which saves what is queued and
//! drops the socket (`on_exit`, then `Bound::drop`). If the window doesn't close within [`GRACE`] (it is
//! minimized and draws no frames, or stuck), or a second signal comes, the process removes the socket itself and
//! ends with the exit code a shell shows for a signal (128 plus its number).

use super::signals;
use super::unix::Claim;
use eframe::egui;
use std::sync::mpsc::Receiver;
use std::time::Duration;

/// How long the window gets to close on its own after the first signal.
// ponytail: 5 s is a guess at "a save and a close, with room"; the save is one write of the project.
#[cfg_attr(test, expect(dead_code, reason = "the tests must not take over the test process's own signals"))]
const GRACE: Duration = Duration::from_secs(5);

/// The signals that close the window.
#[cfg_attr(test, expect(dead_code, reason = "the tests must not take over the test process's own signals"))]
const CLOSING_SIGNALS: [libc::c_int; 3] = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP];

/// From now on, a closing signal closes the window of `ctx`, and `socket` is removed if the process has to end
/// without it. Starts one thread; a problem is logged and the app runs as before.
#[cfg_attr(test, expect(dead_code, reason = "the tests must not take over the test process's own signals"))]
pub(super) fn close_on_signal(ctx: egui::Context, socket: Claim) {
    let signals = match signals::install(&CLOSING_SIGNALS) {
        Ok(signals) => signals,
        Err(error) => {
            eprintln!("modde: SIGTERM won't close the window cleanly: {error}");
            return;
        }
    };
    let watcher = std::thread::Builder::new()
        .name("fc-shutdown".into())
        .spawn(move || watch(&signals, &ctx, &socket, GRACE, |code| std::process::exit(code)));
    if let Err(error) = watcher {
        eprintln!("modde: SIGTERM won't close the window cleanly: {error}");
    }
}

/// Waits for the first closing signal, asks the window to close, and after `grace` (or a second signal) takes the
/// socket away and calls `exit` with the code for that signal.
fn watch(
    signals: &Receiver<libc::c_int>,
    ctx: &egui::Context,
    socket: &Claim,
    grace: Duration,
    exit: impl FnOnce(i32),
) {
    let Ok(first) = signals.recv() else { return };
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    ctx.request_repaint();
    // The window closing on its own ends the process, and this thread with it. Only a window that stays open, or
    // a second signal, gets here.
    let _ = signals.recv_timeout(grace);
    socket.release();
    exit(128 + first);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;

    /// An empty folder for one test, removed when it ends.
    struct TempFolder(PathBuf);

    impl TempFolder {
        fn new(tag: &str) -> TempFolder {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("clock").subsec_nanos();
            let path = std::env::temp_dir().join(format!("fc-shutdown-{tag}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&path).expect("folder");
            TempFolder(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn claimed_socket(dir: &Path) -> Claim {
        let listener = fc_core::remote::bind_socket(dir).expect("bind");
        let claim = Claim::of(dir).expect("claim");
        // The listener's file stays after the listener is dropped, as it does when the process just ends.
        drop(listener);
        claim
    }

    #[test]
    fn the_first_signal_waits_for_the_window_then_the_socket_goes_and_the_code_says_which_signal() {
        let dir = TempFolder::new("first");
        let socket = claimed_socket(dir.path());
        assert!(fc_core::remote::socket_path(dir.path()).exists());
        let (sender, signals) = mpsc::channel();
        let (exited, exit_code) = mpsc::channel();
        sender.send(libc::SIGTERM).expect("signal");
        let ctx = egui::Context::default();
        watch(&signals, &ctx, &socket, Duration::from_millis(50), |code| exited.send(code).expect("exit"));
        assert_eq!(exit_code.try_recv(), Ok(128 + libc::SIGTERM));
        assert!(!fc_core::remote::socket_path(dir.path()).exists(), "the socket file is removed before the exit");
    }

    #[test]
    fn a_second_signal_does_not_wait_for_the_grace_period() {
        let dir = TempFolder::new("second");
        let socket = claimed_socket(dir.path());
        let (sender, signals) = mpsc::channel();
        sender.send(libc::SIGINT).expect("signal");
        sender.send(libc::SIGINT).expect("signal");
        let (exited, exit_code) = mpsc::channel();
        let started = std::time::Instant::now();
        let ctx = egui::Context::default();
        watch(&signals, &ctx, &socket, Duration::from_secs(60), |code| exited.send(code).expect("exit"));
        assert!(started.elapsed() < Duration::from_secs(5), "the second signal cut the grace period short");
        assert_eq!(exit_code.try_recv(), Ok(128 + libc::SIGINT));
    }

    #[test]
    fn nothing_happens_without_a_signal_and_the_watcher_ends_when_the_signals_stop() {
        let dir = TempFolder::new("none");
        let socket = claimed_socket(dir.path());
        let (sender, signals) = mpsc::channel::<libc::c_int>();
        drop(sender);
        let ctx = egui::Context::default();
        watch(&signals, &ctx, &socket, Duration::from_millis(10), |_| panic!("no signal came"));
        assert!(fc_core::remote::socket_path(dir.path()).exists(), "the socket stays");
    }

    #[test]
    fn a_socket_another_window_took_over_is_left_alone() {
        let dir = TempFolder::new("taken-over");
        let socket = claimed_socket(dir.path());
        // Another window starts and replaces the dead socket file with its own. The old file is moved aside, not
        // deleted, so its inode number can't be handed to the new file.
        let path = fc_core::remote::socket_path(dir.path());
        std::fs::rename(&path, dir.path().join("moved-aside")).expect("move aside");
        let others = fc_core::remote::bind_socket(dir.path()).expect("bind");
        socket.release();
        assert!(path.exists(), "not ours any more, so not removed");
        drop(others);
    }
}
