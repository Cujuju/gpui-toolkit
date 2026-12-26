// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten for GPUI. See ../../cujuju-charts/UPSTREAM.md.
//! Mouse and trackpad input, with upstream's distances and speeds.

use std::rc::Rc;

use gpui::{
    Entity, Hitbox, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, Point, ScrollEvent, Window, px,
};

use crate::chart::Chart;
use crate::frame::{Frame, Region};

/// A press becomes a drag after this many pixels, counted along both axes.
const DRAG_THRESHOLD: f64 = 5.0;
/// Pixels per wheel line. Browsers report lines like this to upstream.
const WHEEL_LINE: Pixels = px(32.0);
/// Wheel pixels for one zoom step, which is also the largest step per event.
const WHEEL_PIXELS_PER_STEP: f64 = 100.0;
/// Chart pixels per wheel pixel when scrolling sideways.
const WHEEL_SCROLL_SPEED: f64 = 0.8;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Drag {
    /// Pressed on a pane, but not moved far enough yet.
    Pressed {
        pane: usize,
        from: (f64, f64),
    },
    Pane(usize),
    PriceAxis(usize),
    TimeAxis,
}

/// Registers this frame's listeners.
pub(crate) fn listen(
    chart: Entity<Chart>,
    frame: Rc<Frame>,
    hitboxes: Vec<(Region, Hitbox)>,
    window: &mut Window,
) {
    let hitboxes: Rc<[_]> = hitboxes.into();
    // Respects anything drawn over the chart, unlike the bounds alone.
    let hovered = move |window: &Window| {
        hitboxes
            .iter()
            .find(|(_, hitbox)| hitbox.is_hovered(window))
            .map(|(region, _)| *region)
    };

    let (entity, at, region) = (chart.clone(), frame.clone(), hovered.clone());
    window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
        if let (true, MouseButton::Left, Some(region)) =
            (phase.bubble(), event.button, region(window))
        {
            entity.update(cx, |chart, cx| {
                chart.press(region, at.local(region, event.position), event.click_count);
                cx.notify();
            });
        }
    });

    let (entity, at, region) = (chart.clone(), frame.clone(), hovered.clone());
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
        if !phase.bubble() {
            return;
        }
        let region = region(window);
        let (dragging, has_crosshair) = {
            let chart = entity.read(cx);
            (chart.drag.is_some(), chart.model.crosshair().is_some())
        };
        let on_pane = matches!(region, Some(Region::Pane(_)));
        if dragging || on_pane || has_crosshair {
            entity.update(cx, |chart, cx| {
                if chart.drag.is_some() && event.pressed_button != Some(MouseButton::Left) {
                    chart.release();
                }
                chart.pointer_moved(region, event.position, &at);
                cx.notify();
            });
        }
    });

    let entity = chart.clone();
    window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
        let hovering = |chart: &Chart| chart.drag.is_none() && chart.model.crosshair().is_some();
        if phase.bubble() && hovering(entity.read(cx)) {
            entity.update(cx, |chart, cx| {
                chart.model.clear_crosshair();
                cx.notify();
            });
        }
    });

    let entity = chart.clone();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        let released = phase.bubble() && event.button == MouseButton::Left;
        if released && entity.read(cx).drag.is_some() {
            entity.update(cx, |chart, _| chart.release());
        }
    });

    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if let (true, Some(region)) = (phase.bubble(), hovered(window)) {
            let delta = event.delta.pixel_delta(WHEEL_LINE);
            let x = frame.local(region, event.position).0;
            chart.update(cx, |chart, cx| {
                chart.wheel(
                    x,
                    f64::from(f32::from(delta.x)),
                    f64::from(f32::from(delta.y)),
                );
                cx.notify();
            });
            cx.stop_propagation();
        }
    });
}

impl Frame {
    /// Position inside a region. Pixels are counted from its top left corner.
    fn local(&self, region: Region, position: Point<Pixels>) -> (f64, f64) {
        let origin = match region {
            Region::Pane(index) => self.panes[index].plot.origin,
            Region::PriceAxis(index) => self.panes[index].axis.origin,
            Region::TimeAxis => self.time_axis.origin,
        };
        let local = position - origin;
        (f64::from(f32::from(local.x)), f64::from(f32::from(local.y)))
    }
}

impl Chart {
    fn press(&mut self, region: Region, (x, y): (f64, f64), clicks: usize) {
        self.model.set_animation(None);
        let double = clicks == 2;
        self.drag = match region {
            Region::PriceAxis(pane) if double => {
                self.model.reset_price_scale(pane);
                None
            }
            Region::TimeAxis if double => {
                self.model.reset_time_scale();
                None
            }
            Region::Pane(pane) => Some(Drag::Pressed { pane, from: (x, y) }),
            Region::PriceAxis(pane) => {
                self.model.start_scale_price(pane, y);
                Some(Drag::PriceAxis(pane))
            }
            Region::TimeAxis => {
                self.model.start_scale_time(x);
                Some(Drag::TimeAxis)
            }
        };
    }

    fn pointer_moved(&mut self, region: Option<Region>, position: Point<Pixels>, frame: &Frame) {
        match self.drag {
            None => match region {
                Some(region @ Region::Pane(pane)) => {
                    let (x, y) = frame.local(region, position);
                    self.model.set_crosshair(x, y, pane);
                }
                _ => self.model.clear_crosshair(),
            },
            Some(Drag::Pressed { pane, from }) => {
                let (x, y) = frame.local(Region::Pane(pane), position);
                if (x - from.0).abs() + (y - from.1).abs() >= DRAG_THRESHOLD {
                    self.model.start_scroll_price(pane, y);
                    self.model.start_scroll_time(x);
                    self.drag = Some(Drag::Pane(pane));
                }
            }
            Some(Drag::Pane(pane)) => {
                let (x, y) = frame.local(Region::Pane(pane), position);
                self.model.scroll_price_to(pane, y);
                self.model.scroll_time_to(x);
                self.model.set_crosshair(x, y, pane);
            }
            Some(Drag::PriceAxis(pane)) => {
                let (_, y) = frame.local(Region::PriceAxis(pane), position);
                self.model.scale_price_to(pane, y);
            }
            Some(Drag::TimeAxis) => {
                let (x, _) = frame.local(Region::TimeAxis, position);
                self.model.scale_time_to(x);
            }
        }
    }

    pub(crate) fn release(&mut self) {
        match self.drag.take() {
            Some(Drag::Pane(pane)) => {
                self.model.end_scroll_price(pane);
                self.model.end_scroll_time();
            }
            Some(Drag::PriceAxis(pane)) => self.model.end_scale_price(pane),
            Some(Drag::TimeAxis) => self.model.end_scale_time(),
            Some(Drag::Pressed { .. }) | None => {}
        }
    }

    /// Up zooms in around `x`, sideways scrolls.
    fn wheel(&mut self, x: f64, right: f64, up: f64) {
        self.model.set_animation(None);
        if up != 0.0 {
            self.model
                .zoom_time(x, (up / WHEEL_PIXELS_PER_STEP).clamp(-1.0, 1.0));
        }
        if right != 0.0 {
            self.model.scroll_chart(right * WHEEL_SCROLL_SPEED);
        }
    }
}
