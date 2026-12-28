use super::TextInput;
use crate::theme::theme;
use gpui::{
    Bounds, Context, ElementInputHandler, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels,
    PlatformInputHandler, Subscription, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window,
    canvas, fill, point, prelude::*, px,
};

const SELECTION_OPACITY: f32 = 0.32;
pub(super) const FIELD_HEIGHT: f32 = 22.;

struct ImeBoundsCache {
    bounds: Option<Bounds<Pixels>>,
    _blur: Subscription,
}

impl TextInput {
    pub(super) fn field(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let input = cx.entity();
        let rows = self.rows;
        let appearance = self.style;
        let focus_for_blur = self.focus.clone();
        let ime_cache = window.use_state(cx, |window, cx| {
            let _blur = cx.on_blur(
                &focus_for_blur,
                window,
                |cache: &mut ImeBoundsCache, _, _| {
                    cache.bounds = None;
                },
            );
            ImeBoundsCache {
                bounds: None,
                _blur,
            }
        });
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
                let palette = theme(window, cx);
                let display = s.display_text();
                let cursor = s.display_offset(s.editor.cursor());
                let marked = s.editor.marked().map(|range| s.display_range(range));
                // A host can be shorter than the rows asked for.
                let rows = if rows > 1 {
                    let fitting = (bounds.size.height / s.row_height(bounds)) as usize;
                    rows.min(fitting.max(1))
                } else {
                    rows
                };
                let width = (bounds.size.width - appearance.caret_width).max(px(0.));
                let wrap = s.soft_wrap.then(|| super::wrap::Wrap {
                    width: width.max(px(1.)),
                    size: style.font_size.to_pixels(window.rem_size()),
                    run: TextRun {
                        len: 0,
                        font: style.font(),
                        color: style.color,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    },
                });
                let ranges = wrap.as_ref().map(|w| w.rows(&display, window));
                let row = ranges.as_ref().map_or_else(
                    || display[..cursor].bytes().filter(|b| *b == b'\n').count(),
                    |r| r.partition_point(|line| line.start <= cursor) - 1,
                );
                let first = (row + 1).saturating_sub(rows);
                let shape = |range: std::ops::Range<usize>| {
                    let start = range.start;
                    let text = &display[range];
                    let run = TextRun {
                        len: text.len(),
                        font: style.font(),
                        color: style.color,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let runs = if let Some(mark) = marked
                        .as_ref()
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
                };
                let lines: Vec<_> = match ranges {
                    Some(ranges) => ranges
                        .into_iter()
                        .skip(first)
                        .take(rows)
                        .map(shape)
                        .collect(),
                    None => super::wrap::logical_rows(&display)
                        .skip(first)
                        .take(rows)
                        .map(shape)
                        .collect(),
                };
                let current = &lines[row - first];
                let caret = current.shaped.x_for_index(cursor - current.start);
                let room = width - current.shaped.width();
                let scroll = if s.plain && s.rows == 1 && room > px(0.) {
                    // A negative scroll moves short text toward the host's alignment.
                    match style.text_align {
                        TextAlign::Left => px(0.),
                        TextAlign::Center => -room / 2.,
                        TextAlign::Right => -room,
                    }
                } else {
                    s.scroll
                        .min(caret)
                        .min(-room)
                        .max(caret - width)
                        .max(px(0.))
                };
                let row_height = s.row_height(bounds);
                let selection = s.display_range(s.editor.selection());
                let focus = s.focus.clone();
                let disabled = s.disabled;
                let hint = s.text().is_empty().then(|| {
                    let text = s.placeholder.clone();
                    let run = TextRun {
                        len: text.len(),
                        font: style.font(),
                        color: palette.muted.into(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let size = style.font_size.to_pixels(window.rem_size());
                    let align = if s.plain && s.rows == 1 {
                        style.text_align
                    } else {
                        TextAlign::Left
                    };
                    let hint = window.text_system().shape_line(text, size, &[run], None);
                    (hint, align)
                });
                let mut foreground_caret = None;
                for (i, line) in lines.iter().enumerate() {
                    let origin =
                        point(bounds.left() - scroll, bounds.top() + row_height * i as f32);
                    let x = |pos| origin.x + line.shaped.x_for_index(pos - line.start);
                    let a = line.start.max(selection.start);
                    let b = (line.start + line.shaped.text.len()).min(selection.end);
                    if focus.is_focused(window)
                        && !disabled
                        && (a < b || (selection.is_empty() && i == row - first))
                    {
                        let (right, color) = if selection.is_empty() {
                            (
                                x(a) + appearance.caret_width,
                                appearance.caret_color.unwrap_or(palette.accent),
                            )
                        } else {
                            (
                                x(b),
                                appearance
                                    .selection_color
                                    .unwrap_or_else(|| palette.accent.opacity(SELECTION_OPACITY)),
                            )
                        };
                        let quad = fill(
                            Bounds::from_corners(
                                point(x(a), origin.y),
                                point(right, origin.y + row_height),
                            ),
                            color,
                        );
                        if selection.is_empty() && appearance.caret_on_top {
                            foreground_caret = Some(quad);
                        } else {
                            window.paint_quad(quad);
                        }
                    }
                    let _ =
                        line.shaped
                            .paint(origin, row_height, TextAlign::Left, None, window, cx);
                }
                if let Some((hint, align)) = hint {
                    let width = Some(bounds.size.width);
                    let _ = hint.paint(bounds.origin, row_height, align, width, window, cx);
                }
                if let Some(caret) = foreground_caret {
                    window.paint_quad(caret);
                }
                let focused = focus.is_focused(window) && !disabled;
                let ime_bounds = input.update(cx, |s, _| {
                    s.bounds = Some(bounds);
                    s.lines = lines;
                    s.wrap = wrap;
                    s.scroll = scroll;
                    focused
                        .then(|| {
                            let marked = s.editor.marked().map(|range| s.editor.utf16(range));
                            let selection = UTF16Selection {
                                range: s.editor.utf16(s.editor.selection()),
                                reversed: s.editor.reversed(),
                            };
                            PlatformInputHandler::compute_ime_candidate_bounds(
                                marked,
                                &selection,
                                |range| s.rectangles(range, bounds).into_iter().next(),
                            )
                        })
                        .flatten()
                });
                let ime_changed = ime_cache.update(cx, |cache, _| {
                    let changed = ime_bounds != cache.bounds && ime_bounds.is_some();
                    cache.bounds = ime_bounds;
                    changed
                });
                if !disabled {
                    window.handle_input(&focus, ElementInputHandler::new(bounds, input), cx);
                }
                if ime_changed {
                    window.invalidate_character_coordinates();
                }
            },
        )
        .w_full()
        .map(|field| {
            if self.plain {
                field.h_full()
            } else {
                field.h(px(FIELD_HEIGHT) * rows as f32)
            }
        })
    }
}
