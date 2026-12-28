//! Visual rows use display offsets. Hard line breaks occupy a byte, soft breaks do not.
use super::TextInput;
use gpui::{Pixels, TextRun, Window};
use std::ops::Range;

pub(super) struct Wrap {
    pub width: Pixels,
    pub size: Pixels,
    pub run: TextRun,
}

impl Wrap {
    pub fn rows(&self, text: &str, window: &Window) -> Vec<Range<usize>> {
        // Glyphs may be in paint order. The line wrapper breaks in source order.
        let mut wrapper = window
            .text_system()
            .line_wrapper(self.run.font.clone(), self.size);
        let mut rows = Vec::new();
        for line in logical_rows(text) {
            let mut start = line.start;
            let fragments = [gpui::LineFragment::text(&text[line.clone()])];
            for boundary in
                wrapper.wrap_line(&fragments, self.width, gpui::IndentAdjustment::NoIndent)
            {
                let end = line.start + boundary.ix;
                rows.push(start..end);
                start = end;
            }
            rows.push(start..line.end);
        }
        rows
    }

    fn shape(&self, text: &str, window: &Window) -> gpui::ShapedLine {
        let run = TextRun {
            len: text.len(),
            ..self.run.clone()
        };
        window
            .text_system()
            .shape_line(text.to_owned().into(), self.size, &[run], None)
    }
}

pub(super) fn logical_rows(text: &str) -> impl Iterator<Item = Range<usize>> {
    let mut offset = 0;
    text.split('\n').map(move |line| {
        let start = offset;
        offset += line.len() + 1;
        start..start + line.len()
    })
}

impl TextInput {
    /// Wrap multiline content at the editor width and navigate by visual row.
    #[must_use]
    pub fn soft_wrap(mut self) -> Self {
        self.soft_wrap = self.rows > 1;
        self
    }

    pub(super) fn visual_target(&self, key: &str, window: &Window) -> Option<usize> {
        let wrap = self.wrap.as_ref()?;
        let text = self.display_text();
        let rows = wrap.rows(&text, window);
        let cursor = self.display_offset(self.editor.cursor());
        let row = rows.partition_point(|r| r.start <= cursor) - 1;
        let current = rows[row].clone();
        let (target_row, target) = match key {
            "home" => (row, current.start),
            "end" => (row, current.end),
            "up" | "down" => {
                let Some(next_row) = (if key == "up" {
                    row.checked_sub(1)
                } else {
                    Some(row + 1)
                }) else {
                    return Some(0);
                };
                let Some(next) = rows.get(next_row) else {
                    return Some(self.text().len());
                };
                let x = wrap
                    .shape(&text[current.clone()], window)
                    .x_for_index(cursor - current.start);
                (
                    next_row,
                    next.start
                        + wrap
                            .shape(&text[next.clone()], window)
                            .closest_index_for_x(x),
                )
            }
            _ => return None,
        };
        // At a shared byte offset the caret belongs to the following row.
        let source = self.source_offset(&text, target)?;
        if rows
            .get(target_row + 1)
            .is_some_and(|next| next.start == target)
        {
            Some(self.editor.previous_grapheme(source))
        } else {
            Some(source)
        }
    }
}
