//! Panels anchored to a trigger.
//!
//! ```ignore
//! let menu = cx.new(|cx| PopoverState::new(window, cx));
//! div()
//!     .child(popover_anchor(&menu, trigger))
//!     .child(anchored_popover(&menu, content).placement(Placement::BelowEnd))
//! ```

use crate::{
    controls::presence::is_closing,
    hooks::floating_bounds,
    layer::{
        Layer, LayerKind, Overlay, extent, floating, menu_position, overlay_probe, rect,
        watch_escape, watch_release,
    },
};
pub use cujuju_core::overlay::Placement;
use cujuju_core::overlay::PopoverPlacement;
use gpui::{
    AnyElement, App, Bounds, Context, Entity, EntityId, FocusHandle, Focusable, Pixels, Point,
    Role, SharedString, Subscription, Window, div, prelude::*, px,
};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DismissReason {
    Escape,
    OutsidePress(Point<Pixels>),
}

type Veto = Rc<dyn Fn(DismissReason, &mut Window, &mut App) -> bool>;
type OnDismiss = Rc<dyn Fn(DismissReason, &mut Window, &mut App)>;
type OnShown = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone, Copy, PartialEq)]
struct Anchor {
    mark: EntityId,
    bounds: Bounds<Pixels>,
    /// The part inside every clipping ancestor. `None` once scrolled out of view.
    visible: Option<Bounds<Pixels>>,
}

/// Open state for one popover. Closing returns focus to where it was before opening.
///
/// While its `anchored_popover` is hidden or not rendered it stays open, but takes no keys and
/// gives focus back to the page. It closes with whatever it was opened from.
pub struct PopoverState {
    layer: Layer,
    focus: FocusHandle,
    anchor_focus: FocusHandle,
    anchor: Option<Anchor>,
    /// The anchor that the panel was last placed for.
    placed_for: Option<Anchor>,
    side_anchor: Option<Bounds<Pixels>>,
    /// The view that draws the panel. A cached view redraws only when notified itself.
    view: Option<EntityId>,
    /// The `PanelMark` last drawn.
    panel: Option<EntityId>,
    shown: bool,
    announced: bool,
    veto: Option<Veto>,
    on_dismiss: Option<OnDismiss>,
    _subscriptions: Vec<Subscription>,
}

impl PopoverState {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = Vec::from(watch_escape(cx));
        subscriptions.push(watch_release(cx));
        let focus = cx.focus_handle();
        Self {
            layer: Layer::new(LayerKind::Panel, window, cx).with_scopes(&[&focus]),
            focus,
            anchor_focus: cx.focus_handle(),
            anchor: None,
            placed_for: None,
            side_anchor: None,
            view: None,
            panel: None,
            shown: false,
            announced: false,
            veto: None,
            on_dismiss: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn is_open(&self) -> bool {
        self.layer.is_open()
    }

    /// False while closed, inside a hidden parent, and while the anchor is scrolled out of view.
    pub fn is_shown(&self) -> bool {
        self.layer.is_drawn()
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() {
            self.layer.open(window, cx);
            self.announced = false;
            self.redraw(cx);
        }
    }

    /// Popovers, menus and dialogs opened from this one close too.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open() {
            self.layer.close(window, cx);
            self.shown = false;
            // Host callbacks may own this state, so a closed popover must not keep them.
            self.veto = None;
            self.on_dismiss = None;
            self.layer.restore_focus(window, cx);
            self.redraw(cx);
        }
    }

    fn redraw(&self, cx: &mut Context<Self>) {
        cx.notify();
        if let Some(view) = self.view {
            App::notify(cx, view);
        }
    }

    /// Call while drawing. The panel may be in a view that does not redraw with the anchor.
    fn anchor_measured(&mut self, anchor: Anchor, window: &Window, cx: &mut Context<Self>) {
        if self.anchor.replace(anchor) == Some(anchor) || !self.is_open() {
            return;
        }
        let state = cx.weak_entity();
        window.defer(cx, move |_, cx| {
            state
                .update(cx, |state, cx| {
                    if state.is_open() && state.placed_for != state.anchor {
                        state.redraw(cx);
                    }
                })
                .ok();
        });
    }

    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_open() {
            self.close(window, cx);
        } else {
            self.open(window, cx);
        }
    }

    fn dismiss(this: &Entity<Self>, reason: DismissReason, window: &mut Window, cx: &mut App) {
        let state = this.read(cx);
        let (veto, on_dismiss) = (state.veto.clone(), state.on_dismiss.clone());
        if veto.is_some_and(|veto| veto(reason, window, cx)) {
            return;
        }
        this.update(cx, |state, cx| state.close(window, cx));
        if let Some(on_dismiss) = on_dismiss {
            on_dismiss(reason, window, cx);
        }
    }

    /// Presses on the visible anchors are left for the trigger to handle.
    fn pressed_outside(
        this: &Entity<Self>,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let state = this.read(cx);
        let anchors = [
            state.anchor.and_then(|anchor| anchor.visible),
            state.side_anchor,
        ];
        let on_anchor = anchors
            .into_iter()
            .flatten()
            .any(|bounds| bounds.contains(&position));
        if !on_anchor || !state.layer.is_uncovered(position, cx) {
            Self::dismiss(this, DismissReason::OutsidePress(position), window, cx);
        }
    }
}

impl Focusable for PopoverState {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Overlay for PopoverState {
    fn layer(&self) -> &Layer {
        &self.layer
    }

    fn focus_scopes(&self) -> Vec<FocusHandle> {
        vec![self.focus.clone(), self.anchor_focus.clone()]
    }

    fn escape(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        Self::dismiss(this, DismissReason::Escape, window, cx);
    }

    fn close_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
    }
}

/// Whether part of an anchor lies in the visible range, along one axis. An anchor without a size,
/// such as an empty wrapper, still marks a place, also on the edge.
fn is_visible(start: Pixels, end: Pixels, from: Pixels, to: Pixels) -> bool {
    if start == end {
        from <= start && start <= to
    } else {
        from < to && start < to && end > from
    }
}

/// The part of an anchor that no clipping ancestor cuts off. Call during prepaint.
pub(crate) fn visible_part(bounds: Bounds<Pixels>, window: &Window) -> Option<Bounds<Pixels>> {
    let mask = window.content_mask().bounds;
    let visible = is_visible(bounds.left(), bounds.right(), mask.left(), mask.right())
        && is_visible(bounds.top(), bounds.bottom(), mask.top(), mask.bottom());
    visible.then(|| bounds.intersect(&mask))
}

/// Wraps the trigger a popover opens from.
pub fn popover_anchor(state: &Entity<PopoverState>, trigger: impl IntoElement) -> PopoverAnchor {
    PopoverAnchor {
        state: state.clone(),
        trigger: trigger.into_any_element(),
    }
}

/// Lives as long as an anchor is placed on the page, so not inside a hidden parent. Without one
/// the popover is hidden.
struct AnchorMark;

impl AnchorMark {
    fn new(state: &Entity<PopoverState>, cx: &mut Context<Self>) -> Self {
        let (mark, state) = (cx.entity_id(), state.downgrade());
        cx.on_release(move |_, cx| {
            state
                .update(cx, |state, cx| {
                    if state.anchor.is_some_and(|anchor| anchor.mark == mark) {
                        state.anchor = None;
                        state.redraw(cx);
                    }
                })
                .ok();
        })
        .detach();
        Self
    }
}

#[derive(IntoElement)]
pub struct PopoverAnchor {
    state: Entity<PopoverState>,
    trigger: AnyElement,
}

impl RenderOnce for PopoverAnchor {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = self.state.read(cx).anchor_focus.clone();
        let state = self.state;
        let measure = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let key = ("popover-anchor", state.entity_id());
            let mark = window
                .use_keyed_state(key, cx, |_, cx| AnchorMark::new(&state, cx))
                .entity_id();
            // In a section that is closing, the panel leaves at once, so it takes no more keys.
            let visible = visible_part(bounds, window).filter(|_| !is_closing(cx));
            let anchor = Anchor {
                mark,
                bounds,
                visible,
            };
            state.update(cx, |state, cx| state.anchor_measured(anchor, window, cx));
        };
        div()
            .relative()
            .track_focus(&focus)
            .child(self.trigger)
            .child(overlay_probe(measure))
    }
}

/// Lives as long as an `AnchoredPopover` is rendered. GPUI does not tell a hidden view from a
/// removed one, so the popover closes with it only if the surface around it has closed.
struct PanelMark;

impl PanelMark {
    fn new(state: &Entity<PopoverState>, window: &Window, cx: &mut Context<Self>) -> Self {
        let (mark, state) = (cx.entity_id(), state.downgrade());
        cx.on_release_in(window, move |_, window, cx| {
            state
                .update(cx, |state, cx| {
                    if state.panel == Some(mark) && !state.layer.owner().is_parent_open() {
                        state.close(window, cx);
                    }
                })
                .ok();
        })
        .detach();
        Self
    }
}

#[derive(IntoElement)]
pub struct AnchoredPopover {
    state: Entity<PopoverState>,
    content: AnyElement,
    placement: PopoverPlacement,
    match_anchor_width: bool,
    insets: gpui::Edges<Pixels>,
    occlude_backdrop: bool,
    round_offset: bool,
    side_anchor: Option<Bounds<Pixels>>,
    parent: Option<Entity<PopoverState>>,

    role: Role,
    label: Option<SharedString>,
    veto: Option<Veto>,
    on_dismiss: Option<OnDismiss>,
    on_shown: Option<OnShown>,
}

/// Positions `content` against its anchor while `state` is open. It paints no surface of its
/// own, so wrap the content in `glass_menu` or another panel.
pub fn anchored_popover(
    state: &Entity<PopoverState>,
    content: impl IntoElement,
) -> AnchoredPopover {
    AnchoredPopover {
        state: state.clone(),
        content: content.into_any_element(),
        placement: PopoverPlacement::default(),
        match_anchor_width: false,
        insets: Default::default(),
        occlude_backdrop: false,
        round_offset: false,
        side_anchor: None,
        parent: None,

        role: Role::Group,
        label: None,
        veto: None,
        on_dismiss: None,
        on_shown: None,
    }
}

fn inset_anchor(bounds: Bounds<Pixels>, insets: gpui::Edges<Pixels>) -> Bounds<Pixels> {
    let left = (bounds.left() + insets.left).min(bounds.right());
    let top = (bounds.top() + insets.top).min(bounds.bottom());
    Bounds::from_corners(
        gpui::point(left, top),
        gpui::point(
            (bounds.right() - insets.right).max(left),
            (bounds.bottom() - insets.bottom).max(top),
        ),
    )
}

impl AnchoredPopover {
    pub(crate) fn round_offset(mut self, round: bool) -> Self {
        self.round_offset = round;
        self
    }
    pub(crate) fn anchor_insets(mut self, insets: gpui::Edges<Pixels>) -> Self {
        self.insets = insets;
        self
    }
    pub(crate) fn occlude_backdrop(mut self, occlude: bool) -> Self {
        self.occlude_backdrop = occlude;
        self
    }

    /// Use the anchor as a minimum width, bounded by available window space.
    pub fn match_anchor_width(mut self) -> Self {
        self.match_anchor_width = true;
        self
    }

    pub fn placement(mut self, placement: Placement) -> Self {
        self.placement.placement = placement;
        self
    }

    pub fn offset(mut self, offset: Pixels) -> Self {
        self.placement.offset = offset.into();
        self
    }

    pub fn viewport_margin(mut self, margin: Pixels) -> Self {
        self.placement.margin = margin.into();
        self
    }

    /// Opens on the other side when only that one has room, above or below the anchor.
    pub fn flips(mut self) -> Self {
        self.placement.flips = true;
        self
    }

    /// Centers in the window. Placements beside the anchor ignore this.
    pub fn centered(mut self) -> Self {
        self.placement.centered = true;
        self
    }

    /// Opens beside these bounds instead of the anchor, for example beside a whole menu
    /// rather than one of its rows. Vertical alignment still follows the anchor.
    pub fn side_anchor(mut self, bounds: Bounds<Pixels>) -> Self {
        self.side_anchor = Some(bounds);
        self
    }

    /// Names the owning popover when this one is rendered outside its content. A popover
    /// rendered inside another is owned automatically.
    pub fn parent(mut self, parent: &Entity<PopoverState>) -> Self {
        self.parent = Some(parent.clone());
        self
    }

    pub fn role(mut self, role: Role) -> Self {
        self.role = role;
        self
    }

    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Keeps the popover open when this returns true.
    pub fn veto_dismiss(
        mut self,
        veto: impl Fn(DismissReason, &mut Window, &mut App) -> bool + 'static,
    ) -> Self {
        self.veto = Some(Rc::new(veto));
        self
    }

    /// Runs after Escape or an outside press closes the popover. Closing it in code, or closing
    /// the popover it was opened from, does not run this.
    pub fn on_dismiss(
        mut self,
        listener: impl Fn(DismissReason, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_dismiss = Some(Rc::new(listener));
        self
    }

    /// Runs once per opening, after the panel is in place. Move focus into it here.
    pub fn on_shown(mut self, listener: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_shown = Some(Rc::new(listener));
        self
    }
}

impl RenderOnce for AnchoredPopover {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let view = window.current_view();
        let key = ("anchored-popover", self.state.entity_id());
        let mark = window
            .use_keyed_state(key, cx, |window, cx| {
                PanelMark::new(&self.state, window, cx)
            })
            .entity_id();
        let parent = self.parent.map(|parent| parent.read(cx).layer.clone());
        let (layer, focus) = self.state.update(cx, |state, cx| {
            // Its old window may have closed without releasing the panel mark.
            let moved = state.is_open() && !state.layer.is_in(window);
            state.layer.place_in_tree(parent.as_ref(), window, cx);
            if moved {
                state.close(window, cx);
            }
            state.view = Some(view);
            state.panel = Some(mark);
            if state.is_open() {
                state.veto = self.veto;
                state.on_dismiss = self.on_dismiss;
            }
            state.side_anchor = self.side_anchor;
            (state.layer.clone(), state.focus.clone())
        });
        if !layer.is_open() {
            return div().absolute().into_any_element();
        }

        let margin = px(self.placement.margin) * 2.;
        let room = floating_bounds(window, cx).size;
        let anchor_bounds = move |a: Anchor| inset_anchor(a.bounds, self.insets);
        let anchor_width = self
            .state
            .read(cx)
            .anchor
            .map(|anchor| anchor_bounds(anchor).size.width);
        let max_width = (room.width - margin).max(px(0.));
        let panel = div()
            .id(("popover", self.state.entity_id()))
            .track_focus(&focus)
            .role(self.role)
            .when_some(self.label, |panel, label| panel.aria_label(label))
            .flex()
            .flex_col()
            .when_some(
                anchor_width.filter(|_| self.match_anchor_width),
                |panel, width| panel.min_w(width.min(max_width)),
            )
            .max_w(max_width)
            .max_h((room.height - margin).max(px(0.)))
            .child(self.content);

        let (state, placement, on_shown) = (self.state.clone(), self.placement, self.on_shown);
        floating(&layer, panel, move |measured, window, cx| {
            let bounds = rect(floating_bounds(window, cx));
            state.update(cx, |this, cx| {
                let anchor = this.anchor;
                this.placed_for = anchor;
                let shown = anchor.is_some_and(|anchor| anchor.visible.is_some());
                let resized = self.match_anchor_width
                    && anchor.map(|a| anchor_bounds(a).size.width) != anchor_width;
                if this.shown != shown || resized {
                    this.shown = shown;
                    // Observers may read `is_shown`, so tell them once drawing is done.
                    let state = cx.weak_entity();
                    window.defer(cx, move |_, cx| {
                        state.update(cx, |state, cx| state.redraw(cx)).ok();
                    });
                }
                let anchor = anchor.filter(|_| shown)?;
                if !this.announced {
                    this.announced = true;
                    if let Some(on_shown) = on_shown {
                        let state = cx.weak_entity();
                        window.defer(cx, move |window, cx| {
                            if state.upgrade().is_some_and(|this| this.read(cx).is_open()) {
                                on_shown(window, cx);
                            }
                        });
                    }
                }
                let side = this.side_anchor.map(rect);
                let origin =
                    placement.place(rect(anchor_bounds(anchor)), side, extent(measured), bounds);
                Some(menu_position(origin, self.round_offset))
            })
        })
        .occlude_backdrop(self.occlude_backdrop)
        .on_outside_press({
            let state = self.state;
            move |event, window, cx| {
                if self.occlude_backdrop {
                    // The trigger sits behind the backdrop and cannot toggle the list itself.
                    PopoverState::dismiss(
                        &state,
                        DismissReason::OutsidePress(event.position),
                        window,
                        cx,
                    );
                } else {
                    PopoverState::pressed_outside(&state, event.position, window, cx);
                }
            }
        })
        .into_any_element()
    }
}
