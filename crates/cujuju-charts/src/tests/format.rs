// Ported from TradingView Lightweight Charts unit tests (Apache-2.0); changed: rewritten in Rust.
//! From `formatters.spec.ts` and `default-tick-mark-formatter.spec.ts`.

use crate::calendar::TickWeight;
use crate::format::{PriceFormat, format_date_time, format_price, format_tick};

#[test]
fn prices() {
    assert_eq!(format_price(1.5, 100.0, 1.0), "1.50");
    assert_eq!(format_price(1.5, 1000.0, 1.0), "1.500");
    assert_eq!(format_price(1.6, 1000.0, 250.0), "1.500");
    assert_eq!(format_price(-1.5, 100.0, 1.0), "\u{2212}1.50");
    assert_eq!(
        PriceFormat::Percent {
            precision: 2,
            min_move: 0.01
        }
        .format(1.5),
        "1.50%"
    );
}

#[test]
fn prices_round_to_steps_of_one_or_more() {
    assert_eq!(format_price(12.4, 1.0, 1.0), "12");
    assert_eq!(format_price(12.6, 1.0, 1.0), "13");
    assert_eq!(format_price(99.9, 1.0, 1.0), "100");
    assert_eq!(format_price(-12.6, 1.0, 1.0), "\u{2212}13");
    assert_eq!(format_price(12.4, 1.0, 5.0), "10");
    assert_eq!(format_price(12.6, 1.0, 5.0), "15");
    assert_eq!(format_price(14.9, 1.0, 5.0), "15");
    assert_eq!(format_price(12.9, 10.0, 20.0), "12.0");
    assert_eq!(format_price(13.1, 10.0, 20.0), "14.0");
}

#[test]
fn volumes() {
    let volume = PriceFormat::Volume {
        precision: 3,
        min_move: 0.001,
    };
    for (value, text) in [
        (1.0, "1"),
        (10.0, "10"),
        (100.0, "100"),
        (1000.0, "1K"),
        (5500.0, "5.5K"),
        (1_155_000.0, "1.155M"),
    ] {
        assert_eq!(volume.format(value), text);
    }
}

#[test]
fn dates_and_times() {
    const OCTOBER_FIRST: f64 = 1_538_381_512.0;
    assert_eq!(
        format_date_time(OCTOBER_FIRST, true, true),
        "01 Oct '18   08:11:52"
    );
    assert_eq!(
        format_date_time(OCTOBER_FIRST, true, false),
        "01 Oct '18   08:11"
    );
    assert_eq!(format_date_time(OCTOBER_FIRST, false, true), "01 Oct '18");
}

#[test]
fn time_axis_labels() {
    const JANUARY_FIRST_2019: f64 = 1_546_300_800.0;
    const DAY: f64 = 86_400.0;
    let label = |time, weight| format_tick(time, weight, true, true);
    assert_eq!(label(JANUARY_FIRST_2019, TickWeight::Year), "2019");
    assert_eq!(
        label(JANUARY_FIRST_2019 + 365.0 * DAY, TickWeight::Year),
        "2020"
    );
    assert_eq!(label(JANUARY_FIRST_2019, TickWeight::Month), "Jan");
    assert_eq!(
        label(JANUARY_FIRST_2019 + 334.0 * DAY, TickWeight::Month),
        "Dec"
    );
    assert_eq!(label(JANUARY_FIRST_2019, TickWeight::Day), "1");
    assert_eq!(
        label(JANUARY_FIRST_2019 + 30.0 * DAY, TickWeight::Day),
        "31"
    );
    assert_eq!(
        label(JANUARY_FIRST_2019 + 4200.0, TickWeight::Hour1),
        "01:10"
    );
    assert_eq!(
        label(JANUARY_FIRST_2019 + 68_399.0, TickWeight::Minute1),
        "18:59"
    );
    assert_eq!(
        label(JANUARY_FIRST_2019 + 4210.0, TickWeight::Second),
        "01:10:10"
    );
}
