//! Simulated live charts.
//!
//! ```sh
//! cargo run --release -p cujuju-charts-gpui --example chart             # one chart
//! cargo run --release -p cujuju-charts-gpui --example chart -- --grid   # sixteen
//! ```
//!
//! Options: `--idle` stops the ticks, `--tick-ms <n>` sets their interval, `--tick-seconds <n>`
//! ends them early, `--seconds <n>` quits after printing measurements once a second, `--focused`
//! measures in a window that takes the focus, and `--shot <file.png>` saves a picture first.

mod cone;
mod feed;
mod live;
mod trendline;

use std::time::{Duration, Instant};

use gpui::{
    AnyView, App, AppContext, AsyncApp, Bounds, Context, IntoElement, ParentElement, Render,
    StyleRefinement, Styled, WeakEntity, Window, WindowBounds, WindowKind, WindowOptions, div,
    point, px, rgb, size,
};

use live::LiveChart;

const GRID_COLUMNS: usize = 4;
const GRID_CHARTS: usize = GRID_COLUMNS * GRID_COLUMNS;
/// About four trades a second per chart.
const DEFAULT_TICK: Duration = Duration::from_millis(250);

#[derive(Clone, Default)]
struct Args {
    grid: bool,
    idle: bool,
    focused: bool,
    tick: Option<Duration>,
    tick_for: Option<Duration>,
    seconds: Option<u64>,
    shot: Option<String>,
}

impl Args {
    fn parse() -> Self {
        let mut args = Self::default();
        let mut words = std::env::args().skip(1);
        while let Some(word) = words.next() {
            let mut value = || {
                words
                    .next()
                    .unwrap_or_else(|| panic!("{word} needs a value"))
            };
            match word.as_str() {
                "--grid" => args.grid = true,
                "--idle" => args.idle = true,
                "--tick-ms" => {
                    args.tick = Some(Duration::from_millis(
                        value().parse().expect("milliseconds"),
                    ));
                }
                "--tick-seconds" => {
                    args.tick_for = Some(Duration::from_secs(value().parse().expect("seconds")));
                }
                "--focused" => args.focused = true,
                "--seconds" => args.seconds = Some(value().parse().expect("seconds")),
                "--shot" => args.shot = Some(value()),
                other => panic!("unknown option {other}"),
            }
        }
        args
    }
}

struct Grid {
    charts: Vec<LiveChart>,
}

impl Grid {
    fn new(args: &Args, cx: &mut Context<Self>) -> Self {
        let count = if args.grid { GRID_CHARTS } else { 1 };
        let charts = (0..count)
            .map(|seed| LiveChart::new(seed as u64, cx))
            .collect();
        if !args.idle {
            let interval = args.tick.unwrap_or(DEFAULT_TICK);
            let limit = args.tick_for.unwrap_or(Duration::MAX);
            cx.spawn(async move |grid, cx| run_ticks(grid, interval, limit, cx).await)
                .detach();
        }
        Self { charts }
    }
}

async fn run_ticks(grid: WeakEntity<Grid>, interval: Duration, limit: Duration, cx: &mut AsyncApp) {
    let started = Instant::now();
    while started.elapsed() < limit {
        cx.background_executor().timer(interval).await;
        let ticked = grid.update(cx, |grid, cx| {
            for chart in &mut grid.charts {
                chart.tick(cx);
            }
        });
        if ticked.is_err() {
            return;
        }
    }
}

impl Render for Grid {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let columns = self.charts.len().min(GRID_COLUMNS);
        let rows = self.charts.chunks(columns).map(|row| {
            // Cached views redraw only the charts that changed.
            let cells = row.iter().map(|live| {
                let view = AnyView::from(live.chart.clone());
                div()
                    .flex_1()
                    .h_full()
                    .child(view.cached(StyleRefinement::default().size_full()))
            });
            div().flex().flex_1().w_full().gap(px(2.0)).children(cells)
        });
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .bg(rgb(0x334155))
            .children(rows)
    }
}

fn main() {
    let args = Args::parse();
    gpui_platform::application().run(move |cx: &mut App| {
        // Unfocused windows redraw at most 30 times a second.
        let aside = args.seconds.is_some() && !args.focused;
        let bounds = Bounds::new(point(px(40.0), px(60.0)), size(px(1600.0), px(1000.0)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // Measurements must not take the keyboard from whatever is being used.
            focus: !aside,
            kind: if aside {
                WindowKind::PopUp
            } else {
                WindowKind::Normal
            },
            ..WindowOptions::default()
        };
        let grid_args = args.clone();
        let window = cx.open_window(options, move |_, cx| cx.new(|cx| Grid::new(&grid_args, cx)));
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let args = args.clone();
        cx.spawn(async move |cx| {
            let window = window.await.expect("window");
            let measuring = args.seconds.is_some() || args.shot.is_some();
            if args.focused || !measuring {
                cx.update(|cx| cx.activate(true));
            }
            if !measuring {
                return;
            }
            for _ in 0..args.seconds.unwrap_or(1) {
                let started = Instant::now();
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let line = window.update(cx, |grid, _, cx| report(grid, started.elapsed(), cx));
                println!("{}", line.expect("open window"));
            }
            if let Some(path) = &args.shot {
                let image = window.update(cx, |_, window, _| window.render_to_image());
                image
                    .expect("open window")
                    .expect("picture")
                    .save(path)
                    .expect("saved picture");
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
}

fn report(grid: &mut Grid, elapsed: Duration, cx: &mut Context<Grid>) -> String {
    let (mut time, mut draws) = (Duration::ZERO, 0);
    for live in &grid.charts {
        let (spent, count) = live.chart.update(cx, |chart, _| chart.take_draw_time());
        time += spent;
        draws += count;
    }
    let charts = grid.charts.len() as f64;
    let per_second = f64::from(draws) / charts / elapsed.as_secs_f64();
    let each = time.as_secs_f64() * 1000.0 / f64::from(draws.max(1));
    format!(
        "{per_second:.0} redraws/s, {each:.3} ms per chart, {:.2} ms for all",
        each * charts
    )
}
