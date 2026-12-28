//! Focusable text input with native clipboard, selection and composition.
mod display;
#[cfg(test)]
mod embed_tests;
mod ime;
mod lines;
mod paint;
#[cfg(test)]
mod tests;
mod wrap;
use crate::{a11y::A11yDisabledExt, hooks::FocusScrollExt, theme::theme};
use cujuju_core::editing::Editor;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, FocusHandle, Focusable, KeyBinding,
    MouseButton, MouseDownEvent, Pixels, Point, Role, ShapedLine, SharedString, Window, actions,
    div, prelude::*, relative,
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

/// Use with GPUI's KeyBinding to add host shortcuts for these fields.
pub const INPUT_CONTEXT: &str = "CujujuInput";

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

/// Unset colors follow the window accent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextInputStyle {
    /// Paint the caret over glyphs and placeholder text. Selection stays behind text.
    pub caret_on_top: bool,
    pub caret_width: Pixels,
    pub caret_color: Option<gpui::Rgba>,
    pub selection_color: Option<gpui::Rgba>,
    /// Plain multiline fields only. Single lines fill their host.
    pub row_height: Pixels,
}
impl Default for TextInputStyle {
    fn default() -> Self {
        Self {
            caret_on_top: false,
            caret_width: gpui::px(1.5),
            caret_color: None,
            selection_color: None,
            row_height: gpui::px(paint::FIELD_HEIGHT),
        }
    }
}

pub struct TextInput {
    style: TextInputStyle,
    focus: FocusHandle,
    editor: Editor,
    rows: usize,
    lines: Vec<lines::Line>,
    bounds: Option<Bounds<Pixels>>,
    scroll: Pixels,
    selecting: bool,
    masked: bool,
    submit_on_enter: bool,
    soft_wrap: bool,
    wrap: Option<wrap::Wrap>,
    filter_controls: bool,
    plain: bool,
    disabled: bool,
    tab_stop: bool,
    placeholder: SharedString,
    label: Option<SharedString>,
}

impl TextInput {
    pub fn new(initial: impl Into<String>, cx: &mut Context<Self>) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            editor: Editor::new(&initial.into()),
            rows: 1,
            lines: vec![],
            bounds: None,
            scroll: Pixels::default(),
            selecting: false,
            masked: false,
            submit_on_enter: false,
            soft_wrap: false,
            wrap: None,
            filter_controls: false,
            plain: false,
            style: TextInputStyle::default(),
            disabled: false,
            tab_stop: true,
            placeholder: SharedString::default(),
            label: None,
        }
    }

    /// Leaves the frame to the host. The text fills the host's height and takes its alignment.
    #[must_use]
    pub fn plain(mut self) -> Self {
        self.plain = true;
        self
    }

    #[must_use]
    pub fn with_style(mut self, style: TextInputStyle) -> Self {
        self.style = Self::normalize_style(style);
        self
    }

    /// Let the host handle Enter in multiline fields. Shift-Enter still inserts a newline.
    #[must_use]
    pub fn submit_on_enter(mut self) -> Self {
        self.submit_on_enter = true;
        self
    }

    /// Apply theme changes without resetting the editor or its selection.
    pub fn set_style(&mut self, style: TextInputStyle, cx: &mut Context<Self>) {
        let style = Self::normalize_style(style);
        if self.style != style {
            self.style = style;
            cx.notify();
        }
    }

    fn normalize_style(mut style: TextInputStyle) -> TextInputStyle {
        let defaults = TextInputStyle::default();
        if !f32::from(style.row_height).is_finite() || style.row_height <= gpui::px(0.) {
            style.row_height = defaults.row_height;
        }
        if !f32::from(style.caret_width).is_finite() || style.caret_width <= gpui::px(0.) {
            style.caret_width = defaults.caret_width;
        }
        style
    }

    /// Set the traversal position, including where Tab continues after direct focus.
    #[must_use]
    pub fn tab_index(mut self, index: isize) -> Self {
        self.focus = self.focus.tab_index(index);
        self
    }

    /// Keep direct focus and editing available when skipping this field during Tab traversal.
    #[must_use]
    pub fn tab_stop(mut self, enabled: bool) -> Self {
        self.tab_stop = enabled;
        self
    }

    /// Shown while the input is empty.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<SharedString>) -> Self {
        self.placeholder = text.into();
        self
    }

    /// Blocks edits by the user and leaves the tab order. The text stays, and so does focus, so
    /// enabling the input again resumes where the user was.
    pub fn set_disabled(&mut self, disabled: bool, window: &Window, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            self.selecting = false;
            self.editor.unmark();
            self.changed(window, cx);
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
    fn edit(&mut self, window: &Window, cx: &mut Context<Self>, edit: impl FnOnce(&mut Editor)) {
        if !self.disabled {
            edit(&mut self.editor);
            self.changed(window, cx);
        }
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
        if !self.masked && !range.is_empty() {
            cx.write_clipboard(
                gpui::ClipboardKind::Standard,
                ClipboardItem::new_string(self.text()[range].to_owned()),
            );
        }
    }
    fn hit(&self, position: Point<Pixels>) -> Option<usize> {
        let bounds = self.bounds?;
        let row = ((position.y - bounds.top()) / self.row_height(bounds)).floor() as usize;
        let line = self.lines.get(row).or_else(|| self.lines.last())?;
        let display = self.display_text();
        if !line.current(&display) {
            return None;
        }
        self.source_offset(
            &display,
            line.start
                + line
                    .shaped
                    .closest_index_for_x(position.x - bounds.left() + self.scroll),
        )
    }
    /// Forward a left press in host padding to the nearest text position.
    pub fn press_padding(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .bounds
            .is_some_and(|bounds| !bounds.contains(&event.position))
        {
            self.press(event, window, cx);
            window.prevent_default();
        }
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.disabled {
            window.prevent_default();
            return;
        }
        window.focus(&self.focus, cx);
        if !self.editor.is_read_only() {
            window.request_virtual_keyboard();
        }
        self.selecting = true;
        if let Some(i) = self.hit(event.position) {
            self.editor.move_to(i, event.modifiers.shift);
            match event.click_count {
                2 if !self.masked => self.editor.select_word(i),
                2.. => self.editor.select(0..self.text().len()),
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme(window, cx);
        div()
            .id(("input", cx.entity_id()))
            .track_focus(&self.focus.clone().tab_stop(self.tab_stop && !self.disabled))
            .key_context(INPUT_CONTEXT)
            .role(if self.masked {
                Role::PasswordInput
            } else if self.rows > 1 {
                Role::MultilineTextInput
            } else {
                Role::TextInput
            })
            .report_disabled(self.disabled)
            .when_some(self.label.clone(), |field, label| field.aria_label(label))
            .when(self.rows > 1, |field| {
                field.on_key_down(cx.listener(Self::line_key))
            })
            .when(!self.masked, |d| d.aria_value(self.text().to_owned()))
            .when(!self.placeholder.is_empty(), |s| {
                s.aria_placeholder(self.placeholder.clone())
            })
            .cursor(if self.disabled {
                CursorStyle::OperationNotAllowed
            } else {
                CursorStyle::IBeam
            })
            .w_full()
            .min_w_0()
            .map(|s| {
                if self.plain {
                    return s.h_full();
                }
                s.px_2()
                    .py_1()
                    .rounded_md()
                    .bg(palette.bg)
                    .border_1()
                    .border_color(palette.border)
                    .focus(move |s| s.border_color(palette.accent))
                    .text_color(palette.text)
            })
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
                if !s.masked && !s.disabled && !s.editor.selection().is_empty() {
                    s.copy(c);
                    s.edit(w, c, |editor| editor.delete(false));
                }
            }))
            .on_action(cx.listener(|s, _: &Paste, w, c| {
                if let Some(text) = c
                    .read_clipboard(gpui::ClipboardKind::Standard)
                    .and_then(|item| item.text())
                {
                    s.replace_input(None, &text, false, None, w, c);
                }
            }))
            .on_action(cx.listener(|s, _: &Backspace, w, c| {
                s.edit(w, c, |editor| editor.delete(false));
            }))
            .on_action(cx.listener(|s, _: &Delete, w, c| {
                s.edit(w, c, |editor| editor.delete(true));
            }))
            .on_action(cx.listener(|s, _: &Undo, w, c| {
                s.edit(w, c, |editor| editor.undo());
            }))
            .on_action(cx.listener(|s, _: &Redo, w, c| {
                s.edit(w, c, |editor| editor.redo());
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .child(
                div()
                    .overflow_hidden()
                    .when(self.plain, |s| s.h(relative(1.)))
                    .child(self.field(window, cx)),
            )
            .reveal_on_focus()
    }
}

impl TextInput {
    fn step(&mut self, right: bool, extend: bool, window: &Window, cx: &mut Context<Self>) {
        self.editor.step(right, extend);
        self.selection_changed(window, cx);
    }
    fn edge(&mut self, end: bool, extend: bool, window: &Window, cx: &mut Context<Self>) {
        let cursor = self.editor.cursor();
        let offset =
            if let Some(target) = self.visual_target(if end { "end" } else { "home" }, window) {
                target
            } else if end {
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
