//! Ordering, grouping and searching of chip options.

use crate::{TriState, TriStateSelection};
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences, options::CollatorOptions};
use icu_locale_core::Locale;
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

/// How many states a chip option can take.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ChipMode {
    /// Unselected, included, excluded.
    #[default]
    TriState,
    /// Unselected, included.
    Multi,
}

impl ChipMode {
    #[must_use]
    pub fn next(self, state: TriState) -> TriState {
        match (self, state) {
            (Self::TriState, state) => state.cycle(),
            (Self::Multi, TriState::Unselected) => TriState::Included,
            (Self::Multi, _) => TriState::Unselected,
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ChipOption {
    /// Identifies the option across groups, tabs and pages.
    pub value: String,
    pub label: String,
    pub group: Option<String>,
}

impl ChipOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            group: None,
        }
    }

    #[must_use]
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    /// The label with its group, for lists that mix groups.
    #[must_use]
    pub fn qualified_label(&self) -> String {
        match self.group.as_deref() {
            Some(group) if !group.is_empty() => format!("{} · {group}", self.label),
            _ => self.label.clone(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChipGroup {
    /// Empty for options without a group.
    pub name: String,
    pub options: Vec<ChipOption>,
}

/// Sorts labels as people read them, using `language` when it is a recognized BCP 47 tag and
/// falling back to the root Unicode order otherwise.
fn sort_labels(ordered: &mut [&ChipOption], language: Option<&str>) {
    static ROOT: LazyLock<CollatorBorrowed<'static>> = LazyLock::new(|| {
        Collator::try_new(Default::default(), CollatorOptions::default())
            .expect("the shared order is built in")
    });
    let custom = language
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .and_then(|tag| Locale::try_from_str(tag).ok())
        .and_then(|locale| {
            Collator::try_new(
                CollatorPreferences::from(&locale),
                CollatorOptions::default(),
            )
            .ok()
        });
    let collator = custom.as_ref().unwrap_or(&*ROOT);
    ordered.sort_by(|a, b| collator.compare(&a.label, &b.label));
}

/// Groups options in the order their groups first appear. Within each group, `first` values lead.
#[must_use]
pub fn group_chips(options: &[ChipOption], sort: bool, first: &HashSet<String>) -> Vec<ChipGroup> {
    group_chips_for_language(options, sort, first, None)
}

/// Like [`group_chips`], ordering labels for the given BCP 47 `language` tag when `sort` is true.
#[must_use]
pub fn group_chips_for_language(
    options: &[ChipOption],
    sort: bool,
    first: &HashSet<String>,
    language: Option<&str>,
) -> Vec<ChipGroup> {
    let mut ordered: Vec<_> = options.iter().collect();
    if sort {
        sort_labels(&mut ordered, language);
    }
    let mut groups: Vec<ChipGroup> = Vec::new();
    let mut positions = HashMap::new();
    for option in ordered {
        let name = option.group.as_deref().unwrap_or_default();
        let position = *positions.entry(name).or_insert_with(|| {
            groups.push(ChipGroup {
                name: name.to_owned(),
                options: Vec::new(),
            });
            groups.len() - 1
        });
        groups[position].options.push(option.clone());
    }
    for group in &mut groups {
        group
            .options
            .sort_by_key(|option| !first.contains(&option.value));
    }
    groups
}

/// The order of the pinned active chips. New selections lead; existing ones never move.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ActiveOrder(Vec<String>);

impl ActiveOrder {
    #[must_use]
    pub fn values(&self) -> &[String] {
        &self.0
    }

    /// Follows the selection. Returns whether it gained a value.
    pub fn update(&mut self, selection: &TriStateSelection) -> bool {
        let selected: Vec<_> = selection
            .included()
            .iter()
            .chain(selection.excluded())
            .collect();
        let current: HashSet<_> = selected.iter().map(|value| value.as_str()).collect();
        self.0.retain(|value| current.contains(value.as_str()));
        let known: HashSet<_> = self.0.iter().collect();
        let mut added: Vec<_> = selected
            .into_iter()
            .filter(|value| !known.contains(value))
            .cloned()
            .collect();
        let gained = !added.is_empty();
        added.append(&mut self.0);
        self.0 = added;
        gained
    }

    /// Values whose label or group contains the query.
    pub fn matching<'a>(
        &'a self,
        query: &str,
        option: impl Fn(&str) -> Option<&'a ChipOption>,
    ) -> Vec<&'a str> {
        let query = query.trim().to_lowercase();
        self.0
            .iter()
            .map(String::as_str)
            .filter(|value| {
                let option = option(value);
                let label = option.map_or(*value, |option| option.label.as_str());
                let group = option
                    .and_then(|option| option.group.as_deref())
                    .unwrap_or_default();
                [label, group]
                    .iter()
                    .any(|text| text.to_lowercase().contains(&query))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TriState::*;

    fn labels(groups: &[ChipGroup]) -> Vec<(&str, Vec<&str>)> {
        groups
            .iter()
            .map(|group| {
                let labels = group
                    .options
                    .iter()
                    .map(|option| option.label.as_str())
                    .collect();
                (group.name.as_str(), labels)
            })
            .collect()
    }

    fn catalog() -> Vec<ChipOption> {
        vec![
            ChipOption::new("d", "delta").group("genre"),
            ChipOption::new("a", "Alpha").group("genre"),
            ChipOption::new("p", "Plain"),
            ChipOption::new("c", "Charlie").group("genre"),
        ]
    }

    #[test]
    fn multi_mode_never_excludes() {
        assert_eq!(ChipMode::Multi.next(Unselected), Included);
        assert_eq!(ChipMode::Multi.next(Included), Unselected);
        assert_eq!(ChipMode::TriState.next(Included), Excluded);
    }

    #[test]
    fn groups_keep_their_order_and_lead_with_chosen_values() {
        let none = HashSet::new();
        let options = catalog();
        assert_eq!(
            labels(&group_chips(&options, false, &none)),
            [
                ("genre", vec!["delta", "Alpha", "Charlie"]),
                ("", vec!["Plain"])
            ]
        );
        assert_eq!(
            labels(&group_chips(&options, true, &none)),
            [
                ("genre", vec!["Alpha", "Charlie", "delta"]),
                ("", vec!["Plain"])
            ]
        );
        let first = HashSet::from(["c".to_owned(), "d".to_owned()]);
        assert_eq!(
            labels(&group_chips(&options, true, &first))[0],
            ("genre", vec!["Charlie", "delta", "Alpha"])
        );
    }

    #[test]
    fn sorting_keeps_accented_labels_beside_plain_ones() {
        let names = [
            "zebra",
            "Éclair",
            "apple",
            "eclipse",
            "Ångström",
            "Zoo",
            "écho",
        ];
        let options = names.map(|name| ChipOption::new(name, name));
        assert_eq!(
            labels(&group_chips(&options, true, &HashSet::new()))[0].1,
            [
                "Ångström",
                "apple",
                "écho",
                "Éclair",
                "eclipse",
                "zebra",
                "Zoo"
            ]
        );
    }

    #[test]
    fn sorting_follows_language_and_falls_back_to_root() {
        let options = ["ö", "å", "a", "z", "o"].map(|label| ChipOption::new(label, label));
        let none = HashSet::new();
        let root = ["a", "å", "o", "ö", "z"];
        let swedish = ["a", "o", "z", "å", "ö"];
        assert_eq!(labels(&group_chips(&options, true, &none))[0].1, root);
        for tag in [
            None,
            Some(""),
            Some("  "),
            Some("???"),
            Some("sv_SE"),
            Some("en"),
        ] {
            assert_eq!(
                labels(&group_chips_for_language(&options, true, &none, tag))[0].1,
                root,
                "tag {tag:?}"
            );
        }
        for tag in ["sv", "sv-SE", " sv "] {
            assert_eq!(
                labels(&group_chips_for_language(&options, true, &none, Some(tag)))[0].1,
                swedish,
                "tag {tag:?}"
            );
        }
        assert_eq!(
            labels(&group_chips_for_language(
                &options,
                false,
                &none,
                Some("sv")
            ))[0]
                .1,
            ["ö", "å", "a", "z", "o"]
        );
    }

    #[test]
    fn language_sorting_preserves_groups_pinned_values_and_stable_ties() {
        let options = vec![
            ChipOption::new("oe1", "ö").group("letters"),
            ChipOption::new("z", "z").group("letters"),
            ChipOption::new("oe2", "ö").group("letters"),
            ChipOption::new("o", "o").group("other"),
        ];
        let first = HashSet::from(["oe2".to_owned()]);
        let groups = group_chips_for_language(&options, true, &first, Some("sv"));
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].name, "other");
        assert_eq!(groups[1].name, "letters");
        let values: Vec<_> = groups[1]
            .options
            .iter()
            .map(|option| option.value.as_str())
            .collect();
        assert_eq!(values, ["oe2", "z", "oe1"]);

        let tied = group_chips_for_language(&options, true, &HashSet::new(), Some("sv"));
        let tied_values: Vec<_> = tied[1]
            .options
            .iter()
            .map(|option| option.value.as_str())
            .collect();
        assert_eq!(tied_values, ["z", "oe1", "oe2"]);
    }

    #[test]
    fn active_chips_stay_put_when_their_state_changes() {
        let mut selection = TriStateSelection::default();
        let mut active = ActiveOrder::default();
        selection.set("a", Included);
        selection.set("b", Included);
        assert!(active.update(&selection));
        assert_eq!(active.values(), ["a", "b"]);
        selection.set("a", Excluded);
        assert!(!active.update(&selection));
        assert_eq!(active.values(), ["a", "b"]);
        selection.set("c", Excluded);
        assert!(active.update(&selection));
        assert_eq!(active.values(), ["c", "a", "b"]);
        selection.set("a", Unselected);
        assert!(!active.update(&selection));
        assert_eq!(active.values(), ["c", "b"]);
    }

    #[test]
    fn active_search_covers_labels_groups_and_unknown_values() {
        let options = catalog();
        let mut selection = TriStateSelection::default();
        for value in ["a", "p", "other"] {
            selection.set(value, Included);
        }
        let mut active = ActiveOrder::default();
        active.update(&selection);
        let find = |value: &str| options.iter().find(|option| option.value == value);
        assert_eq!(active.matching(" ALP ", find), ["a"]);
        assert_eq!(active.matching("genre", find), ["a"]);
        assert_eq!(active.matching("oth", find), ["other"]);
        assert_eq!(active.matching("", find), ["a", "p", "other"]);
        assert_eq!(options[0].qualified_label(), "delta · genre");
        assert_eq!(options[2].qualified_label(), "Plain");
    }
}
