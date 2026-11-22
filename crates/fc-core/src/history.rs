//! Snapshot-based undo/redo, generic over the snapshot type.
//!
//! The app calls [`History::commit`] whenever the user is "at rest" (no drag,
//! no focused text field). Any difference from the last committed snapshot
//! becomes one undo step, so individual edit paths never need to record undo.

const MAX_STEPS: usize = 200;

pub struct History<T: Clone + PartialEq> {
    undo: Vec<T>,
    redo: Vec<T>,
    committed: T,
}

impl<T: Clone + PartialEq> History<T> {
    pub fn new(state: &T) -> Self {
        History { undo: Vec::new(), redo: Vec::new(), committed: state.clone() }
    }

    /// Records `state` as a new undo step if it changed since the last commit.
    pub fn commit(&mut self, state: &T) -> bool {
        if *state == self.committed {
            return false;
        }
        let prev = std::mem::replace(&mut self.committed, state.clone());
        self.undo.push(prev);
        if self.undo.len() > MAX_STEPS {
            self.undo.remove(0);
        }
        self.redo.clear();
        true
    }

    pub fn undo(&mut self, state: &mut T) {
        self.commit(state);
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.committed, prev.clone()));
            *state = prev;
        }
    }

    pub fn redo(&mut self, state: &mut T) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.committed, next.clone()));
            *state = next;
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn reset(&mut self, state: &T) {
        *self = History::new(state);
    }
}
