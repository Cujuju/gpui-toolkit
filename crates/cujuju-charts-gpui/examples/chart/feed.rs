//! Simulated one-minute candles with live ticks.

use cujuju_charts::{Color, Item};

pub const HISTORY_BARS: usize = 2_000;
/// Blank slots kept after the newest bar, where the cone is drawn.
pub const FUTURE_SLOTS: usize = 120;
pub const BAR_SECONDS: f64 = 60.0;
/// 2023-11-14 22:13:20 UTC.
const FIRST_BAR: f64 = 1_700_000_000.0;
const TICKS_PER_BAR: u32 = 40;
const AVERAGE_BARS: usize = 20;
const VOLUME_UP: Color = Color(0x22c5_5e66);
const VOLUME_DOWN: Color = Color(0xef44_4466);

#[derive(Clone, Copy)]
pub struct Candle {
    pub time: f64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

impl Candle {
    pub fn item(&self) -> Item {
        Item::bar(self.time, self.open, self.high, self.low, self.close)
    }

    pub fn volume_item(&self) -> Item {
        let rising = self.close >= self.open;
        let color = if rising { VOLUME_UP } else { VOLUME_DOWN };
        Item::value(self.time, self.volume).with_color(color)
    }
}

/// Repeatable random walk.
pub struct Feed {
    state: u64,
    /// Newest candles only, enough for the average.
    recent: Vec<Candle>,
    ticks: u32,
}

impl Feed {
    /// A feed and its history.
    pub fn new(seed: u64) -> (Self, Vec<Candle>) {
        let mut feed = Self {
            state: seed + 1,
            recent: Vec::new(),
            ticks: 0,
        };
        let mut price = 100.0 + 25.0 * seed as f64;
        let history: Vec<Candle> = (0..HISTORY_BARS)
            .map(|bar| {
                let mut candle = feed.open(FIRST_BAR + bar as f64 * BAR_SECONDS, price);
                (0..TICKS_PER_BAR / 4).for_each(|_| feed.trade(&mut candle));
                price = candle.close;
                candle
            })
            .collect();
        feed.recent = history[HISTORY_BARS - AVERAGE_BARS..].to_vec();
        (feed, history)
    }

    /// The next trade. Returns the candle it changed and whether that candle is new.
    pub fn tick(&mut self) -> (Candle, bool) {
        self.ticks += 1;
        let mut candle = self.newest();
        let starts_bar = self.ticks.is_multiple_of(TICKS_PER_BAR);
        if starts_bar {
            candle = self.open(candle.time + BAR_SECONDS, candle.close);
            self.recent.remove(0);
            self.recent.push(candle);
        }
        self.trade(&mut candle);
        if let Some(newest) = self.recent.last_mut() {
            *newest = candle;
        }
        (candle, starts_bar)
    }

    pub fn newest(&self) -> Candle {
        self.recent[self.recent.len() - 1]
    }

    /// How much of the newest bar has passed.
    pub fn bar_progress(&self) -> f64 {
        f64::from(self.ticks % TICKS_PER_BAR) / f64::from(TICKS_PER_BAR)
    }

    pub fn average(&self) -> f64 {
        average(&self.recent)
    }

    fn open(&self, time: f64, price: f64) -> Candle {
        Candle {
            time,
            open: price,
            high: price,
            low: price,
            close: price,
            volume: 0.0,
        }
    }

    fn trade(&mut self, candle: &mut Candle) {
        let step = candle.close * 0.0006 * (self.random() - 0.5);
        candle.close = ((candle.close + step) * 100.0).round() / 100.0;
        candle.high = candle.high.max(candle.close);
        candle.low = candle.low.min(candle.close);
        candle.volume += (self.random() * 400.0).round();
    }

    /// Between zero and one (SplitMix64).
    fn random(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.state;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)) as f64 / u64::MAX as f64
    }
}

fn average(candles: &[Candle]) -> f64 {
    candles.iter().map(|candle| candle.close).sum::<f64>() / candles.len() as f64
}

/// Moving average over the history.
pub fn averages(history: &[Candle]) -> Vec<Item> {
    history
        .windows(AVERAGE_BARS)
        .map(|window| Item::value(window[AVERAGE_BARS - 1].time, average(window)))
        .collect()
}
