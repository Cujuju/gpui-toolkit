//! The editor and IME use original text offsets. Only the display string reaches the shaper.
use super::TextInput;
use gpui::{Context, Window};
use std::{borrow::Cow, ops::Range};

const MASK: char = '•';

fn glyph(ch: char) -> char {
    if ch == '\n' { ch } else { MASK }
}

impl TextInput {
    /// Hide the value from the renderer, accessibility value, clipboard and native text queries.
    /// The host can still read the original through `text()`.
    #[must_use]
    pub fn masked(mut self, masked: bool) -> Self {
        self.masked = masked;
        self.lines.clear();
        self
    }

    /// Reveal or hide the current value without resetting the selection or undo history.
    pub fn set_masked(&mut self, masked: bool, window: &Window, cx: &mut Context<Self>) {
        if self.masked != masked {
            self.masked = masked;
            self.lines.clear();
            self.changed(window, cx);
        }
    }

    pub(super) fn display_text(&self) -> Cow<'_, str> {
        if self.masked {
            Cow::Owned(self.text().chars().map(glyph).collect())
        } else {
            Cow::Borrowed(self.text())
        }
    }

    pub(super) fn display_offset(&self, offset: usize) -> usize {
        if !self.masked {
            return offset;
        }
        self.text()[..offset]
            .chars()
            .map(|c| glyph(c).len_utf8())
            .sum()
    }

    pub(super) fn display_range(&self, range: Range<usize>) -> Range<usize> {
        self.display_offset(range.start)..self.display_offset(range.end)
    }

    pub(super) fn source_offset(&self, display: &str, offset: usize) -> Option<usize> {
        if !self.masked {
            return Some(offset);
        }
        let count = display.get(..offset)?.chars().count();
        Some(
            self.text()
                .char_indices()
                .nth(count)
                .map_or(self.text().len(), |(i, _)| i),
        )
    }
}
