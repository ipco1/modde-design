//! A cap on the live connections served at once, so a client that opens connections without end can't make the
//! app start threads without end.
//!
//! Each connection a client opens gets a thread that reads its request lines (`wire::serve`). An agent session
//! has one connection in flight at a time (`fc-mcp` connects per request, plus one for its hello), so a handful
//! of sessions need a handful of threads. [`Connections`] counts the open ones; a connection past
//! [`MAX_CONNECTIONS`] is refused with a message instead of getting a thread, and each [`Slot`] gives its place
//! back when its connection ends, however it ends.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

/// Connections served at once.
// ponytail: 16 is four or five agent sessions with their hellos and a script on top. A serving thread is a 2 MiB
// stack reserved (a few KiB used) and a 8 KiB read buffer, so the cap costs well under 1 MiB resident.
const MAX_CONNECTIONS: usize = 16;

/// A connection that sends nothing for this long is closed, so a client that connects and goes quiet can't hold a
/// place for good. Only the wait for a request counts: while the app works on one, the thread isn't reading.
// ponytail: 60 s is long for `fc-mcp`, which connects for each request and never idles on a connection.
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);

/// What bounds the connections of one server.
#[derive(Clone, Copy, Debug)]
pub(super) struct ConnectionLimits {
    /// Connections served at once; one past it is refused.
    pub(super) max_open: usize,
    /// How long a connection may send nothing before it is closed.
    pub(super) idle: Duration,
}

impl Default for ConnectionLimits {
    fn default() -> Self {
        ConnectionLimits { max_open: MAX_CONNECTIONS, idle: IDLE_TIMEOUT }
    }
}

/// How many connections are open, against a maximum.
pub(super) struct Connections {
    open: AtomicUsize,
    max: usize,
}

/// One open connection's place. Dropping it frees the place.
pub(super) struct Slot {
    connections: Arc<Connections>,
}

impl Connections {
    pub(super) fn new(max: usize) -> Arc<Connections> {
        Arc::new(Connections { open: AtomicUsize::new(0), max })
    }

    /// A place for one more connection, or `None` when `max` are open.
    pub(super) fn take(self: &Arc<Self>) -> Option<Slot> {
        let mut open = self.open.load(Ordering::Acquire);
        loop {
            if open >= self.max {
                return None;
            }
            match self.open.compare_exchange_weak(open, open + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return Some(Slot { connections: Arc::clone(self) }),
                Err(now_open) => open = now_open,
            }
        }
    }

    #[cfg(test)]
    pub(super) fn open(&self) -> usize {
        self.open.load(Ordering::Acquire)
    }

    pub(super) fn max(&self) -> usize {
        self.max
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        self.connections.open.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_more_places_than_the_maximum_are_given_and_a_dropped_one_is_given_again() {
        let connections = Connections::new(3);
        let first = connections.take().expect("a place");
        let second = connections.take().expect("a place");
        let third = connections.take().expect("a place");
        assert_eq!(connections.open(), 3);
        assert!(connections.take().is_none(), "the fourth is refused");
        drop(second);
        assert_eq!(connections.open(), 2);
        let again = connections.take().expect("the freed place");
        assert!(connections.take().is_none());
        drop((first, third, again));
        assert_eq!(connections.open(), 0);
    }

    #[test]
    fn threads_racing_for_places_never_get_more_than_the_maximum() {
        const RACERS: usize = 16;
        let connections = Connections::new(4);
        let everyone_has_tried = Arc::new(std::sync::Barrier::new(RACERS));
        let handles: Vec<_> = (0..RACERS)
            .map(|_| {
                let connections = Arc::clone(&connections);
                let everyone_has_tried = Arc::clone(&everyone_has_tried);
                std::thread::spawn(move || {
                    let slot = connections.take();
                    // Hold the place until every racer has tried, so a place given twice would show in the count.
                    everyone_has_tried.wait();
                    assert!(connections.open() <= connections.max());
                    slot.is_some()
                })
            })
            .collect();
        let served = handles.into_iter().map(|handle| handle.join().expect("racer")).filter(|had| *had).count();
        assert_eq!(served, 4, "exactly the maximum got a place while all were held");
        assert_eq!(connections.open(), 0);
    }
}
