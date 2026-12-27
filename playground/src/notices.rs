use crate::{button, log::EventLog};
use cujuju_ui::{notices::*, theme::theme};
use gpui::{AnyView, App, Context, Entity, Window, div, prelude::*};
use serde_json::json;

pub fn demo(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(Demo::new).into()
}

struct Demo {
    center: Entity<NoticeCenter>,
    events: Entity<EventLog>,
    native: bool,
    sent: usize,
}

const JOB: &str = "snapshot";
const TONES: [&str; 4] = ["info", "ok", "warn", "error"];

impl Demo {
    fn new(cx: &mut Context<Self>) -> Self {
        let center = cx.new(NoticeCenter::new);
        let events = cx.new(|_| EventLog::default());
        center.update(cx, |center, cx| {
            center.appearance.label = "Playground  ·  UTC".into();
            center.appearance.renderers.insert(
                JOB.into(),
                Parts {
                    body: Some(Box::new(|n, window, cx| {
                        let data = &n.input.content.as_ref().unwrap().data;
                        Some(
                            div()
                                .text_color(theme(window, cx).green)
                                .child(format!("{} files written", data["count"]))
                                .into_any_element(),
                        )
                    })),
                    foot: Some(Box::new(|_, window, cx| {
                        Some(
                            div()
                                .text_color(theme(window, cx).muted)
                                .child("Local snapshot")
                                .into_any_element(),
                        )
                    })),
                    ..Default::default()
                },
            );
            center.configure(
                Config {
                    lip: true,
                    ..Default::default()
                },
                cx,
            );
        });
        cx.subscribe(&center, |s, _, event: &Event, cx| {
            let (name, detail) = match event {
                Event::System(n) => ("system request", n.input.title.clone()),
                Event::Open(n) => ("open", n.input.title.clone()),
                Event::Action(n, a) => ("action", format!("{} · {a}", n.input.title)),
                Event::Close(n) => ("close", n.input.title.clone()),
            };
            s.events.update(cx, |e, cx| e.record(name, detail, cx));
        })
        .detach();
        cx.on_release(|s, cx| s.center.update(cx, |center, cx| center.destroy(cx)))
            .detach();
        Self {
            center,
            events,
            native: false,
            sent: 0,
        }
    }

    fn send(&mut self, tone: &str, job: bool, cx: &mut Context<Self>) {
        self.sent += 1;
        let title = if job {
            "Saving changes".to_string()
        } else {
            format!("{tone} notice {}", self.sent)
        };
        let input = Input {
            tone: tone.into(),
            title,
            body: "Click the card to open it.".into(),
            pinnable: true,
            key: job.then(|| JOB.into()),
            content: job.then(|| Content {
                kind: JOB.into(),
                data: json!({"count":self.sent}),
            }),
            actions: vec![
                Action {
                    id: "retry".into(),
                    label: "Retry".into(),
                    ..Default::default()
                },
                Action {
                    id: "cancel".into(),
                    label: "Cancel".into(),
                    danger: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let receipt = self.center.update(cx, |s, cx| s.show(input, cx));
        let log = self.events.downgrade();
        cx.spawn(async move |_, cx| {
            let id = receipt.id;
            let delivered = receipt.await;
            log.update(cx, |e, cx| {
                e.record("notify", json!({"id":id,"delivered":delivered}), cx)
            })
            .ok();
        })
        .detach();
    }
}

impl Render for Demo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let config = self.center.read(cx).queue().config();
        let send = TONES.map(|tone| {
            button(tone, tone, t, false)
                .on_click(cx.listener(move |s, _, _, cx| s.send(tone, false, cx)))
        });
        let styles = [
            ("Tray", Style::Tray),
            ("Top", Style::Top),
            ("Console", Style::Console),
        ]
        .map(|(label, style)| {
            button(label, label, t, style == config.style).on_click(cx.listener(
                move |s, _, _, cx| {
                    s.center
                        .update(cx, |c, cx| c.configure(Config { style, ..config }, cx));
                    cx.notify();
                },
            ))
        });
        let snapshot = button("snapshot", "Snapshot", t, false)
            .on_click(cx.listener(|s, _, _, cx| s.send("info", true, cx)));
        let withdraw = button("withdraw", "Withdraw snapshot", t, false).on_click(cx.listener(
            |s, _, _, cx| {
                s.center
                    .update(cx, |c, cx| c.withdraw(Withdraw::Key(JOB), cx))
            },
        ));
        let native = button("native", "Native windows", t, self.native).on_click(cx.listener(
            |s, _, w, cx| {
                s.native = !s.native;
                let display = w.display(cx).map(|d| d.id());
                s.center.update(cx, |c, cx| {
                    c.set_native(s.native, display, cx);
                });
                cx.notify();
            },
        ));
        let disabled = config.delivery == Delivery::System;
        let delivery = button("delivery", "Overlay off", t, disabled).on_click(cx.listener(
            move |s, _, _, cx| {
                let delivery = if disabled {
                    Delivery::Overlay
                } else {
                    Delivery::System
                };
                s.center
                    .update(cx, |c, cx| c.configure(Config { delivery, ..config }, cx));
                cx.notify();
            },
        ));
        let clear = button("retire", "Clear notices", t, false)
            .on_click(cx.listener(|s, _, _, cx| s.center.update(cx, |c, cx| c.clear(cx))));
        let help = "Errors stay until opened. Hover to pause all timers. Send another snapshot to replace it.";
        div()
            .size_full()
            .p_6()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_xl().child("Notices"))
            .child(div().text_color(t.muted).child(help))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(send)
                    .child(snapshot)
                    .child(withdraw),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .children(styles)
                    .when(supports_overlay(cx), |r| r.child(native))
                    .child(delivery)
                    .child(clear),
            )
            .child(self.events.clone())
            .child(self.center.clone())
    }
}
