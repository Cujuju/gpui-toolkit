//! What a host needs to render one tile.
use super::workspace::TilingWorkspace;
use cujuju_workspace::tiling::{CollapseEdge, CollapsePermission, LayoutRect, Peek};
use gpui::{
    App, Entity, InteractiveElement, IntoElement, MouseButton, MouseDownEvent, Styled, Window,
    canvas,
};

/// The tabs sharing a tile's slot.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TabGroup {
    pub ids: Vec<String>,
    pub active: usize,
}

/// One tile as it is drawn this frame, and the edits its header offers.
#[derive(Clone)]
pub struct TileContext {
    pub id: String,
    /// The tile's box in workspace pixels.
    pub rect: LayoutRect,
    pub dragging: bool,
    pub tabs: Option<TabGroup>,
    /// The edge the slot is folded toward, or `None` when open.
    pub collapsed: Option<CollapseEdge>,
    /// Where a folded slot's content may open over its neighbors.
    pub peek: Option<Peek>,
    pub raised: bool,
    pub(super) workspace: Entity<TilingWorkspace>,
}

impl TileContext {
    /// Call from the grip's `on_mouse_down`. A drag docks the tile; a click stays a click.
    pub fn start_move(&self, event: &MouseDownEvent, window: &mut Window, cx: &mut App) {
        self.workspace
            .update(cx, |this, cx| this.press_grip(&self.id, event, window, cx));
    }

    /// Fills its positioned parent, where a drop joins this tile's slot as a tab.
    pub fn tab_target(&self) -> impl IntoElement + use<> {
        let (id, workspace) = (self.id.clone(), self.workspace.downgrade());
        canvas(
            move |bounds, _, cx| {
                workspace
                    .update(cx, |this, _| this.tab_targets.insert(id, bounds))
                    .ok();
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    pub fn remove(&self, cx: &mut App) {
        self.workspace
            .update(cx, |this, cx| this.remove(&self.id, cx));
    }

    /// Whether the slot may fold toward `edge`, or why not.
    pub fn can_collapse(&self, edge: CollapseEdge, cx: &App) -> CollapsePermission {
        self.workspace.read(cx).can_collapse(&self.id, edge)
    }

    /// Folds toward `edge`, or reopens with `None`.
    pub fn set_collapsed(&self, edge: Option<CollapseEdge>, cx: &mut App) {
        self.workspace
            .update(cx, |this, cx| this.set_collapsed(&self.id, edge, cx));
    }

    pub fn can_expand_alone(&self, cx: &App) -> CollapsePermission {
        self.workspace.read(cx).can_expand_alone(&self.id)
    }

    pub fn expand_alone(&self, cx: &mut App) {
        self.workspace
            .update(cx, |this, cx| this.expand_alone(&self.id, cx));
    }

    pub fn can_collapse_alone(&self, cx: &App) -> CollapsePermission {
        self.workspace.read(cx).can_collapse_alone(&self.id)
    }

    pub fn collapse_alone(&self, cx: &mut App) {
        self.workspace
            .update(cx, |this, cx| this.collapse_alone(&self.id, cx));
    }

    /// Paints this tile over its neighbors, such as while a folded tile peeks.
    pub fn set_raised(&self, raised: bool, cx: &mut App) {
        self.workspace.update(cx, |this, cx| {
            let changed = if raised {
                this.raised.insert(self.id.clone())
            } else {
                this.raised.remove(&self.id)
            };
            if changed {
                cx.notify();
            }
        });
    }

    pub fn workspace(&self) -> &Entity<TilingWorkspace> {
        &self.workspace
    }
}

/// Keeps a control inside a grip from starting a tile drag.
pub fn no_drag<E: InteractiveElement>(control: E) -> E {
    control.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}
