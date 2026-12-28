use crate::button;
use cujuju_ui::{theme::theme, virtual_log::*};
use gpui::{AnyElement, AnyView, App, Context, Entity, Window, div, prelude::*, px};
use std::{ops::Range, time::Duration};

const INITIAL: usize = 2000;
const PAGE: usize = 100;
const ESTIMATE: f64 = 44.;
const HISTORY: usize = INITIAL / 2;
const MEDIA_EVERY: usize = 5;
const LOAD: Duration = Duration::from_millis(250);
const OLDER: Duration = Duration::from_millis(300);
const NEWER: Duration = Duration::from_millis(200);
const TEXT: &str =
    "The worker received a new revision. Checking the index and updating the local snapshot. ";
const LINES: usize = 4;
const MEDIA_HEIGHT: f32 = 96.;
const END_PADDING: f64 = 12.;

fn message(key: &str, w: &mut Window, cx: &mut App) -> AnyElement {
    let n = key.parse::<usize>().unwrap();
    let t = theme(w, cx);
    div()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(t.border)
        .child(
            div()
                .text_xs()
                .text_color(t.accent)
                .child(format!("Message #{n}")),
        )
        .child(TEXT.repeat(1 + n % LINES))
        .when(n.is_multiple_of(MEDIA_EVERY), |row| {
            let loaded = w.use_keyed_state(("media", n), cx, |_, cx| {
                let timer = cx.background_executor().timer(LOAD);
                cx.spawn(async move |weak, cx| {
                    timer.await;
                    weak.update(cx, |loaded, cx| {
                        *loaded = true;
                        cx.notify()
                    })
                    .ok();
                })
                .detach();
                false
            });
            row.when(*loaded.read(cx), |row| {
                row.child(
                    div()
                        .mt_1()
                        .h(px(MEDIA_HEIGHT))
                        .rounded_md()
                        .bg(t.surface_2)
                        .p_3()
                        .text_color(t.muted)
                        .child("Attachment"),
                )
            })
        })
        .into_any_element()
}

struct Demo {
    view: Entity<VirtualLog>,
    range: Range<usize>,
    live: usize,
    menu: String,
}

pub fn demo(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(Demo::new).into()
}

impl Demo {
    fn new(cx: &mut Context<Self>) -> Self {
        let view = cx.new(|cx| VirtualLog::new(cx, message));
        cx.subscribe(&view, |s, _, menu: &RowMenu, cx| {
            s.menu = menu.0.clone();
            cx.notify();
        })
        .detach();
        cx.subscribe(&view, |_, _, page: &PageRequest, cx| {
            let page = *page;
            let timer = cx.background_executor().timer(match page.direction {
                Direction::Older => OLDER,
                Direction::Newer => NEWER,
            });
            cx.spawn(async move |weak, cx| {
                timer.await;
                weak.update(cx, |s, cx| {
                    if !s.view.read(cx).log.pending(page) {
                        return;
                    }
                    match page.direction {
                        Direction::Older => s.range.start = s.range.start.saturating_sub(PAGE),
                        Direction::Newer => s.range.end = (s.range.end + PAGE).min(s.live),
                    }
                    s.sync(cx);
                    s.view.update(cx, |v, cx| {
                        v.log.finish_page(page);
                        cx.notify();
                    });
                })
                .ok();
            })
            .detach();
        })
        .detach();
        let s = Self {
            view,
            range: INITIAL - PAGE..INITIAL,
            live: INITIAL,
            menu: "—".into(),
        };
        s.sync(cx);
        s
    }

    fn sync(&self, cx: &mut Context<Self>) {
        self.view.update(cx, |v, cx| {
            v.follow_at_end = true;
            v.log.configure(Options {
                end_padding: END_PADDING,
                has_older: self.range.start > 0,
                has_newer: self.range.end < self.live,
                following: self.range.end == self.live && v.log.at_end(),
                ..Default::default()
            });
            v.log
                .replace(self.range.clone().map(|n| (n.to_string(), ESTIMATE)));
            cx.notify();
        });
        cx.notify();
    }

    fn jump(&mut self, history: bool, cx: &mut Context<Self>) {
        self.view.update(cx, |v, _| v.log.cancel_pages());
        self.range = if history {
            HISTORY - PAGE / 2..HISTORY + PAGE / 2
        } else {
            self.live - PAGE..self.live
        };
        self.sync(cx);
        self.view.update(cx, |v, cx| {
            v.log.set_following(!history);
            if history {
                v.log.hold_row(&HISTORY.to_string(), Align::Center);
            } else {
                v.log.scroll_to_bottom();
            }
            cx.notify();
        });
    }
}

impl Render for Demo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let help = "Scroll for history. Attachments expand after loading. Use ↑ ↓ to move and Shift+F10 for the row menu.";
        let append = button("append", "Append", t, false).on_click(cx.listener(|s, _, _, cx| {
            if s.range.end == s.live {
                s.range.end += 1;
            }
            s.live += 1;
            s.sync(cx);
        }));
        let newest = button("newest", "Newest", t, false)
            .on_click(cx.listener(|s, _, _, cx| s.jump(false, cx)));
        let history = button("history", "Hold #1000", t, false)
            .on_click(cx.listener(|s, _, _, cx| s.jump(true, cx)));
        let status = format!(
            "Loaded {}–{}   ·   Live {}   ·   Menu {}",
            self.range.start,
            self.range.end - 1,
            self.live - 1,
            self.menu
        );
        div()
            .size_full()
            .p_6()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_xl().child("Virtual log"))
            .child(div().text_color(t.muted).child(help))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(append)
                    .child(newest)
                    .child(history)
                    .child(div().text_xs().text_color(t.muted).child(status)),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .rounded_lg()
                    .border_1()
                    .border_color(t.border)
                    .bg(t.surface)
                    .overflow_hidden()
                    .child(self.view.clone()),
            )
    }
}

#[gpui::test]
fn measured_history_survives_scroll_append_and_media(cx: &mut gpui::TestAppContext) {
    use gpui::{Focusable, ScrollDelta, ScrollEvent, point};
    let (demo, ref mut cx) = cx.add_window_view(|_, cx| Demo::new(cx));
    cx.run_until_parked_with_frame();
    let view = demo.read_with(cx, |s, _| s.view.clone());
    let position = cx.update(|w, app| {
        w.focus(&view.focus_handle(app), app);
        w.bounds().center()
    });
    cx.simulate_keystrokes("up shift-f10");
    demo.read_with(cx, |s, _| assert_eq!(s.menu, "1998"));
    let click = |cx: &mut gpui::VisualTestContext, id| {
        let position = cx.debug_bounds(id).unwrap().center();
        cx.simulate_click(position, gpui::Modifiers::none());
        cx.run_until_parked_with_frame();
    };
    click(cx, "history");
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(50.), px(0.))),
        ..Default::default()
    });
    cx.advance_clock(LOAD);
    cx.run_until_parked_with_frame();
    view.read_with(cx, |v, _| {
        let log = &v.log;
        let center = log.bottom_of("1000").unwrap() + log.rows().size("1000").unwrap() / 2.;
        assert_eq!(log.holding(), Some("1000"));
        assert_eq!(center, log.viewport_height() / 2.);
        assert!(log.rows().size("1000").unwrap() > MEDIA_HEIGHT.into());
    });
    click(cx, "newest");
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(350.))),
        ..Default::default()
    });
    let before = view.read_with(cx, |v, _| {
        assert!(v.log.is_scrolling());
        assert!(!v.log.options().following);
        v.log.bottom_of("1997")
    });
    click(cx, "append");
    view.read_with(cx, |v, _| {
        assert_eq!(v.log.bottom_of("1997"), before);
        assert!(v.log.drawn().len() < v.log.rows().keys().len());
    });
    click(cx, "newest");
    click(cx, "append");
    view.read_with(cx, |v, _| {
        assert_eq!(v.log.bottom_of("2001"), Some(END_PADDING))
    });
}

#[gpui::test]
fn resize_then_page_in_both_directions(cx: &mut gpui::TestAppContext) {
    use gpui::{Focusable, size};
    let (demo, ref mut cx) = cx.add_window_view(|_, cx| Demo::new(cx));
    cx.simulate_resize(size(px(700.), px(540.)));
    cx.run_until_parked_with_frame();
    let view = demo.update(cx, |s, cx| {
        s.jump(true, cx);
        s.view.clone()
    });
    cx.run_until_parked_with_frame();
    cx.simulate_resize(size(px(485.), px(600.)));
    cx.run_until_parked_with_frame();
    view.read_with(cx, |v, _| {
        let row = v.log.rows().size("1000").unwrap();
        assert_eq!(
            v.log.bottom_of("1000"),
            Some((v.log.viewport_height() - row) / 2.)
        );
    });
    cx.update(|w, app| w.focus(&view.focus_handle(app), app));
    for (key, delay) in [("home", OLDER), ("end", NEWER)] {
        cx.simulate_keystrokes(key);
        cx.advance_clock(delay);
        cx.run_until_parked_with_frame();
    }
    demo.read_with(cx, |s, _| {
        assert_eq!(
            s.range,
            HISTORY - PAGE - PAGE / 2..HISTORY + PAGE + PAGE / 2
        );
    });
}
