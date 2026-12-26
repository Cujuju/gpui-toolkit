/// An individual option in a tri-state filter.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TriState {
    #[default]
    Unselected,
    Included,
    Excluded,
}

impl TriState {
    #[must_use]
    pub fn cycle(self) -> Self {
        match self {
            Self::Unselected => Self::Included,
            Self::Included => Self::Excluded,
            Self::Excluded => Self::Unselected,
        }
    }
}

/// Ordered filter values. Each key belongs to at most one group.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TriStateSelection {
    included: Vec<String>,
    excluded: Vec<String>,
}

impl TriStateSelection {
    pub fn included(&self) -> &[String] {
        &self.included
    }

    pub fn excluded(&self) -> &[String] {
        &self.excluded
    }

    pub fn state(&self, key: &str) -> TriState {
        if self.included.iter().any(|item| item == key) {
            TriState::Included
        } else if self.excluded.iter().any(|item| item == key) {
            TriState::Excluded
        } else {
            TriState::Unselected
        }
    }

    /// Reapplying a selection moves the key to the end of its group.
    pub fn set(&mut self, key: &str, next: TriState) {
        self.included.retain(|item| item != key);
        self.excluded.retain(|item| item != key);
        match next {
            TriState::Included => self.included.push(key.to_owned()),
            TriState::Excluded => self.excluded.push(key.to_owned()),
            TriState::Unselected => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TriState::*;

    #[test]
    fn cycle_returns_to_an_empty_selection() {
        let mut filter = TriStateSelection::default();
        for expected in [Included, Excluded, Unselected] {
            filter.set("a", filter.state("a").cycle());
            assert_eq!(filter.state("a"), expected);
        }
        assert_eq!(filter, TriStateSelection::default());
    }

    #[test]
    fn moving_and_reapplying_preserves_other_keys_and_snapshots() {
        let mut filter = TriStateSelection::default();
        for key in ["z", "a", "m"] {
            filter.set(key, Included);
        }
        filter.set("b", Excluded);
        let original = filter.clone();
        filter.set("a", Excluded);
        assert_eq!(filter.included(), ["z", "m"]);
        assert_eq!(filter.excluded(), ["b", "a"]);
        filter.set("b", Excluded);
        assert_eq!(filter.excluded(), ["a", "b"]);
        filter.set("b", Included);
        assert_eq!(filter.included(), ["z", "m", "b"]);
        assert_eq!(filter.excluded(), ["a"]);
        assert_eq!(filter.state("other"), Unselected);
        assert_eq!(original.included(), ["z", "a", "m"]);
        assert_eq!(original.excluded(), ["b"]);
    }
}
