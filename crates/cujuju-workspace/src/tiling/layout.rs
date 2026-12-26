//! One geometry source for tiles, strips, dividers, drop previews and placement planning.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::collapse::{collapsed_indices, own_shares, peek_edge_of, share_holders, view_shares};
use super::geometry::{LayoutRect, TileSize};
use super::tree::{CollapseEdge, DockSide, SplitDir, TileNode, TileSlot, TileSplit, is_share};

/// A collapsed slot's thickness when none is given: one header row.
pub const DEFAULT_COLLAPSED_PX: f64 = 32.0;
/// Space between tiles when none is given.
pub const DEFAULT_GAP_PX: f64 = 8.0;

/// Shares of one split under a live drag, shown before they are committed.
#[derive(Clone, Debug, PartialEq)]
pub struct DraftShares {
    pub path: Vec<usize>,
    pub sizes: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct TileLayoutOptions {
    pub gap_px: f64,
    /// Tiles without an entry have no minimum.
    pub min_sizes: HashMap<String, TileSize>,
    /// Height of a slot collapsed in a column.
    pub bar_px: f64,
    /// Width of a slot collapsed in a row.
    pub strip_px: f64,
    /// Push mode: a collapsed slot in the top-level column shortens the content.
    pub column_collapse_shrinks: bool,
    pub draft: Option<DraftShares>,
}

impl Default for TileLayoutOptions {
    fn default() -> Self {
        Self {
            gap_px: DEFAULT_GAP_PX,
            min_sizes: HashMap::new(),
            bar_px: DEFAULT_COLLAPSED_PX,
            strip_px: DEFAULT_COLLAPSED_PX,
            column_collapse_shrinks: false,
            draft: None,
        }
    }
}

impl TileLayoutOptions {
    pub fn minimum_of(&self, id: &str) -> TileSize {
        self.min_sizes.get(id).copied().unwrap_or_default()
    }

    fn thickness(&self, dir: SplitDir) -> f64 {
        match dir {
            SplitDir::Row => self.strip_px,
            SplitDir::Column => self.bar_px,
        }
    }
}

/// How a collapsed slot's content may open over its neighbors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Peek {
    pub edge: CollapseEdge,
    /// Pixels from the strip to the workspace edge the content opens toward.
    pub extent_px: f64,
}

/// One tile or tab group and its box.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutSlot {
    pub slot: TileSlot,
    pub path: Vec<usize>,
    pub rect: LayoutRect,
    pub collapsed: bool,
    pub peek: Option<Peek>,
}

/// A divider between two open children. Collapsed strips between them move with it.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutHandle {
    /// The divider sits after this child.
    pub gap: usize,
    pub path: Vec<usize>,
    pub split: TileSplit,
    /// Shares a drag starts from. Shares clamped by minimums match their pixels.
    pub sizes: Vec<f64>,
    pub a: usize,
    pub b: usize,
    pub rect: LayoutRect,
    pub child_rects: Vec<LayoutRect>,
    pub extent_px: f64,
    /// Pixels the open shares divide: their own lengths plus the strips they fund.
    pub share_space_px: f64,
    /// Each child's minimum along the split axis, as if it were open.
    pub minimums: Vec<f64>,
    /// Pixels each open child gives to the strips it holds.
    pub funded_px: Vec<f64>,
}

impl LayoutHandle {
    /// Center along the axis the divider moves on.
    pub fn center(&self) -> f64 {
        self.rect.start(self.split.dir) + self.rect.length(self.split.dir) / 2.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplitSpace {
    pub share_space_px: f64,
    pub total_share: f64,
}

#[derive(Clone, Debug, Default)]
pub struct TileLayout {
    /// Every tile's box; tabs of one group share their group's.
    pub tiles: HashMap<String, LayoutRect>,
    pub slots: Vec<LayoutSlot>,
    pub handles: Vec<LayoutHandle>,
    pub split_spaces: BTreeMap<Vec<usize>, SplitSpace>,
}

impl TileLayout {
    pub fn slot_of(&self, id: &str) -> Option<&LayoutSlot> {
        self.slots.iter().find(|entry| entry.slot.contains(id))
    }
}

struct Distribution {
    px: Vec<f64>,
    clamped: bool,
}

/// Splits `space` by share above each minimum. Minimums that overflow shrink in proportion.
fn distribute(shares: &[f64], minima: &[f64], space: f64) -> Distribution {
    let minimum_total: f64 = minima.iter().sum();
    if minimum_total >= space && minimum_total > 0.0 {
        return Distribution {
            px: minima
                .iter()
                .map(|min| space * min / minimum_total)
                .collect(),
            clamped: true,
        };
    }
    let mut px = vec![0.0; shares.len()];
    let mut pending: BTreeSet<usize> = (0..shares.len()).collect();
    let mut remaining = space;
    let mut clamped = false;
    while !pending.is_empty() {
        let total: f64 = pending.iter().map(|&i| shares[i]).sum();
        let short: Vec<usize> = pending
            .iter()
            .copied()
            .filter(|&i| remaining * shares[i] / total < minima[i])
            .collect();
        if short.is_empty() {
            for &i in &pending {
                px[i] = remaining * shares[i] / total;
            }
            break;
        }
        clamped = true;
        for i in short {
            px[i] = minima[i];
            remaining -= minima[i];
            pending.remove(&i);
        }
    }
    Distribution { px, clamped }
}

/// Smallest size that keeps every tile's minimum. Collapsed slots count as strips.
pub fn minimum_size(node: &TileNode, options: &TileLayoutOptions) -> TileSize {
    measure_minimum(node, options, false)
}

fn measure_minimum(node: &TileNode, options: &TileLayoutOptions, open: bool) -> TileSize {
    let split = match node {
        TileNode::Slot(slot) => {
            return slot.tabs.iter().map(|id| options.minimum_of(id)).fold(
                TileSize::default(),
                |max, min| TileSize {
                    width: max.width.max(min.width),
                    height: max.height.max(min.height),
                },
            );
        }
        TileNode::Split(split) => split,
    };
    let collapsed = if open {
        BTreeSet::new()
    } else {
        collapsed_indices(split)
    };
    let mut along = options.gap_px * split.children.len().saturating_sub(1) as f64;
    let mut across: f64 = 0.0;
    for (index, child) in split.children.iter().enumerate() {
        let min = measure_minimum(child, options, open);
        along += if collapsed.contains(&index) {
            options.thickness(split.dir)
        } else {
            min.along(split.dir)
        };
        across = across.max(min.across(split.dir));
    }
    TileSize::from_axes(split.dir, along, across)
}

/// Pixels along one split's axis. `shown` is `None` for a collapsed child.
struct Lengths {
    holders: BTreeMap<usize, usize>,
    shown: Vec<Option<f64>>,
    gap_px: f64,
    funded_px: Vec<f64>,
    allocated: Vec<f64>,
    own: Option<Distribution>,
    open_minimums: Vec<f64>,
}

fn lengths(
    split: &TileSplit,
    rect: LayoutRect,
    options: &TileLayoutOptions,
    shrinks: bool,
) -> Lengths {
    let dir = split.dir;
    let count = split.children.len();
    let collapsed = collapsed_indices(split);
    let holders = if shrinks {
        BTreeMap::new()
    } else {
        share_holders(split)
    };
    let shown: Vec<Option<f64>> = view_shares(split, &holders)
        .into_iter()
        .enumerate()
        .map(|(i, share)| (!collapsed.contains(&i)).then_some(share))
        .collect();
    let gaps = count.saturating_sub(1).max(1) as f64;
    let gap_px = options.gap_px.min(rect.length(dir) / gaps);
    let available = (rect.length(dir) - gap_px * gaps).max(0.0);
    let folds = collapsed.len() as f64;
    let bar = options.thickness(dir).min(available / folds.max(1.0));
    let mut strips = vec![0.0; count];
    for &holder in holders.values() {
        strips[holder] += bar;
    }
    // Own pixels ignore folds, so a toggle moves only the toggled slot and its holder.
    let open_minimums: Vec<f64> = split
        .children
        .iter()
        .map(|child| measure_minimum(child, options, true).along(dir))
        .collect();
    let open: Vec<f64> = shown.iter().map(|share| share.unwrap_or(0.0)).collect();
    let shown_minimums = || -> Vec<f64> {
        split
            .children
            .iter()
            .enumerate()
            .map(|(i, child)| {
                if collapsed.contains(&i) {
                    0.0
                } else {
                    minimum_size(child, options).along(dir)
                }
            })
            .collect()
    };
    let with_bars = |px: &[f64]| -> Vec<f64> {
        px.iter()
            .enumerate()
            .map(|(i, px)| if collapsed.contains(&i) { bar } else { *px })
            .collect()
    };
    let open_space = (available - folds * bar).max(0.0);
    if shrinks {
        let own = distribute(&open, &shown_minimums(), open_space);
        return Lengths {
            allocated: with_bars(&own.px),
            own: collapsed.is_empty().then_some(own),
            holders,
            shown,
            gap_px,
            funded_px: strips,
            open_minimums,
        };
    }
    if open_minimums.iter().sum::<f64>() <= available {
        let own = distribute(&split.sizes, &open_minimums, available);
        let mut allocated = with_bars(&own.px);
        for (&index, &holder) in &holders {
            allocated[holder] += own.px[index] - bar;
        }
        // A strip wider than its slot's own pixels could push its holder below the minimum.
        if holders
            .values()
            .all(|&holder| allocated[holder] >= open_minimums[holder])
        {
            return Lengths {
                holders,
                shown,
                gap_px,
                funded_px: strips,
                allocated,
                own: Some(own),
                open_minimums,
            };
        }
    }
    // Too small for every slot open at its minimum: fit the shown shares instead.
    let share_per_px = if available > 0.0 {
        open.iter().sum::<f64>() / available
    } else {
        0.0
    };
    let debited: Vec<f64> = open
        .iter()
        .zip(&strips)
        .map(|(share, strip)| (share - strip * share_per_px).max(0.0))
        .collect();
    // Strips filling the whole split leave nothing to debit.
    let funds = debited.iter().any(|share| *share > 0.0);
    let fitted = distribute(
        if funds { &debited } else { &open },
        &shown_minimums(),
        open_space,
    );
    Lengths {
        allocated: with_bars(&fitted.px),
        holders,
        shown,
        gap_px,
        funded_px: if funds { strips } else { vec![0.0; count] },
        own: None,
        open_minimums,
    }
}

fn peek_extent(rect: LayoutRect, edge: CollapseEdge, size: TileSize) -> f64 {
    match edge {
        DockSide::Left => size.width - rect.x - rect.width,
        DockSide::Right => rect.x,
        DockSide::Top => size.height - rect.y - rect.height,
        DockSide::Bottom => rect.y,
    }
    .max(0.0)
}

pub fn compute_tile_layout(
    root: Option<&TileNode>,
    size: TileSize,
    options: &TileLayoutOptions,
) -> TileLayout {
    let bounds = TileSize {
        width: size.width.max(0.0),
        height: size.height.max(0.0),
    };
    let mut pass = LayoutPass {
        options,
        bounds,
        layout: TileLayout::default(),
    };
    if let Some(root) = root {
        pass.visit(root, LayoutRect::from_size(bounds), &mut Vec::new(), None);
    }
    pass.layout
}

struct LayoutPass<'a> {
    options: &'a TileLayoutOptions,
    bounds: TileSize,
    layout: TileLayout,
}

impl LayoutPass<'_> {
    /// `fold` is the peek edge of a collapsed node.
    fn visit(
        &mut self,
        node: &TileNode,
        rect: LayoutRect,
        path: &mut Vec<usize>,
        fold: Option<CollapseEdge>,
    ) {
        match node {
            TileNode::Slot(slot) => {
                for id in &slot.tabs {
                    self.layout.tiles.insert(id.clone(), rect);
                }
                self.layout.slots.push(LayoutSlot {
                    slot: slot.clone(),
                    path: path.clone(),
                    rect,
                    collapsed: fold.is_some(),
                    peek: fold.map(|edge| Peek {
                        edge,
                        extent_px: peek_extent(rect, edge, self.bounds),
                    }),
                });
            }
            TileNode::Split(split) => self.visit_split(split, rect, path),
        }
    }

    fn visit_split(&mut self, stored: &TileSplit, rect: LayoutRect, path: &mut Vec<usize>) {
        let mut split = stored.clone();
        if let Some(draft) = &self.options.draft
            && draft.path == *path
            && draft.sizes.len() == split.sizes.len()
        {
            split.sizes.clone_from(&draft.sizes);
        }
        let dir = split.dir;
        let shrinks =
            self.options.column_collapse_shrinks && path.is_empty() && dir == SplitDir::Column;
        let measured = lengths(&split, rect, self.options, shrinks);
        let shown = &measured.shown;
        let share_space_px: f64 = (0..shown.len())
            .filter(|&i| shown[i].is_some())
            .map(|i| measured.allocated[i] + measured.funded_px[i])
            .sum();
        let total_share: f64 = shown.iter().flatten().sum();
        self.layout.split_spaces.insert(
            path.clone(),
            SplitSpace {
                share_space_px,
                total_share,
            },
        );
        let sizes = drag_shares(&split, &measured, share_space_px, total_share, shrinks);

        let mut offset = rect.start(dir);
        let child_rects: Vec<LayoutRect> = measured
            .allocated
            .iter()
            .map(|&length| {
                let child = rect.with_span(dir, offset, length);
                offset += length + measured.gap_px;
                child
            })
            .collect();
        let peek_holders = if shrinks {
            share_holders(&split)
        } else {
            measured.holders.clone()
        };
        let mut before = None;
        for (index, child) in split.children.iter().enumerate() {
            let fold = shown[index]
                .is_none()
                .then(|| peek_edge_of(dir, index, &peek_holders))
                .flatten();
            path.push(index);
            self.visit(child, child_rects[index], path, fold);
            path.pop();
            if shown[index].is_some() {
                before = Some(index);
            }
            let after = (index + 1..shown.len()).find(|&i| shown[i].is_some());
            if let (Some(a), Some(b)) = (before, after) {
                let end = child_rects[index].start(dir) + child_rects[index].length(dir);
                self.layout.handles.push(LayoutHandle {
                    gap: index,
                    path: path.clone(),
                    split: stored.clone(),
                    sizes: sizes.clone(),
                    a,
                    b,
                    rect: child_rects[index].with_span(dir, end, measured.gap_px),
                    child_rects: child_rects.clone(),
                    extent_px: rect.length(dir),
                    share_space_px,
                    minimums: measured.open_minimums.clone(),
                    funded_px: measured.funded_px.clone(),
                });
            }
        }
    }
}

/// Unclamped shares stay as stored; clamped ones resync to their pixels.
fn drag_shares(
    split: &TileSplit,
    measured: &Lengths,
    share_space_px: f64,
    total_share: f64,
    shrinks: bool,
) -> Vec<f64> {
    let to_share = |px: f64| px * total_share / share_space_px;
    let basis: Vec<f64> = match &measured.own {
        Some(own) if own.clamped => own.px.iter().map(|px| to_share(*px)).collect(),
        Some(_) => split.sizes.clone(),
        None => (0..split.sizes.len())
            .map(|i| match measured.shown[i] {
                None => split.sizes[i],
                Some(_) => to_share(measured.allocated[i] + measured.funded_px[i]),
            })
            .collect(),
    };
    if share_space_px <= 0.0 || !basis.iter().all(|share| is_share(*share)) {
        return split.sizes.clone();
    }
    if measured.own.is_some() || shrinks {
        basis
    } else {
        own_shares(&basis, &measured.holders)
    }
}
