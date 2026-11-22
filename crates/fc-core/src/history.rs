//! Snapshot-based undo/redo.
//!
//! The app calls [`History::commit`] whenever the user is "at rest" (no drag,
//! no focused text field). Any difference from the last committed snapshot
//! becomes one undo step, so individual edit paths never need to record undo.

use crate::model::Document;

const MAX_STEPS: usize = 200;

pub struct History {
    undo: Vec<Document>,
    redo: Vec<Document>,
    committed: Document,
}

impl History {
    pub fn new(doc: &Document) -> Self {
        History { undo: Vec::new(), redo: Vec::new(), committed: doc.clone() }
    }

    /// Records `doc` as a new undo step if it changed since the last commit.
    /// Returns `true` if something was recorded.
    pub fn commit(&mut self, doc: &Document) -> bool {
        if *doc == self.committed {
            return false;
        }
        let prev = std::mem::replace(&mut self.committed, doc.clone());
        self.undo.push(prev);
        if self.undo.len() > MAX_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
        true
    }

    pub fn undo(&mut self, doc: &mut Document) {
        self.commit(doc);
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.committed, prev.clone()));
            *doc = prev;
        }
    }

    pub fn redo(&mut self, doc: &mut Document) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.committed, next.clone()));
            *doc = next;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Forget history (e.g. after opening another file).
    pub fn reset(&mut self, doc: &Document) {
        *self = History::new(doc);
    }
}
