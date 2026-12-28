//! Tray cards for hosts that manage a single native popup and its click-through regions.
use super::{cards::*, *};
use gpui::{Bounds, BoxShadow, ClickEvent, Hsla, Pixels, Role, canvas, div, px};

const WASH: f32 = 0.08;
const BORDER: f32 = 1.;

pub struct TrayCardStyle {
    pub surface: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub tone: Hsla,
    pub shadow: Vec<BoxShadow>,
}

fn opacity(item: &Item, now: Instant, progress: Option<f32>, paused: bool) -> f32 {
    if let Some(start) = item.leaving {
        return EXIT
            .saturating_sub(now.saturating_duration_since(start))
            .as_secs_f32()
            / EXIT.as_secs_f32();
    }
    let elapsed = now.saturating_duration_since(item.created);
    let entry = gpui::ease_out_quint()((elapsed.as_secs_f32() / ENTER.as_secs_f32()).min(1.));
    entry
        * if paused {
            1.
        } else {
            progress.map_or(1., life_opacity)
        }
}

/// Render all visible cards against a single clock sample.
pub struct Tray<'a> {
    queue: &'a Queue,
    window: &'a mut Window,
    time: Instant,
    reduced: bool,
}

impl<'a> Tray<'a> {
    pub fn new(queue: &'a Queue, window: &'a mut Window, cx: &App) -> Self {
        Self {
            queue,
            window,
            time: now(cx),
            reduced: !queue.animates() || cx.reduce_motion(),
        }
    }

    /// Render one card from the visible tail. Only live cards register clickable bounds.
    /// Clear the host's hit regions before rendering the stack each frame.
    pub fn card(
        &mut self,
        item: &Item,
        style: TrayCardStyle,
        content: impl IntoElement,
        on_bounds: impl Fn(Bounds<Pixels>) + 'static,
        open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let now = self.time;
        let queue = self.queue;
        let reduced = self.reduced;
        let live = item.leaving.is_none();
        let progress = queue.progress_at(item, now);
        let opacity = if reduced {
            1.
        } else {
            if !live
                || now.saturating_duration_since(item.created) < ENTER
                || (progress.is_some() && item.delivered() && !queue.paused())
            {
                self.window.request_animation_frame();
            }
            opacity(item, now, progress, queue.paused())
        };
        let border = if item.sticky() {
            style.tone.opacity(STICKY_BORDER)
        } else {
            style.border
        };
        let base = div()
            .relative()
            .overflow_hidden()
            .w_full()
            .flex_none()
            .py(px(10.))
            .px(px(14.))
            .rounded(px(RADIUS))
            .border(px(BORDER))
            .border_color(border)
            .bg(style.surface)
            .when(!style.shadow.is_empty(), |d| d.shadow(style.shadow))
            .opacity(opacity)
            .when(live, |d| {
                d.child(
                    canvas(move |bounds, _, _| on_bounds(bounds), |_, _, _, _| ())
                        .absolute()
                        .inset(px(-BORDER)),
                )
            })
            .child(div().absolute().inset_0().bg(gpui::linear_gradient(
                90.,
                gpui::linear_color_stop(style.tone.opacity(WASH), 0.),
                gpui::linear_color_stop(style.tone.opacity(0.), 1.),
            )))
            .child(content)
            .children(
                progress
                    .filter(|_| !reduced)
                    .map(|p| timer_bar(p, style.text)),
            );
        if !live {
            return base.when(reduced, |d| d.invisible()).into_any_element();
        }
        let input = &item.notice.input;
        base.id(("card", item.notice.id))
            .role(Role::Button)
            .aria_label(if input.body.is_empty() {
                input.title.clone()
            } else {
                format!("{}. {}", input.title, input.body)
            })
            .cursor_pointer()
            .on_click(open)
            .into_any_element()
    }
}

#[test]
fn tray_keeps_exiting_card_in_order_and_holds_opacity_on_hover() {
    let mut queue = Queue::default();
    let start = Instant::now();
    queue.configure(
        Config {
            tray_visible: 1,
            ..Default::default()
        },
        start,
    );
    for title in ["first", "second"] {
        let receipt = queue.show(
            Input {
                title: title.into(),
                ..Default::default()
            },
            None,
            start,
            SystemTime::now(),
        );
        queue.painted(receipt.id, start);
    }
    let (hidden, visible) = queue.tray_items();
    assert_eq!(hidden, 1);
    assert_eq!(visible.len(), 1);
    let item = &visible[0];
    assert_eq!(item.notice.input.title, "second");
    assert_eq!(opacity(item, start, Some(1.), false), 0.);
    let now = start + ENTER;
    assert_eq!(opacity(item, now, Some(0.1), true), 1.);
    assert!(opacity(item, now, Some(0.1), false) < 1.);
    queue.withdraw(Withdraw::Id(item.notice.id), now);
    let (hidden, visible) = queue.tray_items();
    assert_eq!(hidden, 1);
    assert_eq!(opacity(&visible[0], now + EXIT / 2, None, true), 0.5);
    queue.advance(now + EXIT);
    assert_eq!(queue.tray_items().1[0].notice.input.title, "first");
}

#[gpui::test]
fn only_live_cards_claim_their_border_and_open(cx: &mut gpui::TestAppContext) {
    use gpui::{Context, Render};
    use std::{cell::Cell, rc::Rc};
    #[derive(Default)]
    struct Host {
        queue: Queue,
        bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
        opened: bool,
    }
    impl Render for Host {
        fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.bounds.set(None);
            let hit = self.bounds.clone();
            let item = &self.queue.items()[0];
            let style = TrayCardStyle {
                surface: gpui::white(),
                border: gpui::black(),
                text: gpui::black(),
                tone: gpui::black(),
                shadow: Vec::new(),
            };
            div().w(px(320.)).child(Tray::new(&self.queue, w, cx).card(
                item,
                style,
                div().h(px(24.)),
                move |bounds| hit.set(Some(bounds)),
                cx.listener(|s, _, _, _| s.opened = true),
            ))
        }
    }
    let (host, ref mut cx) = cx.add_window_view(|_, cx| {
        let mut host = Host::default();
        let start = now(cx);
        let id = host
            .queue
            .show(
                Input {
                    title: "Test".into(),
                    ..Default::default()
                },
                None,
                start,
                SystemTime::now(),
            )
            .id;
        host.queue.painted(id, start);
        host
    });
    cx.run_until_parked_with_frame();
    let bounds = host.read_with(cx, |s, _| s.bounds.get().unwrap());
    assert_eq!(bounds.size, gpui::size(px(320.), px(46.)));
    cx.simulate_click(bounds.center(), Default::default());
    host.update(cx, |s, cx| {
        assert!(s.opened);
        s.opened = false;
        s.queue.clear(now(cx));
        cx.notify();
    });
    cx.run_until_parked_with_frame();
    cx.simulate_click(bounds.center(), Default::default());
    host.read_with(cx, |s, _| {
        assert!(s.bounds.get().is_none());
        assert!(!s.opened);
    });
}
