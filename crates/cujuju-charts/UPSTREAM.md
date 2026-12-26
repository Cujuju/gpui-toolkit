# Upstream

This crate is a hand-written Rust port of parts of TradingView Lightweight Charts, which is
Copyright (c) 2025 TradingView, Inc. and licensed under Apache-2.0. See [LICENSE](LICENSE) and
[NOTICE](NOTICE). All ported files were changed: they were rewritten in Rust. An app that ships
this crate must show the TradingView attribution and link that the NOTICE asks for.

| Source | Commit |
| --- | --- |
| [v5.4.0](https://github.com/tradingview/lightweight-charts/releases/tag/v5.4.0) | `09f8159f48e7ce48472c8f15a8d99c7d5240fd74` |
| [PR #2266](https://github.com/tradingview/lightweight-charts/pull/2266), whose merge base is v5.4.0 | `c1dc7efa31d3a282a46e76f040191e18f73553ea` |

To review later changes, diff upstream's `src/` and `tests/unittests/` from the PR commit, then
port what matters by hand and repeat the comparison below.

## Files

| Here | Upstream `src/` |
| --- | --- |
| `data_layer.rs`, `plot_list.rs` | `model/data-layer.ts`, `model/plot-list.ts` |
| `calendar.rs`, `tick_marks.rs`, `format.rs` | `model/horz-scale-behavior-time/`, `model/tick-marks.ts`, `formatters/` |
| `time_scale.rs`, `animation.rs` | `model/time-scale.ts`, `model/kinetic-animation.ts` |
| `price_scale.rs`, `price_range.rs`, `price_ticks.rs` | `model/price-scale.ts`, `model/price-scale-conversions.ts`, `model/price-tick-mark-builder.ts`, `model/price-tick-span-calculator.ts` |
| `model.rs`, `series.rs`, `crosshair.rs` | `model/chart-model.ts`, `model/pane.ts`, `model/series.ts`, `model/crosshair.ts`, `model/magnet.ts` |
| `geometry.rs` | `renderers/candlesticks-renderer.ts`, `renderers/histogram-renderer.ts`, `renderers/optimal-bar-width.ts` |
| `layout.rs` | `gui/chart-widget.ts`, `gui/price-axis-widget.ts`, `gui/time-axis-widget.ts` |

## Comparison with the TypeScript engine

`tests/replay.rs` replays recorded data and gestures and compares every state: visible ranges,
coordinates, prices, axis labels, the crosshair, and candle and column rectangles.

```sh
# <upstream> is a checkout of the PR commit. <tools> has esbuild and fancy-canvas@2.1.0 installed.
crates/cujuju-charts/replay/run.sh <upstream> <tools> /tmp/replay.jsonl 400 300
CHART_REPLAY=/tmp/replay.jsonl cargo test --release -p cujuju-charts --test replay -- --nocapture
```

With 400 scenarios (121,064 steps, 51.5 million values, tolerance 1e-7 of each value), 8 values
differ. Four are label positions on a log scale, by less than a millionth of a pixel. Four are
volumes above 1e21, which JavaScript prints as `2e+23B` and this crate prints in full.

## Deliberate differences

- Price scales refit as soon as something changes. Upstream refits when a value is next read, so
  hiding a series or changing the mode shows there only after another change.
- The crosshair follows a price-scale reset or mode change. Upstream moves it with the pointer.
- Changing the mode with autoscale off fits the bars in view. Upstream fits the bars that were in
  view when autoscale was last on.
- Resetting a log scale with no bar in view keeps its range. Upstream converts it out of log units.
- Removing the newest bars rebuilds time labels from the first removed point. Upstream reports the
  last point instead.
- Unusual price steps use decimal dividers. Upstream throws for them.
- Points in time are numbers (seconds since 1970, UTC). The current time is passed in.

The replay generator avoids the second to fourth cases, so they are not counted above.

## Not ported

Left and overlay price scales, custom price ranges, edge tick marks, conflation, skipping
whitespace, a right offset in pixels, label alignment at fixed edges, custom formatters and
languages, business days and date strings, removing or reordering series and panes, hit tests,
touch input, and all series types other than candles, lines and histograms. Kinetic scrolling is
ported and tested, but no input uses it; upstream's default for a mouse is also off.
