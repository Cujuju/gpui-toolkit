//! The chart entity: a model, its looks and its drawings.

use std::rc::Rc;
use std::time::{Duration, Instant};

use cujuju_charts::layout::SEPARATOR_HEIGHT;
use cujuju_charts::{ChartModel, ChartOptions, PriceFormat, SeriesId, SeriesKind};
use gpui::{
    App, Bounds, Context, CursorStyle, Hitbox, HitboxBehavior, IntoElement, ParentElement, Pixels,
    Render, Styled, Window, canvas, div, fill, point, size,
};

use crate::frame::{Frame, Region};
use crate::input::{Drag, listen};
use crate::overlay::{Overlay, OverlayId};
use crate::text::pixels;
use crate::theme::{ChartTheme, SeriesStyle};

pub struct Chart {
    pub(crate) model: ChartModel,
    pub(crate) theme: ChartTheme,
    pub(crate) styles: Vec<SeriesStyle>,
    pub(crate) overlays: Vec<(SeriesId, Box<dyn Overlay>)>,
    /// Only grows while the same data is shown, so that the panes do not jitter.
    pub(crate) axis_width: f64,
    pub(crate) drag: Option<Drag>,
    started: Instant,
    draw_time: Duration,
    draws: u32,
}

impl Chart {
    pub fn new(options: ChartOptions, theme: ChartTheme) -> Self {
        Self {
            model: ChartModel::new(options),
            theme,
            styles: Vec::new(),
            overlays: Vec::new(),
            axis_width: 0.0,
            drag: None,
            started: Instant::now(),
            draw_time: Duration::ZERO,
            draws: 0,
        }
    }

    pub fn add_series(
        &mut self,
        kind: SeriesKind,
        format: PriceFormat,
        pane: usize,
        style: SeriesStyle,
    ) -> SeriesId {
        self.styles.push(style);
        self.model.add_series(kind, format, pane)
    }

    pub fn add_overlay(&mut self, series: SeriesId, overlay: impl Overlay + 'static) -> OverlayId {
        self.overlays.push((series, Box::new(overlay)));
        OverlayId(self.overlays.len() - 1)
    }

    pub fn replace_overlay(&mut self, id: OverlayId, overlay: impl Overlay + 'static) {
        self.overlays[id.0].1 = Box::new(overlay);
    }

    pub fn model(&self) -> &ChartModel {
        &self.model
    }

    /// Changes the model. The second argument is the time that the model's methods ask for.
    pub fn edit<R>(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut ChartModel, f64) -> R,
    ) -> R {
        cx.notify();
        let now = self.now();
        change(&mut self.model, now)
    }

    /// Lets the price axis shrink again, for example after new data.
    pub fn reset_axis_width(&mut self) {
        self.axis_width = 0.0;
    }

    /// Time spent laying out and painting, and how often, since the last call.
    pub fn take_draw_time(&mut self) -> (Duration, u32) {
        (
            std::mem::take(&mut self.draw_time),
            std::mem::take(&mut self.draws),
        )
    }

    pub(crate) fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64() * 1000.0
    }

    fn prepare(&mut self, bounds: Bounds<Pixels>, window: &Window) -> Frame {
        let started = Instant::now();
        if self.model.advance_animation(self.now()) {
            window.request_animation_frame();
        }
        let frame = self.lay_out(bounds, window);
        self.draw_time += started.elapsed();
        frame
    }

    fn paint(&mut self, frame: &Frame, window: &mut Window, cx: &mut App) {
        let started = Instant::now();
        window.paint_quad(fill(frame.bounds, self.theme.background));
        self.paint_panes(frame, window, cx);
        for index in 0..frame.panes.len() {
            self.paint_price_axis(index, frame, window, cx);
        }
        for pane in frame.panes.iter().skip(1) {
            let above = point(
                frame.bounds.origin.x,
                pane.plot.origin.y - pixels(SEPARATOR_HEIGHT),
            );
            let line = size(frame.bounds.size.width, pixels(SEPARATOR_HEIGHT));
            window.paint_quad(fill(Bounds::new(above, line), self.theme.separator));
        }
        self.paint_time_axis(frame, window, cx);
        self.draw_time += started.elapsed();
        self.draws += 1;
    }
}

/// Pointer areas with their cursors.
fn hitboxes(frame: &Frame, window: &mut Window) -> Vec<(Region, Hitbox)> {
    let mut regions = vec![(Region::TimeAxis, frame.time_axis)];
    for (index, pane) in frame.panes.iter().enumerate() {
        regions.push((Region::Pane(index), pane.plot));
        regions.push((Region::PriceAxis(index), pane.axis));
    }
    regions
        .into_iter()
        .map(|(region, bounds)| (region, window.insert_hitbox(bounds, HitboxBehavior::Normal)))
        .collect()
}

fn cursor(region: Region) -> CursorStyle {
    match region {
        Region::Pane(_) => CursorStyle::Crosshair,
        Region::PriceAxis(_) => CursorStyle::ResizeUpDown,
        Region::TimeAxis => CursorStyle::ResizeLeftRight,
    }
}

impl Render for Chart {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (measured, painted) = (cx.entity(), cx.entity());
        let content = canvas(
            move |bounds, window, cx| {
                let frame = measured.update(cx, |chart, _| chart.prepare(bounds, window));
                let hitboxes = hitboxes(&frame, window);
                (Rc::new(frame), hitboxes)
            },
            move |_, (frame, hitboxes), window, cx| {
                painted.update(cx, |chart, cx| chart.paint(&frame, window, cx));
                for (region, hitbox) in &hitboxes {
                    window.set_cursor_style(cursor(*region), hitbox);
                }
                listen(painted, frame, hitboxes, window);
            },
        );
        div().size_full().child(content.size_full())
    }
}
