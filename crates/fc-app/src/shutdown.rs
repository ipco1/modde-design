//! Closing the window when the system asks the app to stop (SIGTERM, SIGINT and SIGHUP on Unix).
//!
//! Closing the window saves the last changes: `FrankApp::on_exit` closes the open transaction, queues the newest
//! snapshot, the operation record and the view state, and waits for the save thread. A signal used to end the
//! process before any of that, so the last second of work and an agent's open turn were lost. Now a signal asks the
//! window to close, the same way Quit does, and the normal close path runs (it also drops the live socket).
//!
//! A signal handler may do almost nothing: it can't take a lock or allocate. `on_signal` only writes the signal's
//! number to a pipe, and a thread reads the pipe and sends `ViewportCommand::Close`. The handler is installed with
//! `SA_RESETHAND`, so a second signal of the same kind ends the process as it always did. A window that never closes
//! (its thread is stuck) can't ignore the system for good either: after `GRACE`, or at a different second signal,
//! the thread ends the process itself. The project, the view state and the other small files are written as a
//! temporary file and a rename, and the operation record only appends whole lines, so ending the process in the
//! middle of a save leaves the last whole version.
//!
//! Windows has no signal for a closing GUI program: `taskkill` without `/F` sends the window a close request, which
//! already goes through `on_exit`.

use eframe::egui;
#[cfg(unix)]
use std::time::Duration;

/// How long the window gets to save and close after the first signal before the process ends anyway. A heavy
/// project (tens of MB of JSON) writes in about a second.
#[cfg(unix)]
const GRACE: Duration = Duration::from_secs(10);

/// Starts listening for the signals that mean "stop". Call it once, with the window's context, before the window
/// opens. A signal that arrives before that ends the process as usual.
pub fn watch(ctx: egui::Context) {
    #[cfg(unix)]
    unix::watch(ctx, &unix::STOP_SIGNALS, GRACE, |exit_code| std::process::exit(exit_code));
    #[cfg(not(unix))]
    drop(ctx);
}

#[cfg(unix)]
mod unix {
    use super::egui;
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::time::Duration;

    /// The signals that mean "stop": terminate, interrupt (Ctrl+C in a terminal) and hang up (terminal closed).
    pub const STOP_SIGNALS: [libc::c_int; 3] = [libc::SIGTERM, libc::SIGINT, libc::SIGHUP];
    /// Added to a signal's number for the exit code of a process that ended because of it (the shell's convention).
    const EXIT_CODE_BASE: i32 = 128;

    /// The pipe's write end, for the signal handler. -1 until the pipe exists.
    static PIPE_WRITE_FD: AtomicI32 = AtomicI32::new(-1);

    /// Installs the handlers and starts the thread that closes the window. `end_process` runs with the exit code
    /// when the window doesn't close in `grace` (the tests pass a function that doesn't end the test run).
    pub fn watch(
        ctx: egui::Context,
        signals: &[libc::c_int],
        grace: Duration,
        end_process: impl FnOnce(i32) + Send + 'static,
    ) {
        let Some(pipe_read) = make_pipe() else { return };
        for signal in signals {
            install_handler(*signal);
        }
        let spawned = std::thread::Builder::new()
            .name("fc-shutdown".into())
            .spawn(move || wait_and_close(pipe_read, &ctx, grace, end_process));
        if let Err(error) = spawned {
            eprintln!("modde: a stop signal won't save before it ends the app: {error}");
        }
    }

    /// The watcher thread: the first signal closes the window; then it waits for another signal or the grace time
    /// and ends the process.
    fn wait_and_close(mut pipe: File, ctx: &egui::Context, grace: Duration, end_process: impl FnOnce(i32)) {
        let mut signal = [0_u8; 1];
        if pipe.read_exact(&mut signal).is_err() {
            return;
        }
        let exit_code = EXIT_CODE_BASE + i32::from(signal[0]);
        eprintln!("modde: signal {}, closing the window to save", signal[0]);
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        if is_readable_within(&pipe, grace) {
            eprintln!("modde: a second signal, ending the app");
        } else {
            eprintln!("modde: the window did not close in time, ending the app");
        }
        end_process(exit_code);
    }

    /// Waits until `pipe` has something to read (another stop signal) or `timeout` passes. Says whether it does.
    fn is_readable_within(pipe: &File, timeout: Duration) -> bool {
        let mut poll = libc::pollfd { fd: pipe.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let timeout_ms = libc::c_int::try_from(timeout.as_millis()).unwrap_or(libc::c_int::MAX);
        // SAFETY: `poll` points at one valid `pollfd` and the count says so; `poll` only reads and writes it.
        let ready = unsafe { libc::poll(&mut poll, 1, timeout_ms) };
        ready > 0
    }

    /// Makes the pipe the handler writes to, and returns its read end. The write end never blocks, and neither end
    /// is inherited by the programs the app starts (ffmpeg and the like).
    fn make_pipe() -> Option<File> {
        let mut fds = [0 as libc::c_int; 2];
        // SAFETY: `pipe` fills the two ints of `fds`, which is what the array holds.
        if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
            eprintln!("modde: a stop signal won't save before it ends the app: {}", std::io::Error::last_os_error());
            return None;
        }
        let [read_fd, write_fd] = fds;
        set_close_on_exec(read_fd);
        set_close_on_exec(write_fd);
        set_non_blocking(write_fd);
        PIPE_WRITE_FD.store(write_fd, Ordering::Relaxed);
        // SAFETY: `read_fd` was just opened by `pipe` and nothing else owns it, so the `File` may close it.
        Some(unsafe { File::from_raw_fd(read_fd) })
    }

    fn set_close_on_exec(fd: libc::c_int) {
        // SAFETY: `fd` is a descriptor `pipe` opened a moment ago; `fcntl` only reads and sets its flags.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags >= 0 {
                libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
            }
        }
    }

    fn set_non_blocking(fd: libc::c_int) {
        // SAFETY: `fd` is a descriptor `pipe` opened a moment ago; `fcntl` only reads and sets its flags.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            if flags >= 0 {
                libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
        }
    }

    fn install_handler(signal: libc::c_int) {
        let handler: extern "C" fn(libc::c_int) = on_signal;
        // SAFETY: a zeroed `sigaction` is a valid starting value, `sigemptyset` fills its mask, and the handler is
        // an `extern "C"` function that only calls async-signal-safe functions (see `on_signal`).
        let result = unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = handler as libc::sighandler_t;
            action.sa_flags = libc::SA_RESETHAND | libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(signal, &action, std::ptr::null_mut())
        };
        if result != 0 {
            eprintln!("modde: signal {signal} won't save before it ends the app: {}", std::io::Error::last_os_error());
        }
    }

    /// Runs when a stop signal arrives, on whichever thread the system picks. It does only what a signal handler may:
    /// one `write` of the signal's number to the pipe (async-signal-safe, and it can't block), leaving `errno` as it
    /// found it for the code it interrupted.
    extern "C" fn on_signal(signal: libc::c_int) {
        let fd = PIPE_WRITE_FD.load(Ordering::Relaxed);
        if fd < 0 {
            return;
        }
        // Signal numbers are small positive ints, so the cast keeps the number.
        let byte = signal as u8;
        let saved_errno = errno::get();
        // SAFETY: `write` is async-signal-safe, `fd` is the pipe's write end that stays open for the whole run, and
        // the pointer is to one byte on this stack, as the length says.
        unsafe { libc::write(fd, std::ptr::from_ref(&byte).cast(), 1) };
        errno::set(saved_errno);
    }

    /// The calling thread's `errno`, which a signal handler must leave as it found it.
    mod errno {
        #[cfg(target_os = "linux")]
        use libc::__errno_location as location;
        #[cfg(target_os = "macos")]
        use libc::__error as location;

        #[cfg(any(target_os = "linux", target_os = "macos"))]
        pub fn get() -> libc::c_int {
            // SAFETY: the function returns a valid pointer to this thread's `errno` on these systems.
            unsafe { *location() }
        }

        #[cfg(any(target_os = "linux", target_os = "macos"))]
        pub fn set(value: libc::c_int) {
            // SAFETY: as in `get`, and the pointer is only written through for this thread.
            unsafe { *location() = value };
        }

        // ponytail: other Unix systems keep a clobbered errno after a stop signal; the app builds for Linux, Windows
        // and macOS. Add the system's errno function here if it ever builds elsewhere.
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        pub fn get() -> libc::c_int {
            0
        }

        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        pub fn set(_value: libc::c_int) {}
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::sync::mpsc;
        use std::time::Instant;

        /// Whether the context has been asked to close its window.
        fn is_close_requested(ctx: &egui::Context) -> bool {
            let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
            // Nothing paints these frames, so the texture changes they hold are dropped on purpose.
            output.textures_delta.clear();
            output
                .viewport_output
                .values()
                .any(|viewport| viewport.commands.iter().any(|command| matches!(command, egui::ViewportCommand::Close)))
        }

        #[test]
        fn a_termination_signal_asks_the_window_to_close_and_ends_the_process_if_it_does_not() {
            let ctx = egui::Context::default();
            let (ended, exit_codes) = mpsc::channel::<i32>();
            let grace = Duration::from_millis(300);
            // Only SIGTERM, so the test run keeps its Ctrl+C. The handler resets itself after the signal.
            watch(ctx.clone(), &[libc::SIGTERM], grace, move |code| {
                let _ = ended.send(code);
            });

            // SAFETY: `raise` sends the signal to this thread, which now has our handler for it.
            assert_eq!(unsafe { libc::raise(libc::SIGTERM) }, 0);

            let deadline = Instant::now() + Duration::from_secs(5);
            while !is_close_requested(&ctx) {
                assert!(Instant::now() < deadline, "the window was never asked to close");
                std::thread::sleep(Duration::from_millis(10));
            }
            let code = exit_codes.recv_timeout(Duration::from_secs(5)).expect("the process is ended after the grace");
            assert_eq!(code, EXIT_CODE_BASE + libc::SIGTERM, "the code a signal's victim has in a shell");
        }
    }
}
