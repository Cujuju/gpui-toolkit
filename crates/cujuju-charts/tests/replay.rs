//! Replays data and gestures recorded from upstream's TypeScript engine and compares every state.
//!
//! `CHART_REPLAY=<file>` reads a longer recording made with `replay/run.sh`.

use std::collections::BTreeMap;

use cujuju_charts::geometry::{CandlePosition, DeviceRect, candle_shapes, column_shapes};
use cujuju_charts::layout::spread_labels;
use cujuju_charts::{
    ChartModel, ChartOptions, CrosshairMode, Item, Plot, PriceFormat, PriceScaleMode,
    PriceScaleOptions, SeriesId, SeriesKind, TimeScaleOptions, VisibleRange,
};
use serde::Deserialize;
use serde_json::Value;

const RECORDING: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/replay.jsonl");
/// Difference allowed between the engines, relative to the size of the value.
const TOLERANCE: f64 = 1e-7;
/// Values below this are compared as if they had this size, since zero is rarely exact.
const SMALLEST_SIZE: f64 = 1e-3;
const CANDLES: usize = 0;
const COLUMNS: usize = 2;

/// A line of the recording: either a scenario or the label cases.
#[derive(Deserialize)]
struct Record {
    scenario: Option<Scenario>,
    #[serde(default)]
    labels: Vec<Labels>,
}

#[derive(Deserialize)]
struct Scenario {
    config: Config,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    seed: u32,
    ratio: f64,
    bar_spacing: f64,
    right_offset: f64,
    fix_left_edge: bool,
    fix_right_edge: bool,
    lock_range: bool,
    right_bar_stays: bool,
    shift_on_new_bar: bool,
    shift_on_whitespace: bool,
    time_visible: bool,
    seconds_visible: bool,
    mode: u64,
    inverted: bool,
    margin_top: f64,
    margin_bottom: f64,
    crosshair: u64,
    precision: u32,
    min_move: f64,
}

#[derive(Deserialize)]
struct Step {
    now: f64,
    op: Vec<Value>,
    state: State,
}

/// Pane, bar, x, price, y and time label.
type CrosshairState = (usize, i32, f64, Option<f64>, Option<f64>, Option<String>);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    points: usize,
    time: Option<(i32, f64, f64)>,
    logical: Option<(f64, f64)>,
    strict: Option<(i32, i32)>,
    x: Vec<f64>,
    index: Vec<i32>,
    marks: Vec<(f64, String, bool)>,
    panes: Vec<PaneState>,
    close_y: Vec<Option<f64>>,
    crosshair: Option<CrosshairState>,
    shapes: Option<(Vec<f64>, Vec<f64>)>,
}

#[derive(Deserialize)]
struct PaneState {
    auto: bool,
    range: Option<(f64, f64)>,
    marks: Vec<(f64, String)>,
    prices: Vec<f64>,
    labels: Vec<String>,
}

#[derive(Deserialize)]
struct Labels {
    height: f64,
    label: f64,
    before: Vec<f64>,
    after: Vec<f64>,
}

/// Mismatches by kind, with the first examples of each.
#[derive(Default)]
struct Report {
    compared: usize,
    worst: f64,
    mismatches: BTreeMap<&'static str, Vec<String>>,
}

impl Report {
    fn same(
        &mut self,
        kind: &'static str,
        at: &str,
        ours: impl PartialEq + ToText,
        theirs: impl ToText,
    ) {
        self.compared += 1;
        let (ours, theirs) = (ours.text(), theirs.text());
        if ours != theirs {
            self.fail(kind, format!("{at}: ours {ours}, upstream {theirs}"));
        }
    }

    fn close(&mut self, kind: &'static str, at: &str, ours: f64, theirs: f64) {
        self.compared += 1;
        let difference = (ours - theirs).abs() / theirs.abs().max(SMALLEST_SIZE);
        if difference <= TOLERANCE {
            self.worst = self.worst.max(difference);
        } else {
            self.fail(kind, format!("{at}: ours {ours}, upstream {theirs}"));
        }
    }

    fn all_close(&mut self, kind: &'static str, at: &str, ours: &[f64], theirs: &[f64]) {
        if ours.len() == theirs.len() {
            for (&ours, &theirs) in ours.iter().zip(theirs) {
                self.close(kind, at, ours, theirs);
            }
        } else {
            self.fail(
                kind,
                format!(
                    "{at}: ours {} values, upstream {}",
                    ours.len(),
                    theirs.len()
                ),
            );
        }
    }

    fn fail(&mut self, kind: &'static str, message: String) {
        self.mismatches.entry(kind).or_default().push(message);
    }
}

trait ToText {
    fn text(&self) -> String;
}

impl<T: std::fmt::Debug> ToText for T {
    fn text(&self) -> String {
        format!("{self:?}")
    }
}

fn mode(code: u64) -> PriceScaleMode {
    match code {
        0 => PriceScaleMode::Normal,
        1 => PriceScaleMode::Logarithmic,
        2 => PriceScaleMode::Percentage,
        _ => PriceScaleMode::IndexedTo100,
    }
}

fn chart(config: &Config) -> ChartModel {
    let mut model = ChartModel::new(ChartOptions {
        time_scale: TimeScaleOptions {
            right_offset: config.right_offset,
            bar_spacing: config.bar_spacing,
            fix_left_edge: config.fix_left_edge,
            fix_right_edge: config.fix_right_edge,
            lock_visible_range_on_resize: config.lock_range,
            right_bar_stays_on_scroll: config.right_bar_stays,
            shift_visible_range_on_new_bar: config.shift_on_new_bar,
            allow_shift_on_whitespace_replacement: config.shift_on_whitespace,
            time_visible: config.time_visible,
            seconds_visible: config.seconds_visible,
            ..TimeScaleOptions::default()
        },
        price_scale: PriceScaleOptions {
            mode: mode(config.mode),
            inverted: config.inverted,
            margin_top: config.margin_top,
            margin_bottom: config.margin_bottom,
            ..PriceScaleOptions::default()
        },
        crosshair: match config.crosshair {
            0 => CrosshairMode::Normal,
            1 => CrosshairMode::Magnet,
            _ => CrosshairMode::MagnetOhlc,
        },
        ..ChartOptions::default()
    });
    let price = PriceFormat::Price {
        precision: config.precision,
        min_move: config.min_move,
    };
    model.add_series(SeriesKind::Candles, price, 0);
    model.add_series(SeriesKind::Line, price, 0);
    let volume = PriceFormat::Volume {
        precision: 0,
        min_move: 1.0,
    };
    model.add_series(SeriesKind::Histogram { base: 0.0 }, volume, 1);
    model
}

fn item(row: &Value) -> Item {
    let row: Vec<f64> = Vec::deserialize(row).expect("row");
    match row[..] {
        [time] => Item::whitespace(time),
        [time, value] => Item::value(time, value),
        [time, open, high, low, close] => Item::bar(time, open, high, low, close),
        _ => panic!("unexpected row"),
    }
}

fn apply(model: &mut ChartModel, op: &[Value], now: f64) {
    let number = |at: usize| op[at].as_f64().expect("number");
    let count = |at: usize| op[at].as_u64().expect("count") as usize;
    let series = || SeriesId(count(1));
    match op[0].as_str().expect("name") {
        "set" => {
            let items: Vec<Item> = op[2].as_array().expect("rows").iter().map(item).collect();
            model.set_data(series(), &items, now).expect("valid data");
        }
        "update" => model
            .update(series(), item(&op[2]), now)
            .expect("valid update"),
        "history" => model
            .update_history(series(), item(&op[2]), now)
            .expect("valid update"),
        "pop" => model.pop(series(), count(2), now),
        "width" => model.set_width(number(1)),
        "height" => model.set_pane_height(count(1), number(2)),
        "startScroll" => model.start_scroll_time(number(1)),
        "scrollTo" => model.scroll_time_to(number(1)),
        "endScroll" => model.end_scroll_time(),
        "startScale" => model.start_scale_time(number(1)),
        "scaleTo" => model.scale_time_to(number(1)),
        "endScale" => model.end_scale_time(),
        "scrollChart" => model.scroll_chart(number(1)),
        "zoom" => model.zoom_time(number(1), number(2)),
        "startScalePrice" => model.start_scale_price(count(1), number(2)),
        "scalePriceTo" => model.scale_price_to(count(1), number(2)),
        "endScalePrice" => model.end_scale_price(count(1)),
        "startScrollPrice" => model.start_scroll_price(count(1), number(2)),
        "scrollPriceTo" => model.scroll_price_to(count(1), number(2)),
        "endScrollPrice" => model.end_scroll_price(count(1)),
        "resetPrice" => model.reset_price_scale(count(1)),
        "mode" => model.set_price_mode(count(1), mode(op[2].as_u64().expect("mode"))),
        "fit" => model.fit_content(),
        "resetTime" => model.reset_time_scale(),
        "spacing" => model.set_bar_spacing(number(1)),
        "offset" => model.set_right_offset(number(1)),
        "range" => model.set_logical_range(VisibleRange {
            from: number(1),
            to: number(2),
        }),
        "animate" => model.scroll_to_offset(number(1), now, number(2)),
        "stopAnimation" => model.set_animation(None),
        "baseTime" => model.set_base_time(op[1].as_f64(), now),
        "crosshair" => model.set_crosshair(number(1), number(2), count(3)),
        "clearCrosshair" => model.clear_crosshair(),
        "visible" => model.set_visible(series(), op[2].as_bool().expect("flag")),
        "frame" => {}
        name => panic!("unknown step {name}"),
    }
    model.advance_animation(now);
}

fn compare(model: &mut ChartModel, expected: &State, ratio: f64, at: &str, report: &mut Report) {
    let marks = model.time_marks();
    let scale = model.time_scale();
    report.same("time points", at, scale.points().len(), expected.points);
    if let Some((base, spacing, offset)) = expected.time {
        report.same("base index", at, scale.base_index(), base);
        report.close("bar spacing", at, scale.bar_spacing(), spacing);
        report.close("right offset", at, scale.right_offset(), offset);
    }
    let logical = scale.visible_logical_range();
    report.same(
        "logical range",
        at,
        logical.is_some(),
        expected.logical.is_some(),
    );
    if let (Some(ours), Some((from, to))) = (logical, expected.logical) {
        report.close("logical range", at, ours.from, from);
        report.close("logical range", at, ours.to, to);
    }
    let strict = scale.visible_range().map(|range| (range.from, range.to));
    report.same("visible bars", at, strict, expected.strict);
    if let Some((from, to)) = expected.strict.filter(|_| expected.points > 0) {
        const SAMPLES: [f64; 3] = [0.0, 0.37, 1.0];
        let sample = |share: f64| f64::from(from) + share * f64::from(to - from);
        let x =
            SAMPLES.map(|share| scale.index_to_coordinate((sample(share) + 0.5).floor() as i32));
        report.all_close("bar x", at, &x, &expected.x);
        let index = SAMPLES.map(|share| scale.coordinate_to_index(share * scale.width()));
        report.same("bar at x", at, index.to_vec(), &expected.index);
    }

    let labels: Vec<_> = marks
        .iter()
        .map(|mark| (mark.label.clone(), mark.major))
        .collect();
    let theirs: Vec<_> = expected
        .marks
        .iter()
        .map(|mark| (mark.1.clone(), mark.2))
        .collect();
    report.same("time labels", at, labels, theirs);
    let ours: Vec<f64> = marks.iter().map(|mark| mark.coordinate).collect();
    let theirs: Vec<f64> = expected.marks.iter().map(|mark| mark.0).collect();
    report.all_close("time label x", at, &ours, &theirs);

    for (pane, expected) in expected.panes.iter().enumerate() {
        compare_pane(model, pane, expected, at, report);
    }
    for (series, &theirs) in expected.close_y.iter().enumerate() {
        let ours = close_y(model, SeriesId(series));
        report.same("last close", at, ours.is_some(), theirs.is_some());
        if let (Some(ours), Some(theirs)) = (ours, theirs) {
            report.close("last close y", at, ours, theirs);
        }
    }
    compare_crosshair(model, expected, at, report);
    if let Some((candles, columns)) = &expected.shapes {
        report.all_close(
            "candle shapes",
            at,
            &candle_rectangles(model, ratio),
            candles,
        );
        report.all_close(
            "column shapes",
            at,
            &column_rectangles(model, ratio),
            columns,
        );
    }
}

fn compare_pane(
    model: &ChartModel,
    pane: usize,
    expected: &PaneState,
    at: &str,
    report: &mut Report,
) {
    const SAMPLES: [f64; 3] = [0.0, 0.4, 1.0];
    let scale = &model.panes()[pane].scale;
    report.same("auto scale", at, scale.options().auto_scale, expected.auto);
    let range = scale.visible_values();
    report.same("price range", at, range.is_some(), expected.range.is_some());
    let base = model.pane_first_value(pane).filter(|_| !scale.is_empty());
    report.same(
        "base value",
        at,
        base.is_some(),
        !expected.prices.is_empty(),
    );
    let Some(base) = base.filter(|_| !expected.prices.is_empty()) else {
        return;
    };
    // Without data nothing is drawn, and upstream's placeholder range drifts in log mode.
    if let (Some(ours), Some((min, max))) = (range, expected.range) {
        report.close("price range", at, ours.min, min);
        report.close("price range", at, ours.max, max);
    }
    let prices = SAMPLES.map(|share| scale.coordinate_to_price(share * scale.height(), base));
    report.all_close("price at y", at, &prices, &expected.prices);
    let labels = prices.map(|price| scale.format_price(price, base));
    report.same("price text", at, labels.to_vec(), &expected.labels);

    let marks = scale.marks();
    let ours: Vec<&String> = marks.iter().map(|mark| &mark.label).collect();
    let theirs: Vec<&String> = expected.marks.iter().map(|mark| &mark.1).collect();
    report.same("price labels", at, ours, theirs);
    let ours: Vec<f64> = marks.iter().map(|mark| mark.coordinate).collect();
    let theirs: Vec<f64> = expected.marks.iter().map(|mark| mark.0).collect();
    report.all_close("price label y", at, &ours, &theirs);
}

fn compare_crosshair(model: &ChartModel, expected: &State, at: &str, report: &mut Report) {
    let ours = model.crosshair();
    report.same(
        "crosshair",
        at,
        ours.is_some(),
        expected.crosshair.is_some(),
    );
    if let (Some(ours), Some((pane, index, x, price, y, label))) = (ours, &expected.crosshair) {
        report.same("crosshair bar", at, (ours.pane, ours.index), (pane, index));
        report.close("crosshair x", at, ours.x, *x);
        report.same("crosshair price", at, ours.price.is_some(), price.is_some());
        if let (Some(ours), Some(price), Some(y)) = (ours.price, price, y) {
            report.close("crosshair price", at, ours.price, *price);
            report.close("crosshair y", at, ours.y, *y);
        }
        report.same("crosshair time", at, model.crosshair_time_label(), label);
    }
}

fn close_y(model: &ChartModel, id: SeriesId) -> Option<f64> {
    let scale = &model.panes()[model.series()[id.0].pane()].scale;
    let base = model.first_value(id).filter(|_| !scale.is_empty())?;
    let close = model
        .bars(id)
        .value(model.last_visible_bar(id)?, Plot::Close);
    Some(scale.price_to_coordinate(close, base))
}

fn candle_rectangles(model: &ChartModel, ratio: f64) -> Vec<f64> {
    let id = SeriesId(CANDLES);
    let scale = &model.panes()[0].scale;
    let time = model.time_scale();
    let (Some(range), Some(base), false) = (
        time.visible_range(),
        model.first_value(id),
        scale.is_empty(),
    ) else {
        return Vec::new();
    };
    let bars = model.bars(id);
    let y = scale.bar_projection(base);
    let positions = bars
        .positions(range.from, range.to)
        .map(|at| CandlePosition {
            x: time.index_to_coordinate(bars.indices()[at]),
            open: y(bars.value(at, Plot::Open)),
            high: y(bars.value(at, Plot::High)),
            low: y(bars.value(at, Plot::Low)),
            close: y(bars.value(at, Plot::Close)),
        });
    let shapes = candle_shapes(positions, time.bar_spacing(), ratio);
    let mut out = Vec::new();
    let mut add = |rect: DeviceRect| out.extend([rect.x, rect.y, rect.width, rect.height]);
    // Upstream draws all wicks, then all borders, then all bodies.
    for shape in &shapes {
        add(shape.wick_above);
        add(shape.wick_below);
    }
    for shape in &shapes {
        let DeviceRect {
            x,
            y,
            width,
            height,
        } = shape.frame;
        let Some(border) = shape.border else {
            add(shape.frame);
            continue;
        };
        let inner = width - 2.0 * border;
        add(DeviceRect {
            x: x + border,
            y,
            width: inner,
            height: border,
        });
        add(DeviceRect {
            x: x + border,
            y: y + height - border,
            width: inner,
            height: border,
        });
        add(DeviceRect {
            x,
            y,
            width: border,
            height,
        });
        add(DeviceRect {
            x: x + width - border,
            y,
            width: border,
            height,
        });
    }
    shapes
        .iter()
        .filter_map(|shape| shape.body)
        .for_each(&mut add);
    out
}

fn column_rectangles(model: &ChartModel, ratio: f64) -> Vec<f64> {
    let id = SeriesId(COLUMNS);
    let scale = &model.panes()[1].scale;
    let time = model.time_scale();
    let (Some(range), Some(base), false) = (
        time.visible_range(),
        model.first_value(id),
        scale.is_empty(),
    ) else {
        return Vec::new();
    };
    let bars = model.bars(id);
    let y = scale.bar_projection(base);
    let items: Vec<_> = bars
        .positions_with_neighbors(range.from, range.to)
        .map(|at| {
            let index = bars.indices()[at];
            (
                index,
                time.index_to_coordinate(index),
                y(bars.value(at, Plot::Close)),
            )
        })
        .collect();
    let base_y = scale.price_to_coordinate(0.0, base);
    column_shapes(&items, base_y, time.bar_spacing(), ratio)
        .iter()
        .flat_map(|rect| [rect.x, rect.y, rect.width, rect.height])
        .collect()
}

fn replay(Scenario { config, steps }: &Scenario, report: &mut Report) {
    let mut model = chart(config);
    for (position, step) in steps.iter().enumerate() {
        apply(&mut model, &step.op, step.now);
        let at = format!("seed {} step {position} {}", config.seed, step.op[0]);
        compare(&mut model, &step.state, config.ratio, &at, report);
    }
}

#[test]
fn matches_the_typescript_engine() {
    let path = std::env::var("CHART_REPLAY").unwrap_or_else(|_| RECORDING.into());
    let recording = std::fs::read_to_string(&path).expect("recording");
    let mut report = Report::default();
    let (mut scenarios, mut steps_run) = (0, 0);
    for line in recording.lines() {
        let record: Record = serde_json::from_str(line).expect("record");
        if let Some(scenario) = record.scenario {
            scenarios += 1;
            steps_run += scenario.steps.len();
            replay(&scenario, &mut report);
        }
        for (position, case) in record.labels.iter().enumerate() {
            let mut ours = case.before.clone();
            spread_labels(&mut ours, case.label, case.height);
            report.all_close(
                "label overlap",
                &format!("labels {position}"),
                &ours,
                &case.after,
            );
        }
    }
    println!(
        "{scenarios} scenarios, {steps_run} steps, {} values compared, worst accepted difference {:e}",
        report.compared, report.worst
    );
    for (kind, examples) in &report.mismatches {
        println!("{kind}: {} mismatches", examples.len());
        for example in examples.iter().take(3) {
            println!("  {}", &example[..example.len().min(400)]);
        }
    }
    assert!(report.mismatches.is_empty(), "the engines disagree");
}
