use super::TextInput;
use gpui::{Bounds, Context, EntityInputHandler, Pixels, Point, UTF16Selection, Window};
use std::ops::Range;

impl TextInput {
    /// Discard control characters from paste and native input, preserving multiline LF.
    #[must_use]
    pub fn filter_controls(mut self) -> Self {
        self.filter_controls = true;
        self
    }
    pub(super) fn replace_input(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        mark: bool,
        selection: Option<Range<usize>>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let multiline = self.rows > 1;
        let filter = self.filter_controls;
        self.edit(window, cx, |editor| {
            if !filter {
                return editor.replace(range, text, mark, selection);
            }
            let keep = |c: &char| !c.is_control() || (multiline && *c == '\n');
            let remap = |end: usize| {
                text.encode_utf16()
                    .take(end)
                    .filter(|unit| char::from_u32(*unit as u32).as_ref().is_none_or(keep))
                    .count()
            };
            let selection = selection.map(|r| remap(r.start)..remap(r.end));
            editor.replace(
                range,
                &text.chars().filter(keep).collect::<String>(),
                mark,
                selection,
            );
        });
    }
}
impl EntityInputHandler for TextInput {
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        !self.editor.is_read_only()
    }
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        actual: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        if self.masked {
            return None;
        }
        let bytes = self.editor.bytes(range);
        *actual = Some(self.editor.utf16(bytes.clone()));
        Some(self.text()[bytes].to_owned())
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.editor.utf16(self.editor.selection()),
            reversed: self.editor.reversed(),
        })
    }
    fn set_selected_text_range(
        &mut self,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor.select(self.editor.bytes(range));
        self.selection_changed(window, cx);
    }
    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.text().encode_utf16().count())
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.editor.marked().map(|range| self.editor.utf16(range))
    }
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.unmark();
        self.changed(window, cx);
    }
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_input(range, text, false, None, window, cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        selection: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_input(range, text, true, selection, window, cx);
    }
    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        self.rectangles(range, bounds).into_iter().next()
    }
    fn selection_bounds_for_range(
        &mut self,
        range: Range<usize>,
        bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.rectangles(range, bounds)
    }
    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        self.bounds?.localize(&position)?;
        let index = self.hit(position)?;
        Some(self.editor.utf16(index..index).start)
    }
}
