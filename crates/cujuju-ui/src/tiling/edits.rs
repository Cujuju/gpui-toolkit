//! Edits the workspace and its tiles apply to the layout.
use super::options::{CenterAction, CenterActionKind, CenterDrop, TileDrop, TilingEvent};
use super::workspace::TilingWorkspace;
use crate::popup_menu::{PopupItem, PopupMenu, PopupPlace};
use cujuju_workspace::tiling::{
    CollapseBlock, CollapseEdge, CollapsePermission, DropZone, TileNode, TreeEdit,
    can_collapse_alone, can_expand_alone, collapse_slot_alone, expand_slot_alone, move_tab,
    set_active_tab,
};
use gpui::{Anchor, AppContext, Context, Pixels, Point, SharedString, Window};

const SWAP_BLOCKED: &str = "The tiles do not fit swapped";
const TABS_OFF: &str = "Tab groups are off";
const TAB_BLOCKED: &str = "The tabs do not fit here";

impl TilingWorkspace {
    pub(super) fn apply(&mut self, edit: TreeEdit, cx: &mut Context<Self>) {
        let resized = edit.height_px.is_some() && edit.height_px != self.height_px;
        if edit.root == self.layout && !resized {
            return;
        }
        self.layout = edit.root;
        self.height_px = edit.height_px.or(self.height_px);
        self.prune();
        cx.emit(TilingEvent::LayoutChanged);
        cx.notify();
    }

    /// Applies a tree that may need more height than the workspace has.
    pub(super) fn restructure(&mut self, next: TileNode, cx: &mut Context<Self>) {
        if self.layout.as_ref() != Some(&next) {
            let edit = self
                .geometry()
                .finish(self.layout.as_ref(), Some(next), None);
            self.apply(edit, cx);
        }
    }

    /// Applies a tree edit that never changes the height.
    fn change(&mut self, edit: impl FnOnce(&TileNode) -> TileNode, cx: &mut Context<Self>) {
        if let Some(root) = &self.layout {
            let root = Some(edit(root));
            self.apply(
                TreeEdit {
                    root,
                    height_px: None,
                },
                cx,
            );
        }
    }

    pub fn remove(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(root) = self.layout.as_ref().filter(|r| r.find_slot(id).is_some()) else {
            return;
        };
        let edit = self.geometry().remove(root, id);
        self.apply(edit, cx);
    }

    pub fn select_tab(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(slot) = self.layout.as_ref().and_then(|root| root.find_slot(id)) else {
            return;
        };
        let index = slot.slot.tabs().iter().position(|tab| tab == id);
        if let Some(index) = index {
            self.change(|root| set_active_tab(root, id, index), cx);
        }
    }

    pub fn move_tab(&mut self, id: &str, to_index: usize, cx: &mut Context<Self>) {
        self.change(|root| move_tab(root, id, to_index), cx);
    }

    /// Whether `id` may fold toward `edge`, or why not.
    pub fn can_collapse(&self, id: &str, edge: CollapseEdge) -> CollapsePermission {
        self.ask(|root| self.geometry().can_collapse(root, id, edge))
    }

    fn ask(&self, check: impl FnOnce(&TileNode) -> CollapsePermission) -> CollapsePermission {
        match &self.layout {
            _ if self.options.collapse.is_none() => Err(CollapseBlock::Disabled),
            Some(root) => check(root),
            None => Err(CollapseBlock::TileNotFound),
        }
    }

    /// Folds toward `edge`, or reopens with `None`.
    pub fn set_collapsed(&mut self, id: &str, edge: Option<CollapseEdge>, cx: &mut Context<Self>) {
        if self.options.collapse.is_none() {
            return;
        }
        if let Some(root) = &self.layout {
            let edit = self.geometry().set_collapsed(root, id, edge);
            self.apply(edit, cx);
        }
    }

    fn ask_alone(&self, check: impl FnOnce(&TileNode) -> CollapsePermission) -> CollapsePermission {
        if self.options.pushes() {
            return Err(CollapseBlock::PushCollapsesOne);
        }
        self.ask(check)
    }

    pub fn can_expand_alone(&self, id: &str) -> CollapsePermission {
        self.ask_alone(|root| can_expand_alone(root, id))
    }

    /// Opens this slot and rolls its siblings toward it.
    pub fn expand_alone(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.can_expand_alone(id).is_ok() {
            self.change(|root| expand_slot_alone(root, id), cx);
        }
    }

    pub fn can_collapse_alone(&self, id: &str) -> CollapsePermission {
        self.ask_alone(|root| can_collapse_alone(root, id))
    }

    /// Folds this slot and opens its siblings.
    pub fn collapse_alone(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.can_collapse_alone(id).is_ok() {
            self.change(|root| collapse_slot_alone(root, id), cx);
        }
    }

    fn plan(&self, moved: &str, drop: &TileDrop) -> Option<TreeEdit> {
        let root = self.layout.as_ref()?;
        if drop.tab {
            self.geometry().plan_merge(root, moved, &drop.target_id)
        } else {
            self.geometry()
                .plan_drop(root, moved, &drop.target_id, drop.zone)
        }
    }

    /// Whether a release here would do anything. The center needs one enabled action.
    pub(super) fn can_drop(&self, moved: &str, drop: &TileDrop, cx: &gpui::App) -> bool {
        if drop.zone != DropZone::Center || drop.tab {
            return self.plan(moved, drop).is_some();
        }
        let center = CenterDrop {
            moved_id: moved.to_owned(),
            target_id: drop.target_id.clone(),
        };
        self.options
            .center_actions()
            .iter()
            .any(|action| self.center_block(action, &center, cx).is_none())
    }

    fn center_tile_drop(drop: &CenterDrop, tab: bool) -> TileDrop {
        TileDrop {
            target_id: drop.target_id.clone(),
            zone: DropZone::Center,
            tab,
        }
    }

    /// Why a center action cannot run on this drop.
    fn center_block(
        &self,
        action: &CenterAction,
        drop: &CenterDrop,
        cx: &gpui::App,
    ) -> Option<SharedString> {
        let fits = |tab| {
            self.plan(&drop.moved_id, &Self::center_tile_drop(drop, tab))
                .is_some()
        };
        match &action.kind {
            CenterActionKind::Swap => (!fits(false)).then(|| SWAP_BLOCKED.into()),
            CenterActionKind::Tab if !self.options.tabs => Some(TABS_OFF.into()),
            CenterActionKind::Tab => (!fits(true)).then(|| TAB_BLOCKED.into()),
            CenterActionKind::Custom(handler) => handler.disabled_reason(drop, cx),
        }
    }

    fn run_center(
        &mut self,
        action: &CenterAction,
        drop: &CenterDrop,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &action.kind {
            CenterActionKind::Custom(handler) => {
                let (handler, drop) = (handler.clone(), drop.clone());
                window.defer(cx, move |window, cx| handler.run(&drop, window, cx));
            }
            kind => {
                let tab = matches!(kind, CenterActionKind::Tab);
                if let Some(edit) = self.plan(&drop.moved_id, &Self::center_tile_drop(drop, tab)) {
                    self.apply(edit, cx);
                }
            }
        }
    }

    /// Applies a finished drag. Several center actions open a menu at the pointer.
    pub(super) fn drop_tile(
        &mut self,
        moved: &str,
        drop: &TileDrop,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if drop.zone != DropZone::Center || drop.tab {
            if let Some(edit) = self.plan(moved, drop) {
                self.apply(edit, cx);
            }
            return;
        }
        let center = CenterDrop {
            moved_id: moved.to_owned(),
            target_id: drop.target_id.clone(),
        };
        let actions = self.options.center_actions();
        if let [only] = actions.as_slice() {
            if self.center_block(only, &center, cx).is_none() {
                self.run_center(only, &center, window, cx);
            }
            return;
        }
        let this = cx.weak_entity();
        let items = actions
            .into_iter()
            .map(|action| {
                let disabled = self.center_block(&action, &center, cx);
                let (this, center) = (this.clone(), center.clone());
                let icon = action.icon.clone();
                let mut item = PopupItem::new(action.label.clone(), move |window, cx| {
                    this.update(cx, |this, cx| {
                        this.run_center(&action, &center, window, cx);
                    })
                    .ok();
                });
                item.icon = icon;
                item.disabled = disabled;
                item
            })
            .collect();
        let place = PopupPlace {
            position,
            corner: Anchor::TopLeft,
        };
        let restore = window.focused(cx);
        let menu = cx.new(|cx| PopupMenu::new("Drop tile", items, place, restore, window, cx));
        self.show_menu(menu, window, cx);
    }
}
