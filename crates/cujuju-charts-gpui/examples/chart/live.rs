//! One simulated live chart: candles, a moving average, volume, a cone and a trendline.

use cujuju_charts::{
    ChartOptions, CrosshairMode, Item, PriceFormat, SeriesId, SeriesKind, TimeScaleOptions,
};
use cujuju_charts_gpui::{Chart, ChartTheme, OverlayId, SeriesStyle};
use gpui::{App, AppContext, Context, Entity, Hsla, font, px, rgb};

use crate::cone::Cone;
use crate::feed::{BAR_SECONDS, FUTURE_SLOTS, Feed, HISTORY_BARS, averages};
use crate::trendline::{Anchor, Trendline};

/// Blank slots in view at first, so that the cone shows.
const FIRST_RIGHT_OFFSET: f64 = 45.0;
/// Stands in for the real width until the first layout; a chart without width has no room for
/// blank slots.
const FIRST_WIDTH: f64 = 1_600.0;
const CONE_SLOTS: f64 = 60.0;
const EXPECTED_MOVE: f64 = 0.006;
/// Bars before the newest one where the trendline starts and ends.
const TRENDLINE_BARS: [usize; 2] = [70, 12];

pub struct LiveChart {
    pub chart: Entity<Chart>,
    feed: Feed,
    candles: SeriesId,
    average: SeriesId,
    volume: SeriesId,
    cone: OverlayId,
}

fn up() -> Hsla {
    rgb(0x22c55e).into()
}

fn down() -> Hsla {
    rgb(0xef4444).into()
}

/// Close to StockApp's default dark chart.
fn theme() -> ChartTheme {
    ChartTheme {
        font: font("Menlo"),
        background: rgb(0x0f172a).into(),
        text: rgb(0x94a3b8).into(),
        grid: rgb(0x1e2334).into(),
        axis_border: rgb(0x334155).into(),
        separator: rgb(0x334155).into(),
        crosshair: rgb(0x758696).into(),
        crosshair_label: rgb(0x334155).into(),
    }
}

impl LiveChart {
    pub fn new(seed: u64, cx: &mut App) -> Self {
        let (feed, history) = Feed::new(seed);
        let mut chart = Chart::new(
            ChartOptions {
                time_scale: TimeScaleOptions {
                    right_offset: FIRST_RIGHT_OFFSET,
                    time_visible: true,
                    allow_shift_on_whitespace_replacement: true,
                    ..TimeScaleOptions::default()
                },
                crosshair: CrosshairMode::Normal,
                ..ChartOptions::default()
            },
            theme(),
        );
        let price = PriceFormat::default();
        let style = SeriesStyle {
            falling: down(),
            ..SeriesStyle::single(up())
        };
        let candles = chart.add_series(SeriesKind::Candles, price, 0, style);
        let line = SeriesStyle {
            line_width: 1.5,
            last_value: false,
            ..SeriesStyle::single(rgb(0xf0b90b).into())
        };
        let average = chart.add_series(SeriesKind::Line, price, 0, line);
        let shares = PriceFormat::Volume {
            precision: 2,
            min_move: 0.01,
        };
        let columns = SeriesKind::Histogram { base: 0.0 };
        let volume = chart.add_series(columns, shares, 1, SeriesStyle::single(up()));

        let anchor = |bars: usize| {
            let candle = history[HISTORY_BARS - bars];
            Anchor {
                time: candle.time,
                price: candle.low,
            }
        };
        let [from, to] = TRENDLINE_BARS.map(anchor);
        let color = rgb(0x22d3ee).into();
        chart.add_overlay(
            candles,
            Trendline {
                from,
                to,
                color,
                width: px(2.0),
            },
        );
        let cone = chart.add_overlay(candles, cone(&feed, HISTORY_BARS as i32 - 1));

        let newest = feed.newest().time;
        let blanks =
            (1..=FUTURE_SLOTS).map(|slot| Item::whitespace(newest + slot as f64 * BAR_SECONDS));
        let bars: Vec<Item> = history
            .iter()
            .map(|candle| candle.item())
            .chain(blanks)
            .collect();
        let volumes: Vec<Item> = history.iter().map(|candle| candle.volume_item()).collect();
        let entity = cx.new(|cx: &mut Context<Chart>| {
            chart
                .edit(cx, |model, now| {
                    model.set_width(FIRST_WIDTH);
                    model.set_data(candles, &bars, now)?;
                    model.set_data(average, &averages(&history), now)?;
                    model.set_data(volume, &volumes, now)
                })
                .expect("generated bars are in order");
            chart
        });
        Self {
            chart: entity,
            feed,
            candles,
            average,
            volume,
            cone,
        }
    }

    /// Applies one simulated trade.
    pub fn tick(&mut self, cx: &mut App) {
        let (candle, starts_bar) = self.feed.tick();
        let (candles, average, volume) = (self.candles, self.average, self.volume);
        let mean = Item::value(candle.time, self.feed.average());
        self.chart.update(cx, |chart, cx| {
            chart
                .edit(cx, |model, now| {
                    if starts_bar {
                        // The bar fills the first blank slot, so add another at the end.
                        let last = candle.time + FUTURE_SLOTS as f64 * BAR_SECONDS;
                        model.update(candles, Item::whitespace(last), now)?;
                    }
                    model.update_history(candles, candle.item(), now)?;
                    model.update(average, mean, now)?;
                    model.update(volume, candle.volume_item(), now)
                })
                .expect("ticks are in order");
            let newest = chart.model().time_scale().base_index();
            chart.replace_overlay(self.cone, cone(&self.feed, newest));
        });
    }
}

fn cone(feed: &Feed, newest: i32) -> Cone {
    let anchor = feed.newest().close;
    Cone {
        anchor,
        expected_move: anchor * EXPECTED_MOVE,
        last_slot: f64::from(newest),
        start: feed.bar_progress(),
        end: CONE_SLOTS,
        expiry: "Dec 29",
        up: up(),
        down: down(),
    }
}
