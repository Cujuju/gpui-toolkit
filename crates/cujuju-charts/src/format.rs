// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! Text for prices, volumes, dates and time-axis labels. English only.

use crate::calendar::{TickWeight, Time, utc_fields};
use crate::math::js_round;

const MINUS_SIGN: char = '\u{2212}';
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PriceFormat {
    Price {
        precision: u32,
        min_move: f64,
    },
    /// Shortened with K, M or B.
    Volume {
        precision: u32,
        min_move: f64,
    },
    Percent {
        precision: u32,
        min_move: f64,
    },
}

impl Default for PriceFormat {
    fn default() -> Self {
        Self::Price {
            precision: 2,
            min_move: 0.01,
        }
    }
}

impl PriceFormat {
    /// How many price steps make up one unit.
    pub(crate) fn base(self) -> f64 {
        match self {
            Self::Price { min_move, .. }
            | Self::Volume { min_move, .. }
            | Self::Percent { min_move, .. } => 1.0 / min_move,
        }
    }

    pub fn format(self, value: f64) -> String {
        match self {
            Self::Price {
                precision,
                min_move,
            } => {
                let scale = 10f64.powi(precision as i32);
                format_price(value, scale, min_move * scale)
            }
            Self::Volume { precision, .. } => format_volume(value, precision),
            Self::Percent {
                precision,
                min_move,
            } => {
                let scale = 10f64.powi(precision as i32);
                format!("{}%", format_price(value, scale, min_move * scale))
            }
        }
    }
}

/// `scale` is the number of smallest digits per unit, `min_move` the step in those digits.
pub fn format_price(price: f64, scale: f64, min_move: f64) -> String {
    let mut digits = 0;
    let mut rest = scale;
    while rest > 1.0 {
        rest /= 10.0;
        digits += 1;
    }
    let sign = if price < 0.0 {
        String::from(MINUS_SIGN)
    } else {
        String::new()
    };
    let price = price.abs();
    let base = scale / min_move;
    let mut whole = price.floor();
    let fraction = if base > 1.0 {
        let mut part = rounded(js_round(price * base) - whole * base, digits);
        if part >= base {
            part -= base;
            whole += 1.0;
        }
        format!(".{}", zero_padded(rounded(part, digits) * min_move, digits))
    } else {
        whole = js_round(price * base) / base;
        if digits > 0 {
            format!(".{}", zero_padded(0.0, digits))
        } else {
            String::new()
        }
    };
    format!("{sign}{whole:.0}{fraction}")
}

fn rounded(value: f64, digits: usize) -> f64 {
    format!("{value:.digits$}").parse().unwrap_or(value)
}

/// Keeps the last `digits` characters, as upstream does. Zero digits keeps them all.
fn zero_padded(value: f64, digits: usize) -> String {
    if digits == 0 {
        return value.to_string();
    }
    let text = format!("{value:0>digits$}");
    text.get(text.len() - digits..).unwrap_or(&text).to_owned()
}

fn format_volume(volume: f64, precision: u32) -> String {
    const THOUSAND: f64 = 1e3;
    const MILLION: f64 = 1e6;
    const BILLION: f64 = 1e9;
    // Just below each unit, values would round up to it.
    const THOUSANDS_FROM: f64 = 995.0;
    const MILLIONS_FROM: f64 = 999_995.0;
    const BILLIONS_FROM: f64 = 999_999_995.0;

    let sign = if volume < 0.0 { "-" } else { "" };
    let size = volume.abs();
    let (value, unit) = if size < THOUSANDS_FROM {
        (size, "")
    } else if size < MILLIONS_FROM {
        (size / THOUSAND, "K")
    } else if size < BILLIONS_FROM {
        (THOUSAND * js_round(size / THOUSAND) / MILLION, "M")
    } else {
        (MILLION * js_round(size / MILLION) / BILLION, "B")
    };
    let scale = 10f64.powi(precision as i32);
    format!("{sign}{}{unit}", js_round(value * scale) / scale)
}

/// Crosshair time label: `05 Jan '26   14:30:00`.
pub fn format_date_time(time: Time, time_visible: bool, seconds_visible: bool) -> String {
    let at = utc_fields(time);
    let month = MONTHS[usize::from(at.month) - 1];
    let mut text = format!("{:02} {month} '{:02}", at.day, at.year.rem_euclid(100));
    if time_visible {
        text += &format!("   {:02}:{:02}", at.hour, at.minute);
        if seconds_visible {
            text += &format!(":{:02}", at.second);
        }
    }
    text
}

/// Time-axis label for a mark of the given weight.
pub fn format_tick(
    time: Time,
    weight: TickWeight,
    time_visible: bool,
    seconds_visible: bool,
) -> String {
    let at = utc_fields(time);
    match weight {
        TickWeight::Year => at.year.to_string(),
        TickWeight::Month => MONTHS[usize::from(at.month) - 1].to_owned(),
        _ if weight >= TickWeight::Day || !time_visible => at.day.to_string(),
        _ if weight <= TickWeight::Second && seconds_visible => {
            format!("{:02}:{:02}:{:02}", at.hour, at.minute, at.second)
        }
        _ => format!("{:02}:{:02}", at.hour, at.minute),
    }
}
