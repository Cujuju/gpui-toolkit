//! A host-owned modal. Mount it while open and remove it when dismissal is accepted.

use crate::{
    HostStyle,
    layer::{Layer, LayerKind, Overlay, floating, tab_arrow, watch_escape, watch_release},
};
use gpui::{
    App, Context, Div, ElementId, Entity, FocusHandle, IntoElement, MouseButton, Point, RenderOnce,
    Role, SharedString, Stateful, StyleRefinement, Subscription, Window, black, div, prelude::*,
};
use std::rc::Rc;

const BACKDROP_OPACITY: f32 = 0.45;

#[derive(Default, Clone)]
pub struct ModalStyle {
    pub backdrop: StyleRefinement,
    pub frame: StyleRefinement,
}

type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Modal {
    id: ElementId,
    title: SharedString,
    frame: Stateful<Div>,
    scope: FocusHandle,
    last: FocusHandle,
    dismiss: Dismiss,
    style: Option<Box<ModalStyle>>,
}

/// Supply a stable scope for the frame and track `last` on the last enabled tab stop.
/// The title labels the dialog for assistive technology. The host draws all visible content.
pub fn modal(
    id: impl Into<ElementId>,
    title: impl Into<SharedString>,
    frame: Stateful<Div>,
    scope: &FocusHandle,
    last: &FocusHandle,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> Modal {
    Modal {
        id: id.into(),
        title: title.into(),
        frame,
        scope: scope.clone(),
        last: last.clone(),
        dismiss: Rc::new(on_dismiss),
        style: None,
    }
}

impl Modal {
    #[must_use]
    pub fn with_style(mut self, style: ModalStyle) -> Self {
        self.style = Some(Box::new(style));
        self
    }
}

struct State {
    layer: Layer,
    scope: FocusHandle,
    last: FocusHandle,
    dismiss: Dismiss,
    _subscriptions: Vec<Subscription>,
}

impl State {
    fn new(modal: &Modal, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let layer = Layer::new(LayerKind::Modal, window, cx)
            .with_first_focus(&modal.scope)
            .with_scopes(&[&modal.scope]);
        let mut subscriptions = Vec::from(watch_escape(cx));
        subscriptions.push(watch_release(cx));
        subscriptions.push(
            cx.on_focus_out(&modal.scope, window, |state, event, window, cx| {
                if state.front(window)
                    && window.is_window_active()
                    && let Some(previous) = event.blurred.upgrade()
                {
                    window.focus(&previous, cx);
                }
            }),
        );
        let weak = cx.weak_entity();
        subscriptions.push(cx.intercept_keystrokes(move |event, window, cx| {
            let Some(direction) = tab_arrow(&event.keystroke) else {
                return;
            };
            let Some(state) = weak.upgrade() else { return };
            let modal = state.read(cx);
            if modal.front(window) && !window.default_prevented() {
                let (scope, last) = (modal.scope.clone(), modal.last.clone());
                window.prevent_default();
                cx.stop_propagation();
                cycle(&scope, &last, direction == "up", window, cx);
            }
        }));
        layer.open(window, cx);
        window.focus(&modal.scope, cx);
        let weak = cx.weak_entity();
        window.on_next_frame(move |window, cx| {
            if let Some(state) = weak.upgrade() {
                let modal = state.read(cx);
                if modal.front(window) && modal.scope.is_focused(window) {
                    cycle(&modal.scope.clone(), &modal.last.clone(), false, window, cx);
                }
            }
        });
        Self {
            layer,
            scope: modal.scope.clone(),
            last: modal.last.clone(),
            dismiss: modal.dismiss.clone(),
            _subscriptions: subscriptions,
        }
    }

    fn front(&self, window: &Window) -> bool {
        self.layer.is_drawn() && self.layer.is_in(window) && self.layer.owner().is_top()
    }
}

fn cycle(
    scope: &FocusHandle,
    last: &FocusHandle,
    reverse: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if reverse {
        window.focus_prev(cx);
        if !scope.contains_focused(window, cx) || scope.is_focused(window) {
            window.focus(last, cx);
        }
    } else {
        window.focus_next(cx);
        if !scope.contains_focused(window, cx) {
            window.focus(scope, cx);
            window.focus_next(cx);
        }
    }
    if !scope.contains_focused(window, cx) {
        window.focus(scope, cx);
    }
}

impl Overlay for State {
    fn layer(&self) -> &Layer {
        &self.layer
    }
    fn focus_scopes(&self) -> Vec<FocusHandle> {
        vec![self.scope.clone(), self.last.clone()]
    }
    fn escape(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let dismiss = this.read(cx).dismiss.clone();
        dismiss(window, cx);
    }
    fn close_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.layer.close(window, cx);
        self.layer.restore_focus(window, cx);
        (self.dismiss)(window, cx);
    }
}

impl RenderOnce for Modal {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::from((self.id.clone(), "modal"));
        let state = window.use_keyed_state(key, cx, |window, cx| State::new(&self, window, cx));
        let layer = state.update(cx, |state, _| {
            state.last = self.last;
            state.dismiss = self.dismiss;
            state.layer.clone()
        });
        layer.place_in_tree(None, window, cx);
        let frame = dialog_frame(self.frame, self.title)
            .track_focus(&self.scope)
            .host_style(self.style.as_ref().map(|s| &s.frame))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let size = window.viewport_size();
        let weak = state.downgrade();
        let backdrop = div()
            .id(self.id)
            .debug_selector(|| "modal-backdrop".into())
            .occlude()
            .w(size.width)
            .h(size.height)
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(BACKDROP_OPACITY))
            .host_style(self.style.as_ref().map(|s| &s.backdrop))
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                if let Some(state) = weak.upgrade()
                    && state.read(cx).front(window)
                {
                    State::escape(&state, window, cx);
                }
            })
            .child(frame);
        floating(&layer, backdrop, |_, _, _| Some(Point::default()))
    }
}

/// A modal confined to its positioned parent. The host owns mounting, focus and Escape.
pub fn dialog_backdrop(
    id: impl Into<ElementId>,
    on_dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_dismiss(window, cx);
        })
}

/// Keep clicks in a named panel from dismissing its backdrop.
pub fn dialog_frame(frame: Stateful<Div>, title: impl Into<SharedString>) -> Stateful<Div> {
    frame
        .occlude()
        .role(Role::Dialog)
        .aria_label(title)
        .tab_group()
        .on_click(|_, _, cx| cx.stop_propagation())
}

/// Dock a panel at the right edge with fixed header and footer around a scrolling body.
/// Supply a styled backdrop and a named frame from [dialog_frame].
pub fn drawer(
    backdrop: Stateful<Div>,
    frame: Stateful<Div>,
    header: Div,
    body: impl IntoElement,
    footer: Div,
) -> Stateful<Div> {
    backdrop.items_stretch().justify_end().child(
        frame
            .flex()
            .flex_col()
            .min_w_0()
            .max_w(gpui::relative(1.))
            .child(header.flex_none())
            .child(body)
            .child(footer.flex_none()),
    )
}

/// Cycle through an embedded panel bounded by two non-tab-stop handles.
/// Track scope on the panel and end on an empty element after its last child.
pub fn cycle_panel_focus(
    scope: &FocusHandle,
    end: &FocusHandle,
    reverse: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let step = |w: &mut Window, cx: &mut App| {
        if reverse {
            w.focus_prev(cx)
        } else {
            w.focus_next(cx)
        }
    };
    step(window, cx);
    if !scope.contains_focused(window, cx) {
        window.focus(if reverse { end } else { scope }, cx);
        step(window, cx);
        if !scope.contains_focused(window, cx) {
            window.focus(scope, cx);
        }
    }
}
