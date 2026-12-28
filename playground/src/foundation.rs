use crate::{button, log::EventLog, page_scroll, setting};
use cujuju_core::settings::Setting;
use cujuju_ui::{
    hooks::{AsyncStatus, Debounced, FocusScrollExt, Hotkey, observe_window},
    input::{TextInput, TextInputStyle},
    theme::theme,
};
use gpui::{AnyView, App, Context, Entity, FocusHandle, ScrollHandle, Window, div, prelude::*, px};
use std::time::Duration;

const DEBOUNCE: Duration = Duration::from_millis(400);
const SIMULATED_WORK: Duration = Duration::from_millis(600);
const NARROW_WIDTH: f32 = 900.;

pub fn demo(window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Foundation::new(window, cx)).into()
}

struct Foundation {
    focus: FocusHandle,
    scroll: ScrollHandle,
    query: Entity<TextInput>,
    note: Entity<TextInput>,
    saved: Option<Setting<String>>,
    persisted: bool,
    raw: String,
    delayed: Entity<Debounced<String>>,
    action: Entity<AsyncStatus<String>>,
    log: Entity<EventLog>,
}

impl Foundation {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        observe_window(window, cx);
        let saved = setting("note.json", "edit me");
        let query = cx.new(|cx| TextInput::new("", cx).aria_label("Debounced input"));
        let note = cx.new(|cx| {
            TextInput::multiline(
                saved
                    .as_ref()
                    .map(|s| s.get().as_str())
                    .unwrap_or("edit me"),
                2,
                cx,
            )
            .plain()
            .with_style(TextInputStyle {
                row_height: px(18.),
                caret_width: px(1.),
                caret_on_top: true,
                selection_color: Some(gpui::rgb(0x1674de)),
                ..Default::default()
            })
            .aria_label("Saved note")
        });
        let delayed = cx.new(|_| Debounced::new(String::new()));
        let action = cx.new(|_| AsyncStatus::<String>::default());
        let log = cx.new(|_| EventLog::default());
        cx.observe(&query, |s, query, cx| {
            let value = query.read(cx).text().to_owned();
            if value != s.raw {
                s.raw = value.clone();
                s.delayed.update(cx, |d, cx| d.set(value, DEBOUNCE, cx));
                cx.notify();
            }
        })
        .detach();
        cx.observe(&note, |s, note, cx| {
            let note = note.read(cx);
            if !note.is_composing()
                && let Some(saved) = s.saved.as_mut()
                && saved.get() != note.text()
            {
                s.persisted = saved.set(note.text().to_owned()).unwrap_or(false);
                cx.notify();
            }
        })
        .detach();
        cx.observe(&delayed, |s, d, cx| {
            let value = d.read(cx).value.clone();
            s.log.update(cx, |l, cx| l.record("debounced", value, cx));
            cx.notify();
        })
        .detach();
        cx.observe(&action, |s, a, cx| {
            let status = format!("{:?}", a.read(cx).status);
            s.log.update(cx, |l, cx| l.record("action", status, cx));
            cx.notify();
        })
        .detach();
        Self {
            focus,
            scroll: page_scroll(cx),
            query,
            note,
            persisted: saved.is_some(),
            saved,
            raw: String::new(),
            delayed,
            action,
            log,
        }
    }
}

impl Render for Foundation {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(w, cx);
        let shortcut = Hotkey::new("ctrl+k");
        let label = move |s| div().text_xs().text_color(t.muted).child(s);
        let card = move || {
            div()
                .flex_none()
                .flex()
                .flex_col()
                .p_4()
                .rounded_md()
                .gap_2()
                .border_1()
                .border_color(t.border)
                .bg(t.surface)
        };
        let run = [("run", "Run", true), ("fail", "Fail", false)].map(|(id, name, success)| {
            button(id, name, t, false).on_click(cx.listener(move |s, _, _, cx| {
                let timer = cx.background_executor().timer(SIMULATED_WORK);
                s.action.update(cx, |a, cx| {
                    a.run(
                        async move {
                            timer.await;
                            if success {
                                Ok("Finished".into())
                            } else {
                                Err("Example error".into())
                            }
                        },
                        cx,
                    )
                    .detach()
                });
            }))
        });
        let viewport = w.viewport_size();
        let status = format!("{:?}", self.action.read(cx).status);
        let info = format!(
            "{} px   ·   {}   ·   {}   ·   {}",
            f32::from(viewport.width).round(),
            if viewport.width <= px(NARROW_WIDTH) {
                "Narrow"
            } else {
                "Wide"
            },
            if w.is_window_active() {
                "Active"
            } else {
                "Inactive"
            },
            if w.is_visible() { "Visible" } else { "Hidden" }
        );
        div()
            .id("foundation")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_4()
            .p_6()
            .on_key_down(cx.listener(move |s, e: &gpui::KeyDownEvent, w, cx| {
                if shortcut.handle(&e.keystroke, true, true, w) {
                    cx.focus_view(&s.query, w);
                    s.query.update(cx, |q, cx| q.select_all(w, cx));
                }
            }))
            .child(
                div()
                    .flex_none()
                    .child(crate::heading("Foundation"))
                    .child(div().text_color(t.muted).child(info)),
            )
            .child(
                card()
                    .child("Debounced input")
                    .child(label(
                        "Ctrl+K selects the query. The second value updates after 400 ms.",
                    ))
                    .child(
                        div()
                            .id("query")
                            .debug_selector(|| "query".into())
                            .child(self.query.clone()),
                    )
                    .child(div().truncate().child(format!("Raw   ·   {}", self.raw)))
                    .child(
                        div()
                            .truncate()
                            .text_color(t.accent)
                            .child(format!("Debounced   ·   {}", self.delayed.read(cx).value)),
                    ),
            )
            .child(
                card()
                    .child("Saved note")
                    .child(div().h(px(36.)).child(self.note.clone()))
                    .child(label(if self.persisted {
                        "Stored on this device across restarts."
                    } else {
                        "Storage unavailable. Changes are in memory only."
                    })),
            )
            .child(
                card().child("Async action").child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .children(run)
                        .child(button("reset", "Reset", t, false).on_click(
                            cx.listener(|s, _, _, cx| s.action.update(cx, |a, cx| a.reset(cx))),
                        ))
                        .child(div().text_color(t.accent).child(status)),
                ),
            )
            .child(self.log.clone())
            .follow_focus(&self.scroll)
    }
}

#[gpui::test]
fn shortcut_selects_and_debounce_tracks_the_last_edit(cx: &mut gpui::TestAppContext) {
    cx.update(crate::bind_keys);
    let (v, ref mut cx) = cx.add_window_view(Foundation::new);
    cx.run_until_parked_with_frame();
    cx.simulate_keystrokes("ctrl-k");
    cx.simulate_input("abc");
    cx.simulate_keystrokes("ctrl-k");
    cx.simulate_input("xyz");
    v.read_with(cx, |s, cx| {
        assert_eq!(s.raw, "xyz");
        assert_eq!(s.delayed.read(cx).value, "");
    });
    cx.advance_clock(DEBOUNCE);
    cx.run_until_parked_with_frame();
    v.read_with(cx, |s, cx| {
        assert_eq!(s.delayed.read(cx).value, "xyz");
        assert_eq!(s.log.read(cx).events(), [("debounced", "xyz")]);
    });
}
