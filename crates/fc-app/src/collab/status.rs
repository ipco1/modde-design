//! The sync status next to the avatars in the top bar: synced, syncing N, offline or rejected (with the reason).

use std::time::{Duration, Instant};

/// How long a refusal stays in the chip before it goes back to the plain status.
pub const REJECTION_SHOWN: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncStatus {
    /// Connecting or waiting for the first welcome.
    Connecting,
    Synced,
    /// This many of the person's changes are waiting for the server (or for their files to upload).
    Syncing(usize),
    /// Not connected; changes wait and go out on reconnect.
    Offline,
    /// The server refused a change, or the person can't edit: the reason is for the chip's tooltip.
    Rejected(String),
    /// The room is closed to this device (removed, deleted, wrong app version): the reason says why.
    Closed(String),
}

/// What the app knows about its connection, as [`SyncStatus::of`] reads it.
pub struct Facts<'a> {
    pub is_connected: bool,
    pub has_replica: bool,
    pub pending: usize,
    pub rejection: Option<(&'a str, Instant)>,
    pub closed: Option<&'a str>,
    pub now: Instant,
}

impl SyncStatus {
    pub fn of(facts: &Facts<'_>) -> SyncStatus {
        if let Some(reason) = facts.closed {
            return SyncStatus::Closed(reason.to_owned());
        }
        if let Some((reason, at)) = facts.rejection
            && facts.now.saturating_duration_since(at) < REJECTION_SHOWN
        {
            return SyncStatus::Rejected(reason.to_owned());
        }
        match (facts.is_connected, facts.has_replica) {
            (false, false) => SyncStatus::Connecting,
            (false, true) => SyncStatus::Offline,
            (true, false) => SyncStatus::Connecting,
            (true, true) if facts.pending > 0 => SyncStatus::Syncing(facts.pending),
            (true, true) => SyncStatus::Synced,
        }
    }

    /// The chip's text.
    pub fn label(&self) -> String {
        match self {
            SyncStatus::Connecting => "Connecting…".to_owned(),
            SyncStatus::Synced => "Synced".to_owned(),
            SyncStatus::Syncing(count) => format!("Syncing {count}"),
            SyncStatus::Offline => "Offline".to_owned(),
            SyncStatus::Rejected(_) => "Rejected".to_owned(),
            SyncStatus::Closed(_) => "Closed".to_owned(),
        }
    }

    /// The chip's tooltip: what the label means, with the reason when there is one.
    pub fn detail(&self) -> String {
        match self {
            SyncStatus::Connecting => "Connecting to the live session".to_owned(),
            SyncStatus::Synced => "Everything you did is on the server".to_owned(),
            SyncStatus::Syncing(count) => format!("{count} changes are on their way to the server"),
            SyncStatus::Offline => "Not connected. Your changes are kept and go out when the connection is back".to_owned(),
            SyncStatus::Rejected(reason) | SyncStatus::Closed(reason) => reason.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts<'a>(is_connected: bool, has_replica: bool, pending: usize, now: Instant) -> Facts<'a> {
        Facts { is_connected, has_replica, pending, rejection: None, closed: None, now }
    }

    #[test]
    fn the_chip_says_what_the_connection_is_doing() {
        let now = Instant::now();
        assert_eq!(SyncStatus::of(&facts(false, false, 0, now)), SyncStatus::Connecting);
        assert_eq!(SyncStatus::of(&facts(true, true, 0, now)), SyncStatus::Synced);
        assert_eq!(SyncStatus::of(&facts(true, true, 3, now)).label(), "Syncing 3");
        let offline = SyncStatus::of(&facts(false, true, 5, now));
        assert_eq!(offline, SyncStatus::Offline);
        assert!(offline.detail().contains("kept"));
    }

    #[test]
    fn a_refusal_shows_with_its_reason_for_a_while_and_a_closed_room_stays_closed() {
        let now = Instant::now();
        let mut f = facts(true, true, 0, now);
        f.rejection = Some(("a viewer can't edit this room", now));
        let rejected = SyncStatus::of(&f);
        assert_eq!(rejected, SyncStatus::Rejected("a viewer can't edit this room".into()));
        assert_eq!(rejected.label(), "Rejected");
        f.now = now + REJECTION_SHOWN;
        assert_eq!(SyncStatus::of(&f), SyncStatus::Synced);
        f.closed = Some("you were removed from this room");
        assert_eq!(SyncStatus::of(&f), SyncStatus::Closed("you were removed from this room".into()));
    }
}
