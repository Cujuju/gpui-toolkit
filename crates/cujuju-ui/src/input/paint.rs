use super::TextInput;
use crate::theme::theme;
use gpui::{
    Bounds, Context, ElementInputHandler, MouseButton, MouseMoveEvent, MouseUpEvent, TextAlign,
    TextRun, UnderlineStyle, canvas, fill, point, prelude::*, px,
};

const CARET_WIDTH: f32 = 1.5;
const SELECTION_OPACITY: f32 = 0.32;
pub(super) const FIELD_HEIGHT: f32 = 22.;

impl TextInput {
    pub(super) fn field(&self, cx: &Context<Self>) -> impl IntoElement + use<> {
        let input = cx.entity();
        let rows = self.rows;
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
                let cursor = s.editor.cursor();
                let row = s.text()[..cursor].bytes().filter(|b| *b == b'\n').count();
                let first = (row + 1).saturating_sub(rows);
                let mut start = 0;
                let lines = s
                    .text()
                    .split('\n')
                    .map(|text| {
                        let offset = start;
                        start += text.len() + 1;
                        (offset, text)
                    })
                    .skip(first)
                    .take(rows)
                    .map(|(start, text)| {
                        let run = TextRun {
                            len: text.len(),
                            font: style.font(),
                            color: style.color,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        };
                        let runs = if let Some(mark) = s
                            .editor
                            .marked()
                            .filter(|m| m.end > start && m.start < start + text.len())
                        {
                            let a = mark.start.saturating_sub(start);
                            let b = (mark.end - start).min(text.len());
                            vec![
                                TextRun {
                                    len: a,
                                    ..run.clone()
                                },
                                TextRun {
                                    len: b - a,
                                    underline: Some(UnderlineStyle {
                                        thickness: px(1.),
                                        color: Some(style.color),
                                        wavy: false,
                                    }),
                                    ..run.clone()
                                },
                                TextRun {
                                    len: text.len() - b,
                                    ..run
                                },
                            ]
                            .into_iter()
                            .filter(|r| r.len > 0)
                            .collect()
                        } else {
                            vec![run]
                        };
                        let shaped = window.text_system().shape_line(
                            text.to_owned().into(),
                            style.font_size.to_pixels(window.rem_size()),
                            &runs,
                            None,
                        );
                        super::lines::Line { start, shaped }
                    })
                    .collect::<Vec<_>>();
                let current = &lines[row - first];
                let caret = current.shaped.x_for_index(cursor - current.start);
                let width = (bounds.size.width - px(CARET_WIDTH)).max(px(0.));
                let scroll = s
                    .scroll
                    .min(caret)
                    .min(current.shaped.width() - width)
                    .max(caret - width)
                    .max(px(0.));
                let selection = s.editor.selection();
                let focus = s.focus.clone();
                for (i, line) in lines.iter().enumerate() {
                    let origin = point(
                        bounds.left() - scroll,
                        bounds.top() + px(FIELD_HEIGHT) * i as f32,
                    );
                    let x = |pos| origin.x + line.shaped.x_for_index(pos - line.start);
                    let a = line.start.max(selection.start);
                    let b = (line.start + line.shaped.text.len()).min(selection.end);
                    if focus.is_focused(window) && a <= b {
                        let (right, color) = if selection.is_empty() {
                            (x(a) + px(CARET_WIDTH), palette.accent)
                        } else {
                            (x(b), palette.accent.opacity(SELECTION_OPACITY))
                        };
                        window.paint_quad(fill(
                            Bounds::from_corners(
                                point(x(a), origin.y),
                                point(right, origin.y + px(FIELD_HEIGHT)),
                            ),
                            color,
                        ));
                    }
                    let _ = line.shaped.paint(
                        origin,
                        px(FIELD_HEIGHT),
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                }
                input.update(cx, |s, _| {
                    s.bounds = Some(bounds);
                    s.lines = lines;
                    s.scroll = scroll;
                });
                window.handle_input(&focus, ElementInputHandler::new(bounds, input), cx);
            },
        )
        .w_full()
        .h(px(FIELD_HEIGHT) * rows as f32)
    }
}
