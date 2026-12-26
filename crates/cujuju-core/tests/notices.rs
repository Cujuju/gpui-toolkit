use cujuju_core::notices::*;
use std::time::{Duration, Instant, SystemTime};

const SECOND: Duration = Duration::from_secs(1);

fn show(q: &mut Queue, t: Instant, key: Option<&str>) -> Receipt {
    q.show(
        Input {
            title: "Saved".into(),
            key: key.map(str::to_owned),
            pinnable: true,
            actions: vec![Action {
                id: "retry".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        None,
        t,
        SystemTime::UNIX_EPOCH,
    )
}

fn closed(q: &mut Queue) -> Vec<u64> {
    q.events()
        .filter_map(|e| match e {
            Event::Close(n) => Some(n.id),
            _ => None,
        })
        .collect()
}

#[test]
fn pending_key_follows_replacement_and_closes_exactly_once() {
    let t = Instant::now();
    let mut q = Queue::default();
    let a = show(&mut q, t, Some("build"));
    let b = show(&mut q, t, None);
    let c = show(&mut q, t, Some("build"));
    assert_eq!(closed(&mut q), [a.id]);
    q.painted(a.id, t);
    assert_eq!(a.delivered(), None);
    q.painted(c.id, t);
    assert_eq!((a.delivered(), c.delivered()), (Some(true), Some(true)));
    assert_eq!(q.items()[0].notice.id, b.id);
    q.withdraw(Withdraw::Key("build"), t);
    q.withdraw(Withdraw::Id(c.id), t);
    assert!(q.items()[1].leaving.is_some());
    q.advance(t + EXIT);
    assert_eq!(closed(&mut q), [c.id]);
    q.destroy();
    assert_eq!(b.delivered(), Some(false));
    assert_eq!(closed(&mut q), [b.id]);
}

#[test]
fn replay_retains_elapsed_time_and_pin_restarts_full_duration() {
    let t = Instant::now();
    let mut q = Queue::default();
    let a = show(&mut q, t, None);
    q.painted(a.id, t);
    q.pause(true, t + SECOND);
    let b = show(&mut q, t + SECOND, None);
    q.painted(b.id, t + SECOND);
    q.advance(t + SECOND * 20);
    assert_eq!(q.items()[0].remaining(), DEFAULT_VISIBLE - SECOND);
    assert_eq!(q.items()[1].remaining(), DEFAULT_VISIBLE);
    q.pause(false, t + SECOND * 20);
    let resume = t + SECOND * 21;
    let c = show(&mut q, resume, None);
    q.gone(resume);
    assert_eq!(c.delivered(), Some(false));
    assert_eq!(q.items()[0].remaining(), DEFAULT_VISIBLE - SECOND * 2);
    q.painted(a.id, resume);
    q.pin(a.id, true, resume);
    q.advance(resume + DEFAULT_VISIBLE);
    assert!(q.items()[0].sticky());
    assert_eq!(q.items()[0].progress(), None);
    q.pin(a.id, false, resume + DEFAULT_VISIBLE);
    assert_eq!(q.items()[0].remaining(), DEFAULT_VISIBLE);
    q.advance(resume + DEFAULT_VISIBLE * 2);
    assert!(q.items()[0].leaving.is_some());
    q.advance(resume + DEFAULT_VISIBLE * 2 + EXIT);
    assert!(q.items().is_empty());
}

#[test]
fn timeouts_ignore_late_paint_and_dropped_queue_resolves_pending() {
    let t = Instant::now();
    let mut q = Queue::default();
    let a = show(&mut q, t, None);
    q.painted(a.id, t + ACK_TIMEOUT);
    assert_eq!(a.delivered(), Some(false));
    assert!(q.items().is_empty());
    let b = show(&mut q, t + ACK_TIMEOUT, None);
    drop(q);
    assert_eq!(b.delivered(), Some(false));
}

#[test]
fn delivery_off_clears_and_both_routes_system_with_consecutive_ids() {
    let mut q = Queue::default();
    let t = Instant::now();
    let a = show(&mut q, t, None);
    q.configure(
        Config {
            delivery: Delivery::System,
            ..Default::default()
        },
        t,
    );
    let b = show(&mut q, t, None);
    assert_eq!(a.delivered(), Some(false));
    assert_eq!(b.delivered(), Some(false));
    q.configure(
        Config {
            delivery: Delivery::Both,
            ..Default::default()
        },
        t,
    );
    assert!(q.items().is_empty());
    let c = show(&mut q, t, None);
    q.painted(c.id, t);
    assert_eq!(c.delivered(), Some(true));
    assert_eq!(
        q.events()
            .filter_map(|e| match e {
                Event::System(n) => Some(n.id),
                _ => None,
            })
            .collect::<Vec<_>>(),
        [2, 3]
    );
}

#[test]
fn actions_are_validated_open_is_terminal_and_exits_are_not_live() {
    let mut q = Queue::default();
    let t = Instant::now();
    q.configure(
        Config {
            max_kept: 1,
            ..Default::default()
        },
        t,
    );
    let a = show(&mut q, t, None);
    q.painted(a.id, t);
    q.action(a.id, "delete");
    q.action(a.id, "retry");
    q.open(a.id, t);
    q.open(a.id, t);
    q.action(a.id, "retry");
    let b = show(&mut q, t, None);
    assert_eq!(q.items().len(), 2);
    assert!(
        matches!(q.events().collect::<Vec<_>>().as_slice(),[Event::Action(_,key),Event::Open(_)] if key=="retry")
    );
    q.advance(t + EXIT);
    assert_eq!(closed(&mut q), [a.id]);
    assert_eq!(q.items()[0].notice.id, b.id);
}

#[test]
fn oldest_unpinned_then_oldest_when_all_pinned() {
    let mut q = Queue::default();
    let t = Instant::now();
    q.configure(
        Config {
            max_kept: 2,
            ..Default::default()
        },
        t,
    );
    let a = show(&mut q, t, None);
    let b = show(&mut q, t, None);
    q.pin(a.id, true, t);
    let c = show(&mut q, t, None);
    assert_eq!(closed(&mut q), [b.id]);
    q.pin(c.id, true, t);
    let _d = show(&mut q, t, None);
    assert_eq!(closed(&mut q), [a.id]);
}

#[test]
fn sticky_drip_settles_reopens_then_returns_to_lip() {
    let mut q = Queue::default();
    let t = Instant::now();
    q.configure(
        Config {
            style: Style::Top,
            lip: true,
            ..Default::default()
        },
        t,
    );
    assert_eq!(q.drip(), Drip::Lip);
    let a = q.show(Input::default(), Some(Duration::ZERO), t, SystemTime::now());
    q.painted(a.id, t);
    assert_eq!(q.drip(), Drip::Open);
    q.advance(t + SETTLE);
    assert_eq!(q.drip(), Drip::Chip);
    q.open(a.id, t + SETTLE);
    assert_eq!(q.drip(), Drip::Open);
    q.open(a.id, t + SETTLE);
    assert_eq!(q.drip(), Drip::Lip);
    let b = q.show(
        Input {
            duration: Some(SECOND),
            ..Default::default()
        },
        Some(Duration::ZERO),
        t + SETTLE,
        SystemTime::now(),
    );
    q.painted(b.id, t + SETTLE);
    assert_eq!(q.items()[0].remaining(), SECOND);
    q.advance(t + SETTLE + SECOND);
    assert_eq!(q.drip(), Drip::Lip);
}

#[test]
fn normalize_limits_and_resolve_taskbar_corners() {
    let mut config = Config {
        max_kept: usize::MAX,
        tray_visible: usize::MAX,
        console_lines: 0,
        ..Default::default()
    }
    .normalized();
    assert_eq!(
        (config.max_kept, config.tray_visible, config.console_lines),
        (50, 50, 2)
    );
    assert_eq!(
        config.placement(true, true),
        Placement {
            top: true,
            side: Side::Left
        }
    );
    for top in [true, false] {
        for side in [Side::Left, Side::Right, Side::Center] {
            let p = Placement { top, side };
            config.position = Some(p);
            assert_eq!(config.placement(false, false), p);
        }
    }
    config.style = Style::Top;
    assert_eq!(
        config.placement(false, true),
        Placement {
            top: true,
            side: Side::Center
        }
    );
}

#[test]
fn removal_accounts_for_time_since_last_update() {
    let mut q = Queue::default();
    let t = Instant::now();
    let a = show(&mut q, t, None);
    let b = show(&mut q, t, None);
    q.painted(a.id, t);
    q.painted(b.id, t);
    q.withdraw(Withdraw::Id(a.id), t + SECOND);
    assert_eq!(q.items()[1].remaining(), DEFAULT_VISIBLE - SECOND);
    q.clear(t + SECOND + EXIT);
    assert_eq!(closed(&mut q), [a.id]);
    assert_eq!(q.items().len(), 1);
}
