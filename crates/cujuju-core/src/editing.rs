//! Text editing. Public offsets are UTF-8 bytes unless marked UTF-16.
use std::{collections::VecDeque, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

// Limit retained snapshots for long-running search fields.
const HISTORY_LIMIT: usize = 100;

#[derive(Clone, Default, PartialEq, Eq)]
struct Snapshot {
    text: String,
    anchor: usize,
    cursor: usize,
}

#[derive(Default)]
pub struct Editor {
    multiline: bool,
    read_only: bool,
    current: Snapshot,
    marked: Option<Range<usize>>,
    before_composition: Option<Snapshot>,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
}

fn normalize(text: &str, multiline: bool) -> String {
    let line = if multiline { "\n" } else { " " };
    text.replace("\r\n", line).replace(['\r', '\n'], line)
}

fn byte_offset(text: &str, utf16: usize) -> usize {
    let mut remaining = utf16;
    for (i, ch) in text.char_indices() {
        if remaining == 0 {
            return i;
        }
        remaining = remaining.saturating_sub(ch.len_utf16());
    }
    text.len()
}

impl Editor {
    pub fn new(text: &str) -> Self {
        Self::with_lines(text, false)
    }
    pub fn with_lines(text: &str, multiline: bool) -> Self {
        let text = normalize(text, multiline);
        let end = text.len();
        Self {
            multiline,
            current: Snapshot {
                text,
                cursor: end,
                anchor: end,
            },
            ..Self::default()
        }
    }
    pub fn selection_only(text: &str) -> Self {
        Self {
            read_only: true,
            ..Self::with_lines(text, true)
        }
    }
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }
    pub fn text(&self) -> &str {
        &self.current.text
    }
    pub fn cursor(&self) -> usize {
        self.current.cursor
    }
    pub fn reversed(&self) -> bool {
        self.cursor() < self.current.anchor
    }
    pub fn selection(&self) -> Range<usize> {
        let (a, b) = (self.current.anchor, self.cursor());
        a.min(b)..a.max(b)
    }
    pub fn marked(&self) -> Option<Range<usize>> {
        self.marked.clone()
    }
    pub fn unmark(&mut self) {
        self.marked = None;
        if let Some(before) = self.before_composition.take() {
            self.record(before);
        }
    }

    fn record(&mut self, before: Snapshot) {
        if before.text == self.current.text {
            return;
        }
        if self.undo.len() == HISTORY_LIMIT {
            self.undo.pop_front();
        }
        self.undo.push_back(before);
        self.redo.clear();
    }
    pub fn bytes(&self, range: Range<usize>) -> Range<usize> {
        let start = byte_offset(self.text(), range.start);
        start..byte_offset(self.text(), range.end).max(start)
    }
    pub fn utf16(&self, range: Range<usize>) -> Range<usize> {
        let index = |i| {
            self.text()[..self.text().floor_char_boundary(i)]
                .encode_utf16()
                .count()
        };
        index(range.start)..index(range.end)
    }
    pub fn select(&mut self, range: Range<usize>) {
        self.current.anchor = self.text().floor_char_boundary(range.start);
        self.current.cursor = self.text().floor_char_boundary(range.end);
    }
    pub fn move_to(&mut self, offset: usize, extend: bool) {
        self.unmark();
        let offset = self.text().floor_char_boundary(offset);
        self.current.cursor = offset;
        if !extend {
            self.current.anchor = offset;
        }
    }
    /// Byte offset of the grapheme immediately before a caret or visual row boundary.
    pub fn previous_grapheme(&self, offset: usize) -> usize {
        self.text()
            .grapheme_indices(true)
            .rev()
            .find(|(i, _)| *i < offset)
            .map_or(0, |(i, _)| i)
    }
    pub fn step(&mut self, right: bool, extend: bool) {
        let range = self.selection();
        let cursor = self.cursor();
        let offset = if !extend && !range.is_empty() {
            if right { range.end } else { range.start }
        } else if right {
            self.text()
                .grapheme_indices(true)
                .find(|(i, _)| *i > cursor)
                .map_or(self.text().len(), |(i, _)| i)
        } else {
            self.previous_grapheme(cursor)
        };
        self.move_to(offset, extend);
    }

    pub fn select_word(&mut self, offset: usize) {
        if let Some((i, word)) = self
            .text()
            .split_word_bound_indices()
            .find(|(i, word)| i + word.len() > offset)
        {
            self.select(i..i + word.len());
        }
    }

    pub fn delete(&mut self, forward: bool) {
        let (anchor, cursor) = (self.current.anchor, self.current.cursor);
        if self.selection().is_empty() {
            self.step(forward, true);
        }
        let range = self.selection();
        self.select(anchor..cursor);
        if !range.is_empty() {
            self.replace(Some(self.utf16(range)), "", false, None);
        }
    }

    /// The IME's selection is relative to its inserted text. All updates through commit share one undo snapshot.
    pub fn replace(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        composing: bool,
        selection_utf16: Option<Range<usize>>,
    ) {
        if self.read_only {
            return;
        }
        let range = range_utf16
            .map(|r| self.bytes(r))
            .or_else(|| self.marked())
            .unwrap_or_else(|| self.selection());
        let text = normalize(text, self.multiline);
        let before = self
            .before_composition
            .take()
            .unwrap_or_else(|| self.current.clone());
        let start = range.start;
        let end = start + text.len();
        self.current.text.replace_range(range, &text);
        self.marked = (composing && !text.is_empty()).then_some(start..end);
        let selection = selection_utf16
            .map(|r| start + byte_offset(&text, r.start)..start + byte_offset(&text, r.end))
            .unwrap_or(end..end);
        self.select(selection);
        if self.marked.is_some() {
            self.before_composition = Some(before);
        } else {
            self.record(before);
        }
    }

    pub fn undo(&mut self) {
        self.unmark();
        if let Some(previous) = self.undo.pop_back() {
            self.redo
                .push(std::mem::replace(&mut self.current, previous));
        }
    }

    pub fn redo(&mut self) {
        self.unmark();
        if let Some(next) = self.redo.pop() {
            self.undo
                .push_back(std::mem::replace(&mut self.current, next));
        }
    }
}
