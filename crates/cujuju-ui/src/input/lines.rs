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
    #[must_use]
    pub fn aria_label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }
    /// Follows a name that changes while the field is shown. Safe to call on every render.
    pub fn set_aria_label(&mut self, label: SharedString, cx: &mut Context<Self>) {
        if self.label.as_ref() != Some(&label) {
            self.label = Some(label);
            cx.notify();
        }
    }
    /// Follows a placeholder that changes, like `set_aria_label`.
    pub fn set_placeholder(&mut self, text: SharedString, cx: &mut Context<Self>) {
        if self.placeholder != text {
            self.placeholder = text;
            cx.notify();
        }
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
        let modifiers = event.keystroke.modifiers;
        match key {
            "enter"
                if !self.disabled
                    && !modifiers.platform
                    && !modifiers.control
                    && (!self.submit_on_enter || modifiers.shift) =>
            {
                self.insert("\n", w, cx)
            }
            "down" | "up" if let Some(target) = self.visual_target(key, w) => {
                self.editor.move_to(target, modifiers.shift);
                self.selection_changed(w, cx);
            }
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
    /// A single line fills the field, which a plain input takes from its host.
    pub(super) fn row_height(&self, bounds: Bounds<Pixels>) -> Pixels {
        if self.rows > 1 && self.plain {
            self.style.row_height
        } else if self.rows > 1 {
            px(FIELD_HEIGHT)
        } else {
            bounds.size.height
        }
    }
    pub(super) fn rectangles(
        &self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
    ) -> Vec<Bounds<Pixels>> {
        let bytes = self.display_range(self.editor.bytes(range));
        let display = self.display_text();
        let row_height = self.row_height(bounds);
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(row, line)| {
                let start = bytes.start.max(line.start);
                let end = bytes.end.min(line.start + line.shaped.text.len());
                if start > end
                    || !line.current(&display)
                    || (self.soft_wrap
                        && start == end
                        && (!bytes.is_empty()
                            || self
                                .lines
                                .get(row + 1)
                                .is_some_and(|next| next.start == start)))
                {
                    return None;
                }
                let y = bounds.top() + row_height * row as f32;
                let x = |i| bounds.left() + line.shaped.x_for_index(i - line.start) - self.scroll;
                Some(Bounds::from_corners(
                    point(x(start), y),
                    point(x(end), y + row_height),
                ))
            })
            .collect()
    }
}
