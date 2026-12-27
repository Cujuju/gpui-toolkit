use gpui::{
    AnyElement, App, Bounds, Element, ElementId, FocusHandle, Global, GlobalElementId,
    InspectorElementId, InteractiveElement, Interactivity, IntoElement, LayoutId, ParentElement,
    Pixels, Point, ScrollHandle, StatefulInteractiveElement, StyleRefinement, Styled,
    WeakFocusHandle, Window, WindowId, point, px,
};
use std::collections::HashMap;

#[derive(Default)]
struct WindowFocusScroll {
    last_focused: Option<WeakFocusHandle>,
    pending: Option<WeakFocusHandle>,
}

#[derive(Default)]
struct FocusScrollWindows(HashMap<WindowId, WindowFocusScroll>);
impl Global for FocusScrollWindows {}

fn window_state<'a>(window: &Window, cx: &'a mut App) -> &'a mut WindowFocusScroll {
    if !cx.has_global::<FocusScrollWindows>() {
        cx.set_global(FocusScrollWindows::default());
        cx.on_window_closed(|cx, id| {
            cx.global_mut::<FocusScrollWindows>().0.remove(&id);
        })
        .detach();
    }
    let id = window.window_handle().window_id();
    cx.global_mut::<FocusScrollWindows>()
        .0
        .entry(id)
        .or_default()
}

fn sync_focus(window: &Window, cx: &mut App) {
    let current = window.focused(cx).map(|focus| focus.downgrade());
    let state = window_state(window, cx);
    if state.last_focused != current {
        state.last_focused = current.clone();
        state.pending = if window.last_input_was_keyboard() {
            current
        } else {
            None
        };
    }
}

fn take_pending(focused: &FocusHandle, window: &Window, cx: &mut App) -> bool {
    sync_focus(window, cx);
    let state = window_state(window, cx);
    if state.pending.as_ref() == Some(&focused.downgrade()) {
        state.pending = None;
        true
    } else {
        false
    }
}

fn shift_axis(start: Pixels, end: Pixels, view_start: Pixels, view_end: Pixels) -> Pixels {
    if start < view_start {
        view_start - start
    } else if end > view_end {
        (view_end - end).max(view_start - start)
    } else {
        px(0.)
    }
}

fn shift_into_view(scroll: &ScrollHandle, target: Bounds<Pixels>) -> Point<Pixels> {
    let view = scroll.bounds();
    let offset = scroll.offset();
    let max = scroll.max_offset();
    let want = point(
        shift_axis(target.left(), target.right(), view.left(), view.right()),
        shift_axis(target.top(), target.bottom(), view.top(), view.bottom()),
    );
    let next = point(
        (offset.x + want.x).clamp(-max.x, px(0.)),
        (offset.y + want.y).clamp(-max.y, px(0.)),
    );
    next - offset
}

/// Wraps a scrollable element so keyboard focus moves scroll matching descendants into view.
/// Nested scroll areas shift innermost first and propagate the adjusted bounds outward.
pub struct FollowFocus {
    scroll: ScrollHandle,
    child: AnyElement,
}

pub fn follow_focus(scroll: &ScrollHandle, content: impl IntoElement) -> FollowFocus {
    FollowFocus {
        scroll: scroll.clone(),
        child: content.into_any_element(),
    }
}

impl Element for FollowFocus {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        sync_focus(window, cx);
        let prior = window.take_autoscroll();
        self.child.prepaint(window, cx);
        if let Some(mut target) = window.take_autoscroll() {
            let by = shift_into_view(&self.scroll, target);
            if by != Point::default() {
                self.scroll.set_offset(self.scroll.offset() + by);
                target.origin += by;
                window.defer(cx, |window, _| window.refresh());
            }
            window.request_autoscroll(target);
        } else if let Some(prior) = prior {
            window.request_autoscroll(prior);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

/// Marks a focusable element so enclosing [`follow_focus`] areas scroll it into view on keyboard
/// focus changes.
pub struct Reveal<E> {
    child: Option<E>,
    element: Option<AnyElement>,
}

pub fn reveal_on_focus<E: IntoElement>(child: E) -> Reveal<E> {
    Reveal {
        child: Some(child),
        element: None,
    }
}

impl<E> Reveal<E> {
    fn child_mut(&mut self) -> &mut E {
        self.child
            .as_mut()
            .expect("Reveal cannot be mutated after layout")
    }
}

impl<E: Styled> Styled for Reveal<E> {
    fn style(&mut self) -> &mut StyleRefinement {
        self.child_mut().style()
    }
}

impl<E: InteractiveElement> InteractiveElement for Reveal<E> {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.child_mut().interactivity()
    }
}

impl<E: StatefulInteractiveElement> StatefulInteractiveElement for Reveal<E> {}

impl<E: ParentElement> ParentElement for Reveal<E> {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.child_mut().extend(elements);
    }
}

impl<E: IntoElement + 'static> Element for Reveal<E> {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let element = self.element.get_or_insert_with(|| {
            self.child
                .take()
                .expect("Reveal child missing before layout")
                .into_any_element()
        });
        (element.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let element = self
            .element
            .as_mut()
            .expect("Reveal prepaint called before layout");
        if let Some(focused) = element.prepaint(window, cx)
            && take_pending(&focused, window, cx)
        {
            window.request_autoscroll(bounds);
        }
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        _: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let element = self
            .element
            .as_mut()
            .expect("Reveal paint called before layout");
        element.paint(window, cx);
    }
}

/// Extension methods for wiring keyboard focus scrolling onto GPUI elements.
pub trait FocusScrollExt: IntoElement + Sized {
    fn follow_focus(self, scroll: &ScrollHandle) -> FollowFocus {
        follow_focus(scroll, self)
    }

    fn reveal_on_focus(self) -> Reveal<Self> {
        reveal_on_focus(self)
    }
}

impl<E: IntoElement + Sized> FocusScrollExt for E {}
