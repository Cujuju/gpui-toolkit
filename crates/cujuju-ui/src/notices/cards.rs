use super::*;
use gpui::{Div, FontWeight, Role, Stateful, div, px, relative};

const TILE: f32 = 24.;
pub(super) const RADIUS: f32 = 10.;
const TONE_WASH: f32 = 0.16;
pub(super) const STICKY_BORDER: f32 = 0.35;
pub(super) const ENTER: Duration = Duration::from_millis(250);
const SOLID: f32 = 0.6;
const END_OPACITY: f32 = 0.7;
const BAR_HEIGHT: f32 = 2.;
const BAR_SHARE: f32 = 0.35;
const CENTER_TRAVEL: f32 = 30.;

pub(super) fn life_opacity(progress: f32) -> f32 {
    END_OPACITY + (1. - END_OPACITY) * (progress / (1. - SOLID)).min(1.)
}

pub(super) fn timer_bar(progress: f32, text: gpui::Hsla) -> Div {
    div()
        .absolute()
        .bottom_0()
        .left_0()
        .h(px(BAR_HEIGHT))
        .w(relative(progress))
        .bg(text.opacity(BAR_SHARE))
}

pub(super) fn control(id: impl Into<gpui::ElementId>, label: &str, t: Theme) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.to_owned())
        .focusable()
        .tab_stop(true)
        .cursor_pointer()
        .rounded_sm()
        .px_1()
        .text_xs()
        .text_color(t.accent)
        .hover(move |s| s.bg(t.border))
        .focus_visible(move |s| s.underline().opacity(1.).bg(t.border))
}

impl Appearance {
    fn icon(&self, key: Option<&str>, fallback: &str, size: f32) -> AnyElement {
        if let Some(icon) = key.and_then(|k| self.icons.get(k)) {
            return icon(size);
        }
        let text = match key {
            Some("ok") => "✓",
            Some("warn") => "⚠",
            Some("error") => "⊗",
            Some("info") => "ⓘ",
            Some("pin") => "Pin",
            Some("pin-off") => "Unpin",
            Some("dismiss") => "×",
            _ => fallback,
        };
        div()
            .text_size(px(size))
            .child(text.to_owned())
            .into_any_element()
    }

    pub(super) fn head(&self, n: &Notice, t: Theme, compact: bool) -> Div {
        let input = &n.input;
        let tone = self.tone(&input.tone, t);
        let key = input.icon.as_deref().or(tone.icon.as_deref());
        div()
            .flex()
            .items_start()
            .gap_2()
            .min_w_0()
            .w_full()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_md()
                    .size(px(TILE))
                    .bg(tone.color.opacity(TONE_WASH))
                    .text_color(tone.color)
                    .child(self.icon(key, "•", self.glyph)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(input.title.clone()),
                    )
                    .when(!input.body.is_empty(), |r| {
                        r.child(
                            div()
                                .text_color(t.muted)
                                .when(compact, |d| d.truncate())
                                .child(input.body.clone()),
                        )
                    }),
            )
    }
}

fn reveal(tool: Stateful<Div>) -> Stateful<Div> {
    tool.opacity(0.)
        .group_hover("notice", |s| s.opacity(1.))
        .focus_visible(|s| s.opacity(1.).underline())
}

impl NoticeCenter {
    fn tools(&self, n: &Notice, t: Theme, cx: &Context<Self>) -> Div {
        let id = n.id;
        let mut footer = div().flex().items_center().gap_1();
        for action in n.input.actions.iter().filter(|a| !a.danger) {
            let key = action.id.clone();
            footer = footer.child(
                reveal(control(key.clone(), &action.label, t))
                    .debug_selector({
                        let key = key.clone();
                        move || format!("action-{id}-{key}")
                    })
                    .child(self.appearance.icon(
                        action.icon.as_deref(),
                        &action.label,
                        self.appearance.tool,
                    ))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        s.queue.action(id, &key);
                        s.refresh(cx);
                    })),
            );
        }
        if n.input.pinnable {
            let (name, label) = if n.pinned {
                ("pin-off", "Unpin")
            } else {
                ("pin", "Pin")
            };
            let pin = !n.pinned;
            footer = footer.child(
                control("pin", label, t)
                    .debug_selector(move || format!("pin-{id}"))
                    .aria_toggled(n.pinned.into())
                    .when(pin, reveal)
                    .child(
                        self.appearance
                            .icon(Some(name), label, self.appearance.tool),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        s.queue_mut(cx).pin(id, pin, now(cx));
                        s.refresh(cx);
                    })),
            );
        }
        footer
    }

    pub(super) fn card(
        &self,
        item: &Item,
        t: Theme,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let n = &item.notice;
        let id = n.id;
        let input = &n.input;
        let tone = self.appearance.tone(&input.tone, t);
        let parts = input
            .content
            .as_ref()
            .and_then(|c| self.appearance.renderers.get(&c.kind));
        let border = if item.sticky() {
            t.border.blend(tone.color.opacity(STICKY_BORDER))
        } else {
            t.border
        };
        let head = match parts.and_then(|p| p.head.as_ref()) {
            Some(head) => head(n, w, cx)?,
            None => self.appearance.head(n, t, false).into_any_element(),
        };
        let mut card = control(("notice", id), &input.title, t)
            .debug_selector(move || format!("card-{id}"))
            .group("notice")
            .relative()
            .flex()
            .flex_col()
            .gap_2()
            .w_full()
            .px_3()
            .py_2()
            .bg(t.surface)
            .rounded(px(RADIUS))
            .border_1()
            .border_color(border)
            .text_color(t.text)
            .overflow_hidden()
            .child(head)
            .on_click(cx.listener(move |s, _, _, cx| {
                cx.stop_propagation();
                s.queue_mut(cx).open(id, now(cx));
                s.refresh(cx);
            }));
        if let Some(body) = parts.and_then(|p| p.body.as_ref()) {
            card = card.child(body(n, w, cx)?);
        }
        let foot = match parts.and_then(|p| p.foot.as_ref()) {
            Some(f) => Some(f(n, w, cx)?),
            None => None,
        };
        if foot.is_some() || input.pinnable || input.actions.iter().any(|a| !a.danger) {
            card = card.child(
                div()
                    .flex()
                    .items_center()
                    .pt_1()
                    .border_t_1()
                    .border_color(t.border)
                    .child(div().flex_1().min_w_0().children(foot))
                    .child(self.tools(n, t, cx)),
            );
        }
        for a in input.actions.iter().filter(|a| a.danger) {
            let key = a.id.clone();
            card = card.child(
                control(key.clone(), &a.label, t)
                    .text_color(t.red)
                    .py_1()
                    .border_1()
                    .border_color(t.red.opacity(STICKY_BORDER))
                    .child(a.label.clone())
                    .on_click(cx.listener(move |s, _, _, cx| {
                        cx.stop_propagation();
                        s.queue.action(id, &key);
                        s.refresh(cx);
                    })),
            );
        }
        let time = now(cx);
        let config = self.queue.config();
        if !config.reduced_motion && !cx.reduce_motion() {
            let mut opacity = 1.;
            if let Some(progress) = self.queue.progress_at(item, time) {
                card = card.child(timer_bar(progress, t.text.into()));
                if !self.queue.paused() {
                    opacity = life_opacity(progress);
                    w.request_animation_frame();
                }
            }
            if let Some(start) = item.leaving {
                opacity *=
                    1. - (time.duration_since(start).as_secs_f32() / EXIT.as_secs_f32()).min(1.);
                w.request_animation_frame();
            } else {
                let elapsed = time.duration_since(item.created);
                if elapsed < ENTER {
                    let travel = (1. - elapsed.as_secs_f32() / ENTER.as_secs_f32()).powi(2);
                    opacity *= 1. - travel;
                    if self.native.is_none() {
                        let p = config.placement(false, false);
                        card = match p.side {
                            Side::Left => card.left(relative(-travel)),
                            Side::Right => card.left(relative(travel)),
                            Side::Center => {
                                card.top(px(
                                    if p.top { -CENTER_TRAVEL } else { CENTER_TRAVEL } * travel
                                ))
                            }
                        };
                    }
                    w.request_animation_frame();
                }
            }
            card = card.opacity(opacity);
        } else if item.leaving.is_some() {
            // The preference changed during the fade. The next refresh removes the card.
            card = card.invisible();
        }
        Some(card.into_any_element())
    }
}
