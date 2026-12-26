//! The saved form of a tile tree, shared with the SolidJS toolkit.

use std::collections::HashSet;

use serde_json::{Map, Value, json};

use super::repair::{SavedNode, SavedSlotState, normalize};
use super::tree::{CollapseEdge, DockSide, SplitDir, TileCollapse, TileNode, TileSlot};

/// Reads a saved tree, dropping what cannot be read and ids outside `known`.
pub fn load_tree(saved: &Value, known: Option<&HashSet<String>>) -> Option<TileNode> {
    normalize(&read_node(saved), known)
}

pub fn save_tree(root: &TileNode) -> Value {
    match root {
        TileNode::Slot(slot) => save_slot(slot),
        TileNode::Split(split) => json!({
            "kind": "split",
            "dir": match split.dir {
                SplitDir::Row => "row",
                SplitDir::Column => "column",
            },
            "sizes": split.sizes,
            "children": split.children.iter().map(save_tree).collect::<Vec<_>>(),
        }),
    }
}

fn save_slot(slot: &TileSlot) -> Value {
    let tile = |id: &String| json!({"kind": "tile", "id": id});
    let mut saved = match slot.tabs() {
        [only] => tile(only),
        tabs => json!({
            "kind": "tabs",
            "active": slot.active(),
            "children": tabs.iter().map(tile).collect::<Vec<_>>(),
        }),
    };
    if let Some(collapse) = slot.collapsed() {
        let mut state = Map::from_iter([("edge".into(), edge_name(collapse.edge).into())]);
        if let Some(px) = collapse.come_back_px {
            state.insert("comeBackPx".into(), px.into());
        }
        saved["collapsed"] = state.into();
    }
    if let Some(edge) = slot.last_collapse_edge() {
        saved["lastCollapseEdge"] = edge_name(edge).into();
    }
    saved
}

fn edge_name(edge: CollapseEdge) -> &'static str {
    match edge {
        DockSide::Left => "left",
        DockSide::Right => "right",
        DockSide::Top => "top",
        DockSide::Bottom => "bottom",
    }
}

fn read_edge(saved: &Value) -> Option<CollapseEdge> {
    DockSide::ALL
        .into_iter()
        .find(|edge| saved.as_str() == Some(edge_name(*edge)))
}

fn read_node(saved: &Value) -> SavedNode {
    let children = || saved["children"].as_array();
    let tile_id = |node: &Value| {
        let id = node["id"].as_str().filter(|_| node["kind"] == "tile");
        id.map(str::to_owned)
    };
    let slot = |active, tabs| SavedNode::Slot {
        active,
        tabs,
        state: read_state(saved),
    };
    match (saved["kind"].as_str(), children()) {
        (Some("tile"), _) => slot(Some(0), vec![tile_id(saved)]),
        (Some("tabs"), Some(children)) => slot(
            saved["active"].as_u64().map(|index| index as usize),
            children.iter().map(tile_id).collect(),
        ),
        (Some("split"), Some(children)) => {
            let dir = match saved["dir"].as_str() {
                Some("row") => SplitDir::Row,
                Some("column") => SplitDir::Column,
                _ => return SavedNode::Invalid,
            };
            let sizes = saved["sizes"].as_array().into_iter().flatten();
            SavedNode::Split {
                dir,
                sizes: sizes.map(Value::as_f64).collect(),
                children: children.iter().map(read_node).collect(),
            }
        }
        _ => SavedNode::Invalid,
    }
}

fn read_state(saved: &Value) -> SavedSlotState {
    let collapsed = &saved["collapsed"];
    SavedSlotState {
        collapsed: read_edge(&collapsed["edge"]).map(|edge| TileCollapse {
            edge,
            come_back_px: collapsed["comeBackPx"].as_f64(),
        }),
        last_collapse_edge: read_edge(&saved["lastCollapseEdge"]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_solidjs_layout_round_trips() {
        let saved = json!({
            "kind": "split", "dir": "row", "sizes": [0.5, 1.0],
            "children": [
                {"kind": "tile", "id": "a", "lastCollapseEdge": "left"},
                {"kind": "split", "dir": "column", "sizes": [1.0, 1.0], "children": [
                    {"kind": "tabs", "active": 1, "children": [
                        {"kind": "tile", "id": "b"}, {"kind": "tile", "id": "c"},
                    ]},
                    {"kind": "tile", "id": "d", "collapsed": {"edge": "bottom", "comeBackPx": 180.0}},
                ]},
            ],
        });
        let root = load_tree(&saved, None).unwrap();
        assert_eq!(save_tree(&root), saved);
    }

    #[test]
    fn damaged_nodes_are_left_out() {
        let saved = json!({
            "kind": "split", "dir": "row", "sizes": ["wide", 3.0, 1.0],
            "children": [
                {"kind": "tile", "id": 7},
                {"kind": "tabs", "active": "last", "children": [{"kind": "tile", "id": "a"}, null, {"id": "b"}]},
                {"kind": "tile", "id": "c", "collapsed": {"edge": "inward"}},
                "tile",
            ],
        });
        let root = load_tree(&saved, None).unwrap();
        assert_eq!(root.tile_ids(), ["a", "c"]);
        assert_eq!(save_tree(&root)["sizes"], json!([1.0, 1.0 / 3.0]));
        let known = HashSet::from(["c".to_owned()]);
        assert_eq!(
            load_tree(&saved, Some(&known)),
            Some(TileNode::Slot(TileSlot::tile("c")))
        );
        for junk in [
            json!(null),
            json!([]),
            json!({"kind": "split", "dir": "up", "children": []}),
        ] {
            assert_eq!(load_tree(&junk, None), None);
        }
    }
}
