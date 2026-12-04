//! The moment of a composition a comment thread is about (MO24: comments at an instant).
//!
//! A timed thread is an ordinary thread anchored to a Design frame (`CommentThread::anchor`) that also carries a
//! [`TimeAnchor`]: which of the frame's compositions, the instant (or the stretch) of composition time, and
//! optionally the layer it is about. The point in the viewer is the thread's existing [`super::Spot`] (a fraction of
//! the frame), so replies, edits, deletes, resolving and `@` mentions are the board comments' own commands.
//!
//! The anchor is kept as written when the composition or the layer goes away (a composition's delete is undone from
//! the trash, and its threads must come back with it): readers check that the composition exists
//! ([`timed_threads`]) and treat a layer that is gone as no layer.

use super::{CommentThread, error};
use crate::command::CommandError;
use crate::model::{Document, Id, ItemKind};
use crate::motion::composition::Composition;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// When in a composition a thread is about: an instant, or a stretch when `end_ms` is set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TimeAnchor {
    /// The composition (`composition_list`'s id). Leave out for the frame's default composition; it is stored
    /// resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composition: Option<Id>,
    /// The instant, in composition time (ms): from 0 to the composition's duration. With `end_ms`, where the
    /// stretch starts.
    pub at_ms: f32,
    /// Where a stretch ends (ms); leave out for an instant. After `at_ms`, within the composition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_ms: Option<f32>,
    /// The node whose layer the thread is about (a node of the frame); leave out for the whole composition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<Id>,
}

impl TimeAnchor {
    /// The composition this anchor means on a thread anchored to `frame`: its own, else the frame's default (known
    /// by the frame's id, see `Composition::id`).
    pub fn composition_id(&self, frame: Id) -> Id {
        self.composition.unwrap_or(frame)
    }

    /// Whether the playhead at `time_ms` is on it: within half a frame of an instant, or inside the stretch.
    pub fn is_at(&self, time_ms: f32, frame_ms: f32) -> bool {
        let half_frame = frame_ms * 0.5;
        match self.end_ms {
            Some(end_ms) => time_ms >= self.at_ms - half_frame && time_ms <= end_ms + half_frame,
            None => (time_ms - self.at_ms).abs() <= half_frame,
        }
    }

    /// Refuses an anchor that can't be right whatever the composition is: times that aren't numbers, before 0, or a
    /// stretch that doesn't end after it starts.
    pub(super) fn check_shape(&self) -> Result<(), CommandError> {
        if !self.at_ms.is_finite() || self.at_ms < 0.0 {
            return error("a comment's time is a number of milliseconds from the start of the composition, 0 or more");
        }
        match self.end_ms {
            Some(end_ms) if !end_ms.is_finite() || end_ms <= self.at_ms => {
                error("a comment's stretch must end after it starts: `end_ms` is later than `at_ms`")
            }
            _ => Ok(()),
        }
    }
}

/// `time` checked against the compositions of `target` (a top-level Design frame of the board) and resolved: the
/// composition is named, and the times and the layer are inside it.
pub(super) fn checked_time(doc: &Document, target: Id, time: &TimeAnchor) -> Result<TimeAnchor, CommandError> {
    time.check_shape()?;
    let compositions = &doc.timeline.compositions;
    let found = match time.composition {
        Some(id) => compositions.iter().find(|composition| composition.frame == target && composition.id() == id),
        None => compositions.iter().find(|composition| composition.frame == target),
    };
    let Some(composition) = found else {
        return error(format!(
            "item {target} has no such composition: a timed comment goes on a Design frame that is a composition \
             (`composition_create`)"
        ));
    };
    let end_ms = time.end_ms.unwrap_or(time.at_ms);
    if end_ms > composition.duration_ms {
        return error(format!("the composition lasts {} ms; the comment's time is past its end", composition.duration_ms));
    }
    if let Some(node) = time.layer
        && composition.layer(node).is_none()
    {
        return error(format!("node {node} has no layer in this composition"));
    }
    Ok(TimeAnchor { composition: Some(composition.id()), ..*time })
}

impl CommentThread {
    /// The frame and the moment this thread is about, if it is timed.
    pub fn anchored_time(&self) -> Option<(Id, TimeAnchor)> {
        Some((self.anchor?, self.time?))
    }
}

/// One timed thread of a composition.
#[derive(Clone, Copy, Debug)]
pub struct TimedThread<'a> {
    /// The thread's comment card.
    pub card: Id,
    pub thread: &'a CommentThread,
    pub time: TimeAnchor,
}

/// The threads about `composition`, earliest first (ties in board order): the marks on the time ruler and the pins
/// in the viewer. A thread about a layer that is gone counts as about the whole composition (`time.layer` is
/// cleared). The Motion screen asks again only when the board changes.
pub fn timed_threads<'a>(doc: &'a Document, composition: &Composition) -> Vec<TimedThread<'a>> {
    let mut threads = Vec::new();
    for item in &doc.items {
        let ItemKind::Comment(thread) = &item.kind else { continue };
        let Some((frame, mut time)) = thread.anchored_time() else { continue };
        if frame != composition.frame || time.composition_id(frame) != composition.id() {
            continue;
        }
        time.layer = time.layer.filter(|node| composition.layer(*node).is_some());
        threads.push(TimedThread { card: item.id, thread, time });
    }
    threads.sort_by(|a, b| a.time.at_ms.total_cmp(&b.time.at_ms));
    threads
}
