//! A thumbnail of the layout in unit coordinates.

use super::collapse::{collapsed_indices, share_holders, view_shares};
use super::geometry::{LayoutRect, TileSize};
use super::tree::{TileNode, TileSplit, largest};

const MINIMAP_STRIP_FRACTION: f64 = 0.04;
/// Largest part of a split its strips may take together.
const MINIMAP_MAX_STRIP_BUDGET: f64 = 0.5;

/// Unit-square slot boxes keyed by active tile id, with no pixel gaps or minimums.
pub fn minimap_slot_rects(root: Option<&TileNode>) -> Vec<(String, LayoutRect)> {
    let mut rects = Vec::new();
    if let Some(root) = root {
        let unit = TileSize {
            width: 1.0,
            height: 1.0,
        };
        visit_minimap(root, LayoutRect::from_size(unit), &mut rects);
    }
    rects
}

fn visit_minimap(node: &TileNode, rect: LayoutRect, rects: &mut Vec<(String, LayoutRect)>) {
    let split = match node {
        TileNode::Slot(slot) => {
            rects.push((slot.key().to_owned(), rect));
            return;
        }
        TileNode::Split(split) => split,
    };
    let count = split.children.len();
    let collapsed = collapsed_indices(split);
    let holders = share_holders(split);
    let strip = MINIMAP_STRIP_FRACTION.min(MINIMAP_MAX_STRIP_BUDGET / count as f64);
    // Relative shares keep the sum finite.
    let max = largest(&split.sizes);
    let relative = TileSplit {
        sizes: split.sizes.iter().map(|share| share / max).collect(),
        ..split.clone()
    };
    let shown: Vec<f64> = view_shares(&relative, &holders)
        .into_iter()
        .enumerate()
        .map(|(i, share)| if collapsed.contains(&i) { 0.0 } else { share })
        .collect();
    let total: f64 = shown.iter().sum();
    let mut funded = vec![0.0; count];
    for &holder in holders.values() {
        funded[holder] += strip;
    }
    let open: Vec<f64> = shown
        .iter()
        .zip(&funded)
        .map(|(share, funded)| (share / total - funded).max(0.0))
        .collect();
    // Redistribute the deficit when a holder cannot fund all its strips.
    let scale = (1.0 - collapsed.len() as f64 * strip) / open.iter().sum::<f64>();
    let mut offset = rect.start(split.dir);
    let limit = offset + rect.length(split.dir);
    for (index, child) in split.children.iter().enumerate() {
        let fraction = if collapsed.contains(&index) {
            strip
        } else {
            open[index] * scale
        };
        let end = if index + 1 == count {
            limit
        } else {
            limit.min(offset + fraction * rect.length(split.dir))
        };
        visit_minimap(
            child,
            rect.with_span(split.dir, offset, end - offset),
            rects,
        );
        offset = end;
    }
}
