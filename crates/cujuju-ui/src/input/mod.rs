//! Focusable text input with native clipboard, selection and composition.
mod ime;
mod lines;
mod paint;
use crate::theme::theme;
use cujuju_core::editing::Editor;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, FocusHandle, Focusable, KeyBinding,
    MouseButton, MouseDownEvent, Pixels, Point, Role, ShapedLine, Window, actions, div, prelude::*,
};

actions!(
    cujuju_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        ExtendLeft,
        ExtendRight,
        Home,
        End,
        ExtendHome,
        ExtendEnd,
        SelectAll,
        Copy,
        Cut,
        Paste,
        Undo,
        Redo
    ]
);

const INPUT_CONTEXT: &str = "CujujuInput";

/// Register once in the host application's startup callback.
pub fn bind_input_keys(cx: &mut App) {
    let context = Some(INPUT_CONTEXT);
    let primary = |mac, other| {
        if cfg!(target_os = "macos") {
            mac
        } else {
            other
        }
    };
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("shift-left", ExtendLeft, context),
        KeyBinding::new("shift-right", ExtendRight, context),
        KeyBinding::new("home", Home, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new("shift-home", ExtendHome, context),
        KeyBinding::new("shift-end", ExtendEnd, context),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-left", Home, context),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-right", End, context),
        KeyBinding::new(primary("cmd-a", "ctrl-a"), SelectAll, context),
        KeyBinding::new(primary("cmd-c", "ctrl-c"), Copy, context),
        KeyBinding::new(primary("cmd-x", "ctrl-x"), Cut, context),
        KeyBinding::new(primary("cmd-v", "ctrl-v"), Paste, context),
        KeyBinding::new(primary("cmd-z", "ctrl-z"), Undo, context),
        KeyBinding::new(primary("cmd-shift-z", "ctrl-shift-z"), Redo, context),
        #[cfg(not(target_os = "macos"))]
        KeyBinding::new("ctrl-y", Redo, context),
    ]);
}

pub struct TextInput {
    focus: FocusHandle,
    editor: Editor,
    rows: usize,
    lines: Vec<lines::Line>,
    label: Option<gpui::SharedString>,
    bounds: Option<Bounds<Pixels>>,
    scroll: Pixels,
    selecting: bool,
}

impl TextInput {
    pub fn new(initial: impl Into<String>, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            editor: Editor::new(&initial.into()),
            rows: 1,
            lines: vec![],
            label: None,
            bounds: None,
            scroll: Pixels::default(),
            selecting: false,
        }
    }
    pub fn text(&self) -> &str {
        self.editor.text()
    }

    pub fn is_composing(&self) -> bool {
        self.editor.marked().is_some()
    }

    pub fn set_text(
        &mut self,
        value: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.editor = Editor::with_lines(&value.into(), self.rows > 1);
        self.changed(window, cx);
    }

    pub fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.unmark();
        self.editor.select(0..self.text().len());
        self.selection_changed(window, cx);
    }
    fn changed(&self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }
    fn selection_changed(&self, window: &Window, cx: &mut Context<Self>) {
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }
    fn copy(&self, cx: &mut App) {
        let range = self.editor.selection();
        if !range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.text()[range].to_owned()));
        }
    }
    fn hit(&self, position: Point<Pixels>) -> Option<usize> {
        let bounds = self.bounds?;
        let row = ((position.y - bounds.top()) / gpui::px(paint::FIELD_HEIGHT)).floor() as usize;
        let line = self.lines.get(row).or_else(|| self.lines.last())?;
        if !line.current(self.text()) {
            return None;
        }
        Some(
            line.start
                + line
                    .shaped
                    .closest_index_for_x(position.x - bounds.left() + self.scroll),
        )
    }
    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if !self.editor.is_read_only() {
            window.request_virtual_keyboard();
        }
        self.selecting = true;
        if let Some(i) = self.hit(event.position) {
            self.editor.move_to(i, event.modifiers.shift);
            match event.click_count {
                2 => self.editor.select_word(i),
                3.. => self.editor.select(0..self.text().len()),
                _ => {}
            }
            self.selection_changed(window, cx);
        }
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme(cx);
        div()
            .id(("input", cx.entity_id()))
            .track_focus(&self.focus)
            .key_context(INPUT_CONTEXT)
            .role(Role::TextInput)
            .when_some(self.label.clone(), |field, label| field.aria_label(label))
            .when(self.rows > 1, |field| {
                field.on_key_down(cx.listener(Self::line_key))
            })
            .aria_value(self.text().to_owned())
            .cursor(CursorStyle::IBeam)
            .w_full()
            .min_w_0()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(palette.bg)
            .border_1()
            .border_color(palette.border)
            .focus(move |s| s.border_color(palette.accent))
            .text_color(palette.text)
            .on_action(cx.listener(|s, _: &Left, w, c| s.step(false, false, w, c)))
            .on_action(cx.listener(|s, _: &Right, w, c| s.step(true, false, w, c)))
            .on_action(cx.listener(|s, _: &ExtendLeft, w, c| s.step(false, true, w, c)))
            .on_action(cx.listener(|s, _: &ExtendRight, w, c| s.step(true, true, w, c)))
            .on_action(cx.listener(|s, _: &Home, w, c| s.edge(false, false, w, c)))
            .on_action(cx.listener(|s, _: &End, w, c| s.edge(true, false, w, c)))
            .on_action(cx.listener(|s, _: &ExtendHome, w, c| s.edge(false, true, w, c)))
            .on_action(cx.listener(|s, _: &ExtendEnd, w, c| s.edge(true, true, w, c)))
            .on_action(cx.listener(|s, _: &SelectAll, w, c| s.select_all(w, c)))
            .on_action(cx.listener(|s, _: &Copy, _, c| s.copy(c)))
            .on_action(cx.listener(|s, _: &Cut, w, c| {
                if !s.editor.selection().is_empty() {
                    s.copy(c);
                    s.editor.delete(false);
                    s.changed(w, c);
                }
            }))
            .on_action(cx.listener(|s, _: &Paste, w, c| {
                if let Some(text) = c.read_from_clipboard().and_then(|item| item.text()) {
                    s.editor.replace(None, &text, false, None);
                    s.changed(w, c);
                }
            }))
            .on_action(cx.listener(|s, _: &Backspace, w, c| {
                s.editor.delete(false);
                s.changed(w, c);
            }))
            .on_action(cx.listener(|s, _: &Delete, w, c| {
                s.editor.delete(true);
                s.changed(w, c);
            }))
            .on_action(cx.listener(|s, _: &Undo, w, c| {
                s.editor.undo();
                s.changed(w, c);
            }))
            .on_action(cx.listener(|s, _: &Redo, w, c| {
                s.editor.redo();
                s.changed(w, c);
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .child(div().overflow_hidden().child(self.field(cx)))
    }
}

impl TextInput {
    fn step(&mut self, right: bool, extend: bool, window: &Window, cx: &mut Context<Self>) {
        self.editor.step(right, extend);
        self.selection_changed(window, cx);
    }
    fn edge(&mut self, end: bool, extend: bool, window: &Window, cx: &mut Context<Self>) {
        let cursor = self.editor.cursor();
        let offset = if end {
            cursor
                + self.text()[cursor..]
                    .find('\n')
                    .unwrap_or(self.text().len() - cursor)
        } else {
            self.text()[..cursor].rfind('\n').map_or(0, |i| i + 1)
        };
        self.editor.move_to(offset, extend);
        self.selection_changed(window, cx);
    }
}

#[cfg(test)]
mod tests;
