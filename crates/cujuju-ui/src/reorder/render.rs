use super::*;
use crate::theme::theme;
use gpui::{
    HitboxBehavior, KeyDownEvent, MouseButton, MouseDownEvent, Role, TouchDragEvent, TouchPhase,
    canvas, deferred, div, px,
};
use std::time::Duration;

const TRANSITION: Duration = Duration::from_millis(200);

#[derive(Default, Clone)]
pub(super) struct Shift {
    start: Point,
    end: Point,
    since: Option<Instant>,
}

impl Shift {
    fn sample(&mut self, end: Point, now: Instant, w: &mut Window) -> Point {
        let t = self.since.map_or(1., |since| {
            (now.duration_since(since).as_secs_f32() / TRANSITION.as_secs_f32()).min(1.)
        });
        let remaining = (1. - t).powi(3);
        let value = Point {
            x: self.end.x + (self.start.x - self.end.x) * remaining,
            y: self.end.y + (self.start.y - self.end.y) * remaining,
        };
        if self.end != end {
            self.start = value;
            self.since = Some(now);
            self.end = end;
        }
        if value != end {
            w.request_animation_frame();
        }
        value
    }
}

impl ReorderView {
    fn keyboard(&mut self, from: usize, e: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let m = e.keystroke.modifiers;
        if self.pointer.active()
            || !self.entries[from].focus.is_focused(w)
            || !m.alt
            || m.control
            || m.platform
            || m.shift
        {
            return;
        }
        let cols = match self.layout {
            Layout::Grid(n) => usize::from(n.get()),
            Layout::Horizontal => self.entries.len(),
            Layout::Vertical => 1,
        };
        let to = match e.keystroke.key.as_str() {
            "up" if from >= cols => from - cols,
            "down" if from + cols < self.entries.len() => from + cols,
            "left" if !from.is_multiple_of(cols) => from - 1,
            "right" if !(from + 1).is_multiple_of(cols) && from + 1 < self.entries.len() => {
                from + 1
            }
            _ => return,
        };
        self.commit(Reorder { from, to }, cx);
        w.prevent_default();
        cx.stop_propagation();
    }

    fn touch_listener(cx: &Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        canvas(
            |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hit, w, _| {
                w.on_mouse_event(move |e: &TouchDragEvent, phase, w, cx| {
                    if !phase.bubble() {
                        return;
                    }
                    view.update(cx, |s, cx| {
                        let p = position(e.position);
                        match e.phase {
                            TouchPhase::Started if hit.is_hovered(w) && !s.pointer.active() => {
                                if let Some(i) = s.slots.iter().position(|r| {
                                    let d = p - r.origin;
                                    d.x >= 0. && d.y >= 0. && d.x < r.size.x && d.y < r.size.y
                                }) {
                                    s.begin(i, p, true, w, cx);
                                    w.prevent_default();
                                    cx.stop_propagation();
                                }
                            }
                            _ if !s.tracking_touch() => {}
                            TouchPhase::Moved => s.moved(p, w, cx),
                            TouchPhase::Ended => s.end_gesture(DragReason::Release, w, cx),
                            TouchPhase::Cancelled => s.cancel(w, cx),
                            _ => {}
                        }
                    })
                    .ok();
                });
            },
        )
        .absolute()
        .inset_0()
    }
}

impl Render for ReorderView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(w, cx);
        let now = cx.background_executor().now();
        let view = cx.entity();
        let layout = match self.layout {
            Layout::Vertical => div().flex().flex_col(),
            Layout::Horizontal => div().flex().flex_row(),
            Layout::Grid(cols) => div().grid().grid_cols(cols.get()),
        };
        self.shifts.resize(self.entries.len(), Shift::default());
        let items = self
            .entries
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                let active = self.drag.as_ref().is_some_and(|d| d.preview().from == i);
                let delta = self
                    .drag
                    .as_ref()
                    .map_or_else(Point::default, |d| d.offset(i));
                let offset = if active {
                    delta
                } else {
                    self.shifts[i].sample(delta, now, w)
                };
                let body = div()
                    .relative()
                    .left(px(offset.x))
                    .top(px(offset.y))
                    .child((entry.item.body)(w, cx));
                let slot = div()
                    .id(("reorder", entry.key))
                    .relative()
                    .flex_none()
                    .role(Role::ListItem)
                    .aria_label(format!(
                        "{}, {} of {}",
                        entry.item.label,
                        i + 1,
                        self.entries.len()
                    ))
                    .track_focus(&entry.focus)
                    .cursor_grab()
                    .on_key_down(cx.listener(move |s, e, w, cx| s.keyboard(i, e, w, cx)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            s.begin(i, position(e.position), false, w, cx);
                            cx.stop_propagation();
                        }),
                    );
                if active {
                    let size = self.slots[i].size;
                    slot.w(px(size.x)).h(px(size.y)).child(deferred(
                        body.absolute().size_full().shadow_lg().cursor_grabbing(),
                    ))
                } else {
                    slot.child(body).when(
                        w.last_input_was_keyboard() && entry.focus.is_focused(w),
                        |slot| {
                            slot.child(div().absolute().inset_0().border_2().border_color(t.accent))
                        },
                    )
                }
            })
            .collect::<Vec<_>>();
        // Mouse release capture must follow cleanup even in the deferred drag body.
        const AFTER_CLICK_TARGETS: usize = usize::MAX;
        let owner = cx.entity();
        let mouse = canvas(|_, _, _| {}, move |_, _, w, _| gestures::listen(&owner, w))
            .absolute()
            .size_0();
        div()
            .relative()
            .child(Self::touch_listener(cx))
            .child(
                layout
                    .gap(self.gap)
                    .on_children_prepainted(move |bounds, _, cx| {
                        view.update(cx, |s, _| {
                            s.slots = bounds
                                .into_iter()
                                .map(|b| Rect {
                                    origin: position(b.origin),
                                    size: Point {
                                        x: b.size.width.into(),
                                        y: b.size.height.into(),
                                    },
                                })
                                .collect();
                        })
                    })
                    .id("items")
                    .role(Role::List)
                    .children(items),
            )
            .child(deferred(mouse).with_priority(AFTER_CLICK_TARGETS))
    }
}
