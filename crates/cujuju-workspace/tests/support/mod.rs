#![allow(dead_code, reason = "each test binary uses part of this fixture")]

use cujuju_workspace::tiling::*;

pub const GAP: f64 = 10.0;
const PX_TOLERANCE: f64 = 1e-6;

pub fn t(id: &str) -> TileNode {
    TileNode::tile(id)
}

pub fn fold(id: &str, edge: DockSide) -> TileNode {
    TileNode::Slot(TileSlot::tile(id).with_collapse(TileCollapse::toward(edge)))
}

pub fn fold_px(id: &str, edge: DockSide, px: f64) -> TileNode {
    let collapse = TileCollapse {
        edge,
        come_back_px: Some(px),
    };
    TileNode::Slot(TileSlot::tile(id).with_collapse(collapse))
}

pub fn opened(id: &str, last: DockSide) -> TileNode {
    TileNode::Slot(TileSlot::tile(id).with_last_collapse_edge(last))
}

pub fn tabs(active: usize, ids: &[&str]) -> TileNode {
    TileNode::Slot(TileSlot::group(active, ids.iter().copied()).expect("tabs"))
}

pub fn row<const N: usize>(sizes: [f64; N], children: [TileNode; N]) -> TileNode {
    TileNode::row(sizes, children)
}

pub fn col<const N: usize>(sizes: [f64; N], children: [TileNode; N]) -> TileNode {
    TileNode::column(sizes, children)
}

pub fn size(width: f64, height: f64) -> TileSize {
    TileSize { width, height }
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> LayoutRect {
    LayoutRect {
        x,
        y,
        width,
        height,
    }
}

pub fn mins(entries: &[(&str, f64, f64)]) -> TileLayoutOptions {
    TileLayoutOptions {
        gap_px: GAP,
        min_sizes: entries
            .iter()
            .map(|(id, width, height)| ((*id).to_owned(), size(*width, *height)))
            .collect(),
        ..TileLayoutOptions::default()
    }
}

pub fn square_mins(entries: &[(&str, f64)]) -> TileLayoutOptions {
    let entries: Vec<_> = entries.iter().map(|(id, px)| (*id, *px, *px)).collect();
    mins(&entries)
}

pub fn layout(root: &TileNode, size: TileSize, options: &TileLayoutOptions) -> TileLayout {
    compute_tile_layout(Some(root), size, options)
}

pub fn sizes(node: &TileNode) -> &[f64] {
    &node.as_split().expect("split").sizes
}

pub fn child(node: &TileNode, index: usize) -> &TileNode {
    &node.as_split().expect("split").children[index]
}

pub fn edge(root: &TileNode, id: &str) -> Option<DockSide> {
    let slot = root.find_slot(id).expect("slot").slot;
    slot.collapsed().map(|collapse| collapse.edge)
}

pub fn handle(layout: &TileLayout, a: usize, b: usize) -> LayoutHandle {
    let found = layout.handles.iter().find(|h| h.a == a && h.b == b);
    found.expect("divider").clone()
}

pub fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < PX_TOLERANCE,
        "{actual} is not close to {expected}"
    );
}

pub fn assert_rect(actual: LayoutRect, expected: LayoutRect) {
    let pairs = [
        (actual.x, expected.x),
        (actual.y, expected.y),
        (actual.width, expected.width),
        (actual.height, expected.height),
    ];
    assert!(
        pairs.iter().all(|(a, b)| (a - b).abs() < PX_TOLERANCE),
        "{actual:?} is not close to {expected:?}"
    );
}

/// Checks each tile's top and height.
pub fn assert_column(layout: &TileLayout, expected: &[(&str, f64, f64)]) {
    for (id, y, height) in expected {
        let actual = layout.tiles[*id];
        assert_rect(actual, rect(actual.x, *y, actual.width, *height));
    }
}
