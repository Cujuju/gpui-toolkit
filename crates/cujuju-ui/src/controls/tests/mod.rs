//! Interaction tests that drive the controls through a window.

mod a11y;
mod chips;
mod color_picker;
mod control_options;
mod editable;
mod focus;
mod form;
mod hidden;
mod hold_action;
mod hold_keys;
mod host;
mod number;
mod options;
mod pickers;
mod preferences;
mod scroll_area;
mod simple;
mod stacks;

use gpui::{
    AnyElement, App, Context, IntoElement, KeyUpEvent, Keystroke, Modifiers, MouseButton, Point,
    Render, TestAppContext, TouchEvent, TouchId, TouchPhase, VisualTestContext, Window, div,
    prelude::*, px,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

/// A view with plain state and a render function.
pub(super) struct Harness<S: 'static> {
    pub state: S,
    render: fn(&S, &mut Window, &mut Context<Self>) -> AnyElement,
}

impl<S> Render for Harness<S> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = (self.render)(&self.state, window, cx);
        div()
            .size_full()
            .p(px(40.))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(20.))
            .child(content)
    }
}

pub(super) fn open<S>(
    cx: &mut TestAppContext,
    state: S,
    render: fn(&S, &mut Window, &mut Context<Harness<S>>) -> AnyElement,
) -> (gpui::Entity<Harness<S>>, VisualTestContext) {
    let (view, mut visual) = cx.add_window_view(|_, _| Harness { state, render });
    let cx = &mut visual;
    cx.update(|window, _| window.activate_window());
    settle(cx);
    (view, visual)
}

pub(super) fn center(cx: &mut VisualTestContext, selector: &'static str) -> Point<gpui::Pixels> {
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is rendered"))
        .center()
}

pub(super) fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let position = center(cx, selector);
    cx.simulate_click(position, Modifiers::none());
    settle(cx);
}

/// Presses and releases a key. Buttons act on release.
pub(super) fn press(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_keystrokes(key);
    settle(cx);
}

pub(super) fn touch(cx: &mut VisualTestContext, phase: TouchPhase, position: Point<gpui::Pixels>) {
    cx.simulate_event(TouchEvent {
        id: TouchId(1),
        phase,
        position,
        ..Default::default()
    });
    settle(cx);
}

/// The accessibility tree of the last frame, as JSON.
pub(super) fn a11y_tree(cx: &mut VisualTestContext) -> String {
    cx.simulate_accessibility_activation();
    settle(cx);
    cx.update(|window, _| window.debug_a11y_tree_json())
        .expect("accessibility is active")
}

pub(super) fn focus_next(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.focus_next(cx));
    settle(cx);
}

/// Moves the clock and delivers one frame.
pub(super) fn frame(cx: &mut VisualTestContext, elapsed: Duration) {
    cx.advance_clock(elapsed);
    cx.run_until_parked_with_frame();
}

/// Records what a control reports.
pub(super) struct Log<T>(Rc<RefCell<Vec<T>>>);

impl<T> Clone for Log<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Default for Log<T> {
    fn default() -> Self {
        Self(Rc::default())
    }
}

impl<T> Log<T> {
    pub fn push(&self, value: T) {
        self.0.borrow_mut().push(value);
    }

    pub fn take(&self) -> Vec<T> {
        self.0.take()
    }
}

pub(super) const LEFT: MouseButton = MouseButton::Left;

pub(super) fn rtl(cx: &mut App) {
    super::TextDirection::RightToLeft.apply(cx);
}

/// How a control goes out of view while its owner still draws it.
#[derive(Clone, Copy, Debug)]
pub(super) enum Away {
    /// Its section plays the closing animation.
    Closing,
    /// It moves past the edge of a clipping area.
    Clipped,
}

impl Away {
    pub const ALL: [Self; 2] = [Self::Closing, Self::Clipped];

    pub fn place(
        self,
        away: bool,
        content: impl FnOnce(&mut Window, &mut App) -> AnyElement + 'static,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        match self {
            Self::Closing => crate::controls::collapsible("s", "Filters", content)
                .animated()
                .force_open(Some(!away))
                .into_any_element(),
            Self::Clipped => {
                let left = if away { px(1000.) } else { px(0.) };
                let content = div().absolute().left(left).child(content(window, cx));
                div()
                    .w(px(400.))
                    .h(px(200.))
                    .overflow_hidden()
                    .child(content)
                    .into_any_element()
            }
        }
    }
}

/// Paint the change, then the layout or focus reaction it scheduled.
fn settle(cx: &mut VisualTestContext) {
    cx.run_until_parked_with_frame();
    cx.run_until_parked_with_frame();
}
