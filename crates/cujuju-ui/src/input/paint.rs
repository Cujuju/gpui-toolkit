use super::TextInput;
use crate::theme::theme;
use gpui::{
    Bounds, Context, ElementInputHandler, MouseButton, MouseMoveEvent, MouseUpEvent, TextAlign,
    TextRun, UnderlineStyle, canvas, fill, point, prelude::*, px,
};

const CARET_WIDTH: f32 = 1.5;
const SELECTION_OPACITY: f32 = 0.32;
const FIELD_HEIGHT: f32 = 22.;

impl TextInput {
    pub(super) fn field(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let input = cx.entity();
        canvas(
            |_, _, _| (),
            move |bounds, _, window, cx| {
                let weak = input.downgrade();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, w, cx| {
                    if phase.capture() {
                        weak.update(cx, |s, cx| {
                            if !s.selecting {
                                return;
                            }
                            if event.pressed_button != Some(MouseButton::Left)
                                || !s.focus.is_focused(w)
                            {
                                s.selecting = false;
                            } else if let Some(offset) = s.hit(event.position) {
                                s.editor.move_to(offset, true);
                                s.selection_changed(w, cx);
                            }
                        })
                        .ok();
                    }
                });
                let weak = input.downgrade();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.capture() {
                        weak.update(cx, |s, _| s.selecting = false).ok();
                    }
                });
                let s = input.read(cx);
                let style = window.text_style();
                let palette = theme(cx);
                let run = TextRun {
                    len: s.text().len(),
                    font: style.font(),
                    color: style.color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let runs = if let Some(mark) = s.editor.marked() {
                    vec![
                        TextRun {
                            len: mark.start,
                            ..run.clone()
                        },
                        TextRun {
                            len: mark.len(),
                            underline: Some(UnderlineStyle {
                                thickness: px(1.),
                                color: Some(style.color),
                                wavy: false,
                            }),
                            ..run.clone()
                        },
                        TextRun {
                            len: s.text().len() - mark.end,
                            ..run
                        },
                    ]
                    .into_iter()
                    .filter(|r| r.len > 0)
                    .collect()
                } else {
                    vec![run]
                };
                let line = window.text_system().shape_line(
                    s.text().to_owned().into(),
                    style.font_size.to_pixels(window.rem_size()),
                    &runs,
                    None,
                );
                let caret = line.x_for_index(s.editor.cursor());
                let width = (bounds.size.width - px(CARET_WIDTH)).max(px(0.));
                let scroll = s
                    .scroll
                    .min(caret)
                    .min(line.width() - width)
                    .max(caret - width)
                    .max(px(0.));
                let selection = s.editor.selection();
                let focus = s.focus.clone();
                let origin = point(bounds.left() - scroll, bounds.top());
                let x = |i| origin.x + line.x_for_index(i);
                if focus.is_focused(window) {
                    let (right, color) = if selection.is_empty() {
                        (x(selection.start) + px(CARET_WIDTH), palette.accent)
                    } else {
                        (x(selection.end), palette.accent.opacity(SELECTION_OPACITY))
                    };
                    window.paint_quad(fill(
                        Bounds::from_corners(
                            point(x(selection.start), bounds.top()),
                            point(right, bounds.bottom()),
                        ),
                        color,
                    ));
                }
                let _ = line.paint(
                    origin,
                    bounds.size.height,
                    TextAlign::Left,
                    None,
                    window,
                    cx,
                );
                input.update(cx, |s, _| {
                    s.bounds = Some(bounds);
                    s.line = Some(line);
                    s.scroll = scroll;
                });
                window.handle_input(&focus, ElementInputHandler::new(bounds, input), cx);
            },
        )
        .w_full()
        .h(px(FIELD_HEIGHT))
    }
}
