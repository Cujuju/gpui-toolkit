//! The inline name field that editable rows and lists share.

use super::{
    panel_focus::PanelFocus,
    presence::Presence,
    support::{Action, focus_ring},
};
use crate::{
    input::TextInput,
    layer::{is_shown_since, last_shown, replace_part},
    theme::theme,
};
use cujuju_core::edit::{CommitSource, EditCommit, EditSession};
use gpui::{
    App, Context, Div, Entity, FocusHandle, Focusable, SharedString, Stateful, Subscription, Task,
    Window, div, prelude::*,
};
use std::rc::Rc;

const FIELD_TINT: f32 = 0.08;

/// Saves a name. Resolve to false to keep the editor open with the typed text.
pub(super) type OnSave = Rc<dyn Fn(&str, &mut Window, &mut App) -> Task<bool>>;

struct Field {
    input: Entity<TextInput>,
    _focus: [Subscription; 2],
}

struct Panel {
    focus: PanelFocus,
    /// Of the control that the panel belongs to.
    presence: Presence,
}

pub(super) struct NameEdit {
    session: EditSession,
    field: Option<Field>,
    original: SharedString,
    /// Whether the field had focus, so that removing it counts as leaving it.
    focused: bool,
    busy: bool,
    on_save: Option<OnSave>,
    on_close: Option<Action>,
    /// Takes the focus when the edit ends in the field.
    home: FocusHandle,
    /// The panel around the field. It takes focus that nothing else has.
    panel: Option<Panel>,
    /// False while that panel is closed.
    shown: bool,
    /// The place of the field, which can be out of view while it is still rendered.
    row: Option<Presence>,
    _release: Subscription,
}

impl NameEdit {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            session: EditSession::default(),
            field: None,
            original: SharedString::default(),
            focused: false,
            busy: false,
            on_save: None,
            on_close: None,
            home: cx.focus_handle(),
            panel: None,
            shown: true,
            row: None,
            _release: cx.on_release_in(window, Self::save_on_removal),
        }
    }

    /// An edit inside a panel that may close and open again.
    pub fn in_panel(
        focus: PanelFocus,
        presence: Presence,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            panel: Some(Panel { focus, presence }),
            ..Self::new(window, cx)
        }
    }

    /// Whether the field has focus, also before it was drawn.
    pub fn has_focus(&self, window: &Window, cx: &App) -> bool {
        self.field_focused(window, cx)
    }

    /// Whether there is an edit that a closed panel has to keep.
    pub fn is_open(&self) -> bool {
        self.session.is_open()
    }

    /// Ties the edit to the row that shows it. `home` takes the focus when the edit ends there.
    pub fn set_row(&mut self, row: Presence, home: Option<FocusHandle>) {
        self.row = Some(row);
        self.home = home.unwrap_or_else(|| self.home.clone());
    }

    /// Whether the field can be seen, and so may take the focus.
    pub fn is_shown(&self) -> bool {
        let panel = self.panel.as_ref().map(|panel| &panel.presence);
        let mut around = self.row.iter().chain(panel);
        self.shown && around.all(Presence::is_shown)
    }

    pub fn set_shown(&mut self) {
        self.shown = true;
    }

    /// Call it when the panel closed. That leaves the field, and leaving it saves.
    pub fn leave(state: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let left = state.update(cx, |this, cx| {
            this.shown = false;
            if this.field_focused(window, cx) {
                window.blur(cx);
            }
            std::mem::take(&mut this.focused)
        });
        if left {
            Self::commit(state, CommitSource::Blur, window, cx);
        }
    }

    pub fn home(&self) -> &FocusHandle {
        &self.home
    }

    /// Takes the latest configuration. Call it on every render. `original` is the name as the
    /// owner has it now, which decides whether the text is a change.
    pub fn sync(
        state: &Entity<Self>,
        original: SharedString,
        busy: bool,
        on_save: Option<OnSave>,
        on_close: Option<Action>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let freed = state.update(cx, |this, _| {
            (this.on_save, this.on_close) = (on_save, on_close);
            this.original = original;
            std::mem::replace(&mut this.busy, busy) && !busy
        });
        if freed {
            let state = state.clone();
            window.defer(cx, move |window, cx| {
                let resumes = state.update(cx, |this, cx| {
                    let focused = this.field_focused(window, cx);
                    this.session.resume(focused)
                });
                if resumes {
                    Self::commit(&state, CommitSource::Blur, window, cx);
                }
            });
        }
    }

    /// Follows the owner's request to edit. Only a change to true opens the field. A request made
    /// while busy or hidden waits.
    pub fn follow_request(
        state: &Entity<Self>,
        requested: bool,
        original: SharedString,
        window: &mut Window,
        cx: &mut App,
    ) {
        let state = state.clone();
        window.defer(cx, move |window, cx| {
            let opens = state.update(cx, |this, _| {
                let blocked = this.busy || !this.is_shown();
                this.on_save.is_some() && this.session.follow_request(requested, blocked)
            });
            if opens {
                Self::show(&state, original, window, cx);
            }
        });
    }

    pub fn open(state: &Entity<Self>, original: SharedString, window: &mut Window, cx: &mut App) {
        let opens = state.update(cx, |this, _| {
            this.on_save.is_some() && this.session.open(this.busy)
        });
        if opens {
            Self::show(state, original, window, cx);
        }
    }

    fn show(state: &Entity<Self>, original: SharedString, window: &mut Window, cx: &mut App) {
        let input = cx.new(|cx| TextInput::new(original.to_string(), cx).plain());
        input.update(cx, |input, cx| input.select_all(window, cx));
        let focus = input.focus_handle(cx);
        window.focus(&focus, cx);
        state.update(cx, |this, cx| {
            // Focus events arrive while drawing, so the change waits until that is over.
            let blur = cx.on_blur(&focus, window, |_, window, cx| {
                cx.defer_in(window, |this, window, cx| {
                    // Another window taking over is not the end of the edit.
                    if !window.is_window_active() || this.field_focused(window, cx) {
                        return;
                    }
                    if !std::mem::take(&mut this.focused) {
                        return;
                    }
                    let state = cx.entity();
                    window.defer(cx, move |window, cx| {
                        Self::commit(&state, CommitSource::Blur, window, cx);
                    });
                });
            });
            let refocus = cx.on_focus(&focus, window, |this, _, _| this.focused = true);
            this.field = Some(Field {
                input,
                _focus: [blur, refocus],
            });
            (this.original, this.focused) = (original, true);
            cx.notify();
        });
    }

    fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.field
            .as_ref()
            .is_some_and(|field| field.input.focus_handle(cx).is_focused(window))
    }

    /// Whether the focus is on text that can be neither seen nor saved any more.
    fn is_withdrawn(&self, window: &Window, cx: &App) -> bool {
        self.on_save.is_none() && !self.is_shown() && self.field_focused(window, cx)
    }

    /// Whether the edit may ask for the focus without taking it from anything. `since` is
    /// when the save started.
    fn lacks_focus(&self, since: usize, window: &Window, cx: &App) -> bool {
        let focused = window.focused(cx);
        self.is_shown()
            && match &self.panel {
                // It waits until the panel is on top.
                Some(panel) => focused.is_none_or(|focus| focus == panel.focus.panel(cx)),
                // A list opened since then takes the keys while nothing has focus.
                None => focused.is_none() && !is_shown_since(since, window, cx),
            }
    }

    /// Gives a part of the row the focus that something else dropped. `since` is when
    /// that started.
    pub fn reclaim(
        state: &Entity<Self>,
        part: &FocusHandle,
        since: usize,
        window: &mut Window,
        cx: &mut App,
    ) {
        let this = state.read(cx);
        // A panel waits for a part that is gone.
        let can_focus = this.panel.is_some() || part.is_rendered(window);
        let dropped = window.focused(cx).is_none();
        if dropped && can_focus && this.lacks_focus(since, window, cx) {
            Self::take_focus(state, part, window, cx);
        }
    }

    fn take_focus(state: &Entity<Self>, part: &FocusHandle, window: &mut Window, cx: &mut App) {
        let panel = state.read(cx).panel.as_ref();
        match panel.map(|panel| panel.focus.clone()) {
            Some(panel) => panel.give(part, window, cx),
            None => window.focus(part, cx),
        }
    }

    fn commit(state: &Entity<Self>, source: CommitSource, window: &mut Window, cx: &mut App) {
        let (outcome, on_save, input) = state.update(cx, |this, cx| {
            let input = this.field.as_ref().map(|field| field.input.clone());
            let text = input.as_ref().map_or("", |input| input.read(cx).text());
            // The owner withdrew saving, so there is nothing left to edit.
            let text = if this.on_save.is_some() { text } else { "" };
            let outcome = this.session.commit(text, &this.original, source, this.busy);
            cx.notify();
            (outcome, this.on_save.clone(), input)
        });
        match (outcome, on_save, input) {
            (EditCommit::Closed, ..) => Self::ended(state, None, window, cx),
            (EditCommit::Save(name), Some(on_save), Some(input)) => {
                input.update(cx, |input, cx| input.set_disabled(true, window, cx));
                let since = last_shown(cx);
                let save = on_save(&name, window, cx);
                let (state, on_close) = (state.downgrade(), state.read(cx).on_close.clone());
                window
                    .spawn(cx, async move |cx| {
                        let saved = save.await;
                        cx.update(|window, cx| match state.upgrade() {
                            Some(state) => {
                                input.update(cx, |input, cx| input.set_disabled(false, window, cx));
                                state.update(cx, |this, cx| {
                                    this.session.finish(saved);
                                    cx.notify();
                                });
                                let keyboard = (source == CommitSource::Keyboard).then_some(since);
                                if saved {
                                    Self::ended(&state, keyboard, window, cx);
                                } else if state.read(cx).is_withdrawn(window, cx) {
                                    Self::cancel(&state, window, cx);
                                } else if let Some(since) = keyboard
                                    && state.read(cx).lacks_focus(since, window, cx)
                                {
                                    // The user can correct the name, unless they went on.
                                    let field = input.focus_handle(cx);
                                    Self::take_focus(&state, &field, window, cx);
                                    state.update(cx, |this, cx| {
                                        this.focused = this.field_focused(window, cx);
                                    });
                                }
                            }
                            // The row was removed while saving.
                            None => {
                                if let Some(on_close) = on_close.filter(|_| saved) {
                                    on_close(window, cx);
                                }
                            }
                        })
                        .ok();
                    })
                    .detach();
            }
            _ => {}
        }
    }

    /// Abandons the edit. Returns whether there was one to abandon.
    fn cancel(state: &Entity<Self>, window: &mut Window, cx: &mut App) -> bool {
        let canceled = state.update(cx, |this, cx| {
            cx.notify();
            this.session.cancel()
        });
        if canceled {
            Self::ended(state, None, window, cx);
        }
        canceled
    }

    /// Hands focus on, but never takes it from where the user moved it. `keyboard` is set after a
    /// save the user confirmed there, which keeps the keyboard even if nothing has focus. It holds
    /// when that save started.
    fn ended(state: &Entity<Self>, keyboard: Option<usize>, window: &mut Window, cx: &mut App) {
        let this = state.read(cx);
        let dropped = keyboard.is_some_and(|since| this.lacks_focus(since, window, cx));
        let home = this.home.clone();
        let (kept, on_close) = state.update(cx, |this, cx| {
            let focused = this.field_focused(window, cx);
            if focused && !this.is_shown() {
                window.blur(cx);
            }
            if let Some(field) = this.field.take() {
                // A newer surface would return focus to the field.
                let field = field.input.focus_handle(cx);
                replace_part(&field, &this.home, window, cx);
                if let Some(panel) = &this.panel {
                    panel.focus.replace(&field, &this.home);
                }
            }
            this.focused = false;
            (focused && this.is_shown(), this.on_close.clone())
        });
        if kept {
            window.focus(&home, cx);
        } else if dropped {
            Self::take_focus(state, &home, window, cx);
        }
        if let Some(on_close) = on_close {
            on_close(window, cx);
        }
    }

    /// Removing a field that has focus leaves it, and leaving it saves.
    fn save_on_removal(&mut self, window: &mut Window, cx: &mut App) {
        let Some(field) = self.field.take().filter(|_| self.focused) else {
            return;
        };
        let text = field.input.read(cx).text().to_owned();
        let outcome = self
            .session
            .commit(&text, &self.original, CommitSource::Blur, self.busy);
        let on_close = self.on_close.clone();
        let save = match (outcome, &self.on_save) {
            (EditCommit::Save(name), Some(on_save)) => on_save(&name, window, cx),
            (EditCommit::Closed, _) => Task::ready(true),
            _ => return,
        };
        window
            .spawn(cx, async move |cx| {
                if save.await
                    && let Some(on_close) = on_close
                {
                    cx.update(|window, cx| on_close(window, cx)).ok();
                }
            })
            .detach();
    }

    /// The field, while the edit is open. `label` names it for assistive technology.
    pub fn field(
        state: &Entity<Self>,
        label: SharedString,
        placeholder: SharedString,
        window: &Window,
        cx: &mut App,
    ) -> Option<Stateful<Div>> {
        let input = state.read(cx).field.as_ref()?.input.clone();
        input.update(cx, |input, cx| {
            input.set_aria_label(label, cx);
            input.set_placeholder(placeholder, cx);
        });
        let palette = theme(window, cx);
        let (keys, focus) = (state.clone(), input.focus_handle(cx));
        Some(
            div()
                .id("name-field")
                .border_1()
                .border_color(palette.accent)
                .bg(palette.text.opacity(FIELD_TINT))
                .shadow(focus_ring(palette.accent))
                .child(input.clone())
                .on_key_down(move |event, window, cx| {
                    if input.read(cx).is_composing() {
                        return;
                    }
                    let handled = match event.keystroke.key.as_str() {
                        "enter" => {
                            Self::commit(&keys, CommitSource::Keyboard, window, cx);
                            true
                        }
                        "escape" => Self::cancel(&keys, window, cx),
                        _ => false,
                    };
                    if handled {
                        cx.stop_propagation();
                    }
                })
                // GPUI keeps focus when the press lands on something that cannot take it.
                .on_mouse_down_out(move |_, window, cx| {
                    if focus.is_focused(window) {
                        window.blur(cx);
                    }
                })
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation()),
        )
    }
}
