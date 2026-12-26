use cujuju_core::virtual_log::{Align, Direction::*, Log, Options};
use std::time::{Duration, Instant};

fn rows(range: std::ops::Range<usize>) -> impl Iterator<Item = (String, f64)> {
    range.map(|i| (i.to_string(), 20.))
}
fn log(options: Options) -> Log {
    let mut log = Log::default();
    log.configure(options);
    log.resize(400., 100.);
    log.replace(rows(0..100));
    log
}
fn rest(l: &mut Log, time: Instant) {
    for _ in 0..3 {
        l.frame(time + Duration::from_millis(151));
    }
    assert!(!l.is_scrolling());
}

#[test]
fn keys_survive_prepend_and_reorder_until_removed() {
    let mut l = log(Options {
        end_padding: 12.,
        overscan: 1,
        overscan_px: Some(0.),
        ..Default::default()
    });
    assert_eq!(l.drawn(), 94..100);
    assert_eq!(l.bottom_of("99"), Some(12.));
    l.measure([("99", 36.), ("98", 60.), ("missing", 1.)]);
    assert_eq!(l.start_of("98"), Some(48.));
    l.replace(rows(97..100).chain([("a".into(), 18.)]));
    assert_eq!(l.rows().size("98"), Some(60.));
    assert_eq!(l.rows().size("a"), Some(18.));
    l.resize(0., 0.);
    l.measure([("98", 0.)]);
    assert!(l.rows().measured("98"));
    l.resize(200., 100.);
    assert!(!l.rows().measured("98"));
    assert_eq!(l.rows().size("98"), Some(60.));
    l.measure([("98", 60.)]);
    l.invalidate();
    assert!(!l.rows().measured("98"));
    l.replace(rows(0..4));
    l.replace(rows(0..100));
    assert_eq!(l.rows().size("98"), Some(20.));
}

#[test]
fn reading_pins_top_cut_then_neighbor_and_new_channel_resets() {
    let mut l = log(Options::default());
    l.scroll_to_key("20", Align::Bottom(90.));
    l.measure([("20", 30.)]);
    assert_eq!(l.bottom_of("20"), Some(90.));
    l.measure([("20", 100.), ("19", 60.), ("21", 40.)]);
    assert_eq!(l.bottom_of("20"), Some(90.));
    l.resize(0., 0.);
    l.replace(rows(0..103).filter(|(key, _)| key != "20"));
    l.resize(400., 100.);
    assert_eq!(l.bottom_of("21"), Some(50.));
    l.replace(rows(200..300));
    assert_eq!(l.distance_from_bottom(), 0.);
    assert_eq!(l.in_view_key(), Some("299"));
}

#[test]
fn navigation_refines_holds_and_releases_on_input() {
    let mut l = log(Options::default());
    assert!(!l.scroll_to_key("unknown", Align::Center));
    assert!(l.scroll_to_key("10", Align::Center));
    l.measure([("10", 60.)]);
    assert_eq!(l.bottom_of("10"), Some(20.));
    l.hold_row("10", Align::Center);
    l.resize(280., 140.);
    l.measure([("10", 80.), ("11", 80.)]);
    assert_eq!(l.bottom_of("10"), Some(30.));
    l.hold_row("10", Align::Bottom(-10.));
    l.replace(rows(0..120));
    assert_eq!(l.bottom_of("10"), Some(-10.));
    l.scroll(5., Instant::now());
    assert_eq!(l.holding(), None);
    assert_eq!(l.last_scroll_delta(), 5.);
    assert_eq!(l.in_view_key(), Some("9"));
    l.scroll_to_bottom();
    assert_eq!(l.last_scroll_delta(), 0.);
    l.measure([("55", 200.)]);
    l.scroll_to_key("55", Align::Auto);
    assert_eq!(l.bottom_of("55"), Some(-60.));
}

#[test]
fn rest_needs_time_and_frames_and_no_pointer() {
    let mut l = log(Options::default());
    let now = Instant::now();
    l.scroll(400., now);
    l.pointer(true, now);
    let before = (l.extent(), l.offset(), l.bottom_of("77"));
    l.replace(rows(0..130));
    assert_eq!((l.extent(), l.offset(), l.bottom_of("77")), before);
    assert_eq!(l.shift(), 600.);
    for _ in 0..5 {
        l.frame(now + Duration::from_secs(60));
    }
    assert!(l.is_scrolling());
    let end = now + Duration::from_secs(61);
    l.pointer(false, end);
    for _ in 0..5 {
        l.frame(end);
    }
    for _ in 0..2 {
        l.frame(end + Duration::from_millis(150));
    }
    assert!(l.is_scrolling());
    l.frame(end + Duration::from_millis(151));
    assert!(!l.is_scrolling());
    assert_eq!(
        (l.shift(), l.offset(), l.bottom_of("77")),
        (0., 1000., before.2)
    );
}

#[test]
fn following_handles_appends_resize_and_partial_scroll() {
    let mut l = log(Options {
        following: true,
        ..Default::default()
    });
    let now = Instant::now();
    l.pointer(true, now);
    l.replace(rows(0..101));
    l.measure([("100", 50.)]);
    l.resize(300., 170.);
    assert_eq!(
        (l.offset(), l.shift(), l.bottom_of("100")),
        (0., 0., Some(0.))
    );
    l.pointer(false, now);
    rest(&mut l, now);
    l.scroll(8., now);
    rest(&mut l, now);
    let before = l.bottom_of("100");
    l.replace(rows(0..102));
    assert_eq!(l.bottom_of("100"), before);
    l.scroll_to_bottom();
    l.replace(rows(0..103));
    assert_eq!(l.bottom_of("102"), Some(0.));
}

#[test]
fn live_corrections_fold_at_most_one_extra_pixel_per_pixel() {
    let mut l = log(Options::default());
    let now = Instant::now();
    l.scroll(500., now);
    l.replace(rows(0..105));
    for _ in 0..100 {
        let y = l.distance_from_bottom();
        l.scroll(-5., now);
        assert!((5. - 1e-8..=10. + 1e-8).contains(&(y - l.distance_from_bottom())));
    }
    assert_eq!(l.distance_from_bottom(), 0.);
    rest(&mut l, now);
    assert!(l.at_end());
}

#[test]
fn consume_and_refill_runway_without_moving_visible_rows() {
    let mut l = log(Options {
        has_older: true,
        has_newer: true,
        runway_px: Some(300.),
        ..Default::default()
    });
    assert_eq!((l.extent(), l.offset()), (2600., 300.));
    let now = Instant::now();
    l.scroll(300., now);
    let before = l.bottom_of("82");
    l.replace(rows(0..110));
    assert_eq!(
        (l.offset(), l.shift(), l.bottom_of("82")),
        (600., 0., before)
    );
    rest(&mut l, now);
    assert_eq!((l.offset(), l.bottom_of("82")), (800., before));
    l.scroll(l.max_offset(), now);
    l.configure(Options::default());
    assert!(l.distance_from_top() > 0.);
    rest(&mut l, now);
    assert_eq!(l.distance_from_top(), 0.);
}

#[test]
fn coalesce_each_end_recheck_short_pages_and_reject_stale_completions() {
    let mut l = log(Options {
        has_older: true,
        has_newer: true,
        ..Default::default()
    });
    assert!(l.check_page(Older).is_none());
    l.scroll_to_key("45", Align::Center);
    assert!(l.check_page(Newer).is_none());
    l.replace(rows(0..8));
    let older = l.check_page(Older).unwrap();
    let newer = l.check_page(Newer).unwrap();
    assert!(l.check_page(Older).is_none() && l.check_page(Newer).is_none());
    l.finish_page(newer);
    assert!(l.check_page(Newer).is_none());
    l.replace(rows(0..9));
    l.finish_page(older);
    assert!(l.check_page(Newer).is_some());
    let stale = l.check_page(Older).unwrap();
    l.cancel_pages();
    let fresh = l.check_page(Older).unwrap();
    l.finish_page(stale);
    assert!(l.pending(fresh));
    l.replace([]);
    assert!(l.check_page(Newer).is_none());
}

#[test]
fn high_volume_slow_scroll_measures_and_calibrates_without_jump() {
    let mut l = log(Options::default());
    l.replace(rows(0..100_000));
    l.hold_row("50000", Align::Center);
    let drawn: Vec<_> = l.drawn().map(|i| (i.to_string(), 40.)).collect();
    l.measure(drawn.iter().map(|(k, h)| (k.as_str(), *h)));
    let now = Instant::now();
    for i in 0..50 {
        let before = l.bottom_of("50000").unwrap();
        l.scroll(1., now);
        l.measure([((60000 + i).to_string().as_str(), 40.)]);
        assert_eq!(l.bottom_of("50000"), Some(before - 1.));
        assert!(l.drawn().len() < 30);
    }
    let before = l.bottom_of("50000");
    rest(&mut l, now);
    assert_eq!(l.rows().size("90000"), Some(40.));
    assert_eq!(l.bottom_of("50000"), before);
}
