//! Keyboard movement through lists with disabled entries.

use std::time::{Duration, Instant};

/// Typing after this much idle time starts a new search.
pub const TYPEAHEAD_RESET: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ListMove {
    Next,
    Previous,
    First,
    Last,
}

/// Finds the entry a key press lands on. Next and previous wrap around. Returns `None` when no
/// entry is enabled.
#[must_use]
pub fn move_in_list(
    len: usize,
    from: Option<usize>,
    movement: ListMove,
    enabled: impl Fn(usize) -> bool,
) -> Option<usize> {
    let from = from.filter(|index| *index < len);
    let (start, forward) = match (movement, from) {
        (ListMove::Next, Some(index)) => (index + 1, true),
        (ListMove::Previous, Some(index)) => (index + len - 1, false),
        (ListMove::Next | ListMove::First, _) => (0, true),
        (ListMove::Previous | ListMove::Last, _) => (len.saturating_sub(1), false),
    };
    (0..len)
        .map(|offset| if forward { start + offset } else { start + len - offset } % len)
        .find(|index| enabled(*index))
}

/// Collects typed characters into a search prefix.
#[derive(Clone, Debug, Default)]
pub struct Typeahead {
    prefix: String,
    last_input: Option<Instant>,
}

impl Typeahead {
    /// Adds a character and returns the first enabled label that starts with the prefix.
    pub fn push<'a>(
        &mut self,
        text: &str,
        now: Instant,
        labels: impl IntoIterator<Item = (&'a str, bool)>,
    ) -> Option<usize> {
        let expired = self
            .last_input
            .is_some_and(|last| now.saturating_duration_since(last) >= TYPEAHEAD_RESET);
        if expired {
            self.prefix.clear();
        }
        self.last_input = Some(now);
        self.prefix.push_str(&text.to_lowercase());
        labels
            .into_iter()
            .position(|(label, enabled)| enabled && label.to_lowercase().starts_with(&self.prefix))
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::ListMove::*;
    use super::*;

    #[test]
    fn movement_skips_disabled_entries_and_wraps() {
        // Entries 0, 2 and 4 are disabled.
        let step = |from, movement| move_in_list(5, from, movement, |index| index % 2 == 1);
        for (from, movement, expected) in [
            (None, Next, 1),
            (None, Previous, 3),
            (Some(1), Next, 3),
            (Some(3), Next, 1),
            (Some(1), Previous, 3),
            (Some(0), Previous, 3),
            (Some(9), Next, 1),
            (Some(1), First, 1),
            (Some(1), Last, 3),
        ] {
            assert_eq!(
                step(from, movement),
                Some(expected),
                "{from:?} {movement:?}"
            );
        }
        for movement in [Next, Previous, First, Last] {
            assert_eq!(move_in_list(0, None, movement, |_| true), None);
            assert_eq!(move_in_list(3, Some(1), movement, |_| false), None);
            assert_eq!(
                move_in_list(3, Some(1), movement, |index| index == 1),
                Some(1)
            );
        }
    }

    #[test]
    fn typeahead_builds_a_prefix_until_idle() {
        let start = Instant::now();
        let labels = [
            ("Apple", true),
            ("Banana", false),
            ("Blueberry", true),
            ("Cherry", true),
        ];
        let mut search = Typeahead::default();
        assert_eq!(search.push("B", start, labels), Some(2));
        assert_eq!(
            search.push("l", start + TYPEAHEAD_RESET / 2, labels),
            Some(2)
        );
        assert_eq!(search.push("x", start + TYPEAHEAD_RESET / 2, labels), None);
        assert_eq!(
            search.push("c", start + TYPEAHEAD_RESET * 2, labels),
            Some(3)
        );
        search.clear();
        assert_eq!(
            search.push("a", start + TYPEAHEAD_RESET * 2, labels),
            Some(0)
        );
    }
}
