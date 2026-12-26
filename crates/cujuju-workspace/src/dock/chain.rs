//! Paint order for leaves that open further leaves.

use std::collections::HashSet;

/// Every ancestor of `id`, nearest first. Stops at the first repeat, so a cycle ends.
pub(super) fn ancestors<'a>(
    id: &'a str,
    parent_of: impl Fn(&str) -> Option<&'a str>,
) -> Vec<&'a str> {
    let mut seen = HashSet::from([id]);
    let mut out = Vec::new();
    let mut cursor = parent_of(id);
    while let Some(parent) = cursor.filter(|parent| seen.insert(parent)) {
        out.push(parent);
        cursor = parent_of(parent);
    }
    out
}

/// Open leaves with every chain kept together: roots first, children in the order they opened.
pub(super) fn order_leaves<'a>(
    open: &[&'a str],
    parent_of: impl Fn(&str) -> Option<&'a str>,
) -> Vec<&'a str> {
    let open_parent = |id: &str| parent_of(id).filter(|parent| open.contains(parent));
    let mut out: Vec<&str> = Vec::with_capacity(open.len());
    let mut stack: Vec<&str> = open
        .iter()
        .rev()
        .copied()
        .filter(|id| open_parent(id).is_none())
        .collect();
    while let Some(id) = stack.pop() {
        if out.contains(&id) {
            continue;
        }
        out.push(id);
        let children = open
            .iter()
            .rev()
            .filter(|child| open_parent(child) == Some(id));
        stack.extend(children);
    }
    // What is left forms a cycle. It keeps its open order rather than losing a column.
    let cyclic: Vec<&str> = open
        .iter()
        .copied()
        .filter(|id| !out.contains(id))
        .collect();
    out.extend(cyclic);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<&'a str> {
        move |id| {
            pairs
                .iter()
                .find(|(child, _)| *child == id)
                .map(|(_, parent)| *parent)
        }
    }

    #[test]
    fn a_late_child_stays_with_its_chain() {
        let parent = links(&[("a2", "a1"), ("a3", "a2"), ("b2", "b1")]);
        let open = ["a1", "b1", "b2", "a3", "a2"];
        assert_eq!(order_leaves(&open, parent), ["a1", "a2", "a3", "b1", "b2"]);
    }

    #[test]
    fn fork_children_keep_open_order_and_unlinked_leaves_do_not_move() {
        let parent = links(&[("y", "root"), ("x", "root")]);
        assert_eq!(
            order_leaves(&["root", "z", "y", "x"], parent),
            ["root", "y", "x", "z"]
        );
    }

    #[test]
    fn a_leaf_with_a_closed_parent_is_a_root() {
        let parent = links(&[("b", "a")]);
        assert_eq!(order_leaves(&["b", "c"], parent), ["b", "c"]);
    }

    #[test]
    fn cycles_end_and_keep_every_leaf() {
        let parent = links(&[("a", "b"), ("b", "a"), ("self", "self")]);
        assert_eq!(
            order_leaves(&["ok", "a", "b", "self"], &parent),
            ["ok", "a", "b", "self"]
        );
        assert_eq!(ancestors("a", &parent), ["b"]);
        assert!(ancestors("self", &parent).is_empty());
    }
}
