use super::{receipt::Resolver, *};
use std::time::Instant;

pub struct Item {
    pub notice: Notice,
    pub created: Instant,
    pub leaving: Option<Instant>,
    pub duration: Duration,
    remaining: Duration,
    pending: Vec<Resolver>,
}

impl Item {
    pub fn sticky(&self) -> bool {
        self.notice.pinned || self.duration.is_zero()
    }
    pub fn delivered(&self) -> bool {
        self.pending.is_empty()
    }
    pub fn remaining(&self) -> Duration {
        self.remaining
    }
    pub fn progress(&self) -> Option<f32> {
        (!self.sticky()).then(|| self.remaining.as_secs_f32() / self.duration.as_secs_f32())
    }
}

#[derive(Default)]
pub struct Queue {
    config: Config,
    prefers_reduced_motion: bool,
    items: Vec<Item>,
    events: Vec<Event>,
    next: u64,
    last: Option<Instant>,
    paused: bool,
    latest: Option<u64>,
    opened: Option<Instant>,
}

impl Queue {
    pub fn config(&self) -> Config {
        self.config
    }
    /// Follow the current app preference. Config carries an explicit request to suppress motion.
    pub fn prefer_reduced_motion(&mut self, reduced: bool) {
        self.prefers_reduced_motion = reduced;
    }
    pub fn animates(&self) -> bool {
        !self.config.reduced_motion && !self.prefers_reduced_motion
    }
    pub fn items(&self) -> &[Item] {
        &self.items
    }
    /// Hidden count and the visible tail, including cards fading out in place.
    pub fn tray_items(&self) -> (usize, &[Item]) {
        let hidden = self.items.len().saturating_sub(self.config.tray_visible);
        (hidden, &self.items[hidden..])
    }
    pub fn events(&mut self) -> impl Iterator<Item = Event> + '_ {
        self.events.drain(..)
    }
    pub fn progress_at(&self, item: &Item, now: Instant) -> Option<f32> {
        let progress = item.progress()?;
        if self.paused || !item.delivered() {
            return Some(progress);
        }
        let elapsed = now.duration_since(self.last.unwrap_or(now));
        Some(item.remaining.saturating_sub(elapsed).as_secs_f32() / item.duration.as_secs_f32())
    }
    pub fn paused(&self) -> bool {
        self.paused
    }

    pub fn configure(&mut self, config: Config, now: Instant) {
        self.advance(now);
        if config.style != self.config.style && config.style == Style::Top && self.latest.is_some()
        {
            self.opened = Some(now);
        }
        self.config = config.normalized();
        if config.delivery == Delivery::System {
            self.destroy();
        }
        while self.live().count() > self.config.max_kept {
            self.evict();
        }
    }

    fn live(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.leaving.is_none())
    }
    fn index(&self, id: u64) -> Option<usize> {
        self.items
            .iter()
            .position(|i| i.notice.id == id && i.leaving.is_none())
    }
    fn remove(&mut self, index: usize) {
        let item = self.items.remove(index);
        if Some(item.notice.id) == self.latest {
            self.latest = None;
            self.opened = None;
        }
        self.events.push(Event::Close(item.notice));
        if self.items.is_empty() {
            self.paused = false;
        }
    }

    fn evict(&mut self) {
        let victim = self
            .live()
            .find(|i| !i.notice.pinned)
            .or_else(|| self.live().next())
            .unwrap()
            .notice
            .id;
        self.remove(self.index(victim).unwrap());
    }

    pub fn show(
        &mut self,
        input: Input,
        tone_duration: Option<Duration>,
        now: Instant,
        at: SystemTime,
    ) -> Receipt {
        self.advance(now);
        self.next += 1;
        let notice = Notice {
            id: self.next,
            input,
            pinned: false,
            at,
        };
        let (receipt, resolve) = Receipt::new(notice.id);
        if self.config.delivery != Delivery::Overlay {
            self.events.push(Event::System(notice.clone()));
        }
        if self.config.delivery == Delivery::System {
            return receipt;
        }
        let mut pending = vec![];
        let paused = self.paused;
        if let Some(key) = &notice.input.key
            && let Some(i) = self
                .items
                .iter()
                .position(|i| i.notice.input.key.as_ref() == Some(key))
        {
            pending.append(&mut self.items[i].pending);
            self.remove(i);
        }
        pending.push(resolve);
        if self.live().count() >= self.config.max_kept {
            self.evict();
        }
        self.paused = paused;
        self.latest = Some(notice.id);
        self.opened = Some(now);
        let duration = notice
            .input
            .duration
            .or(tone_duration)
            .unwrap_or(self.config.duration);
        self.items.push(Item {
            notice,
            created: now,
            leaving: None,
            duration,
            remaining: duration,
            pending,
        });
        receipt
    }

    pub fn painted(&mut self, id: u64, now: Instant) {
        self.advance(now);
        if let Some(i) = self.index(id) {
            for resolve in self.items[i].pending.drain(..) {
                resolve.painted();
            }
        }
    }

    pub fn pause(&mut self, paused: bool, now: Instant) {
        self.advance(now);
        if self.paused && !paused && self.opened.is_some() {
            self.opened = Some(now);
        }
        self.paused = paused && !self.items.is_empty();
    }

    pub fn pin(&mut self, id: u64, pinned: bool, now: Instant) {
        self.advance(now);
        if let Some(i) = self.index(id)
            && self.items[i].notice.input.pinnable
        {
            self.items[i].notice.pinned = pinned;
            self.items[i].remaining = self.items[i].duration;
        }
    }

    pub fn action(&mut self, id: u64, action: &str) {
        if let Some(i) = self.index(id)
            && self.items[i]
                .notice
                .input
                .actions
                .iter()
                .any(|a| a.id == action)
        {
            self.events.push(Event::Action(
                self.items[i].notice.clone(),
                action.to_owned(),
            ));
        }
    }

    pub fn open(&mut self, id: u64, now: Instant) {
        self.advance(now);
        if let Some(i) = self.index(id) {
            if self.config.style == Style::Top && self.latest == Some(id) && self.opened.is_none() {
                self.opened = Some(now);
                return;
            }
            self.events.push(Event::Open(self.items[i].notice.clone()));
            self.dismiss(i, now);
        }
    }

    fn dismiss(&mut self, i: usize, now: Instant) {
        if self.config.style == Style::Tray && self.animates() && self.items[i].delivered() {
            self.items[i].leaving = Some(now);
        } else {
            self.remove(i);
        }
    }
    pub fn withdraw(&mut self, which: Withdraw, now: Instant) {
        self.advance(now);
        if let Some(i) = self.items.iter().position(|i| {
            i.leaving.is_none()
                && match which {
                    Withdraw::Id(id) => i.notice.id == id,
                    Withdraw::Key(key) => i.notice.input.key.as_deref() == Some(key),
                }
        }) {
            self.dismiss(i, now);
        }
    }
    pub fn clear(&mut self, now: Instant) {
        self.advance(now);
        for i in (0..self.items.len()).rev() {
            if self.items[i].leaving.is_none() {
                self.dismiss(i, now);
            }
        }
    }
    pub fn destroy(&mut self) {
        while !self.items.is_empty() {
            self.remove(0);
        }
    }
    /// Unexpected window loss fails unpainted deliveries and retains live timers for replay.
    pub fn gone(&mut self, now: Instant) {
        self.pause(false, now);
        for i in (0..self.items.len()).rev() {
            if !self.items[i].delivered() {
                self.remove(i);
            }
        }
    }
    pub fn latest(&self) -> Option<&Item> {
        Some(&self.items[self.index(self.latest?)?])
    }
    pub fn drip(&self) -> Drip {
        match self.latest() {
            Some(_) if self.opened.is_some() => Drip::Open,
            Some(item) if item.sticky() => Drip::Chip,
            _ if self.config.lip && self.config.delivery != Delivery::System => Drip::Lip,
            _ => Drip::Hidden,
        }
    }

    /// Delay to the next state transition. Animations may sample more frequently.
    pub fn advance(&mut self, now: Instant) -> Option<Duration> {
        let dt = now.duration_since(self.last.replace(now).unwrap_or(now));
        let mut next = None;
        let exit = if self.animates() {
            EXIT
        } else {
            Duration::ZERO
        };
        let mut schedule = |d: Duration| next = Some(d.min(next.unwrap_or(d)));
        for i in (0..self.items.len()).rev() {
            let item = &mut self.items[i];
            if let Some(start) = item.leaving {
                let left = exit.saturating_sub(now.duration_since(start));
                if left.is_zero() {
                    self.remove(i);
                } else {
                    schedule(left);
                }
            } else if !item.delivered() {
                let left = self
                    .config
                    .ack_timeout
                    .saturating_sub(now.duration_since(item.created));
                if left.is_zero() {
                    self.remove(i);
                } else {
                    schedule(left);
                }
            } else if !self.paused && !item.sticky() {
                item.remaining = item.remaining.saturating_sub(dt);
                if item.remaining.is_zero() {
                    self.dismiss(i, now);
                    if self.config.style == Style::Tray && self.animates() {
                        schedule(EXIT);
                    }
                } else {
                    schedule(item.remaining);
                }
            }
        }
        if !self.paused
            && self.config.style == Style::Top
            && let Some(opened) = self.opened
        {
            let left = SETTLE.saturating_sub(now.duration_since(opened));
            if left.is_zero() {
                self.opened = None;
            } else {
                schedule(left);
            }
        }
        next
    }
}
