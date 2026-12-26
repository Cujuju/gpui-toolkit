// Replays random data and gestures through upstream's TypeScript engine and prints each state.
// Run it with ./run.sh; ../tests/replay.rs compares the Rust engine against the output.
import { size } from 'fancy-canvas';
import { chartOptionsDefaults } from 'lwc/api/options/chart-options-defaults';
import { seriesOptionsDefaults } from 'lwc/api/options/series-options-defaults';
import { candlestickSeries } from 'lwc/model/series/candlestick-series';
import { histogramSeries } from 'lwc/model/series/histogram-series';
import { lineSeries } from 'lwc/model/series/line-series';
import { ChartModel } from 'lwc/model/chart-model';
import { DataLayer } from 'lwc/model/data-layer';
import { HorzScaleBehaviorTime } from 'lwc/model/horz-scale-behavior-time/horz-scale-behavior-time';
import { InvalidateMask, TimeScaleInvalidationType } from 'lwc/model/invalidate-mask';
import { fromLog } from 'lwc/model/price-scale-conversions';
import { Series } from 'lwc/model/series';
import { PriceAxisWidget } from 'lwc/gui/price-axis-widget';

const [scenarios, stepsPerScenario] = process.argv.slice(2).map(Number);
const SHAPES_EVERY = 7;
const START = 1_700_000_000;

let clock = 0;
performance.now = () => clock;

/** Mulberry32: small, seeded and the same on every machine. */
function random(seed: number): () => number {
	return () => {
		seed = (seed + 0x6d2b79f5) | 0;
		let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
		t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

function scenario(seed: number): unknown {
	const next = random(seed);
	const pick = <T>(values: T[]): T => values[Math.floor(next() * values.length)];
	const between = (min: number, max: number) => min + next() * (max - min);
	const whole = (min: number, max: number) => Math.floor(between(min, max + 1));
	const chance = (share: number) => next() < share;
	clock = 1000;

	const step = pick([1, 60, 300, 3600, 86400]);
	const magnitude = pick([1.2, 100, 42000]);
	const precision = pick([0, 2, 4]);
	const config = {
		seed,
		ratio: pick([1, 2, 1.5]),
		barSpacing: pick([6, 6, 1.3, 14]),
		rightOffset: pick([0, 0, 5]),
		fixLeftEdge: chance(0.15),
		fixRightEdge: chance(0.15),
		lockRange: chance(0.2),
		rightBarStays: chance(0.2),
		shiftOnNewBar: chance(0.8),
		shiftOnWhitespace: chance(0.5),
		timeVisible: chance(0.7),
		secondsVisible: chance(0.5),
		mode: pick([0, 0, 0, 1, 2, 3]),
		inverted: chance(0.1),
		marginTop: pick([0.2, 0.05]),
		marginBottom: pick([0.1, 0.3]),
		crosshair: pick([0, 1, 3]),
		precision,
		minMove: 10 ** -precision * pick([1, 5]),
	};

	const options = chartOptionsDefaults<number>() as any;
	options.localization = { ...options.localization, locale: 'en-US' };
	options.crosshair = { ...options.crosshair, mode: config.crosshair };
	options.timeScale = {
		...options.timeScale,
		barSpacing: config.barSpacing,
		rightOffset: config.rightOffset,
		fixLeftEdge: config.fixLeftEdge,
		fixRightEdge: config.fixRightEdge,
		lockVisibleTimeRangeOnResize: config.lockRange,
		rightBarStaysOnScroll: config.rightBarStays,
		shiftVisibleRangeOnNewBar: config.shiftOnNewBar,
		allowShiftVisibleRangeOnWhitespaceReplacement: config.shiftOnWhitespace,
		timeVisible: config.timeVisible,
		secondsVisible: config.secondsVisible,
	};
	options.rightPriceScale = {
		...options.rightPriceScale,
		mode: config.mode,
		invertScale: config.inverted,
		scaleMargins: { top: config.marginTop, bottom: config.marginBottom },
	};

	(globalThis as any).window = { devicePixelRatio: config.ratio };
	const behavior = new HorzScaleBehaviorTime();
	behavior.setOptions(options);
	let pending: InvalidateMask | null = null;
	const model = new ChartModel<any>((mask: InvalidateMask) => {
		if (pending === null) {
			pending = mask;
		} else {
			pending.merge(mask);
		}
	}, options, behavior as any) as any;
	const layer = new DataLayer<any>(behavior as any) as any;

	const add = (definition: any, pane: number, extra: object) => {
		const all = { ...seriesOptionsDefaults, ...definition.defaultOptions, ...extra };
		const series = new Series(model, definition.type, all, definition.createPaneView);
		model.addSeriesToPane(series, pane);
		return series as any;
	};
	const priceFormat = { type: 'price', precision: config.precision, minMove: config.minMove };
	const candles = add(candlestickSeries, 0, { priceFormat });
	const line = add(lineSeries, 0, { priceFormat });
	const columns = add(histogramSeries, 1, { priceFormat: { type: 'volume', precision: 0, minMove: 1 } });
	const all = [candles, line, columns];
	// Hover tests are not ported, and upstream's throws for columns out of view.
	all.forEach((series: any) => { series._paneView.hitTest = () => null; });
	const scaleOf = (pane: number) => model.panes()[pane].rightPriceScale();

	/** What the chart widget does on the next animation frame. */
	const frame = () => {
		for (let round = 0; round < 2 && pending !== null; round++) {
			const mask: InvalidateMask = pending;
			pending = null;
			model.panes().forEach((pane: any, index: number) => {
				if (mask.invalidateForPane(index).autoScale) {
					pane.momentaryAutoScale();
				}
			});
			for (const change of mask.timeScaleInvalidations() as any[]) {
				const scale = model.timeScale();
				switch (change.type) {
					case TimeScaleInvalidationType.FitContent: scale.fitContent(); break;
					case TimeScaleInvalidationType.ApplyRange: scale.setLogicalRange(change.value); break;
					case TimeScaleInvalidationType.ApplyBarSpacing: scale.setBarSpacing(change.value); break;
					case TimeScaleInvalidationType.ApplyRightOffset: scale.setRightOffset(change.value); break;
					case TimeScaleInvalidationType.Reset: scale.restoreDefault(); break;
					case TimeScaleInvalidationType.Animation:
						scale.setRightOffset(change.value.getPosition(clock));
						if (!change.value.finished(clock)) {
							animation = change.value;
						}
						break;
				}
			}
		}
		pending = null;
		if (animation !== null) {
			model.setTimeScaleAnimation(animation);
			animation = null;
		}
	};
	let animation: any = null;

	const send = (update: any) => {
		for (const series of update.series.keys()) {
			series.invalidatePaneViewData();
		}
		model.updateTimeScale(update.timeScale.baseIndex, update.timeScale.points, update.timeScale.firstChangedPointIndex);
		update.series.forEach((value: any, series: any) => series.setData(value.data, value.info));
		model.timeScale().recalculateIndicesWithData();
		model.recalculateAllPanes();
	};
	const item = (series: number, row: number[]): any => {
		const [time, ...value] = row;
		if (value.length === 0) {
			return { time };
		}
		return series === 0
			? { time, open: value[0], high: value[1], low: value[2], close: value[3] }
			: { time, value: value[0] };
	};

	const internalTime = (time: number) => behavior.convertHorzItemToInternal(time as any);
	const apply = (op: any[]) => {
		const [name, a, b, c] = op;
		switch (name) {
			case 'set': return send(layer.setSeriesData(all[a], b.map((row: number[]) => item(a, row))));
			case 'update': return send(layer.updateSeriesData(all[a], item(a, b), false));
			case 'history': return send(layer.updateSeriesData(all[a], item(a, b), true));
			case 'pop': return send(layer.popSeriesData(all[a], b)[1]);
			case 'width': return model.setWidth(a);
			case 'height': return model.setPaneHeight(model.panes()[a], b);
			case 'startScroll': return model.startScrollTime(a);
			case 'scrollTo': return model.scrollTimeTo(a);
			case 'endScroll': return model.endScrollTime();
			case 'startScale': return model.startScaleTime(a);
			case 'scaleTo': return model.scaleTimeTo(a);
			case 'endScale': return model.endScaleTime();
			case 'scrollChart': return model.scrollChart(a);
			case 'zoom': return model.zoomTime(a, b);
			case 'startScalePrice': return model.startScalePrice(model.panes()[a], scaleOf(a), b);
			case 'scalePriceTo': return model.scalePriceTo(model.panes()[a], scaleOf(a), b);
			case 'endScalePrice': return model.endScalePrice(model.panes()[a], scaleOf(a));
			case 'startScrollPrice': return model.startScrollPrice(model.panes()[a], scaleOf(a), b);
			case 'scrollPriceTo': return model.scrollPriceTo(model.panes()[a], scaleOf(a), b);
			case 'endScrollPrice': return model.endScrollPrice(model.panes()[a], scaleOf(a));
			// Upstream leaves the crosshair behind in these two until the pointer moves. Ours follows.
			case 'resetPrice':
				model.resetPriceScale(model.panes()[a], scaleOf(a));
				return model.updateCrosshair();
			case 'mode':
				model.applyPriceScaleOptions('right', { mode: b }, a);
				return model.updateCrosshair();
			case 'fit': return model.fitContent();
			case 'resetTime': return model.resetTimeScale();
			case 'spacing': return model.setBarSpacing(a);
			case 'offset': return model.setRightOffset(a);
			case 'range': return model.setTargetLogicalRange({ from: a, to: b });
			case 'animate': return model.timeScale().scrollToOffsetAnimated(a, b);
			case 'stopAnimation': return model.stopTimeScaleAnimation();
			case 'baseTime': return model.setBaseTime(a === null ? null : internalTime(a));
			case 'crosshair': return model.setAndSaveCurrentPosition(a, b, null, model.panes()[c]);
			case 'clearCrosshair': return model.clearCurrentPosition();
			// Upstream fits the scale to the remaining series on the next change. Ours does so at once.
			case 'visible':
				all[a].applyOptions({ visible: b });
				return model.recalculateAllPanes();
			case 'frame': return undefined;
			default: throw new Error(name);
		}
	};

	const rectangles = (series: any): number[] => {
		const out: number[] = [];
		const context = { fillStyle: '', fillRect: (...rect: number[]) => out.push(...rect) };
		const scope = { context, horizontalPixelRatio: config.ratio, verticalPixelRatio: config.ratio };
		series._paneView.update();
		series._paneView.renderer()?.draw({ useBitmapCoordinateSpace: (draw: any) => draw(scope) }, false);
		return out;
	};

	const snapshot = (position: number) => {
		const time = model.timeScale();
		const logical = time.visibleLogicalRange();
		const strict = time.visibleStrictRange();
		const width = time.width();
		const marks = time.marks() ?? [];
		const heaviest = marks.length === 0 ? 0 : behavior.maxTickMarkWeight(marks);
		const crosshair = model.crosshairSource();
		const shown = crosshair.pane() !== null && crosshair.visible();
		const point = shown ? time.indexToTimeScalePoint(crosshair.appliedIndex()) : null;
		return {
			points: time.isEmpty() ? 0 : time._points.length,
			time: time.isEmpty() ? null : [time.baseIndex(), time.barSpacing(), time.rightOffset()],
			logical: logical === null ? null : [logical.left(), logical.right()],
			strict: strict === null ? null : [strict.left(), strict.right()],
			x: time.isEmpty() ? [] : [0, 0.37, 1].map((at: number) => time.indexToCoordinate(Math.round(strict.left() + at * (strict.right() - strict.left())))),
			index: time.isEmpty() ? [] : [0, 0.37, 1].map((at: number) => time.coordinateToIndex(at * width)),
			marks: marks.map((mark: any) => [mark.coord, mark.label, mark.weight >= heaviest]),
			panes: model.panes().map((pane: any, index: number) => {
				const scale = scaleOf(index);
				const range = scale.priceRange();
				const first = scale.firstValue();
				const usable = range !== null && first !== null && !scale.isEmpty();
				return {
					auto: scale.isAutoScale(),
					range: range === null ? null : [range.minValue(), range.maxValue()].map(
						(value: number) => scale.isLog() ? fromLog(value, scale.getLogFormula()) : value
					),
					marks: usable ? scale.marks().map((mark: any) => [mark.coord, mark.label]) : [],
					prices: usable ? [0, 0.4, 1].map((at: number) => scale.coordinateToPrice(at * scale.height(), first)) : [],
					labels: usable ? [0, 0.4, 1].map((at: number) => scale.formatPrice(scale.coordinateToPrice(at * scale.height(), first), first)) : [],
				};
			}),
			closeY: all.map((series: any) => {
				const scale = series.priceScale();
				const first = series.firstValue();
				if (first === null || strict === null || scale.isEmpty()) {
					return null;
				}
				const bar = series.bars().search(strict.right(), -1);
				return bar === null ? null : scale.priceToCoordinate(bar.value[3], first.value);
			}),
			crosshair: shown ? [
				model.panes().indexOf(crosshair.pane()),
				crosshair.appliedIndex(),
				crosshair.appliedX(),
				crosshair._price,
				crosshair.appliedY(),
				point === null ? null : time.formatDateTime(point),
			] : null,
			shapes: position % SHAPES_EVERY === 0 ? [rectangles(candles), rectangles(columns)] : null,
		};
	};

	const steps: unknown[] = [];
	const run = (...op: any[]) => {
		clock += pick([5, 16, 16, 90]);
		apply(op);
		frame();
		// The generator keeps changing its rows, so record them as they are now.
		steps.push({ now: clock, op: structuredClone(op), state: snapshot(steps.length) });
	};

	// Generated data. Series 1 and 2 follow the candles, sometimes with holes.
	const round = (value: number) => Number(value.toFixed(config.precision));
	let price = magnitude;
	let time = START + whole(0, 90) * 86400;
	const newBar = (at: number): number[] => {
		const open = price;
		price = Math.max(magnitude * 0.01, price * (1 + between(-0.004, 0.004)));
		const high = Math.max(open, price) * (1 + between(0, 0.002));
		const low = Math.min(open, price) * (1 - between(0, 0.002));
		return [at, round(open), round(high), round(low), round(price)];
	};
	const volume = () => Math.round(between(0, 50000));
	let bars: number[][] = [];
	const count = pick([0, 1, 30, 400, 1500]);
	for (let bar = 0; bar < count; bar++) {
		time += step * (chance(0.03) ? whole(2, 40) : 1);
		bars.push(newBar(time));
	}
	const blanks = (from: number, many: number) => Array.from({ length: many }, (_, index) => [from + (index + 1) * step]);
	let last = bars.at(-1) ?? null;
	let width = whole(200, 900);
	let heights = [whole(100, 500), whole(40, 200)];

	run('width', width);
	run('height', 0, heights[0]);
	run('height', 1, heights[1]);
	const future = chance(0.5) ? whole(1, 60) : 0;
	run('set', 0, [...bars, ...blanks(time, future)]);
	const average = (rows: number[][]) => rows.filter(() => !chance(0.1)).map((row: number[]) => [row[0], round((row[2] + row[3]) / 2)]);
	run('set', 1, average(bars));
	run('set', 2, bars.map((row: number[]) => [row[0], volume()]));

	/** Updates a series, as a change to history when the series already has later items. */
	const change = (series: number, row: number[]): void => {
		const newest = layer._seriesLastTimePoint.get(all[series])?.timestamp;
		if (newest === undefined || row[0] >= newest) {
			run('update', series, row);
		} else if (layer._pointDataByTimePoint.has(behavior.key(internalTime(row[0])))) {
			run('history', series, row);
		}
	};

	const tick = (): void => {
		if (last === null || chance(0.3)) {
			const at = (last?.[0] ?? time) + step * (chance(0.1) ? whole(2, 5) : 1);
			last = newBar(at);
			bars.push(last);
		} else {
			price = Math.max(magnitude * 0.01, price * (1 + between(-0.002, 0.002)));
			last[4] = round(price);
			last[2] = Math.max(last[2], last[4]);
			last[3] = Math.min(last[3], last[4]);
		}
		change(0, [...last]);
		if (chance(0.7)) {
			change(2, [last[0], volume()]);
		}
	};

	const x = () => between(0, width);
	const gestures: [number, () => void][] = [
		[6, () => { tick(); }],
		[4, () => {
			const priced = chance(0.6);
			let [atX, atY] = [x(), between(0, heights[0])];
			run('stopAnimation');
			if (priced) { run('startScrollPrice', 0, atY); }
			run('startScroll', atX);
			for (let move = whole(1, 6); move--;) {
				atX += between(-60, 60);
				atY += between(-20, 20);
				if (priced) { run('scrollPriceTo', 0, atY); }
				run('scrollTo', atX);
				if (chance(0.2)) { tick(); }
			}
			if (priced) { run('endScrollPrice', 0); }
			run('endScroll');
		}],
		[4, () => { for (let turn = whole(1, 5); turn--;) { run('zoom', x(), between(-1, 1)); } }],
		[3, () => run('scrollChart', between(-200, 200))],
		[2, () => {
			const pane = whole(0, 1);
			let y = between(0, heights[pane]);
			run('startScalePrice', pane, y);
			for (let move = whole(1, 4); move--;) { y += between(-30, 30); run('scalePriceTo', pane, y); }
			run('endScalePrice', pane);
		}],
		[2, () => {
			let at = x();
			run('startScale', at);
			for (let move = whole(1, 4); move--;) { at += between(-40, 40); run('scaleTo', at); }
			run('endScale');
		}],
		[5, () => { const pane = whole(0, 1); run('crosshair', x(), between(0, heights[pane]), pane); }],
		[1, () => run('clearCrosshair')],
		[2, () => {
			const pane = whole(0, 1);
			// On a log scale with no bar in view, upstream converts a range that it then never refits.
			if (!scaleOf(pane).isLog() || scaleOf(pane).firstValue() !== null) {
				run('resetPrice', pane);
			}
		}],
		[1, () => run('resetTime')],
		[1, () => run('fit')],
		[1, () => run('spacing', between(0.3, 40))],
		[1, () => run('offset', between(-300, 20))],
		[1, () => { const from = between(-20, count); run('range', from, from + between(2, 300)); }],
		[1, () => {
			const pane = whole(0, 1);
			// With autoscale off, upstream fits the bars that were visible when it was last on.
			if (scaleOf(pane).isAutoScale()) {
				run('mode', pane, pick([0, 1, 2, 3]));
			}
		}],
		[1, () => run('visible', 1, chance(0.5))],
		[2, () => { width = whole(150, 1200); run('width', width); }],
		[1, () => { const pane = whole(0, 1); heights[pane] = whole(30, 600); run('height', pane, heights[pane]); }],
		[1, () => { run('animate', between(-50, 10), 300); for (let left = 4; left--;) { run('frame'); } }],
		[1, () => {
			const points = model.timeScale()._points;
			if (points.length > 0) {
				const at = points[Math.max(0, points.length - whole(1, 80))].originalTime;
				run('baseTime', chance(0.4) ? null : at + (chance(0.1) ? 0.5 : 0));
			}
		}],
		[1, () => {
			// Older history arrives, as when scrolling back.
			if (bars.length > 0) {
				const older = blanks(bars[0][0] - step * 101, whole(1, 100)).map((row: number[]) => newBar(row[0]));
				bars = [...older, ...bars];
				run('set', 0, [...bars, ...blanks(Math.max(time, last![0]), future)]);
				run('set', 1, average(bars));
			}
		}],
		[1, () => {
			if (bars.length > 5) {
				const at = whole(0, bars.length - 2);
				bars[at][4] = bars[at][1];
				run('history', 0, [...bars[at]]);
			}
		}],
		[process.env.POP ? 2 : 0, () => run('pop', 1, whole(1, 3))],
	];
	const total = gestures.reduce((sum: number, [weight]) => sum + weight, 0);
	while (steps.length < stepsPerScenario) {
		let at = next() * total;
		gestures.find(([weight]) => (at -= weight) < 0)![1]();
	}
	return { config, steps };
}

/** Labels of one height on an axis, before and after upstream moves them apart. */
function labels(seed: number): unknown {
	const next = random(seed);
	const height = 40 + Math.floor(next() * 300);
	const label = 12 + Math.floor(next() * 12);
	const before = Array.from({ length: Math.floor(next() * 8) }, () => next() * height);
	const views = before.map((coordinate: number) => {
		let render: number | null = null;
		return {
			coordinate: () => coordinate,
			getRenderCoordinate: () => render ?? coordinate,
			getFixedCoordinate: () => render ?? coordinate,
			hasRenderCoordinate: () => render !== null,
			setRenderCoordinate: (value: number) => { render = value; },
			height: () => label,
		};
	});
	(PriceAxisWidget.prototype as any)._fixLabelOverlap.call({ _size: size({ width: 50, height }) }, views, {}, height / 2);
	return { height, label, before, after: views.map((view: any) => view.getFixedCoordinate()) };
}

for (let seed = 1; seed <= scenarios; seed++) {
	process.stdout.write(JSON.stringify({ scenario: scenario(seed) }) + '\n');
}
process.stdout.write(JSON.stringify({ labels: Array.from({ length: 200 }, (_, seed) => labels(seed)) }) + '\n');
