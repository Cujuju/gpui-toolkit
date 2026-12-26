//! Tells a new press of a key from repeats of one that is still held.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPress {
    New,
    Repeat,
    /// The key went down before, and its release may have gone unseen.
    Unsure,
}

impl KeyPress {
    /// `is_held` is what the platform says, or `None` where it does not mark repeats. An unsure
    /// press then counts as a repeat, since ignoring a key is safer than confirming with it.
    /// A new one can be a repeat too, if the key went down before this app saw any.
    pub fn is_repeat(self, is_held: Option<bool>) -> bool {
        match self {
            Self::New => is_held.unwrap_or(false),
            Self::Repeat => true,
            Self::Unsure => is_held.unwrap_or(true),
        }
    }
}

/// Keys that went down and were not seen to be released.
#[derive(Debug, Default)]
pub struct HeldKeys {
    /// Whether a release since the last press would have been seen.
    watched: HashMap<String, bool>,
}

impl HeldKeys {
    /// `watched` says whether the release of this press would be seen.
    pub fn press(&mut self, key: &str, watched: bool) -> KeyPress {
        match self.watched.insert(key.to_owned(), watched) {
            None => KeyPress::New,
            Some(true) => KeyPress::Repeat,
            Some(false) => KeyPress::Unsure,
        }
    }

    pub fn release(&mut self, key: &str) {
        self.watched.remove(key);
    }

    /// Call when `keys` may have gone down or up unseen.
    pub fn doubt(&mut self, keys: &[&str]) {
        let doubted = keys.iter().map(|key| ((*key).to_owned(), false));
        self.watched.extend(doubted);
    }

    /// Call when releases may go unseen from now on.
    pub fn lose_sight(&mut self) {
        self.watched
            .values_mut()
            .for_each(|watched| *watched = false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_key_waits_for_its_own_release() {
        let mut keys = HeldKeys::default();
        assert_eq!(keys.press("space", true), KeyPress::New);
        assert_eq!(keys.press("enter", true), KeyPress::New);
        keys.release("space");
        assert_eq!(keys.press("enter", true), KeyPress::Repeat);
        assert_eq!(keys.press("space", true), KeyPress::New);
        keys.release("enter");
        assert_eq!(keys.press("enter", true), KeyPress::New);
    }

    #[test]
    fn an_unseen_release_is_settled_by_the_platform() {
        let mut keys = HeldKeys::default();
        keys.press("enter", true);
        keys.lose_sight();
        let press = keys.press("enter", true);
        assert_eq!(press, KeyPress::Unsure);
        assert!(press.is_repeat(Some(true)) && !press.is_repeat(Some(false)));
    }

    #[test]
    fn a_key_that_went_down_unseen_is_not_new() {
        let mut keys = HeldKeys::default();
        keys.doubt(&["enter"]);
        assert_eq!(keys.press("space", true), KeyPress::New);
        assert_eq!(keys.press("enter", true), KeyPress::Unsure);
        keys.release("enter");
        assert_eq!(keys.press("enter", true), KeyPress::New);
    }

    #[test]
    fn the_first_press_seen_can_be_a_marked_repeat() {
        let mut keys = HeldKeys::default();
        let press = keys.press("enter", true);
        assert_eq!(press, KeyPress::New);
        assert!(press.is_repeat(Some(true)));
        assert!(!press.is_repeat(Some(false)) && !press.is_repeat(None));
        assert!(keys.press("enter", true).is_repeat(Some(true)));
    }

    /// X11 reports every repeat as a new press.
    #[test]
    fn unmarked_repeats_never_count_until_the_release_is_seen() {
        let mut keys = HeldKeys::default();
        keys.press("enter", true);
        keys.lose_sight();
        for _ in 0..3 {
            assert!(keys.press("enter", true).is_repeat(None));
        }
        keys.release("enter");
        assert!(!keys.press("enter", true).is_repeat(None));
    }
}
