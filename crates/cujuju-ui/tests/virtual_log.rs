//! Raw touches run through GPUI's recognizer, which decides what the log is told.
use cujuju_ui::virtual_log::{Align, VirtualLog};
use gpui::{
    AnyElement, App, Context, Empty, Entity, FileDropEvent, Modifiers, MouseButton, Render,
    ScrollEvent, TestAppContext, TouchDragEvent, TouchEvent, TouchId, TouchPhase,
    VisualTestContext, Window, WindowVisibility, canvas, div, point, prelude::*, px, size,
};
use std::{
    cell::RefCell,
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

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
const FLINGS: usize = 20;
const QUIET_FRAMES: usize = 4;

#[derive(Clone, Copy)]
enum Child {
    Plain,
    ClaimsDrag,
    ConsumesScroll,
    /// Stops every press in the capture phase.
    CapturesPresses,
    /// Stops every release in the capture phase.
    CapturesReleases,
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
        Child::CapturesPresses => row.capture_any_mouse_down(|_, _, cx| cx.stop_propagation()),
        Child::CapturesReleases => row
            .capture_any_mouse_up(|_, _, cx| cx.stop_propagation())
            .child(canvas(
                |_, _, _| (),
                |_, _, w, _| {
                    w.on_mouse_event(|e: &ScrollEvent, phase, _, cx| {
                        let over =
                            matches!(e.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled);
                        if phase.capture() && over {
                            cx.stop_propagation();
                        }
                    });
                },
            )),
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

#[derive(Clone, Copy)]
enum Slot {
    Shown,
    Unmounted,
    Hidden,
    /// Under a parent with an id of its own.
    Moved,
}

/// Two logs side by side. The host keeps both and places the first.
struct Pair {
    logs: [Entity<VirtualLog>; 2],
    first: Slot,
    /// Leaves out the second log, which would hear events for the first.
    alone: bool,
}

impl Render for Pair {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let half = || div().flex_1().h_full();
        let log = self.logs[0].clone();
        let first = match self.first {
            Slot::Shown => half().child(log).into_any_element(),
            Slot::Unmounted => half().into_any_element(),
            Slot::Hidden => half().hidden().child(log).into_any_element(),
            Slot::Moved => half().id("moved").child(log).into_any_element(),
        };
        div()
            .size_full()
            .flex()
            .child(first)
            .when(!self.alone, |d| d.child(half().child(self.logs[1].clone())))
    }
}

fn log(child: Child, seen: Phases, cx: &mut Context<VirtualLog>) -> VirtualLog {
    let render = move |_: &str, _: &mut Window, _: &mut App| row(child, &seen);
    let mut view = VirtualLog::new(cx, render);
    view.log.replace(rows(0..ROWS));
    view
}

fn pan_distance() -> f64 {
    f64::from(PAN) - f64::from(gpui::GestureTuning::default().touch_slop)
}

struct Touch {
    x: f32,
    view: Entity<VirtualLog>,
    cx: VisualTestContext,
    seen: Phases,
    id: u64,
    y: f32,
    count: usize,
}

impl Touch {
    /// Starts away from the live edge, so corrections must preserve a reading position.
    fn new(child: Child, cx: &mut TestAppContext) -> Self {
        let seen = Phases::default();
        let phases = seen.clone();
        let (view, cx) = cx.add_window_view(move |_, cx| log(child, phases, cx));
        Self::open(view, VIEW / 2., seen, cx)
    }

    /// Touches the first of two logs, whose rows hold the child.
    fn pair(child: Child, cx: &mut TestAppContext) -> (Self, Entity<Pair>) {
        let (pair, cx) = cx.add_window_view(|_, cx| Pair {
            logs: std::array::from_fn(|_| cx.new(|cx| log(child, Phases::default(), cx))),
            first: Slot::Shown,
            alone: false,
        });
        let view = pair.read_with(&cx, |p, _| p.logs[0].clone());
        (Self::open(view, VIEW / 4., Phases::default(), cx), pair)
    }

    fn open(view: Entity<VirtualLog>, x: f32, seen: Phases, mut cx: VisualTestContext) -> Self {
        cx.simulate_resize(size(px(VIEW), px(VIEW)));
        cx.run_until_parked_with_frame();
        cx.run_until_parked_with_frame();
        view.update(&mut cx, |v, cx| {
            assert!(v.log.scroll_to_key(READING, Align::Center));
            cx.notify();
        });
        cx.run_until_parked_with_frame();
        Self {
            x,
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
            position: point(px(self.x), px(self.y)),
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
            let mut took = Duration::ZERO;
            for _ in 0..SAMPLES {
                std::thread::sleep(SAMPLE.saturating_sub(took));
                let sent = Instant::now();
                self.send(TouchPhase::Moved, PAN / SAMPLES as f32);
                took = sent.elapsed();
            }
            self.send(TouchPhase::Ended, 0.);
            let lifted = self.offset();
            std::thread::sleep(STILL);
            self.cx.update(|w, cx| w.run_next_frame_callbacks(cx));
            if self.offset() > lifted {
                return;
            }
        }
        panic!("no momentum to catch");
    }

    fn rest(&mut self) {
        self.cx.advance_clock(REST);
        for _ in 0..QUIET_FRAMES {
            self.cx.update(|w, cx| w.run_next_frame_callbacks(cx));
            self.cx.run_until_parked_with_frame();
        }
    }

    /// New rows arrive below the reading position.
    fn append(&mut self) {
        self.count += APPENDED;
        let count = self.count;
        self.view.update(&mut self.cx, |v, cx| {
            v.log.replace(rows(0..count));
            cx.notify();
        });
        self.cx.run_until_parked_with_frame();
    }

    fn read<T>(&mut self, read: impl FnOnce(&VirtualLog) -> T) -> T {
        self.view.read_with(&self.cx, |v, _| read(v))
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
    assert_eq!(t.offset() - start, pan_distance());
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
        let mut held = false;
        // A stalled machine can let the momentum run out before the finger lands.
        for _ in 0..FLINGS {
            t.fling();
            t.send(TouchPhase::Started, 0.);
            let caught = t.offset();
            t.append();
            t.rest();
            held = t.scrolling();
            if held {
                assert_eq!(t.offset(), caught);
                break;
            }
            t.send(TouchPhase::Cancelled, 0.);
            t.rest();
        }
        assert!(held, "released under a resting finger");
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
    assert_eq!(t.place(), place - pan_distance());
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

#[gpui::test]
fn child_that_captures_the_release_cannot_hide_it(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::CapturesReleases, cx);
    t.send(TouchPhase::Started, 0.);
    t.send(TouchPhase::Ended, 0.);
    t.assert_settles();
    t.pan();
    assert!(t.scrolling());
    t.send(TouchPhase::Cancelled, 0.);
    t.assert_settles();
}

fn place(pair: &Entity<Pair>, first: Slot, t: &mut Touch) {
    pair.update(&mut t.cx, |p, cx| {
        p.first = first;
        cx.notify();
    });
    t.cx.run_until_parked_with_frame();
}

#[gpui::test]
fn log_that_misses_the_release_settles_when_it_returns(cx: &mut TestAppContext) {
    let (mut t, pair) = Touch::pair(Child::Plain, cx);
    pair.update(&mut t.cx, |p, _| p.alone = true);
    for away in [Slot::Unmounted, Slot::Hidden] {
        t.pan();
        place(&pair, away, &mut t);
        t.send(TouchPhase::Cancelled, 0.);
        place(&pair, Slot::Shown, &mut t);
        t.assert_settles();
    }
}

#[gpui::test]
fn a_new_parent_keeps_the_pan(cx: &mut TestAppContext) {
    let (mut t, pair) = Touch::pair(Child::Plain, cx);
    t.pan();
    place(&pair, Slot::Moved, &mut t);
    t.append();
    t.rest();
    assert!(t.scrolling(), "moving the log released the finger");
    t.send(TouchPhase::Cancelled, 0.);
    t.assert_settles();
}

#[gpui::test]
fn stray_mouse_move_does_not_release_a_pan(cx: &mut TestAppContext) {
    let (mut t, _) = Touch::pair(Child::Plain, cx);
    t.pan();
    let elsewhere = point(px(VIEW * 3. / 4.), px(VIEW / 2.));
    t.cx.simulate_mouse_move(elsewhere, None, Modifiers::none());
    let before = t.offset();
    t.append();
    t.rest();
    assert!(t.scrolling(), "the mouse released a finger");
    assert_eq!(t.offset(), before);
    t.send(TouchPhase::Cancelled, 0.);
    t.assert_settles();
}

#[gpui::test]
fn a_touch_ending_elsewhere_does_not_release_the_mouse(cx: &mut TestAppContext) {
    let (mut t, pair) = Touch::pair(Child::Plain, cx);
    let second = pair.read_with(&t.cx, |p, _| p.logs[1].clone());
    let held = point(px(VIEW * 3. / 4.), px(VIEW / 2.));
    t.cx.simulate_mouse_down(held, MouseButton::Left, Modifiers::none());
    t.pan();
    t.send(TouchPhase::Cancelled, 0.);
    t.rest();
    assert!(second.read_with(&t.cx, |v, _| v.log.is_scrolling()));
    t.send(TouchPhase::Started, 0.);
    t.send(TouchPhase::Ended, 0.);
    t.rest();
    assert!(
        second.read_with(&t.cx, |v, _| v.log.is_scrolling()),
        "a tap released the mouse"
    );
    t.cx.simulate_mouse_up(held, MouseButton::Right, Modifiers::none());
    t.rest();
    assert!(
        second.read_with(&t.cx, |v, _| v.log.is_scrolling()),
        "another button released the mouse"
    );
    t.cx.simulate_mouse_up(held, MouseButton::Left, Modifiers::none());
    t.rest();
    assert!(!second.read_with(&t.cx, |v, _| v.log.is_scrolling()));
    t.assert_settles();
}

#[gpui::test]
fn a_captured_tap_does_not_hide_the_mouse_release(cx: &mut TestAppContext) {
    let (mut t, pair) = Touch::pair(Child::CapturesReleases, cx);
    let second = pair.read_with(&t.cx, |p, _| p.logs[1].clone());
    let held = point(px(VIEW * 3. / 4.), px(VIEW / 2.));
    t.cx.simulate_mouse_down(held, MouseButton::Left, Modifiers::none());
    t.send(TouchPhase::Started, 0.);
    t.send(TouchPhase::Ended, 0.);
    t.rest();
    assert!(second.read_with(&t.cx, |v, _| v.log.is_scrolling()));
    // The first log's rows stop this release before the second log's own listeners.
    let first = point(px(t.x), px(VIEW / 2.));
    t.cx.simulate_mouse_up(first, MouseButton::Left, Modifiers::none());
    t.rest();
    assert!(!second.read_with(&t.cx, |v, _| v.log.is_scrolling()));
}

#[gpui::test]
fn a_captured_tap_does_not_release_the_mouse(cx: &mut TestAppContext) {
    let (mut t, pair) = Touch::pair(Child::CapturesPresses, cx);
    let second = pair.read_with(&t.cx, |p, _| p.logs[1].clone());
    // The second log's rows stop presses too, so press below them.
    second.update(&mut t.cx, |v, cx| {
        v.log.replace(rows(0..1));
        cx.notify();
    });
    t.cx.run_until_parked_with_frame();
    let held = point(px(VIEW * 3. / 4.), px(VIEW / 2.));
    t.cx.simulate_mouse_down(held, MouseButton::Left, Modifiers::none());
    assert!(second.read_with(&t.cx, |v, _| v.log.is_scrolling()));
    t.send(TouchPhase::Started, 0.);
    t.send(TouchPhase::Ended, 0.);
    t.rest();
    assert!(second.read_with(&t.cx, |v, _| v.log.is_scrolling()));
    t.cx.simulate_mouse_up(held, MouseButton::Left, Modifiers::none());
    t.rest();
    assert!(!second.read_with(&t.cx, |v, _| v.log.is_scrolling()));
}

#[gpui::test]
fn a_captured_pan_end_reaches_the_other_log(cx: &mut TestAppContext) {
    let (mut t, pair) = Touch::pair(Child::CapturesReleases, cx);
    t.x = VIEW * 3. / 4.;
    t.view = pair.read_with(&t.cx, |p, _| p.logs[1].clone());
    t.pan();
    assert!(t.scrolling());
    t.send(TouchPhase::Cancelled, 0.);
    t.rest();
    assert!(!t.scrolling());
}

struct Host(Entity<VirtualLog>);

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.0.clone())
    }
}

#[gpui::test]
fn a_held_log_starts_fresh_in_another_window(cx: &mut TestAppContext) {
    moves_to_another_window(true, cx);
}

#[gpui::test]
fn a_log_still_scrolling_settles_in_another_window(cx: &mut TestAppContext) {
    moves_to_another_window(false, cx);
}

fn moves_to_another_window(held: bool, cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    t.pan();
    if !held {
        t.send(TouchPhase::Cancelled, 0.);
    }
    assert!(t.scrolling());
    let view = t.view.clone();
    // The new window paints the log before the old one drops its listeners.
    let next = t.cx.add_window(move |_, _| Host(view));
    let cx = &mut VisualTestContext::from_window(next.into(), &t.cx);
    cx.simulate_resize(size(px(VIEW), px(VIEW)));
    cx.run_until_parked_with_frame();
    // The old window paints it once more, then closes without repainting the new one.
    t.cx.update(|w, _| w.refresh());
    t.cx.run_until_parked_with_frame();
    t.cx.update(|w, _| w.remove_window());
    let log = t.view;
    let settled = |cx: &mut VisualTestContext| {
        cx.advance_clock(REST);
        for _ in 0..QUIET_FRAMES {
            cx.update(|w, cx| w.run_next_frame_callbacks(cx));
            cx.run_until_parked_with_frame();
        }
        !log.read_with(cx, |v, _| v.log.is_scrolling())
    };
    assert!(settled(cx), "still waiting for the closed window");
    let at = point(px(VIEW / 2.), px(VIEW / 2.));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    assert!(!settled(cx));
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    assert!(settled(cx));
    cx.update(|w, _| w.activate_window());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    assert!(!settled(cx));
    cx.deactivate_window();
    assert!(settled(cx), "the log still watches the closed window");
}

#[gpui::test]
fn a_second_window_showing_the_log_keeps_the_hold(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    let view = t.view.clone();
    let next = t.cx.add_window(move |_, _| Host(view));
    let other = &mut VisualTestContext::from_window(next.into(), &t.cx);
    other.simulate_resize(size(px(VIEW), px(VIEW)));
    let rest = |t: &mut Touch, other: &mut VisualTestContext| {
        other.advance_clock(REST);
        for _ in 0..QUIET_FRAMES {
            for cx in [&mut t.cx, &mut *other] {
                cx.update(|w, cx| w.run_next_frame_callbacks(cx));
                cx.update(|w, _| w.refresh());
                cx.run_until_parked_with_frame();
            }
        }
    };
    let at = point(px(VIEW / 2.), px(VIEW / 2.));
    other.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    rest(&mut t, other);
    assert!(t.scrolling(), "the other window released the mouse");
    other.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    rest(&mut t, other);
    assert!(!t.scrolling());
}

#[gpui::test]
fn a_shared_log_settles_when_its_scrolling_window_hides(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    let view = t.view.clone();
    let next = t.cx.add_window(move |_, _| Host(view));
    let other = &mut VisualTestContext::from_window(next.into(), &t.cx);
    other.simulate_resize(size(px(VIEW), px(VIEW)));
    t.pan();
    t.send(TouchPhase::Cancelled, 0.);
    assert!(t.scrolling());
    t.cx.simulate_visibility_change(WindowVisibility::Hidden);
    // A hidden window runs no frames.
    other.advance_clock(REST);
    for _ in 0..QUIET_FRAMES {
        other.update(|w, cx| w.run_next_frame_callbacks(cx));
        other.run_until_parked_with_frame();
    }
    assert!(!t.scrolling());
}

#[gpui::test]
fn a_hidden_window_does_not_take_over_the_frames(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    let view = t.view.clone();
    let next = t.cx.add_window(|_, _| Empty);
    let other = &mut VisualTestContext::from_window(next.into(), &t.cx);
    other.simulate_visibility_change(WindowVisibility::Hidden);
    t.pan();
    t.send(TouchPhase::Cancelled, 0.);
    // GPUI also draws a new window once before it is shown.
    other.update(|w, cx| {
        w.replace_root(cx, |_, _| Host(view));
        w.draw(cx).clear(cx);
    });
    assert!(t.scrolling());
    t.rest();
    assert!(!t.scrolling());
}

#[gpui::test]
fn a_drag_that_ends_outside_the_app_releases_the_mouse(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    let at = point(px(VIEW / 2.), px(VIEW / 2.));
    t.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    t.rest();
    assert!(t.scrolling());
    t.cx.simulate_event(FileDropEvent::Ended);
    t.rest();
    assert!(!t.scrolling());
}

#[gpui::test]
fn a_tap_lets_go_of_a_held_row(cx: &mut TestAppContext) {
    let mut t = Touch::new(Child::Plain, cx);
    t.view.update(&mut t.cx, |v, _| {
        assert!(v.log.hold_row(READING, Align::Center))
    });
    assert!(t.read(|v| v.log.holding().is_some()));
    t.send(TouchPhase::Started, 0.);
    t.send(TouchPhase::Ended, 0.);
    assert!(t.read(|v| v.log.holding().is_none()));
}
