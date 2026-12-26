use crate::feed::UpdateChannel;
use std::time::{Duration, SystemTime};

const MINUTE: Duration = Duration::from_secs(60);
/// A few checks a day find a release the day it ships, well inside GitHub's anonymous rate limit.
pub const STABLE_CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// Two feed requests per hour, even while the same build stays staged.
pub const NIGHTLY_CHECK_INTERVAL: Duration = Duration::from_secs(30 * 60);
/// Lets a login launch settle before the first scheduled check.
pub const STARTUP_CHECK_DELAY: Duration = MINUTE;
/// Bounds how late an overdue check runs after the computer sleeps.
pub(crate) const WAKE_INTERVAL: Duration = MINUTE;

/// Uses the wall clock, which advances through sleep.
#[derive(Default)]
pub(crate) struct Schedule {
    last: Option<SystemTime>,
}

impl Schedule {
    pub fn due(&mut self, now: SystemTime, channel: UpdateChannel) -> bool {
        let interval = match channel {
            UpdateChannel::Stable => STABLE_CHECK_INTERVAL,
            UpdateChannel::Nightly => NIGHTLY_CHECK_INTERVAL,
        };
        // A clock set backwards makes the last check meaningless.
        let due = self
            .last
            .and_then(|last| now.duration_since(last).ok())
            .is_none_or(|elapsed| elapsed >= interval);
        if due {
            self.last = Some(now);
        }
        due
    }
}

#[test]
fn checks_follow_the_channel_and_catch_up_once_after_sleep() {
    use UpdateChannel::{Nightly, Stable};
    let mut schedule = Schedule::default();
    let start = SystemTime::UNIX_EPOCH + STABLE_CHECK_INTERVAL * 10;
    assert!(schedule.due(start, Nightly));
    assert!(!schedule.due(start + NIGHTLY_CHECK_INTERVAL - MINUTE, Nightly));
    assert!(schedule.due(start + NIGHTLY_CHECK_INTERVAL, Nightly));
    let woke = start + STABLE_CHECK_INTERVAL * 2;
    assert!(schedule.due(woke, Nightly));
    assert!(!schedule.due(woke + MINUTE, Nightly));
    assert!(!schedule.due(woke + NIGHTLY_CHECK_INTERVAL, Stable));
    assert!(schedule.due(woke + STABLE_CHECK_INTERVAL, Stable));
    assert!(schedule.due(start, Stable), "the clock went backwards");
}
