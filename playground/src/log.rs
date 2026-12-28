use crate::button;
use cujuju_ui::theme::theme;
use gpui::{Context, Window, div, prelude::*, px};
use serde::Serialize;
use std::{
    collections::VecDeque,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_EVENTS: usize = 300;
const MAX_DETAIL: usize = 90;
const MAX_HEIGHT: f32 = 190.;
const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 60 * SECONDS_PER_MINUTE;
const HOURS_PER_DAY: u64 = 24;

struct Entry {
    seq: usize,
    at: String,
    name: &'static str,
    detail: String,
}

/// Captures stamp every event with this time.
#[cfg(any(test, feature = "capture"))]
pub struct FixedClock(pub SystemTime);
#[cfg(any(test, feature = "capture"))]
impl gpui::Global for FixedClock {}

fn now(_cx: &gpui::App) -> SystemTime {
    #[cfg(any(test, feature = "capture"))]
    if let Some(clock) = _cx.try_global::<FixedClock>() {
        return clock.0;
    }
    SystemTime::now()
}

#[derive(Default)]
pub struct EventLog {
    next: usize,
    entries: VecDeque<Entry>,
    pub hint: Option<&'static str>,
}
impl EventLog {
    pub fn record(&mut self, name: &'static str, value: impl Serialize, cx: &mut Context<Self>) {
        let now = now(cx).duration_since(UNIX_EPOCH).unwrap_or_default();
        let s = now.as_secs();
        let at = format!(
            "{:02}:{:02}:{:02}.{:03}",
            s / SECONDS_PER_HOUR % HOURS_PER_DAY,
            s / SECONDS_PER_MINUTE % SECONDS_PER_MINUTE,
            s % SECONDS_PER_MINUTE,
            now.subsec_millis()
        );
        let detail = match serde_json::to_value(value) {
            Ok(serde_json::Value::String(s)) => s,
            Ok(value) => {
                let mut s = value.to_string();
                if let Some((cut, _)) = s.char_indices().nth(MAX_DETAIL) {
                    s.truncate(cut);
                    s.push('…');
                }
                s
            }
            Err(_) => "[unserialisable]".to_owned(),
        };
        self.next += 1;
        self.entries.push_front(Entry {
            seq: self.next,
            at,
            name,
            detail,
        });
        self.entries.truncate(MAX_EVENTS);
        cx.notify();
    }
}

impl Render for EventLog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        div()
            .flex_none()
            .rounded_md()
            .bg(t.surface)
            .overflow_hidden()
            .border_1()
            .border_color(t.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .p_2()
                    .bg(t.surface_2)
                    .child(format!("Event log   ·   {}   /   UTC", self.entries.len()))
                    .child(button("clear", "Clear", t, false).on_click(cx.listener(
                        |s, _, _, cx| {
                            s.next = 0;
                            s.entries.clear();
                            cx.notify();
                        },
                    ))),
            )
            .when_some(self.hint, |s, h| {
                s.child(div().text_xs().p_2().text_color(t.accent).child(h))
            })
            .child(
                div()
                    .id("entries")
                    .max_h(px(MAX_HEIGHT))
                    .overflow_y_scroll()
                    .text_xs()
                    .when(self.entries.is_empty(), |s| {
                        s.child(div().p_3().text_color(t.muted).child("No events yet"))
                    })
                    .children(self.entries.iter().map(|e| {
                        div()
                            .flex()
                            .gap_3()
                            .px_3()
                            .py_1()
                            .whitespace_nowrap()
                            .child(
                                div()
                                    .text_color(t.muted)
                                    .child(format!("#{}   {}", e.seq, e.at)),
                            )
                            .child(div().text_color(t.accent).child(e.name))
                            .child(div().min_w_0().truncate().child(e.detail.clone()))
                    })),
            )
    }
}

#[cfg(test)]
impl EventLog {
    pub fn events(&self) -> Vec<(&str, &str)> {
        self.entries
            .iter()
            .map(|e| (e.name, e.detail.as_str()))
            .collect()
    }
}

#[gpui::test]
fn newest_first_capped_log_clears_and_restarts(cx: &mut gpui::TestAppContext) {
    let (log, ref mut cx) = cx.add_window_view(|_, _| EventLog::default());
    log.update(cx, |s, cx| {
        for i in 0..MAX_EVENTS {
            s.record("test", i, cx);
        }
        s.record("detail", vec!["😀".repeat(MAX_DETAIL)], cx);
        assert_eq!(s.entries.len(), MAX_EVENTS);
        assert_eq!(s.entries.back().unwrap().seq, 2);
        assert_eq!(s.entries[0].seq, MAX_EVENTS + 1);
        assert_eq!(s.entries[0].detail.chars().count(), MAX_DETAIL + 1);
        assert!(s.entries[0].detail.ends_with('…'));
    });
    cx.run_until_parked_with_frame();
    let p = cx.debug_bounds("clear").unwrap().center();
    cx.simulate_click(p, gpui::Modifiers::none());
    log.update(cx, |s, cx| {
        assert!(s.entries.is_empty());
        s.record("next", (), cx);
        assert_eq!(s.entries[0].seq, 1);
        assert_eq!(s.entries[0].detail, "null");
    });
}
