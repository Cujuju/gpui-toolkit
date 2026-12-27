use crate::{button, log::EventLog};
use cujuju_ui::{
    hooks::{
        DragEnd, DragTarget, EscapeOwner, FocusScrollExt, Measurement, OutsideEvent, PointerDrag,
        drag_target, measure, observe_drag,
    },
    theme::theme,
};
use gpui::{
    Anchor, AnyView, App, Context, Entity, FocusHandle, Pixels, Point, ScrollHandle, Window,
    anchored, deferred, div, prelude::*, px,
};

const CLIP_WIDTH: f32 = 150.;
const SCROLL_WIDTH: f32 = 210.;
const SCROLL_HEIGHT: f32 = 150.;
const FILL_ROWS: usize = 12;
const PANEL_WIDTH: f32 = 260.;
const NARROW_WIDTH: f32 = 108.;
const TALL_HEIGHT: f32 = 420.;
const ENGAGE_DISTANCE: f32 = 4.;
const ANCHORS: [&str; 4] = ["Clipped", "Scrolling", "Right edge", "Bottom"];

pub fn demo(w: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| Fixtures::new(w, cx)).into()
}

struct Fixtures {
    focus: FocusHandle,
    scroll: ScrollHandle,
    box_scroll: ScrollHandle,
    log: Entity<EventLog>,
    owner: EscapeOwner,
    anchors: [Option<Measurement>; ANCHORS.len()],
    active: Option<usize>,
    drag: PointerDrag,
    start: Point<Pixels>,
    delta: Pixels,
}

impl Fixtures {
    fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        w.focus(&focus, cx);
        observe_drag(w, cx);
        let log = cx.new(|_| {
            let mut log = EventLog::default();
            log.hint = Some("An engaged drag consumes its release click. Escape cancels it.");
            log
        });
        Self {
            focus,
            scroll: ScrollHandle::new(),
            box_scroll: ScrollHandle::new(),
            log,
            owner: EscapeOwner::new(w, cx),
            anchors: [None; ANCHORS.len()],
            active: None,
            drag: PointerDrag::default(),
            start: Point::default(),
            delta: px(0.),
        }
    }

    fn close(&mut self, why: &'static str, cx: &mut Context<Self>) {
        self.owner.close();
        self.active = None;
        self.log.update(cx, |l, cx| l.record("closed", why, cx));
        cx.notify();
    }

    fn trigger(
        &self,
        index: usize,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = ANCHORS[index];
        let weak = cx.weak_entity();
        div()
            .relative()
            .child(
                button(name, name, theme(window, cx), self.active == Some(index)).on_click(
                    cx.listener(move |s, _, _, cx| {
                        if s.active == Some(index) {
                            s.close("anchor", cx);
                            return;
                        }
                        s.active = Some(index);
                        s.owner.open(None, false);
                        s.log.update(cx, |l, cx| l.record("opened", name, cx));
                        cx.notify();
                    }),
                ),
            )
            .child(measure(move |m, _, cx| {
                weak.update(cx, |s, cx| {
                    if s.anchors[index] != Some(m) {
                        s.anchors[index] = Some(m);
                        if s.active == Some(index) && !m.intersects(0.) {
                            s.close("clipped", cx);
                        } else {
                            cx.notify();
                        }
                    }
                })
                .ok();
            }))
    }
}

impl DragTarget for Fixtures {
    fn drag(&mut self) -> &mut PointerDrag {
        &mut self.drag
    }
    fn started(&mut self, p: Point<Pixels>, w: &mut Window, cx: &mut Context<Self>) {
        w.focus(&self.focus, cx);
        self.start = p;
        self.delta = px(0.);
    }
    fn moved(&mut self, p: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) {
        self.delta = p.x - self.start.x;
        if self.delta.abs().max((p.y - self.start.y).abs()) >= px(ENGAGE_DISTANCE) {
            self.drag.engage();
        }
    }
    fn ended(&mut self, end: DragEnd, _: &mut Window, cx: &mut App) {
        if end.engaged {
            let detail = format!("{:?}   ·   {:.0} px", end.reason, f32::from(self.delta));
            self.log.update(cx, |l, cx| l.record("drag", detail, cx));
        } else if end.touch_release.is_some() {
            self.log
                .update(cx, |l, cx| l.record("click", "Drag target", cx));
        }
        self.delta = px(0.);
    }
}

impl Render for Fixtures {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme(window, cx);
        let owner = self.owner.clone();
        let weak = cx.weak_entity();
        let root =
            div()
                .id("fixtures")
                .track_focus(&self.focus)
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .flex()
                .flex_col()
                .gap_4()
                .p_6()
                .capture_key_down(cx.listener(Self::escape_drag))
                .child(crate::heading("Clipping & gestures"))
                .child(
                    div()
                        .text_color(t.muted)
                        .child("Open a panel, then scroll its parent or press Escape."),
                )
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .flex_wrap()
                        .items_start()
                        .gap_4()
                        .child(
                            div()
                                .w(px(CLIP_WIDTH))
                                .bg(t.surface)
                                .overflow_hidden()
                                .p_2()
                                .child(self.trigger(0, window, cx)),
                        )
                        .child(
                            div()
                                .id("scrollbox")
                                .debug_selector(|| "scrollbox".into())
                                .w(px(SCROLL_WIDTH))
                                .h(px(SCROLL_HEIGHT))
                                .overflow_y_scroll()
                                .track_scroll(&self.box_scroll)
                                .p_2()
                                .bg(t.surface)
                                .child(self.trigger(1, window, cx))
                                .children((1..=FILL_ROWS).map(|n| {
                                    div()
                                        .py_1()
                                        .text_xs()
                                        .text_color(t.muted)
                                        .child(format!("Filler row {n}"))
                                }))
                                .follow_focus(&self.box_scroll),
                        )
                        .child(
                            div()
                                .w(px(NARROW_WIDTH))
                                .overflow_hidden()
                                .p_2()
                                .border_1()
                                .border_color(t.red)
                                .whitespace_nowrap()
                                .child("Narrow parent clips this text"),
                        )
                        .child(div().ml_auto().child(self.trigger(2, window, cx))),
                )
                .child(
                    div()
                        .id("drag")
                        .debug_selector(|| "drag".into())
                        .relative()
                        .flex_none()
                        .p_4()
                        .border_1()
                        .border_color(t.accent)
                        .rounded_md()
                        .bg(t.surface)
                        .cursor_pointer()
                        .child(format!(
                            "Drag or click here    ·    {:.0} px",
                            f32::from(self.delta)
                        ))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.log
                                .update(cx, |l, cx| l.record("click", "Drag target", cx))
                        }))
                        .child(drag_target(cx)),
                )
                .child(self.log.clone())
                .child(div().flex_none().h(px(TALL_HEIGHT)))
                .child(
                    div()
                        .flex_none()
                        .flex()
                        .justify_end()
                        .child(self.trigger(3, window, cx)),
                )
                .when_some(self.active.and_then(|i| self.anchors[i]), |root, m| {
                    let outside = cx.weak_entity();
                    root.child(self.owner.outside(
                        |_| false,
                        move |e, _, cx| {
                            outside
                                .update(cx, |s, cx| {
                                    s.close(
                                        match e {
                                            OutsideEvent::Press(_) => "outside press",
                                            OutsideEvent::Scroll(_) => "outside scroll",
                                        },
                                        cx,
                                    )
                                })
                                .ok();
                        },
                    ))
                    .child(deferred(
                        anchored().attach(m.bounds, Anchor::BottomLeft).child(
                            div()
                                .id("floating")
                                .debug_selector(|| "floating".into())
                                .relative()
                                .occlude()
                                .w(px(PANEL_WIDTH))
                                .p_4()
                                .rounded_md()
                                .shadow_lg()
                                .bg(t.surface_2)
                                .border_1()
                                .border_color(t.accent)
                                .child("Outside the clipping parent")
                                .child(div().text_xs().text_color(t.muted).child(format!(
                                    "Anchor visible   ·   {:.0}%",
                                    m.ratio() * 100.
                                )))
                                .child(measure(move |panel, _, _| {
                                    owner.set_bounds(vec![panel.visible, m.visible])
                                })),
                        ),
                    ))
                });
        self.owner
            .route(root, vec![], move |_, cx| {
                weak.update(cx, |s, cx| s.close("Escape", cx)).ok();
            })
            .follow_focus(&self.scroll)
    }
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
