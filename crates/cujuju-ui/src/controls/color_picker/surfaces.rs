use super::*;
use gpui::{
    Bounds, HitboxBehavior, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, canvas,
    linear_color_stop, linear_gradient,
};
use std::{cell::Cell, rc::Rc};

const RIGHT: f32 = 90.;
const DOWN: f32 = 180.;
const MARK: f32 = 6.;
const INSET: f32 = 2.;
const STROKE: f32 = 2.;
const CROSS: f32 = 24.;
const RING: f32 = 12.;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Surface {
    Square,
    Hue,
    Shade,
}

fn gradient(angle: f32, start: gpui::Rgba, end: gpui::Rgba) -> gpui::Background {
    linear_gradient(
        angle,
        linear_color_stop(start, 0.),
        linear_color_stop(end, 1.),
    )
}

impl CompactColorPicker {
    pub(super) fn end_drag(&mut self, w: &mut Window) {
        self.drag = None;
        self.pointer.release_capture(w);
    }
}

impl Surface {
    fn pick(
        self,
        editor: &mut CompactColorPicker,
        point: Point<Pixels>,
        bounds: Bounds<Pixels>,
        w: &mut Window,
        cx: &mut Context<CompactColorPicker>,
    ) {
        let x = ((point.x - bounds.left()) / bounds.size.width).clamp(0., 1.);
        let y = ((point.y - bounds.top()) / bounds.size.height).clamp(0., 1.);
        let mut hsv = editor.state.hsv();
        match self {
            Self::Square => {
                hsv.s = x * PERCENT;
                hsv.v = (1. - y) * PERCENT
            }
            Self::Shade => hsv.v = (1. - y) * PERCENT,
            Self::Hue => hsv.h = x * TURN,
        }
        editor.edit(w, cx, |s| s.preview(hsv));
    }

    pub(super) fn draw(
        self,
        hsv: Hsv,
        width: f32,
        height: f32,
        cx: &mut Context<CompactColorPicker>,
    ) -> Div {
        let label = match self {
            Self::Square => "Saturation and brightness",
            Self::Hue => "Hue",
            Self::Shade => "Shade",
        };
        let measured = Rc::new(Cell::new(None));
        let capture = measured.clone();
        let owner = cx.entity();
        let track = canvas(
            move |bounds, w, _| {
                let hitbox = w.insert_hitbox(bounds, HitboxBehavior::Normal);
                capture.set(Some((bounds, hitbox.id)));
            },
            move |bounds, _, w, _| {
                let moved = owner.clone();
                w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                    if phase.capture() && moved.read(cx).drag == Some(self) {
                        moved.update(cx, |editor, cx| {
                            if e.pressed_button == Some(MouseButton::Left)
                                && !editor.pointer.lost_capture(w)
                            {
                                self.pick(editor, e.position, bounds, w, cx)
                            } else {
                                editor.end_drag(w)
                            }
                        });
                    }
                });
                w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                    if phase.capture()
                        && e.button == MouseButton::Left
                        && owner.read(cx).drag == Some(self)
                    {
                        owner.update(cx, |editor, cx| {
                            if !editor.pointer.lost_capture(w) {
                                self.pick(editor, e.position, bounds, w, cx);
                            }
                            editor.end_drag(w);
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0()
        .size_full();
        let surface = div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .debug_selector(move || label.into())
            .rounded_md()
            .overflow_hidden()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |editor, e: &MouseDownEvent, w, cx| {
                    let Some((bounds, id)) = measured.get() else {
                        return;
                    };
                    editor.flush(w, cx);
                    editor.pointer.capture(id, w);
                    editor.drag = Some(self);
                    self.pick(editor, e.position, bounds, w, cx);
                    cx.stop_propagation();
                }),
            )
            .child(track);
        let top = rgb(hsv_to_rgb(Hsv { v: PERCENT, ..hsv }).packed());
        let y = (1. - hsv.v / PERCENT) * height;
        let marker = || {
            div()
                .absolute()
                .rounded_full()
                .bg(gpui::white())
                .shadow_sm()
        };
        match self {
            Self::Square => {
                let pure = rgb(hsv_to_rgb(Hsv {
                    s: PERCENT,
                    v: PERCENT,
                    ..hsv
                })
                .packed());
                let x = hsv.s / PERCENT * width;
                surface
                    .bg(gradient(RIGHT, rgb(0xffffff), pure))
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .bg(gradient(DOWN, gpui::rgba(0), rgb(0))),
                    )
                    .child(
                        marker()
                            .left(px(x - CROSS / 2.))
                            .top(px(y - STROKE / 2.))
                            .w(px(CROSS))
                            .h(px(STROKE)),
                    )
                    .child(
                        marker()
                            .top(px(y - CROSS / 2.))
                            .left(px(x - STROKE / 2.))
                            .h(px(CROSS))
                            .w(px(STROKE)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(x - RING / 2.))
                            .top(px(y - RING / 2.))
                            .size(px(RING))
                            .rounded_full()
                            .border_2()
                            .border_color(gpui::white()),
                    )
            }
            Self::Shade => surface.bg(gradient(DOWN, top, rgb(0))).child(
                marker()
                    .top(px((y - MARK / 2.).clamp(0., height - MARK)))
                    .left(px(INSET))
                    .w(px(width - 2. * INSET))
                    .h(px(MARK)),
            ),
            Self::Hue => {
                let stops = [
                    0xff0000, 0xffff00, 0x00ff00, 0x00ffff, 0x0000ff, 0xff00ff, 0xff0000,
                ];
                let mut rail = surface.flex();
                for pair in stops.windows(2) {
                    rail = rail.child(div().flex_1().h_full().bg(gradient(
                        RIGHT,
                        rgb(pair[0]),
                        rgb(pair[1]),
                    )));
                }
                rail.child(
                    marker()
                        .left(px(
                            (hsv.h / TURN * width - MARK / 2.).clamp(0., width - MARK)
                        ))
                        .top(px(INSET))
                        .h(px(height - 2. * INSET))
                        .w(px(MARK)),
                )
            }
        }
    }
}
