//! Raw touches run through GPUI's recognizer, which decides what the log is told.
use cujuju_ui::virtual_log::{Align, VirtualLog};
use gpui::{
    AnyElement, App, Entity, TestAppContext, TouchDragEvent, TouchEvent, TouchId, TouchPhase,
    VisualTestContext, Window, canvas, div, point, prelude::*, px, size,
};
use std::{cell::RefCell, ops::Range, rc::Rc, time::Duration};

const ROW: f32 = 20.;
const ROWS: usize = 200;
const APPENDED: usize = 10;
const READING: &str = "150";
const VIEW: f32 = 400.;
const PAN: f32 = 100.;
/// Beyond the log's quiet time and GPUI's long press.
const REST: Duration = Duration::from_millis(600);
/// GPUI times flings on the real clock and drops the velocity of a finger this still.
const STILL: Duration = Duration::from_millis(60);
const SAMPLE: Duration = Duration::from_millis(8);
const SAMPLES: usize = 4;
const FLINGS: usize = 5;
const QUIET_FRAMES: usize = 4;

#[derive(Clone, Copy)]
enum Child {
    Plain,
    ClaimsDrag,
    ConsumesScroll,
}

type Phases = Rc<RefCell<Vec<TouchPhase>>>;

fn rows(range: Range<usize>) -> impl Iterator<Item = (String, f64)> {
    range.map(|i| (i.to_string(), ROW.into()))
}

fn row(child: Child, seen: &Phases) -> AnyElement {
    let seen = seen.clone();
    let row = div().id("child").h(px(ROW)).w_full();
    match child {
        Child::Plain => row,
        Child::ConsumesScroll => row.on_scroll(move |e, _, cx| {
            seen.borrow_mut().push(e.touch_phase);
            cx.stop_propagation();
        }),
        Child::ClaimsDrag => row.child(
            canvas(
                |_, _, _| (),
                move |bounds, _, w, _| {
                    w.on_mouse_event(move |e: &TouchDragEvent, phase, w, _| {
                        if phase.bubble() && bounds.contains(&e.start_position) {
                            seen.borrow_mut().push(e.phase);
                            w.prevent_default();
                        }
                    });
                },
            )
            .size_full(),
        ),
    }
    .into_any_element()
}

struct Touch<'a> {
    view: Entity<VirtualLog>,
    cx: &'a mut VisualTestContext,
    seen: Phases,
    id: u64,
    y: f32,
    count: usize,
}

impl<'a> Touch<'a> {
    /// Starts away from the live edge, so corrections must preserve a reading position.
    fn new(child: Child, cx: &'a mut TestAppContext) -> Self {
        let seen = Phases::default();
        let phases = seen.clone();
        let (view, cx) = cx.add_window_view(move |w, cx| {
            let render = move |_: &str, _: &mut Window, _: &mut App| row(child, &phases);
            let mut view = VirtualLog::new(w, cx, render);
            view.log.replace(rows(0..ROWS));
            view
        });
        cx.simulate_resize(size(px(VIEW), px(VIEW)));
        cx.run_until_parked();
        view.update(cx, |v, cx| {
            assert!(v.log.scroll_to_key(READING, Align::Center));
            cx.notify();
        });
        cx.run_until_parked();
        Self {
            view,
            cx,
            seen,
            id: 0,
            y: 0.,
            count: ROWS,
        }
    }

    fn send(&mut self, phase: TouchPhase, by: f32) {
        if phase == TouchPhase::Started {
            self.id += 1;
            self.y = VIEW / 2.;
        }
        self.y += by;
        self.cx.simulate_event(TouchEvent {
            id: TouchId(self.id),
            phase,
            position: point(px(VIEW / 2.), px(self.y)),
            ..Default::default()
        });
    }

    fn pan(&mut self) {
        self.send(TouchPhase::Started, 0.);
        self.send(TouchPhase::Moved, PAN);
    }

    /// Retries when a busy machine stalls between samples and GPUI sees a still finger.
    fn fling(&mut self) {
        for _ in 0..FLINGS {
            self.send(TouchPhase::Started, 0.);
            for _ in 0..SAMPLES {
                std::thread::sleep(SAMPLE);
                self.send(TouchPhase::Moved, PAN / SAMPLES as f32);
            }
            self.send(TouchPhase::Ended, 0.);
            let lifted = self.offset();
            std::thread::sleep(STILL);
            self.cx.update(|w, cx| w.simulate_next_frame(cx));
            if self.offset() > lifted {
                return;
            }
        }
        panic!("no momentum to catch");
    }

    fn rest(&mut self) {
        self.cx.executor().advance_clock(REST);
        for _ in 0..QUIET_FRAMES {
            self.cx.update(|w, cx| w.simulate_next_frame(cx));
            self.cx.run_until_parked();
        }
    }

    /// New rows arrive below the reading position.
    fn append(&mut self) {
        self.count += APPENDED;
        let count = self.count;
        self.view.update(self.cx, |v, cx| {
            v.log.replace(rows(0..count));
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn read<T>(&mut self, read: impl FnOnce(&VirtualLog) -> T) -> T {
        self.view.read_with(self.cx, |v, _| read(v))
    }
    fn place(&mut self) -> f64 {
        self.read(|v| v.log.bottom_of(READING).unwrap())
    }
    fn offset(&mut self) -> f64 {
        self.read(|v| v.log.offset())
    }
    fn scrolling(&mut self) -> bool {
        self.read(|v| v.log.is_scrolling())
    }

    fn assert_settles(&mut self) {
        let place = self.place();
        self.append();
        self.rest();
        assert!(!self.scrolling(), "still scrolling after release");
        assert_eq!(self.read(|v| v.log.shift()), 0., "correction not committed");
        assert_eq!(self.place(), place, "reading position moved");
    }
}

#[gpui::test]
fn touch_that_never_pans_leaves_the_log_at_rest(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    for end in [TouchPhase::Cancelled, TouchPhase::Ended] {
        for long_press in [false, true] {
            t.send(TouchPhase::Started, 0.);
            if long_press {
                t.rest();
            }
            t.send(end, 0.);
            t.assert_settles();
        }
    }
}

#[gpui::test]
fn still_lift_ends_the_pan(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    let start = t.offset();
    t.pan();
    std::thread::sleep(STILL);
    t.send(TouchPhase::Ended, 0.);
    assert_eq!(t.offset() - start, f64::from(PAN));
    t.assert_settles();
}

#[gpui::test]
fn held_pan_defers_offset_writes_until_it_is_cancelled(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    t.pan();
    let before = (t.offset(), t.place());
    t.append();
    t.rest();
    assert!(t.scrolling());
    assert_eq!((t.offset(), t.place()), before);
    assert_ne!(t.read(|v| v.log.shift()), 0.);
    t.send(TouchPhase::Cancelled, 0.);
    t.assert_settles();
}

#[gpui::test]
fn second_touch_holds_the_momentum_it_catches(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    for end in [TouchPhase::Ended, TouchPhase::Cancelled] {
        t.fling();
        t.send(TouchPhase::Started, 0.);
        let caught = t.offset();
        t.append();
        t.rest();
        assert!(t.scrolling(), "released under a resting finger");
        assert_eq!(t.offset(), caught);
        t.send(end, 0.);
        t.assert_settles();
    }
}

#[gpui::test]
fn correction_before_the_pan_keeps_its_travel_exact(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    let place = t.place();
    t.send(TouchPhase::Started, 0.);
    t.append();
    t.rest();
    assert_eq!(t.place(), place);
    t.send(TouchPhase::Moved, PAN);
    assert_eq!(t.place(), place - f64::from(PAN));
    t.send(TouchPhase::Cancelled, 0.);
    t.assert_settles();
}

#[gpui::test]
fn child_keeps_the_drag_it_claims(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::ClaimsDrag, cx);
    let offset = t.offset();
    t.pan();
    assert!(!t.scrolling());
    t.send(TouchPhase::Ended, 0.);
    assert_eq!(t.offset(), offset);
    assert_eq!(
        *t.seen.borrow(),
        [TouchPhase::Started, TouchPhase::Moved, TouchPhase::Ended]
    );
    t.assert_settles();
}

#[gpui::test]
fn child_that_consumes_the_pan_cannot_hide_its_end(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::ConsumesScroll, cx);
    let offset = t.offset();
    t.pan();
    t.send(TouchPhase::Cancelled, 0.);
    assert_eq!(t.offset(), offset);
    assert_eq!(
        *t.seen.borrow(),
        [TouchPhase::Started, TouchPhase::Cancelled]
    );
    t.assert_settles();
}
