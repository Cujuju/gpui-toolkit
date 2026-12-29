//! Item order belongs to the view. Subscribe to `Reorder` and apply it to host data.
//! Nested controls should stop propagation of their left press.
mod render;

use crate::{
    gestures::{self, GestureOwner},
    hooks::{DragEnd, DragReason, EscapeOwner, PointerDrag},
};
use cujuju_core::reorder::{ACTIVATE_DISTANCE, Drag, Point, Rect, TOUCH_HOLD, TOUCH_TOLERANCE};
pub use cujuju_core::reorder::{Layout, Reorder};
use gpui::{
    AnyElement, App, Context, EventEmitter, FocusHandle, MouseMoveEvent, Pixels, SharedString,
    Subscription, Window, prelude::*,
};
use std::time::Instant;

type Body = dyn Fn(&mut Window, &mut App) -> AnyElement;

pub struct Item {
    label: SharedString,
    body: Box<Body>,
}

impl Item {
    pub fn new<E: IntoElement + 'static>(
        label: impl Into<SharedString>,
        body: impl Fn(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            body: Box::new(move |w, cx| body(w, cx).into_any_element()),
        }
    }
}

struct Entry {
    key: usize,
    item: Item,
    focus: FocusHandle,
}

struct Press {
    index: usize,
    start: Point,
    touch: Option<Instant>,
}

pub struct ReorderView {
    layout: Layout,
    entries: Vec<Entry>,
    slots: Vec<Rect>,
    pointer: PointerDrag,
    escape: EscapeOwner,
    press: Option<Press>,
    drag: Option<Drag>,
    origin: Point,
    shifts: Vec<render::Shift>,
    threshold: f32,
    gap: Pixels,
    _watch: [Subscription; 3],
}

impl EventEmitter<Reorder> for ReorderView {}

fn position(p: gpui::Point<Pixels>) -> Point {
    Point {
        x: p.x.into(),
        y: p.y.into(),
    }
}

impl ReorderView {
    /// Use uniform row-major cells for grids. Lists measure each item independently.
    pub fn new(
        layout: Layout,
        items: impl IntoIterator<Item = Item>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let entries = items
            .into_iter()
            .enumerate()
            .map(|(key, item)| Entry {
                key,
                item,
                focus: cx.focus_handle().tab_stop(true),
            })
            .collect();
        Self {
            layout,
            entries,
            slots: Vec::new(),
            pointer: PointerDrag::default(),
            escape: EscapeOwner::new(window, cx),
            press: None,
            drag: None,
            origin: Point::default(),
            shifts: Vec::new(),
            threshold: ACTIVATE_DISTANCE,
            gap: Pixels::ZERO,
            _watch: gestures::watch(window, cx),
        }
    }

    pub fn gap(mut self, gap: Pixels) -> Self {
        self.gap = gap;
        self
    }
    pub fn activate_distance(mut self, distance: f32) -> Self {
        self.threshold = distance.max(0.);
        self
    }

    pub fn preview(&self) -> Option<Reorder> {
        self.drag.as_ref().map(Drag::preview)
    }

    pub fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_gesture(DragReason::PointerCancel, window, cx);
    }

    fn begin(
        &mut self,
        index: usize,
        start: Point,
        touch: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pointer.active() || self.slots.len() != self.entries.len() {
            return;
        }
        if !touch {
            window.focus(&self.entries[index].focus, cx);
        }
        self.pointer.press(false);
        self.press = Some(Press {
            index,
            start,
            touch: touch.then(|| cx.background_executor().now()),
        });
        self.escape.open(None, false);
    }

    fn moved(&mut self, p: Point, window: &mut Window, cx: &mut Context<Self>) {
        let Some(press) = &self.press else { return };
        if let Some(drag) = &mut self.drag {
            let scroll = self.origin - self.slots[0].origin;
            drag.update(Point {
                x: p.x + scroll.x,
                y: p.y + scroll.y,
            });
            cx.notify();
            return;
        }
        if let Some(time) = press.touch
            && cx.background_executor().now().duration_since(time) < TOUCH_HOLD
        {
            let d = p - press.start;
            if d.x.hypot(d.y) > TOUCH_TOLERANCE {
                self.cancel(window, cx);
            }
            return;
        }
        if self.layout.activates(press.start, p, self.threshold)
            && let Some(drag) = Drag::activate(self.layout, self.slots.clone(), press.index, p)
        {
            self.origin = self.slots[0].origin;
            self.drag = Some(drag);
            self.pointer.engage();
            cx.notify();
        }
    }

    fn commit(&mut self, change: Reorder, cx: &mut Context<Self>) {
        if change.apply(&mut self.entries) {
            cx.emit(change);
            cx.notify();
        }
    }
}

impl GestureOwner for ReorderView {
    fn tracking_touch(&self) -> bool {
        self.press.as_ref().is_some_and(|p| p.touch.is_some())
    }
    fn pointer(&mut self) -> &mut PointerDrag {
        &mut self.pointer
    }
    fn gesture_escape(&self) -> &EscapeOwner {
        &self.escape
    }
    fn dragged(&mut self, e: &MouseMoveEvent, w: &mut Window, cx: &mut Context<Self>) {
        self.moved(position(e.position), w, cx);
    }
    fn settled(&mut self, end: DragEnd, _: &mut Window, cx: &mut Context<Self>) {
        if self.tracking_touch() {
            self.pointer.disarm();
        }
        self.press = None;
        self.escape.close();
        self.shifts.clear();
        if let Some(drag) = self.drag.take() {
            if end.reason == DragReason::Release
                && let Some(change) = drag.commit()
            {
                self.commit(change, cx);
            }
            cx.notify();
        }
    }
}
