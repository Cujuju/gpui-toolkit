//! Render the center inline or select native popups. Subscribe to Event for host routing.
mod cards;
mod lines;
mod motion;
mod native;
mod surface;
mod tray;
use crate::{
    hooks::Debounce,
    theme::{Theme, app_theme, theme},
};
pub use cujuju_core::notices::*;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, Rgba, Subscription, Window, prelude::*, rgb,
};
pub use native::supports_overlay;
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant, SystemTime},
};
pub use tray::{Tray, TrayCardStyle};

const GLYPH: f32 = 13.;
const TOOL: f32 = 12.;
const WARNING: u32 = 0xf59e0b;

#[derive(Clone)]
pub struct Tone {
    pub color: Rgba,
    pub duration: Option<Duration>,
    pub tag: Option<String>,
    pub icon: Option<String>,
}

/// Return None if the content cannot be rendered. Delivery waits for a successful paint or timeout.
/// Notify or refresh the center when external data changes so closed native popups can restore.
pub type Renderer = Box<dyn Fn(&Notice, &mut Window, &mut App) -> Option<AnyElement>>;
pub type Icon = Box<dyn Fn(f32) -> AnyElement>;

/// Renderers for one kind of content. A popup takes its height from them, so keep that height
/// steady between renders and do not read the window's height.
#[derive(Default)]
pub struct Parts {
    pub head: Option<Renderer>,
    pub body: Option<Renderer>,
    pub foot: Option<Renderer>,
}

pub struct Appearance {
    pub palette: Option<Theme>,
    pub top: Theme,
    pub glyph: f32,
    pub tool: f32,
    pub label: String,
    pub icons: HashMap<String, Icon>,
    pub renderers: HashMap<String, Parts>,
    pub tones: HashMap<String, Tone>,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            palette: None,
            top: Theme::dark(),
            glyph: GLYPH,
            tool: TOOL,
            label: "Notifications".into(),
            icons: HashMap::new(),
            renderers: HashMap::new(),
            tones: HashMap::new(),
        }
    }
}
impl Appearance {
    fn tone(&self, key: &str, t: Theme) -> Tone {
        if let Some(tone) = self.tones.get(key) {
            return tone.clone();
        }
        let color = match key {
            "ok" => t.green,
            "warn" => rgb(WARNING),
            "error" => t.red,
            _ => t.accent,
        };
        Tone {
            color,
            duration: (key == "error").then_some(Duration::ZERO),
            tag: Some(key.to_uppercase()),
            icon: Some(key.to_string()),
        }
    }
}

pub struct NoticeCenter {
    pub appearance: Appearance,
    queue: Queue,
    timer: Debounce,
    native: Option<native::Windows>,
    /// Repaints popups for the center's own changes. Notifying the center checks closed cards
    /// again, and what they show can cause the next such change.
    repaint: Entity<()>,
    warned: HashSet<String>,
    _observers: Vec<Subscription>,
    scroll: gpui::ScrollHandle,
    last_tail: Option<(bool, u64)>,
    /// Every popup window tracks its own pointer, so more than one can report it for a moment.
    hovered: HashSet<surface::Hover>,
    mounts: HashMap<gpui::WindowId, surface::Mount>,
    reduce_motion: bool,
    morph: motion::Morph,
}
impl EventEmitter<Event> for NoticeCenter {}

fn now(cx: &App) -> Instant {
    cx.background_executor().now()
}

impl NoticeCenter {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let display = cx.observe_displays(move |_, cx| {
            weak.update(cx, |s, cx| s.refresh(cx)).ok();
        });
        let weak = cx.weak_entity();
        let close = cx.on_window_closed(move |cx, id| {
            weak.update(cx, |s, cx| {
                s.closed(id, cx);
            })
            .ok();
        });
        let observe = cx.observe_self(|s, cx| s.probe_empty(cx));
        cx.on_release(|s, cx| {
            if let Some(windows) = s.native.take() {
                windows.close(cx);
            }
        })
        .detach();
        Self {
            appearance: Appearance::default(),
            queue: Queue::default(),
            timer: Debounce::default(),
            native: None,
            repaint: cx.new(|_| ()),
            warned: HashSet::new(),
            _observers: vec![display, close, observe],
            scroll: gpui::ScrollHandle::new(),
            last_tail: None,
            hovered: HashSet::new(),
            mounts: HashMap::new(),
            reduce_motion: cx.reduce_motion(),
            morph: Default::default(),
        }
    }
    /// Observers are not told when the pointer pauses the queue over a native popup.
    pub fn queue(&self) -> &Queue {
        &self.queue
    }
    /// GPUI does not report preference changes, so read the current one before each transition.
    fn queue_mut(&mut self, cx: &App) -> &mut Queue {
        self.queue.prefer_reduced_motion(cx.reduce_motion());
        &mut self.queue
    }
    pub fn configure(&mut self, config: Config, cx: &mut Context<Self>) {
        self.queue_mut(cx).configure(config, now(cx));
        self.refresh(cx);
    }
    pub fn show(&mut self, input: Input, cx: &mut Context<Self>) -> Receipt {
        let key = &input.tone;
        if !matches!(key.as_str(), "info" | "ok" | "warn" | "error")
            && !self.appearance.tones.contains_key(key)
            && self.warned.insert(format!("tone:{key}"))
        {
            eprintln!("Unknown notice tone {key}, using accent");
        }
        if let Some(content) = &input.content
            && !self.appearance.renderers.contains_key(&content.kind)
            && self.warned.insert(format!("content:{}", content.kind))
        {
            eprintln!(
                "No renderer for notice content {}, using title and body",
                content.kind
            );
        }
        let duration = self.appearance.tone(key, app_theme(cx)).duration;
        let receipt = self
            .queue_mut(cx)
            .show(input, duration, now(cx), SystemTime::now());
        if let Some(native) = &mut self.native {
            native.lost = false;
        }
        self.refresh(cx);
        receipt
    }
    pub fn withdraw(&mut self, which: Withdraw, cx: &mut Context<Self>) {
        self.queue_mut(cx).withdraw(which, now(cx));
        self.refresh(cx);
    }
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.queue_mut(cx).clear(now(cx));
        self.refresh(cx);
    }
    pub fn destroy(&mut self, cx: &mut Context<Self>) {
        if let Some(windows) = self.native.take() {
            windows.close(cx);
        }
        self.queue.destroy();
        self.refresh(cx);
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.update_state(cx);
        cx.notify();
    }

    /// Refreshes after a change the center caused by painting or measuring its own panels.
    fn update_own(&mut self, cx: &mut Context<Self>) {
        let notices = self.queue.items().len();
        self.update_state(cx);
        if self.queue.items().len() == notices {
            self.repaint(cx);
        } else {
            // A notice expired, which may uncover a closed card.
            cx.notify();
        }
    }

    fn repaint(&self, cx: &mut Context<Self>) {
        if self.native.is_some() {
            self.repaint.update(cx, |_, cx| cx.notify());
        } else {
            cx.notify();
        }
    }

    fn update_state(&mut self, cx: &mut Context<Self>) {
        let time = now(cx);
        self.reduce_motion = cx.reduce_motion();
        let mut delay = self.queue_mut(cx).advance(time);
        let config = self.queue.config();
        let top = config.style == Style::Top && config.delivery != Delivery::System;
        let shape = if top { self.queue.drip() } else { Drip::Hidden };
        let transition = self.morph.update(
            shape,
            time,
            !top || config.reduced_motion || cx.reduce_motion(),
        );
        self.sync_windows(cx);
        let mut hovered = std::mem::take(&mut self.hovered);
        hovered.retain(|hover| self.shows(hover));
        self.hovered = hovered;
        let paused = !self.hovered.is_empty() && !self.queue.items().is_empty();
        if paused != self.queue.paused() {
            self.queue_mut(cx).pause(paused, time);
            delay = self.queue_mut(cx).advance(time);
        }
        let delay = delay.into_iter().chain(transition).min();
        for event in self.queue.events() {
            cx.emit(event);
        }
        self.timer.cancel();
        if let Some(delay) = delay {
            let weak = cx.weak_entity();
            self.timer.call(delay, cx, move |cx| {
                weak.update(cx, |s, cx| s.refresh(cx)).ok();
            });
        }
    }
}

#[cfg(test)]
mod tests;
