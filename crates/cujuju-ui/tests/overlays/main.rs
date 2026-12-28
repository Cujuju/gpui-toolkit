//! Interaction tests that draw real windows on GPUI's test platform.

mod absent;
mod clearance;
mod dialog;
mod dock;
mod focus;
mod glass;
mod hidden;
mod hint;
mod keys;
mod menu;
mod popover;
mod presses;
mod returning;
mod room;
mod rounds;
mod scrubber;
mod tooltip;
mod touch;
mod upstream;
mod windows;

use gpui::{
    AnyElement, App, Bounds, Context, Entity, FocusHandle, KeyDownEvent, KeyUpEvent, Keystroke,
    Modifiers, Pixels, Point, Render, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext,
    Window, div, point, prelude::*, px, size,
};
use std::{cell::RefCell, rc::Rc, time::Duration};

const WINDOW: (f32, f32) = (800., 600.);
/// Longer than GPUI waits before it shows a native tooltip.
const HINT_DELAY: u64 = 1000;

type Content = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

struct Host {
    content: Content,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .relative()
            .child((self.content)(window, cx))
    }
}

/// Opens an 800 by 600 window. `build` returns the state under test and how to draw it.
fn host<T: Clone + 'static, E: IntoElement>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut App) -> T,
    content: impl Fn(&T, &mut Window, &mut App) -> E + 'static,
) -> (T, Entity<Host>, VisualTestContext) {
    let state = Rc::new(RefCell::new(None));
    let built = state.clone();
    let (view, mut visual) = cx.add_window_view(move |window, cx| {
        let value = build(window, cx);
        *built.borrow_mut() = Some(value.clone());
        Host {
            content: Box::new(move |window, cx| content(&value, window, cx).into_any_element()),
        }
    });
    let cx = &mut visual;
    // Focus events fire only in the active window.
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(size(px(WINDOW.0), px(WINDOW.1)));
    cx.settle();
    let value = state.borrow().clone().unwrap();
    (value, view, visual)
}

fn at(left: f32, top: f32) -> Point<Pixels> {
    point(px(left), px(top))
}

/// A box at a fixed place in its parent.
fn place(left: f32, top: f32, width: f32, height: f32) -> gpui::Div {
    div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width))
        .h(px(height))
}

fn corners(bounds: Bounds<Pixels>) -> (f32, f32, f32, f32) {
    (
        bounds.left().into(),
        bounds.top().into(),
        bounds.right().into(),
        bounds.bottom().into(),
    )
}

type Log = Rc<RefCell<Vec<String>>>;

fn note(log: &Log, entry: impl Into<String>) {
    log.borrow_mut().push(entry.into());
}

fn taken(log: &Log) -> Vec<String> {
    log.take()
}

trait Drive {
    fn settle(&mut self);
    fn bounds(&mut self, selector: &'static str) -> Bounds<Pixels>;
    fn shows(&mut self, selector: &'static str) -> bool;
    fn click_at(&mut self, left: f32, top: f32);
    fn click_on(&mut self, selector: &'static str);
    fn move_to(&mut self, left: f32, top: f32);
    fn hover(&mut self, selector: &'static str);
    fn wheel(&mut self, position: Point<Pixels>, pixels: f32);
    /// Presses and releases each key, since buttons act on release.
    fn press(&mut self, keys: &'static str);
    fn wait(&mut self, milliseconds: u64);
    fn redraw(&mut self);
    fn move_focus(&mut self, handle: &FocusHandle);
    fn has_focus(&mut self, handle: &FocusHandle) -> bool;
    /// The accessibility tree of a fresh frame as JSON.
    fn accessible(&mut self) -> String;
}

impl Drive for VisualTestContext {
    fn settle(&mut self) {
        // Paint the input change and the overlay it scheduled.
        self.run_until_parked_with_frame();
        self.run_until_parked_with_frame();
    }
    fn bounds(&mut self, selector: &'static str) -> Bounds<Pixels> {
        self.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is not drawn"))
    }

    fn shows(&mut self, selector: &'static str) -> bool {
        self.debug_bounds(selector).is_some()
    }

    fn click_at(&mut self, left: f32, top: f32) {
        self.simulate_click(at(left, top), Modifiers::default());
        self.settle();
    }

    fn click_on(&mut self, selector: &'static str) {
        let center = self.bounds(selector).center();
        self.click_at(center.x.into(), center.y.into());
    }

    fn move_to(&mut self, left: f32, top: f32) {
        self.simulate_mouse_move(at(left, top), None, Modifiers::default());
        self.settle();
    }

    fn hover(&mut self, selector: &'static str) {
        let center = self.bounds(selector).center();
        self.move_to(center.x.into(), center.y.into());
    }

    fn wheel(&mut self, position: Point<Pixels>, pixels: f32) {
        self.simulate_mouse_move(position, None, Modifiers::default());
        self.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(at(0., pixels)),
            ..Default::default()
        });
        self.settle();
    }

    fn press(&mut self, keys: &'static str) {
        for key in keys.split(' ') {
            let keystroke = Keystroke::parse(key).unwrap();
            self.simulate_event(KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            });
            self.simulate_event(KeyUpEvent { keystroke });
            self.settle();
        }
    }

    fn wait(&mut self, milliseconds: u64) {
        self.advance_clock(Duration::from_millis(milliseconds));
        self.settle();
    }

    fn redraw(&mut self) {
        self.update(|window, _| window.refresh());
        self.settle();
    }

    fn move_focus(&mut self, handle: &FocusHandle) {
        self.update(|window, cx| window.focus(handle, cx));
        self.settle();
    }

    fn has_focus(&mut self, handle: &FocusHandle) -> bool {
        self.update(|window, _| handle.is_focused(window))
    }

    fn accessible(&mut self) -> String {
        self.simulate_accessibility_activation();
        self.redraw();
        self.update(|window, _| window.debug_a11y_tree_json())
            .expect("accessibility is active")
    }
}
