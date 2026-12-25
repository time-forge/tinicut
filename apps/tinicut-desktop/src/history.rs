//! Snapshot undo/redo. The app commits the current state once an edit is
//! finished (pointer released, typing paused), so a whole drag is one step.

const LIMIT: usize = 200;

pub struct History<T> {
    undo: Vec<T>,
    redo: Vec<T>,
    /// Last committed state.
    baseline: T,
}

impl<T: Clone + PartialEq> History<T> {
    pub fn new(initial: T) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            baseline: initial,
        }
    }

    /// Forgets all history, e.g. after opening another project.
    pub fn reset(&mut self, state: T) {
        *self = Self::new(state);
    }

    /// Records `current` as a new step if it differs from the last one.
    pub fn commit(&mut self, current: &T) -> bool {
        if *current == self.baseline {
            return false;
        }
        let previous = std::mem::replace(&mut self.baseline, current.clone());
        self.undo.push(previous);
        if self.undo.len() > LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        true
    }

    /// Returns the state to restore, committing any pending edit first.
    pub fn undo(&mut self, current: &T) -> Option<T> {
        self.commit(current);
        let previous = self.undo.pop()?;
        let now = std::mem::replace(&mut self.baseline, previous.clone());
        self.redo.push(now);
        Some(previous)
    }

    /// Returns the state to restore; a pending edit discards the redo stack.
    pub fn redo(&mut self, current: &T) -> Option<T> {
        self.commit(current);
        let next = self.redo.pop()?;
        let now = std::mem::replace(&mut self.baseline, next.clone());
        self.undo.push(now);
        Some(next)
    }

    pub fn can_undo(&self, current: &T) -> bool {
        !self.undo.is_empty() || *current != self.baseline
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_and_redo_walk_the_steps() {
        let mut h = History::new(0);
        assert!(h.commit(&1));
        assert!(h.commit(&2));
        assert!(!h.commit(&2));
        assert_eq!(h.undo(&2), Some(1));
        assert_eq!(h.undo(&1), Some(0));
        assert_eq!(h.undo(&0), None);
        assert_eq!(h.redo(&0), Some(1));
        assert_eq!(h.redo(&1), Some(2));
        assert_eq!(h.redo(&2), None);
    }

    #[test]
    fn undo_commits_a_pending_edit_first() {
        let mut h = History::new(0);
        assert!(h.can_undo(&5));
        assert_eq!(h.undo(&5), Some(0));
        assert_eq!(h.redo(&0), Some(5));
    }

    #[test]
    fn a_new_edit_clears_redo() {
        let mut h = History::new(0);
        h.commit(&1);
        h.undo(&1);
        assert!(h.can_redo());
        assert_eq!(h.redo(&7), None);
        assert!(!h.can_redo());
        assert_eq!(h.undo(&7), Some(0));
    }
}
