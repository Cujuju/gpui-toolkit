//! Inline rename and create sessions that survive failed saves.

/// What ended the typing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommitSource {
    Keyboard,
    Blur,
}

/// What the owner must do with a commit request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EditCommit {
    /// Nothing. The session is closed, saving or blocked.
    Ignored,
    /// The session closed without a change.
    Closed,
    /// Save this name, then call [`EditSession::finish`].
    Save(String),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum Phase {
    #[default]
    Closed,
    Open,
    /// A blur was refused while busy. It commits once busy clears.
    BlurDeferred,
    Saving,
}

/// One inline text edit. A failed save keeps it open so the owner can keep the typed text.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct EditSession {
    phase: Phase,
    /// The last external request value, for detecting its rising edge.
    requested: bool,
}

impl EditSession {
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.phase != Phase::Closed
    }

    #[must_use]
    pub fn is_saving(&self) -> bool {
        self.phase == Phase::Saving
    }

    /// Opens the session. Returns false while busy or already open.
    pub fn open(&mut self, busy: bool) -> bool {
        let opened = !busy && !self.is_open();
        if opened {
            self.phase = Phase::Open;
        }
        opened
    }

    /// Follows an external request flag. Only a false-to-true edge opens the session. An edge
    /// refused while busy is kept until busy clears.
    pub fn follow_request(&mut self, requested: bool, busy: bool) -> bool {
        let edge = requested && !self.requested && !self.is_open();
        if edge && busy {
            return false;
        }
        self.requested = requested;
        edge && self.open(busy)
    }

    /// Handles Enter or blur. Empty or unchanged text closes without saving.
    pub fn commit(
        &mut self,
        text: &str,
        original: &str,
        source: CommitSource,
        busy: bool,
    ) -> EditCommit {
        if matches!(self.phase, Phase::Closed | Phase::Saving) {
            return EditCommit::Ignored;
        }
        let name = text.trim();
        if name.is_empty() || name == original {
            self.phase = Phase::Closed;
            return EditCommit::Closed;
        }
        if busy {
            if source == CommitSource::Blur {
                self.phase = Phase::BlurDeferred;
            }
            return EditCommit::Ignored;
        }
        self.phase = Phase::Saving;
        EditCommit::Save(name.to_owned())
    }

    /// Call when busy clears. Returns whether to commit the blur that was refused.
    pub fn resume(&mut self, input_focused: bool) -> bool {
        if self.phase != Phase::BlurDeferred {
            return false;
        }
        self.phase = Phase::Open;
        !input_focused
    }

    /// Ends a save. Success closes the session; failure keeps it open for another try.
    pub fn finish(&mut self, saved: bool) {
        if self.is_saving() {
            self.phase = if saved { Phase::Closed } else { Phase::Open };
        }
    }

    /// Abandons the edit. A save in flight cannot be abandoned.
    pub fn cancel(&mut self) -> bool {
        let canceled = self.is_open() && !self.is_saving();
        if canceled {
            self.phase = Phase::Closed;
        }
        canceled
    }
}

#[cfg(test)]
mod tests {
    use super::CommitSource::*;
    use super::*;

    fn opened() -> EditSession {
        let mut edit = EditSession::default();
        assert!(edit.open(false));
        edit
    }

    #[test]
    fn a_failed_save_stays_open_and_can_be_retried() {
        let mut edit = opened();
        let save = EditCommit::Save("New".into());
        assert_eq!(edit.commit(" New ", "Old", Keyboard, false), save);
        assert_eq!(edit.commit("New", "Old", Blur, false), EditCommit::Ignored);
        assert!(!edit.cancel());
        edit.finish(false);
        assert!(edit.is_open() && !edit.is_saving());
        assert_eq!(edit.commit("New", "Old", Keyboard, false), save);
        edit.finish(true);
        assert!(!edit.is_open());
        assert_eq!(edit.commit("New", "Old", Blur, false), EditCommit::Ignored);
    }

    #[test]
    fn empty_and_unchanged_text_close_without_saving() {
        for text in ["", "  ", "Old", " Old "] {
            let mut edit = opened();
            assert_eq!(edit.commit(text, "Old", Blur, true), EditCommit::Closed);
            assert!(!edit.is_open());
        }
        let mut edit = opened();
        assert!(edit.cancel());
        assert!(!edit.cancel());
    }

    #[test]
    fn a_blur_refused_while_busy_commits_later_unless_refocused() {
        for (focused, resumes) in [(false, true), (true, false)] {
            let mut edit = opened();
            assert_eq!(edit.commit("New", "Old", Blur, true), EditCommit::Ignored);
            assert_eq!(edit.resume(focused), resumes);
            assert!(edit.is_open());
            assert!(!edit.resume(false));
        }
        let mut edit = opened();
        assert_eq!(
            edit.commit("New", "Old", Keyboard, true),
            EditCommit::Ignored
        );
        assert!(!edit.resume(false));
    }

    #[test]
    fn only_a_rising_request_opens_and_busy_keeps_it() {
        let mut edit = EditSession::default();
        assert!(!edit.follow_request(true, true));
        assert!(edit.follow_request(true, false));
        assert!(edit.cancel());
        assert!(!edit.follow_request(true, false));
        assert!(!edit.follow_request(false, false));
        assert!(edit.follow_request(true, false));
    }
}
