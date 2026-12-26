//! Real mouse and wheel events, checked against the model.

use cujuju_charts::price_scale::PriceScale;
use cujuju_charts::{ChartOptions, Item, PriceFormat, SeriesKind};
use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, ScrollDelta, ScrollEvent,
    TestAppContext, VisualTestContext, point, px, size,
};

use crate::text::pixels;
use crate::{Chart, ChartTheme, SeriesStyle};

const WIDTH: f64 = 900.0;
const HEIGHT: f64 = 600.0;
const BARS: usize = 500;
const BAR_SECONDS: f64 = 60.0;
/// Safely inside the only pane.
const INSIDE: (f64, f64) = (400.0, 200.0);
const TOLERANCE: f64 = 1e-6;

struct Rig<'a> {
    chart: Entity<Chart>,
    cx: &'a mut VisualTestContext,
}

fn rig(cx: &mut TestAppContext) -> Rig<'_> {
    let (chart, cx) = cx.add_window_view(|_, cx| {
        let mut chart = Chart::new(ChartOptions::default(), ChartTheme::default());
        let style = SeriesStyle::candles();
        let candles = chart.add_series(SeriesKind::Candles, PriceFormat::default(), 0, style);
        let bars: Vec<Item> = (0..BARS)
            .map(|bar| {
                let open = 100.0 + (bar as f64 / 9.0).sin() * 10.0;
                Item::bar(
                    bar as f64 * BAR_SECONDS,
                    open,
                    open + 2.0,
                    open - 2.0,
                    open + 1.0,
                )
            })
            .collect();
        chart
            .edit(cx, |model, now| {
                model.set_width(WIDTH);
                model.set_data(candles, &bars, now)
            })
            .expect("bars are in order");
        chart
    });
    cx.simulate_resize(size(pixels(WIDTH), pixels(HEIGHT)));
    cx.run_until_parked();
    Rig { chart, cx }
}

impl Rig<'_> {
    fn read<R>(&mut self, get: impl FnOnce(&Chart) -> R) -> R {
        let chart = self.chart.clone();
        self.cx.update(|_, cx| get(chart.read(cx)))
    }

    fn spacing(&mut self) -> f64 {
        self.read(|chart| chart.model.time_scale().bar_spacing())
    }

    fn offset(&mut self) -> f64 {
        self.read(|chart| chart.model.time_scale().right_offset())
    }

    /// Prices at the pane's top and bottom.
    fn prices(&mut self) -> (f64, f64) {
        self.read(|chart| {
            let scale: &PriceScale = &chart.model.panes()[0].scale;
            let base = chart.model.pane_first_value(0).expect("bars are in view");
            (
                scale.coordinate_to_price(0.0, base),
                scale.coordinate_to_price(scale.height(), base),
            )
        })
    }

    fn price_axis(&mut self, y: f64) -> (f64, f64) {
        let width = self.read(|chart| chart.axis_width);
        assert!(width > 0.0, "the price axis has no width");
        (WIDTH - width / 2.0, y)
    }

    fn time_axis(x: f64) -> (f64, f64) {
        (x, HEIGHT - 5.0)
    }

    fn hover(&mut self, to: (f64, f64)) {
        self.cx.simulate_mouse_move(at(to), None, Modifiers::none());
    }

    fn press(&mut self, from: (f64, f64), clicks: usize) {
        self.hover(from);
        self.cx.simulate_event(MouseDownEvent {
            position: at(from),
            button: MouseButton::Left,
            click_count: clicks,
            ..Default::default()
        });
    }

    fn drag_to(&mut self, to: (f64, f64)) {
        self.cx
            .simulate_mouse_move(at(to), MouseButton::Left, Modifiers::none());
    }

    fn release(&mut self, to: (f64, f64)) {
        self.cx
            .simulate_mouse_up(at(to), MouseButton::Left, Modifiers::none());
    }

    fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.press(from, 1);
        self.drag_to(((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0));
        self.drag_to(to);
        self.release(to);
    }

    fn wheel(&mut self, x: f64, y: f64) {
        self.hover(INSIDE);
        self.cx.simulate_event(ScrollEvent {
            position: at(INSIDE),
            delta: ScrollDelta::Pixels(point(pixels(x), pixels(y))),
            ..Default::default()
        });
    }
}

fn at((x, y): (f64, f64)) -> Point<Pixels> {
    point(pixels(x), pixels(y))
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < TOLERANCE
}

#[gpui::test]
fn dragging_a_pane_scrolls_time_with_the_pointer(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    let (spacing, offset) = (rig.spacing(), rig.offset());
    let end = (INSIDE.0 + 120.0, INSIDE.1);
    // Upstream counts from where the drag starts: the first move past the threshold.
    rig.drag(INSIDE, end);
    assert!(near(rig.offset(), offset - 60.0 / spacing));
    assert!(near(rig.spacing(), spacing));
    rig.hover((INSIDE.0, INSIDE.1 + 50.0));
    assert!(
        near(rig.offset(), offset - 60.0 / spacing),
        "still dragging"
    );
}

#[gpui::test]
fn a_press_that_barely_moves_is_not_a_drag(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    let offset = rig.offset();
    rig.drag(INSIDE, (INSIDE.0 + 4.0, INSIDE.1));
    assert!(near(rig.offset(), offset));
}

#[gpui::test]
fn a_release_outside_the_window_ends_the_drag(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    rig.press(INSIDE, 1);
    rig.drag_to((INSIDE.0 + 50.0, INSIDE.1));
    let offset = rig.offset();
    rig.hover((INSIDE.0 + 90.0, INSIDE.1));
    assert!(near(rig.offset(), offset));
    assert!(rig.read(|chart| chart.drag.is_none()));
}

#[gpui::test]
fn the_wheel_zooms_around_the_pointer(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    let bar =
        |rig: &mut Rig| rig.read(|chart| chart.model.time_scale().coordinate_to_logical(INSIDE.0));
    let (spacing, under) = (rig.spacing(), bar(&mut rig));
    rig.wheel(0.0, 50.0);
    assert!(rig.spacing() > spacing);
    assert!(
        (bar(&mut rig) - under).abs() < 0.01,
        "the bar under the pointer moved"
    );
    rig.wheel(0.0, -100.0);
    assert!(rig.spacing() < spacing);
}

#[gpui::test]
fn a_sideways_wheel_scrolls(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    let (spacing, offset) = (rig.spacing(), rig.offset());
    rig.wheel(100.0, 0.0);
    assert!(near(rig.offset(), offset - 80.0 / spacing));
    assert!(near(rig.spacing(), spacing));
}

#[gpui::test]
fn dragging_the_price_axis_stretches_until_a_double_click(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    let (top, bottom) = rig.prices();
    let (from, to) = (rig.price_axis(150.0), rig.price_axis(300.0));
    rig.drag(from, to);
    let (wide_top, wide_bottom) = rig.prices();
    assert!(wide_top > top && wide_bottom < bottom);
    rig.press(from, 2);
    rig.release(from);
    let (reset_top, reset_bottom) = rig.prices();
    assert!(near(reset_top, top) && near(reset_bottom, bottom));
}

#[gpui::test]
fn dragging_the_time_axis_changes_spacing_until_a_double_click(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    let spacing = rig.spacing();
    rig.drag(Rig::time_axis(300.0), Rig::time_axis(500.0));
    assert!(!near(rig.spacing(), spacing));
    rig.press(Rig::time_axis(300.0), 2);
    rig.release(Rig::time_axis(300.0));
    assert!(near(rig.spacing(), spacing));
}

#[gpui::test]
fn the_crosshair_follows_the_pointer_and_leaves_with_it(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    rig.hover(INSIDE);
    let x = rig.read(|chart| chart.model.crosshair().expect("over a pane").x);
    let spacing = rig.spacing();
    assert!(
        (x - INSIDE.0).abs() <= spacing,
        "it snaps to the nearest bar"
    );
    let axis = rig.price_axis(150.0);
    rig.hover(axis);
    assert!(rig.read(|chart| chart.model.crosshair().is_none()));
}

#[gpui::test]
fn the_window_edge_clears_the_crosshair(cx: &mut TestAppContext) {
    let mut rig = rig(cx);
    rig.hover(INSIDE);
    rig.cx.simulate_event(gpui::MouseExitEvent {
        position: point(px(-1.0), px(200.0)),
        ..Default::default()
    });
    assert!(rig.read(|chart| chart.model.crosshair().is_none()));
}
