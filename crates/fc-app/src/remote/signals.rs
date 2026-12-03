//! Unix signals as a channel.
//!
//! A signal handler can run at any instant, in any thread, in the middle of anything, so it may call almost
//! nothing. [`install`] gives each signal a handler that does the one thing allowed there: `write` the signal's
//! number to a pipe. A thread of ours reads the pipe and sends the numbers on a channel, where ordinary code (here
//! `shutdown.rs`) takes them when it likes.

use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::{self, Receiver};

/// Signal numbers go up to 64 on Linux; the table has a place for each (and one for 0).
const SIGNAL_TABLE_SIZE: usize = 65;

/// The write end of the pipe of each handled signal (`-1` for none), which the handlers read.
static PIPE_WRITE_FDS: [AtomicI32; SIGNAL_TABLE_SIZE] = [const { AtomicI32::new(-1) }; SIGNAL_TABLE_SIZE];

/// Handles `signals` from now on: each one that arrives is sent on the returned channel, in the order they came,
/// and no longer ends the process. Handling a signal again replaces what an earlier call set up for it.
pub(super) fn install(signals: &[libc::c_int]) -> io::Result<Receiver<libc::c_int>> {
    let (mut reader, writer) = io::pipe()?;
    // The handlers write to this pipe for as long as the process lives, so its write end is never closed.
    let write_fd = Box::leak(Box::new(writer)).as_raw_fd();
    for &signal in signals {
        let place = usize::try_from(signal).ok().and_then(|number| PIPE_WRITE_FDS.get(number));
        let Some(place) = place else { return Err(io::Error::other(format!("signal {signal} does not exist"))) };
        place.store(write_fd, Ordering::SeqCst);
        handle(signal)?;
    }
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new().name("fc-signals".into()).spawn(move || {
        let mut number = [0_u8; 1];
        while reader.read_exact(&mut number).is_ok() {
            // Nobody listening any more is fine: the pipe still has to be emptied, or a handler could block.
            let _ = sender.send(libc::c_int::from(number[0]));
        }
    })?;
    Ok(receiver)
}

/// The handler: tells the reading thread which signal came.
extern "C" fn write_signal_number(signal: libc::c_int) {
    let place = usize::try_from(signal).ok().and_then(|number| PIPE_WRITE_FDS.get(number));
    let Some(place) = place else { return };
    let fd = place.load(Ordering::Relaxed);
    if fd < 0 {
        return;
    }
    // Signal numbers are below 65, so one byte holds them.
    let number = signal as u8;
    // SAFETY: `write` is async-signal-safe. `fd` is the write end of a pipe that `install` leaked, so it stays open
    // for the life of the process, and `number` is a local that outlives the call and holds the one byte written.
    // ponytail: `errno` is not restored; `write` only sets it when the pipe is full, and then the reading thread
    // already has signals to read.
    unsafe { libc::write(fd, (&raw const number).cast(), 1) };
}

/// Makes `write_signal_number` the handler of `signal`.
fn handle(signal: libc::c_int) -> io::Result<()> {
    // SAFETY: `sigaction` is plain data and all zeros is a valid value of it. The handler is an `extern "C"`
    // function that only calls `write`; `SA_RESTART` makes the system calls it interrupts in other code start
    // again; `sigemptyset` writes only the mask that `&mut action.sa_mask` points to; and `sigaction` reads
    // `action` for the call and keeps nothing of it.
    let result = unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = write_signal_number as extern "C" fn(libc::c_int) as libc::sighandler_t;
        action.sa_flags = libc::SA_RESTART;
        libc::sigemptyset(&mut action.sa_mask);
        libc::sigaction(signal, &action, std::ptr::null_mut())
    };
    if result == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Sends `signal` to this thread, as the system would.
    fn raise(signal: libc::c_int) {
        // SAFETY: `raise` only sends a signal to the calling thread, and the tests raise signals they installed a
        // handler for.
        unsafe { libc::raise(signal) };
    }

    #[test]
    fn a_handled_signal_arrives_on_the_channel_in_order_and_the_process_lives_on() {
        let signals = install(&[libc::SIGUSR1, libc::SIGUSR2]).expect("handlers");
        raise(libc::SIGUSR2);
        raise(libc::SIGUSR1);
        raise(libc::SIGUSR2);
        let wait = Duration::from_secs(5);
        assert_eq!(signals.recv_timeout(wait), Ok(libc::SIGUSR2));
        assert_eq!(signals.recv_timeout(wait), Ok(libc::SIGUSR1));
        assert_eq!(signals.recv_timeout(wait), Ok(libc::SIGUSR2));
    }

    #[test]
    fn a_signal_number_that_does_not_exist_is_an_error_not_a_panic() {
        assert!(install(&[1_000]).is_err());
        assert!(install(&[-1]).is_err());
    }
}
