use super::dock_drag::DockDrag;
use super::options::{TilingEvent, TilingOptions};
use super::placement::Placing;
use super::resize_drag::ResizeDrag;
use super::tab_strip::{StripState, TabDrag};
use super::tile::TileContext;
use super::{length, number};
use crate::hooks::{DragReason, EscapeOwner, PointerDrag};
use crate::popup_menu::PopupMenu;
use cujuju_workspace::tiling::{
    PUSH_MIN_TILE_PX, TileLayout, TileLayoutOptions, TileNode, TileSize, WorkspaceGeometry,
    compute_tile_layout, minimum_size,
};
use gpui::{
    AnyElement, App, Bounds, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Pixels,
    Subscription, Window,
};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub(super) type RenderTile = Rc<dyn Fn(&TileContext, &mut Window, &mut App) -> AnyElement>;

/// The one pointer gesture a workspace can own at a time.
#[derive(Default)]
pub(super) enum Gesture {
    #[default]
    Idle,
    Dock(DockDrag),
    Resize(Box<ResizeDrag>),
    Tab(TabDrag),
}

/// Split-pane tiles that the user resizes, drags to re-dock and adds by pointing at a spot.
pub struct TilingWorkspace {
    pub(super) layout: Option<TileNode>,
    /// Push mode's stored height; `None` fills the height the owner gives.
    pub(super) height_px: Option<f64>,
    pub(super) options: TilingOptions,
    pub(super) render_tile: RenderTile,
    /// The workspace box in window coordinates, as last laid out.
    pub(super) bounds: Bounds<Pixels>,
    /// The height the owner gave while minimums did not stretch the box.
    owner_height_px: Option<f64>,
    pub(super) pointer: PointerDrag,
    pub(super) gesture: Gesture,
    pub(super) placing: Option<Placing>,
    pub(super) menu: Option<(Entity<PopupMenu>, Subscription)>,
    pub(super) raised: HashSet<String>,
    /// Header boxes that accept a drop as a tab, by tile id.
    pub(super) tab_targets: HashMap<String, Bounds<Pixels>>,
    pub(super) strips: HashMap<String, StripState>,
    pub(super) tab_focus: HashMap<String, FocusHandle>,
    pub(super) handle_focus: HashMap<String, FocusHandle>,
    /// Extra height kept after a shrinking push drag until it scrolls away.
    pub(super) trail_px: Option<f64>,
    pub(super) escape: EscapeOwner,
    overlay_open: bool,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<TilingEvent> for TilingWorkspace {}

impl TilingWorkspace {
    pub fn new(
        layout: Option<TileNode>,
        options: TilingOptions,
        render_tile: impl Fn(&TileContext, &mut Window, &mut App) -> AnyElement + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let blur = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.end_gesture(DragReason::Blur, window, cx);
                this.cancel_placing(window, cx);
            }
        });
        let id = window.window_handle().window_id();
        let this = cx.weak_entity();
        let intercept = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape" || window.window_handle().window_id() != id {
                return;
            }
            let Ok(escape) = this.read_with(cx, |this, _| this.escape.clone()) else {
                return;
            };
            escape.dismiss(window, cx, |window, cx| {
                this.update(cx, |this, cx| {
                    if this.pointer.active() {
                        this.end_gesture(DragReason::Escape, window, cx);
                    } else {
                        this.cancel_placing(window, cx);
                    }
                })
                .ok();
            });
        });
        Self {
            layout,
            height_px: None,
            options,
            render_tile: Rc::new(render_tile),
            bounds: Bounds::default(),
            owner_height_px: None,
            pointer: PointerDrag::default(),
            gesture: Gesture::Idle,
            placing: None,
            menu: None,
            raised: HashSet::new(),
            tab_targets: HashMap::new(),
            strips: HashMap::new(),
            tab_focus: HashMap::new(),
            handle_focus: HashMap::new(),
            trail_px: None,
            escape: EscapeOwner::new(window, cx),
            overlay_open: false,
            _subscriptions: [blur, intercept],
        }
    }

    pub fn layout(&self) -> Option<&TileNode> {
        self.layout.as_ref()
    }

    pub fn height_px(&self) -> Option<f64> {
        self.height_px
    }

    pub fn options(&self) -> &TilingOptions {
        &self.options
    }

    /// Replaces the layout without emitting [`TilingEvent::LayoutChanged`].
    pub fn set_layout(
        &mut self,
        layout: Option<TileNode>,
        height_px: Option<f64>,
        cx: &mut Context<Self>,
    ) {
        self.layout = layout;
        self.height_px = height_px;
        self.prune();
        cx.notify();
    }

    pub fn configure(&mut self, change: impl FnOnce(&mut TilingOptions), cx: &mut Context<Self>) {
        change(&mut self.options);
        cx.notify();
    }

    /// Drops per-tile view state for tiles that left the layout.
    pub(super) fn prune(&mut self) {
        let ids: HashSet<String> = self
            .layout
            .as_ref()
            .map(TileNode::tile_ids)
            .unwrap_or_default()
            .into_iter()
            .collect();
        self.raised.retain(|id| ids.contains(id));
        self.strips.retain(|id, _| ids.contains(id));
        self.tab_focus.retain(|id, _| ids.contains(id));
    }

    pub(super) fn options_for(&self, root: &TileNode) -> TileLayoutOptions {
        self.options_for_ids(root.tile_ids())
    }

    fn options_for_ids(&self, ids: Vec<String>) -> TileLayoutOptions {
        let strips = self.options.collapse.unwrap_or_default();
        let pushes = self.options.pushes();
        TileLayoutOptions {
            gap_px: self.options.gap_px,
            min_sizes: ids
                .into_iter()
                .map(|id| {
                    let mut min = (self.options.min_size)(&id);
                    if pushes {
                        min.height = min.height.max(PUSH_MIN_TILE_PX);
                    }
                    (id, min)
                })
                .collect(),
            bar_px: strips.bar_px,
            strip_px: strips.strip_px,
            column_collapse_shrinks: pushes,
            draft: None,
        }
    }

    pub(super) fn base_options(&self) -> TileLayoutOptions {
        let mut ids = self
            .layout
            .as_ref()
            .map(TileNode::tile_ids)
            .unwrap_or_default();
        ids.extend(self.placing.iter().map(|placing| placing.id.clone()));
        self.options_for_ids(ids)
    }

    /// The height the tiles' minimums need when the workspace may exceed its owner's height.
    pub(super) fn min_content_px(&self) -> f64 {
        let stretches = self.options.grow_height || self.options.pushes();
        match &self.layout {
            Some(root) if stretches => minimum_size(root, &self.options_for(root)).height,
            _ => 0.0,
        }
    }

    /// Push mode's set height: a live drag's, else the stored one.
    pub(super) fn fixed_height_px(&self) -> Option<f64> {
        if !self.options.pushes() {
            return None;
        }
        self.push_draft().map(|draft| draft.height_px).or_else(|| {
            let floor = self.min_content_px().max(self.options.min_height_px);
            self.height_px.map(|height| height.max(floor))
        })
    }

    /// The box height. A shrinking push drag holds its tallest height until the space scrolls away.
    pub(super) fn box_height_px(&self) -> Option<f64> {
        let held = match &self.gesture {
            Gesture::Resize(drag) => drag.hold_px(),
            _ => 0.0,
        };
        self.fixed_height_px()
            .map(|height| height.max(held).max(self.trail_px.unwrap_or(0.0)))
    }

    pub(super) fn layout_size(&self) -> TileSize {
        let height = number(self.bounds.size.height);
        TileSize {
            width: number(self.bounds.size.width),
            height: if self.options.pushes() {
                self.fixed_height_px()
                    .unwrap_or_else(|| height.max(self.min_content_px()))
            } else {
                height
            },
        }
    }

    /// Records the laid-out box. Minimums stretch an automatic box, so only an unstretched
    /// height tells what the owner gives.
    pub(super) fn measure(&mut self, bounds: Bounds<Pixels>) {
        self.bounds = bounds;
        let stretched = bounds.size.height <= length(self.min_content_px());
        if self.fixed_height_px().is_none() && !stretched {
            self.owner_height_px = Some(number(bounds.size.height));
        }
    }

    pub(super) fn geometry(&self) -> WorkspaceGeometry {
        let size = self.layout_size();
        WorkspaceGeometry {
            size,
            push: self.options.pushes(),
            height_px: self.height_px,
            min_height_px: self.options.min_height_px,
            owner_height_px: self
                .owner_height_px
                .map_or(size.height, |height| height.min(size.height)),
            grow_height: self.options.grow_height,
            options: self.base_options(),
        }
    }

    /// The layout on screen, including a live divider drag.
    pub(super) fn shown_layout(&self) -> TileLayout {
        let mut options = self.base_options();
        let mut root = self.layout.as_ref();
        if let Gesture::Resize(drag) = &self.gesture {
            options.draft = drag.share_draft();
            root = drag.push_draft().map(|draft| &draft.root).or(root);
        }
        compute_tile_layout(root, self.layout_size(), &options)
    }

    pub(super) fn overlay_is_open(&self) -> bool {
        let dragging =
            self.pointer.engaged() && matches!(self.gesture, Gesture::Dock(_) | Gesture::Resize(_));
        dragging || self.menu.is_some() || self.placing.is_some()
    }

    /// Reports a change of [`Self::overlay_is_open`] once per change.
    pub(super) fn sync_overlay(&mut self, cx: &mut Context<Self>) {
        let open = self.overlay_is_open();
        if open != self.overlay_open {
            self.overlay_open = open;
            cx.emit(TilingEvent::OverlayChanged(open));
        }
        cx.notify();
    }

    pub(super) fn show_menu(
        &mut self,
        menu: Entity<PopupMenu>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closed = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, _, cx| {
            this.menu = None;
            this.sync_overlay(cx);
        });
        self.menu = Some((menu, closed));
        self.sync_overlay(cx);
    }
}
