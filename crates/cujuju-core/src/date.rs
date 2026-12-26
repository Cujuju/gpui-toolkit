//! Calendar dates and days to expiration.

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A date with no time or zone.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct CalendarDate {
    year: i32,
    month: u8,
    day: u8,
}

impl CalendarDate {
    /// Returns `None` for a date that does not exist.
    #[must_use]
    pub fn new(year: i32, month: u8, day: u8) -> Option<Self> {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let last_day = match month {
            2 if leap => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        (1..=last_day)
            .contains(&day)
            .then_some(Self { year, month, day })
    }

    /// Reads a leading `YYYY-MM-DD`, alone or followed by a time.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let number = |range: std::ops::Range<usize>| {
            let part = bytes.get(range)?;
            part.iter().all(u8::is_ascii_digit).then(|| {
                part.iter()
                    .fold(0_u16, |total, digit| total * 10 + u16::from(digit - b'0'))
            })
        };
        let separated = bytes.get(4) == Some(&b'-') && bytes.get(7) == Some(&b'-');
        let ends = bytes
            .get(10)
            .is_none_or(|b| *b == b'T' || b.is_ascii_whitespace());
        if !separated || !ends {
            return None;
        }
        Self::new(
            i32::from(number(0..4)?),
            u8::try_from(number(5..7)?).ok()?,
            u8::try_from(number(8..10)?).ok()?,
        )
    }

    /// Days since 1970-01-01 in the proleptic Gregorian calendar.
    fn day_number(self) -> i64 {
        // Counting years from March puts the leap day last.
        let month = i64::from(self.month);
        let year = i64::from(self.year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + i64::from(self.day) - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    /// Calendar days from `today` until this date. Past dates are negative.
    #[must_use]
    pub fn days_from(self, today: Self) -> i64 {
        self.day_number() - today.day_number()
    }
}

/// `Jul 17`, or the original text when it is not a date.
#[must_use]
pub fn format_month_day(iso: &str) -> String {
    CalendarDate::parse(iso).map_or_else(
        || iso.to_owned(),
        |date| format!("{} {}", MONTHS[usize::from(date.month) - 1], date.day),
    )
}

/// `Jul 17, 2026`, or the original text when it is not a date.
#[must_use]
pub fn format_long_date(iso: &str) -> String {
    CalendarDate::parse(iso).map_or_else(
        || iso.to_owned(),
        |date| format!("{}, {}", format_month_day(iso), date.year),
    )
}

/// `34d`, or a dash when there is no number to show.
#[must_use]
pub fn format_dte(dte: Option<i64>) -> String {
    dte.map_or_else(|| "—".to_owned(), |days| format!("{days}d"))
}

/// Paints days to expiration at or below `max_dte` with `color`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DteStop<C> {
    pub max_dte: i64,
    pub color: C,
}

/// The first matching stop, else the last one.
#[must_use]
pub fn dte_color<C: Copy>(dte: Option<i64>, ramp: &[DteStop<C>]) -> Option<C> {
    let dte = dte?;
    ramp.iter()
        .find(|stop| dte <= stop.max_dte)
        .or(ramp.last())
        .map(|stop| stop.color)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dte(iso: &str, today: &str) -> Option<i64> {
        Some(CalendarDate::parse(iso)?.days_from(CalendarDate::parse(today)?))
    }

    #[test]
    fn parses_only_real_dates() {
        let date = CalendarDate::new(2026, 7, 17);
        assert!(date.is_some());
        for text in ["2026-07-17", "2026-07-17T20:00:00Z", "2026-07-17 20:00"] {
            assert_eq!(CalendarDate::parse(text), date, "{text}");
        }
        for text in [
            "",
            "2026-02-31",
            "2026-13-01",
            "2026-00-10",
            "2026-7-17",
            "2026-07-177",
        ] {
            assert_eq!(CalendarDate::parse(text), None, "{text}");
        }
        assert!(CalendarDate::parse("2028-02-29").is_some());
        assert!(CalendarDate::parse("2026-02-29").is_none());
        assert!(CalendarDate::parse("é026-07-17").is_none());
    }

    #[test]
    fn counts_calendar_days() {
        for (expiry, today, days) in [
            ("2026-07-17", "2026-07-17", 0),
            ("2026-07-17", "2026-06-13", 34),
            ("2027-01-01", "2026-12-31", 1),
            ("2026-03-09", "2026-03-07", 2),
            ("2028-03-01", "2028-02-28", 2),
            ("2026-07-01", "2026-07-17", -16),
            ("2000-01-01", "1970-01-01", 10_957),
        ] {
            assert_eq!(dte(expiry, today), Some(days), "{expiry} from {today}");
        }
        assert_eq!(dte("soon", "2026-07-17"), None);
    }

    #[test]
    fn labels_fall_back_to_the_input() {
        assert_eq!(format_month_day("2026-07-07"), "Jul 7");
        assert_eq!(format_long_date("2026-07-17"), "Jul 17, 2026");
        assert_eq!(format_month_day("weekly"), "weekly");
        assert_eq!(format_long_date("weekly"), "weekly");
        assert_eq!(format_dte(Some(-2)), "-2d");
        assert_eq!(format_dte(None), "—");
    }

    #[test]
    fn ramp_uses_the_first_match_then_the_last_stop() {
        let ramp = [
            DteStop {
                max_dte: 0,
                color: 'a',
            },
            DteStop {
                max_dte: 7,
                color: 'b',
            },
            DteStop {
                max_dte: 30,
                color: 'c',
            },
        ];
        for (days, color) in [
            (-3, 'a'),
            (0, 'a'),
            (1, 'b'),
            (7, 'b'),
            (30, 'c'),
            (99, 'c'),
        ] {
            assert_eq!(dte_color(Some(days), &ramp), Some(color), "{days}");
        }
        assert_eq!(dte_color(None, &ramp), None);
        assert_eq!(dte_color::<char>(Some(1), &[]), None);
    }
}
