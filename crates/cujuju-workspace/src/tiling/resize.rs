//! Divider moves, snapping, alignment guides and the percentages shown during a drag.

use super::collapse::{collapsed_indices, held_by, share_holders, trade_shares, view_shares};
use super::geometry::{LayoutRect, TileSize};
use super::layout::{LayoutHandle, TileLayoutOptions, compute_tile_layout};
use super::tree::{EVEN_SPLIT_PARTS, MIN_SHARE_RATIO, SplitDir, TileNode, TileSplit, largest};

/// Saved shares land on 0.5% of the split, so equal percents give equal layouts.
pub const RESIZE_STEP_RATIO: f64 = 0.005;
/// One arrow press moves 1% of the split.
pub const RESIZE_KEY_STEPS: i32 = 2;
/// Pointer distance at which a divider locks onto another layout's divider.
pub const GUIDE_SNAP_PX: f64 = 6.0;
/// Absorbs float error so a bound sitting on a step counts as on it.
const STEP_EPSILON: f64 = 1e-9;
const TENTHS_PER_WHOLE: f64 = 1000.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResizeSnap {
    /// Follows the pointer.
    Free,
    /// Lands on the closest step.
    Nearest,
    /// Moves whole steps from the current one.
    By(i32),
}

fn snapped_share(
    current: f64,
    target: f64,
    step: f64,
    range: (f64, f64),
    snap: ResizeSnap,
) -> Option<f64> {
    let wanted = match snap {
        ResizeSnap::Free => return None,
        ResizeSnap::Nearest => (target / step).round(),
        ResizeSnap::By(steps) => (current / step).round() + f64::from(steps),
    };
    let lowest = (range.0 / step - STEP_EPSILON).ceil();
    let highest = (range.1 / step + STEP_EPSILON).floor();
    (lowest <= highest).then(|| wanted.clamp(lowest, highest) * step)
}

/// Moves a divider: on-screen share passes between its two open sides, each kept at its minimum.
/// A side holding strips keeps their pixels and spends their come-back shares last.
pub fn resized_shares(handle: &LayoutHandle, delta_px: f64, snap: ResizeSnap) -> Vec<f64> {
    // A move that changes nothing keeps the stored shares; only movement resyncs them.
    move_divider(handle, delta_px, snap).unwrap_or_else(|| handle.split.sizes.clone())
}

fn move_divider(handle: &LayoutHandle, delta_px: f64, snap: ResizeSnap) -> Option<Vec<f64>> {
    let (a, b) = (handle.a, handle.b);
    let split = TileSplit {
        sizes: handle.sizes.clone(),
        ..handle.split.clone()
    };
    let collapsed = collapsed_indices(&split);
    if collapsed.contains(&a) || collapsed.contains(&b) || handle.share_space_px <= 0.0 {
        return None;
    }
    let holders = share_holders(&split);
    let view = view_shares(&split, &holders);
    let total: f64 = (0..view.len())
        .filter(|i| !collapsed.contains(i))
        .map(|i| view[i])
        .sum();
    if total <= 0.0 {
        return None;
    }
    let px_per_share = handle.share_space_px / total;
    let ratio_floor = largest(&split.sizes).max(view[a] + view[b]) * MIN_SHARE_RATIO;
    // Every own share keeps its slot's minimum, so a reopen never squeezes a neighbor.
    let floors: Vec<f64> = handle
        .minimums
        .iter()
        .map(|min| ratio_floor.max(min / px_per_share))
        .collect();
    let view_floor = |i: usize| {
        let held: f64 = held_by(i, &holders).iter().map(|&held| floors[held]).sum();
        ((handle.minimums[i] + handle.funded_px[i]) / px_per_share).max(floors[i] + held)
    };
    // Untouched shares bound the largest share the saved-ratio floor allows.
    let maximum = split
        .sizes
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != a && *i != b)
        .map(|(_, share)| share / MIN_SHARE_RATIO)
        .fold(f64::INFINITY, f64::min);
    let low = (view_floor(a) - view[a]).max(split.sizes[b] - maximum);
    let high = (view[b] - view_floor(b)).min(maximum - split.sizes[a]);
    if low > high {
        return None;
    }
    let current = view[a];
    let free = (delta_px / px_per_share).clamp(low, high);
    let delta = snapped_share(
        current,
        current + free,
        RESIZE_STEP_RATIO * total,
        (current + low, current + high),
        snap,
    )
    .map_or(free, |share| share - current);
    // Clamping or snapping back into bounds never moves a divider against the push.
    let pushed = match snap {
        ResizeSnap::By(steps) => f64::from(steps),
        _ => delta_px,
    };
    if delta * pushed <= 0.0 {
        return None;
    }
    let (gainer, loser) = if delta > 0.0 { (a, b) } else { (b, a) };
    Some(trade_shares(
        &split.sizes,
        &holders,
        gainer,
        loser,
        delta.abs(),
        &floors,
    ))
}

/// Shares that give both sides of a divider the same length.
pub fn equalized_shares(handle: &LayoutHandle) -> Vec<f64> {
    let length = |index: usize| handle.child_rects[index].length(handle.split.dir);
    let delta = (length(handle.b) - length(handle.a)) / EVEN_SPLIT_PARTS;
    resized_shares(handle, delta, ResizeSnap::Free)
}

/// Another layout whose dividers a drag lines up with.
#[derive(Clone, Debug)]
pub struct AlignLayout {
    pub name: String,
    pub layout: Option<TileNode>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResizeGuide {
    pub position_px: f64,
    pub name: String,
}

fn cross_overlaps(a: LayoutRect, b: LayoutRect, dir: SplitDir) -> bool {
    match dir {
        SplitDir::Row => a.y < b.y + b.height && b.y < a.y + a.height,
        SplitDir::Column => a.x < b.x + b.width && b.x < a.x + a.width,
    }
}

/// Same-axis dividers of other layouts at this workspace's size that span the dragged one.
pub fn resize_guides(
    others: &[AlignLayout],
    handle: &LayoutHandle,
    size: TileSize,
    options: impl Fn(&TileNode) -> TileLayoutOptions,
) -> Vec<ResizeGuide> {
    let dir = handle.split.dir;
    let mut guides = Vec::new();
    for other in others {
        let Some(layout) = &other.layout else {
            continue;
        };
        for entry in compute_tile_layout(Some(layout), size, &options(layout)).handles {
            if entry.split.dir == dir && cross_overlaps(entry.rect, handle.rect, dir) {
                guides.push(ResizeGuide {
                    position_px: entry.center(),
                    name: other.name.clone(),
                });
            }
        }
    }
    guides
}

/// The guide closest to `position_px` within the snap distance.
pub fn nearest_guide(guides: &[ResizeGuide], position_px: f64) -> Option<&ResizeGuide> {
    let distance = |guide: &ResizeGuide| (guide.position_px - position_px).abs();
    guides
        .iter()
        .filter(|guide| distance(guide) <= GUIDE_SNAP_PX)
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

/// Largest-remainder rounding to tenths of a percent, so shown percents total 100.0.
pub fn percent_tenths(shares: &[f64]) -> Vec<u32> {
    let total: f64 = shares.iter().sum();
    if total <= 0.0 {
        return vec![0; shares.len()];
    }
    let exact: Vec<f64> = shares
        .iter()
        .map(|share| share / total * TENTHS_PER_WHOLE)
        .collect();
    let mut tenths: Vec<u32> = exact.iter().map(|value| value.floor() as u32).collect();
    let mut order: Vec<usize> = (0..shares.len()).collect();
    order.sort_by(|&x, &y| exact[y].fract().total_cmp(&exact[x].fract()));
    let missing = (TENTHS_PER_WHOLE as u32).saturating_sub(tenths.iter().sum());
    for index in order.into_iter().take(missing as usize) {
        tenths[index] += 1;
    }
    tenths
}

/// On-screen percentages of a split under `shares`; `None` marks a collapsed child.
pub fn readout_tenths(split: &TileSplit, shares: &[f64]) -> Vec<Option<u32>> {
    let shown = TileSplit {
        sizes: shares.to_vec(),
        ..split.clone()
    };
    let collapsed = collapsed_indices(&shown);
    let view: Vec<f64> = view_shares(&shown, &share_holders(&shown))
        .into_iter()
        .enumerate()
        .map(|(i, share)| if collapsed.contains(&i) { 0.0 } else { share })
        .collect();
    percent_tenths(&view)
        .into_iter()
        .enumerate()
        .map(|(i, tenths)| (!collapsed.contains(&i)).then_some(tenths))
        .collect()
}
