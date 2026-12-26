// Ported from TradingView Lightweight Charts (Apache-2.0); changed: rewritten in Rust. See ../UPSTREAM.md.
//! UTC calendar fields and the importance of each point on the time axis.

/// Seconds since the Unix epoch, UTC. Fractions are allowed.
pub type Time = f64;

const SECONDS_PER_MINUTE: i64 = 60;
const SECONDS_PER_HOUR: i64 = 60 * SECONDS_PER_MINUTE;
const SECONDS_PER_DAY: i64 = 24 * SECONDS_PER_HOUR;
const MILLIS_PER_SECOND: f64 = 1000.0;

/// How important a time-axis mark is; larger wins.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum TickWeight {
    #[default]
    LessThanSecond = 0,
    Second = 10,
    Minute1 = 20,
    Minute5 = 21,
    Minute30 = 22,
    Hour1 = 30,
    Hour3 = 31,
    Hour6 = 32,
    Hour12 = 33,
    Day = 50,
    Month = 60,
    Year = 70,
}

/// Longest first, so the first boundary crossed is the most important one.
const INTRADAY_BOUNDARIES: [(i64, TickWeight); 8] = [
    (12 * SECONDS_PER_HOUR, TickWeight::Hour12),
    (6 * SECONDS_PER_HOUR, TickWeight::Hour6),
    (3 * SECONDS_PER_HOUR, TickWeight::Hour3),
    (SECONDS_PER_HOUR, TickWeight::Hour1),
    (30 * SECONDS_PER_MINUTE, TickWeight::Minute30),
    (5 * SECONDS_PER_MINUTE, TickWeight::Minute5),
    (SECONDS_PER_MINUTE, TickWeight::Minute1),
    (1, TickWeight::Second),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UtcFields {
    pub year: i64,
    /// 1 to 12.
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Splits a timestamp into UTC calendar fields.
pub fn utc_fields(time: Time) -> UtcFields {
    let seconds = whole_seconds(time);
    let days = seconds.div_euclid(SECONDS_PER_DAY);
    let of_day = seconds.rem_euclid(SECONDS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    UtcFields {
        year,
        month,
        day,
        hour: (of_day / SECONDS_PER_HOUR) as u8,
        minute: (of_day % SECONDS_PER_HOUR / SECONDS_PER_MINUTE) as u8,
        second: (of_day % SECONDS_PER_MINUTE) as u8,
    }
}

/// JavaScript dates truncate to a whole millisecond before anything else.
fn whole_seconds(time: Time) -> i64 {
    ((time * MILLIS_PER_SECOND).trunc() / MILLIS_PER_SECOND).floor() as i64
}

/// Days since 1970-01-01 to a proleptic Gregorian date (Howard Hinnant's algorithm).
fn civil_from_days(days: i64) -> (i64, u8, u8) {
    const DAYS_PER_ERA: i64 = 146_097;
    const EPOCH_OFFSET_DAYS: i64 = 719_468;
    let shifted = days + EPOCH_OFFSET_DAYS;
    let era = shifted.div_euclid(DAYS_PER_ERA);
    let day_of_era = shifted.rem_euclid(DAYS_PER_ERA);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u8;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    } as u8;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

fn weight_between(current: Time, previous: Time) -> TickWeight {
    let (now, before) = (whole_seconds(current), whole_seconds(previous));
    if now.div_euclid(SECONDS_PER_DAY) != before.div_euclid(SECONDS_PER_DAY) {
        let (a, b) = (utc_fields(current), utc_fields(previous));
        return if a.year != b.year {
            TickWeight::Year
        } else if a.month != b.month {
            TickWeight::Month
        } else {
            TickWeight::Day
        };
    }
    INTRADAY_BOUNDARIES
        .iter()
        .find(|(span, _)| now.div_euclid(*span) != before.div_euclid(*span))
        .map_or(TickWeight::LessThanSecond, |&(_, weight)| weight)
}

/// Weighs every point from `start` on. The first point is weighed against an average step.
pub fn fill_weights(times: &[Time], weights: &mut [TickWeight], start: usize) {
    if times.is_empty() {
        return;
    }
    for index in start.max(1)..times.len() {
        weights[index] = weight_between(times[index], times[index - 1]);
    }
    if start == 0 && times.len() > 1 {
        // Upstream treats a previous time of zero as missing, so that step counts as zero.
        let total: f64 = times
            .windows(2)
            .filter(|pair| pair[0] != 0.0)
            .map(|pair| pair[1] - pair[0])
            .sum();
        let average = (total / (times.len() - 1) as f64).ceil();
        weights[0] = weight_between(times[0], times[0] - average);
    }
}
