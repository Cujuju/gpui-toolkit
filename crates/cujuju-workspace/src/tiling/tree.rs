//! The tile tree: splits divide space between children by share; slots hold one or more tabs.
//! Every edit returns a canonical tree and leaves its input untouched.

/// Keeps a saved tile from becoming effectively invisible.
pub const MIN_SHARE_RATIO: f64 = 0.000_001;
/// Fraction of a tile from an edge that counts as that edge; the rest is the center.
pub const DOCK_EDGE_SHARE: f64 = 0.25;
pub(super) const UNIT_SHARE: f64 = 1.0;
pub(super) const EVEN_SPLIT_PARTS: f64 = 2.0;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SplitDir {
    Row,
    Column,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DockSide {
    Left,
    Right,
    Top,
    Bottom,
}

impl DockSide {
    pub const ALL: [Self; 4] = [Self::Left, Self::Right, Self::Top, Self::Bottom];

    /// The axis a split beside this edge, or a collapse toward it, runs along.
    pub fn axis(self) -> SplitDir {
        match self {
            Self::Left | Self::Right => SplitDir::Row,
            Self::Top | Self::Bottom => SplitDir::Column,
        }
    }

    pub(super) fn cross_axis(self) -> SplitDir {
        match self.axis() {
            SplitDir::Row => SplitDir::Column,
            SplitDir::Column => SplitDir::Row,
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
        }
    }

    pub(super) fn at_start(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }
}

/// The edge a slot folds toward. Its space goes to an open neighbor on the other side.
pub type CollapseEdge = DockSide;

/// `Center` targets the slot itself: a moved tile swaps with it or joins it as a tab.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum DropZone {
    Side(DockSide),
    Center,
}

impl DropZone {
    pub const ALL: [Self; 5] = [
        Self::Side(DockSide::Left),
        Self::Side(DockSide::Right),
        Self::Side(DockSide::Top),
        Self::Side(DockSide::Bottom),
        Self::Center,
    ];
    pub const SIDES: [Self; 4] = [
        Self::Side(DockSide::Left),
        Self::Side(DockSide::Right),
        Self::Side(DockSide::Top),
        Self::Side(DockSide::Bottom),
    ];
}

/// Shares given to the target and to the inserted tile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InsertionShares {
    pub target: f64,
    pub inserted: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TileCollapse {
    pub edge: CollapseEdge,
    /// Push mode's top-level column: the height reopening restores.
    pub come_back_px: Option<f64>,
}

impl TileCollapse {
    pub fn toward(edge: CollapseEdge) -> Self {
        Self {
            edge,
            come_back_px: None,
        }
    }
}

/// One place in the layout, holding one tile or a group of tabs. Never empty.
#[derive(Clone, Debug, PartialEq)]
pub struct TileSlot {
    pub(super) tabs: Vec<String>,
    pub(super) active: usize,
    pub(super) collapsed: Option<TileCollapse>,
    pub(super) last_collapse_edge: Option<CollapseEdge>,
}

impl TileSlot {
    pub fn tile(id: impl Into<String>) -> Self {
        Self {
            tabs: vec![id.into()],
            active: 0,
            collapsed: None,
            last_collapse_edge: None,
        }
    }

    /// Returns `None` without tabs. An active index past the end selects the last tab.
    pub fn group(active: usize, tabs: impl IntoIterator<Item = impl Into<String>>) -> Option<Self> {
        let tabs: Vec<String> = tabs.into_iter().map(Into::into).collect();
        let active = active.min(tabs.len().checked_sub(1)?);
        Some(Self {
            tabs,
            active,
            collapsed: None,
            last_collapse_edge: None,
        })
    }

    pub fn with_collapse(mut self, collapse: TileCollapse) -> Self {
        self.collapsed = Some(collapse);
        self
    }

    pub fn with_last_collapse_edge(mut self, edge: CollapseEdge) -> Self {
        self.last_collapse_edge = Some(edge);
        self
    }

    /// The id that addresses this slot: its active tab.
    pub fn key(&self) -> &str {
        &self.tabs[self.active]
    }

    pub fn tabs(&self) -> &[String] {
        &self.tabs
    }

    pub fn active(&self) -> usize {
        self.active
    }

    pub fn is_group(&self) -> bool {
        self.tabs.len() > 1
    }

    pub fn contains(&self, id: &str) -> bool {
        self.tabs.iter().any(|tab| tab == id)
    }

    pub fn collapsed(&self) -> Option<TileCollapse> {
        self.collapsed
    }

    /// The edge "collapse alone" reuses.
    pub fn last_collapse_edge(&self) -> Option<CollapseEdge> {
        self.last_collapse_edge
    }

    pub(super) fn expand(&mut self) {
        if let Some(collapse) = self.collapsed.take() {
            self.last_collapse_edge = Some(collapse.edge);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TileSplit {
    pub dir: SplitDir,
    /// One positive share per child; only ratios matter.
    pub sizes: Vec<f64>,
    pub children: Vec<TileNode>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TileNode {
    Slot(TileSlot),
    Split(TileSplit),
}

impl TileNode {
    pub fn tile(id: impl Into<String>) -> Self {
        Self::Slot(TileSlot::tile(id))
    }

    pub fn row(sizes: impl Into<Vec<f64>>, children: impl Into<Vec<Self>>) -> Self {
        Self::split(SplitDir::Row, sizes, children)
    }

    pub fn column(sizes: impl Into<Vec<f64>>, children: impl Into<Vec<Self>>) -> Self {
        Self::split(SplitDir::Column, sizes, children)
    }

    fn split(dir: SplitDir, sizes: impl Into<Vec<f64>>, children: impl Into<Vec<Self>>) -> Self {
        Self::Split(TileSplit {
            dir,
            sizes: sizes.into(),
            children: children.into(),
        })
    }

    pub fn as_slot(&self) -> Option<&TileSlot> {
        match self {
            Self::Slot(slot) => Some(slot),
            Self::Split(_) => None,
        }
    }

    pub fn as_split(&self) -> Option<&TileSplit> {
        match self {
            Self::Slot(_) => None,
            Self::Split(split) => Some(split),
        }
    }

    /// Every tile id in tree order.
    pub fn tile_ids(&self) -> Vec<String> {
        match self {
            Self::Slot(slot) => slot.tabs.clone(),
            Self::Split(split) => split.children.iter().flat_map(Self::tile_ids).collect(),
        }
    }

    pub fn node_at(&self, path: &[usize]) -> Option<&Self> {
        path.iter().try_fold(self, |node, &index| {
            node.as_split().and_then(|split| split.children.get(index))
        })
    }

    pub(super) fn node_at_mut(&mut self, path: &[usize]) -> Option<&mut Self> {
        let mut node = self;
        for &index in path {
            node = match node {
                Self::Split(split) => split.children.get_mut(index)?,
                Self::Slot(_) => return None,
            };
        }
        Some(node)
    }

    /// Any tab's id addresses its slot.
    pub fn find_slot(&self, id: &str) -> Option<SlotLocation<'_>> {
        fn visit<'a>(
            node: &'a TileNode,
            id: &str,
            path: &mut Vec<usize>,
            parent: Option<&'a TileSplit>,
        ) -> Option<SlotLocation<'a>> {
            match node {
                TileNode::Slot(slot) => slot.contains(id).then(|| SlotLocation {
                    slot,
                    path: path.clone(),
                    parent,
                }),
                TileNode::Split(split) => {
                    for (index, child) in split.children.iter().enumerate() {
                        path.push(index);
                        if let Some(found) = visit(child, id, path, Some(split)) {
                            return Some(found);
                        }
                        path.pop();
                    }
                    None
                }
            }
        }
        visit(self, id, &mut Vec::new(), None)
    }
}

#[derive(Clone, Debug)]
pub struct SlotLocation<'a> {
    pub slot: &'a TileSlot,
    pub path: Vec<usize>,
    pub parent: Option<&'a TileSplit>,
}

impl SlotLocation<'_> {
    /// Position within the parent split; zero for a lone slot.
    pub fn index(&self) -> usize {
        self.path.last().copied().unwrap_or(0)
    }

    pub fn parent_path(&self) -> &[usize] {
        &self.path[..self.path.len().saturating_sub(1)]
    }
}

pub(super) fn is_share(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

pub(super) fn largest(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

/// Scales shares so the largest is 1 and none falls below the ratio floor.
pub(super) fn repair_shares(sizes: &[f64]) -> Vec<f64> {
    let max = largest(sizes);
    sizes
        .iter()
        .map(|share| (share / max).max(MIN_SHARE_RATIO))
        .collect()
}

/// Flattens same-direction nesting. A nested split's children divide its share in proportion.
pub fn canonicalize(root: TileNode) -> TileNode {
    let split = match root {
        TileNode::Slot(_) => return root,
        TileNode::Split(split) => split,
    };
    let mut children = Vec::with_capacity(split.children.len());
    let mut sizes = Vec::with_capacity(split.sizes.len());
    for (child, share) in split.children.into_iter().zip(split.sizes) {
        match canonicalize(child) {
            TileNode::Split(nested) if nested.dir == split.dir => {
                let ratios = repair_shares(&nested.sizes);
                let total: f64 = ratios.iter().sum();
                sizes.extend(ratios.iter().map(|ratio| share * (ratio / total)));
                children.extend(nested.children);
            }
            child => {
                children.push(child);
                sizes.push(share);
            }
        }
    }
    if children.len() == 1 {
        return children.remove(0);
    }
    let max = largest(&sizes);
    let unsafe_shares = !sizes.iter().sum::<f64>().is_finite()
        || sizes.iter().any(|share| share / max < MIN_SHARE_RATIO);
    if unsafe_shares {
        sizes = repair_shares(&sizes);
    }
    TileNode::Split(TileSplit {
        dir: split.dir,
        sizes,
        children,
    })
}

/// The zone a point falls in, as fractions (0–1) of the tile's width and height.
pub fn drop_zone_at(allowed: &[DropZone], x: f64, y: f64) -> Option<DropZone> {
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    let distance = |side| match side {
        DockSide::Left => x,
        DockSide::Right => 1.0 - x,
        DockSide::Top => y,
        DockSide::Bottom => 1.0 - y,
    };
    let mut nearest: Option<DockSide> = None;
    for zone in allowed {
        if let DropZone::Side(side) = *zone
            && nearest.is_none_or(|best| distance(side) < distance(best))
        {
            nearest = Some(side);
        }
    }
    let center = allowed.contains(&DropZone::Center)
        && nearest.is_none_or(|side| distance(side) >= DOCK_EDGE_SHARE);
    if center {
        Some(DropZone::Center)
    } else {
        nearest.map(DropZone::Side)
    }
}
