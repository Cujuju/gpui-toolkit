use super::{ShapedLine, TextInput, paint::FIELD_HEIGHT};
use cujuju_core::editing::Editor;
use gpui::{Bounds, Context, KeyDownEvent, Pixels, SharedString, Window, point, px};
use std::ops::Range;

pub(super) struct Line {
    pub start: usize,
    pub shaped: ShapedLine,
}
impl Line {
    pub fn current(&self, text: &str) -> bool {
        text.get(self.start..self.start + self.shaped.text.len()) == Some(self.shaped.text.as_ref())
    }
}

impl TextInput {
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
    /// Preserve line breaks and display a bounded number of logical lines.
    pub fn multiline(initial: &str, rows: usize, cx: &mut Context<Self>) -> Self {
        Self {
            editor: Editor::with_lines(initial, true),
            rows: rows.max(2),
            ..Self::new("", cx)
        }
    }
    pub(crate) fn selection_only(initial: &str, rows: usize, cx: &mut Context<Self>) -> Self {
        Self {
            editor: Editor::selection_only(initial),
            rows,
            ..Self::new("", cx)
        }
    }
    pub fn selection_utf16(&self) -> Range<usize> {
        self.editor.utf16(self.editor.selection())
    }
    pub fn insert(&mut self, text: &str, w: &mut Window, cx: &mut Context<Self>) {
        self.editor.replace(None, text, false, None);
        self.changed(w, cx);
    }
    pub(super) fn line_key(
        &mut self,
        event: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_composing() {
            return;
        }
        let key = event.keystroke.key.as_str();
        match key {
            "enter" => self.insert("\n", w, cx),
            "down" | "up" => {
                let pos = self.editor.cursor();
                let start = self.text()[..pos].rfind('\n').map_or(0, |i| i + 1);
                let column = self.text()[start..pos].chars().count();
                let target = if key == "down" {
                    let Some(n) = self.text()[pos..].find('\n') else {
                        return;
                    };
                    pos + n + 1
                } else {
                    if start == 0 {
                        return;
                    }
                    self.text()[..start - 1].rfind('\n').map_or(0, |i| i + 1)
                };
                let offset = self.text()[target..]
                    .chars()
                    .take_while(|c| *c != '\n')
                    .take(column)
                    .map(char::len_utf8)
                    .sum::<usize>();
                self.editor
                    .move_to(target + offset, event.keystroke.modifiers.shift);
                self.selection_changed(w, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        w.prevent_default();
    }
    pub(super) fn rectangles(
        &self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
    ) -> Vec<Bounds<Pixels>> {
        let bytes = self.editor.bytes(range);
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(row, line)| {
                let start = bytes.start.max(line.start);
                let end = bytes.end.min(line.start + line.shaped.text.len());
                if start > end || !line.current(self.text()) {
                    return None;
                }
                let y = bounds.top() + px(FIELD_HEIGHT) * row as f32;
                let x = |i| bounds.left() + line.shaped.x_for_index(i - line.start) - self.scroll;
                Some(Bounds::from_corners(
                    point(x(start), y),
                    point(x(end), y + px(FIELD_HEIGHT)),
                ))
            })
            .collect()
    }
}
