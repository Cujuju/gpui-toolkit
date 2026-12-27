use super::{cards::control, surface::LINE, *};
use gpui::{Div, Role, div, px};
const STICKY_WASH: f32 = 0.19;
const SECONDS_PER_MINUTE: u64 = 60;
const MINUTES_PER_HOUR: u64 = 60;
const HOURS_PER_DAY: u64 = 24;

impl NoticeCenter {
    pub(super) fn clear_row(
        &self,
        label: String,
        action: &str,
        t: Theme,
        cx: &Context<Self>,
    ) -> Div {
        div()
            .h(px(LINE))
            .flex()
            .items_center()
            .justify_between()
            .px_2()
            .bg(t.surface_2)
            .text_xs()
            .text_color(t.muted)
            .child(label)
            .child(
                control("clear-notices", action, t)
                    .child(action.to_owned())
                    .on_click(cx.listener(|s, _, _, cx| s.clear(cx))),
            )
    }

    pub(super) fn console(&self, t: Theme, cx: &Context<Self>) -> gpui::Stateful<Div> {
        let mut console = div()
            .id("console")
            .role(Role::Log)
            .bg(t.bg)
            .w_full()
            .font_family("monospace")
            .text_xs()
            .text_color(t.text)
            .child(self.clear_row(self.appearance.label.clone(), "Clear", t, cx));
        for item in self.tail() {
            let n = &item.notice;
            let id = n.id;
            let input = &n.input;
            let tone = self.appearance.tone(&input.tone, t);
            let tag = input
                .tag
                .clone()
                .or(tone.tag)
                .unwrap_or_else(|| input.tone.to_uppercase());
            let mins =
                n.at.duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
                    / SECONDS_PER_MINUTE;
            let stamp = format!(
                "{:02}:{:02}",
                mins / MINUTES_PER_HOUR % HOURS_PER_DAY,
                mins % MINUTES_PER_HOUR
            );
            console = console.child(
                div()
                    .flex()
                    .group("line")
                    .h(px(LINE))
                    .items_center()
                    .when(item.sticky(), |r| r.bg(tone.color.opacity(STICKY_WASH)))
                    .child(
                        control(id, &input.title, t)
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .flex_1()
                            .text_color(t.text)
                            .child(div().text_color(t.muted).child(stamp))
                            .child(div().text_color(tone.color).child(tag))
                            .child(div().min_w_0().truncate().child(if input.body.is_empty() {
                                input.title.clone()
                            } else {
                                format!("{} · {}", input.title, input.body)
                            }))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.queue_mut(cx).open(id, now(cx));
                                s.refresh(cx);
                            })),
                    )
                    .child(
                        control(("dismiss", id), "Dismiss", t)
                            .opacity(0.)
                            .group_hover("line", |s| s.opacity(1.))
                            .child("×")
                            .on_click(
                                cx.listener(move |s, _, _, cx| s.withdraw(Withdraw::Id(id), cx)),
                            ),
                    ),
            );
        }
        console
    }

    pub(super) fn drip(&self, w: &mut Window, cx: &Context<Self>) -> AnyElement {
        let t = self.appearance.top;
        let shape = self.queue.drip();
        let dim = self.morph.sample(now(cx), w);
        let frame = div().w_full().flex().justify_center().overflow_hidden();
        let mut drip = div()
            .w(dim.width)
            .flex_none()
            .h(dim.height)
            .flex()
            .items_center()
            .justify_center()
            .bg(t.bg)
            .rounded_b(dim.height / 2.)
            .overflow_hidden()
            .text_color(t.text)
            .px_3();
        let Some(item) = self.queue.latest() else {
            return frame.child(drip).into_any_element();
        };
        let n = &item.notice;
        let id = n.id;
        if shape == Drip::Open {
            drip = drip.child(self.appearance.head(n, t, true));
        } else if shape == Drip::Chip {
            let color = self.appearance.tone(&n.input.tone, t).color;
            drip = drip
                .gap_2()
                .child(div().text_color(color).child("●"))
                .child(
                    div().text_xs().truncate().child(
                        n.input
                            .short
                            .clone()
                            .unwrap_or_else(|| n.input.title.clone()),
                    ),
                );
        }
        frame
            .child(
                drip.id("top")
                    .role(Role::Button)
                    .aria_label(n.input.title.clone())
                    .focusable()
                    .tab_stop(true)
                    .cursor_pointer()
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.queue_mut(cx).open(id, now(cx));
                        s.refresh(cx);
                    })),
            )
            .into_any_element()
    }
}
