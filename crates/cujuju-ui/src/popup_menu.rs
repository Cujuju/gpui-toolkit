//! The menu shared by the tiling workspace and the accordion dock.
use crate::a11y::A11yDisabledExt;
use crate::hooks::EscapeOwner;
use crate::theme::theme;
use gpui::{
    Anchor, App, Context, DismissEvent, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Pixels,
    Point, Role, SharedString, Subscription, Window, anchored, deferred, div, prelude::*, px,
};
use std::rc::Rc;

/// Room kept between the menu and the window edge.
const WINDOW_MARGIN: Pixels = px(8.);
const MIN_WIDTH: Pixels = px(140.);
const MAX_WIDTH: Pixels = px(320.);
const MAX_HEIGHT: Pixels = px(420.);
const ACTIVE_TINT: f32 = 0.18;
/// Paints over drag previews and flyouts, which use lower deferred priorities. The layers in
/// `crate::layer` paint over this.
pub(crate) const MENU_PRIORITY: usize = 100;

type Run = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
pub(crate) struct PopupItem {
    pub label: SharedString,
    pub icon: Option<SharedString>,
    pub hint: Option<SharedString>,
    pub checked: Option<bool>,
    /// Why the item cannot run; `None` enables it.
    pub disabled: Option<SharedString>,
    pub separated: bool,
    pub run: Run,
}

impl PopupItem {
    pub fn new(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            icon: None,
            hint: None,
            checked: None,
            disabled: None,
            separated: false,
            run: Rc::new(run),
        }
    }
}

/// Where the menu opens: the corner of the menu that sits on the point.
#[derive(Clone, Copy)]
pub(crate) struct PopupPlace {
    pub position: Point<Pixels>,
    pub corner: Anchor,
}

pub(crate) struct PopupMenu {
    label: SharedString,
    items: Vec<PopupItem>,
    active: Option<usize>,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
    place: PopupPlace,
    escape: EscapeOwner,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<DismissEvent> for PopupMenu {}

impl Focusable for PopupMenu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl PopupMenu {
    /// Opens focused. `restore` receives focus after Escape or a choice.
    pub fn new(
        label: impl Into<SharedString>,
        items: Vec<PopupItem>,
        place: PopupPlace,
        restore: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let escape = EscapeOwner::new(window, cx);
        escape.open(None, false);
        let active = items.iter().position(|item| item.disabled.is_none());
        let id = window.window_handle().window_id();
        let this = cx.weak_entity();
        let intercept = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape" || window.window_handle().window_id() != id {
                return;
            }
            let Ok(escape) = this.read_with(cx, |this, _| this.escape.clone()) else {
                return;
            };
            escape.dismiss(window, cx, |window, cx| {
                this.update(cx, |this, cx| this.close(true, window, cx))
                    .ok();
            });
        });
        let blur = cx.observe_window_activation(window, |this, window, cx| {
            if !window.is_window_active() {
                this.close(false, window, cx);
            }
        });
        Self {
            label: label.into(),
            items,
            active,
            focus,
            restore,
            place,
            escape,
            _subscriptions: [intercept, blur],
        }
    }

    fn close(&mut self, restore: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.escape.is_open() {
            return;
        }
        self.escape.close();
        if let Some(handle) = self.restore.take().filter(|_| restore) {
            window.focus(&handle, cx);
        }
        cx.emit(DismissEvent);
    }

    fn choose(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.items.get(index).filter(|item| item.disabled.is_none()) else {
            return;
        };
        let run = item.run.clone();
        self.close(true, window, cx);
        // The owner clears the menu first, so the action sees settled state.
        window.defer(cx, move |window, cx| run(window, cx));
    }

    fn step(&mut self, forward: bool, from: Option<usize>, cx: &mut Context<Self>) {
        let count = self.items.len();
        let enabled = |index: &usize| self.items[*index].disabled.is_none();
        let next = match (from, forward) {
            (None, true) => (0..count).find(enabled),
            (None, false) => (0..count).rev().find(enabled),
            (Some(at), true) => (1..=count).map(|n| (at + n) % count).find(enabled),
            (Some(at), false) => (1..=count).map(|n| (at + count - n) % count).find(enabled),
        };
        self.active = next;
        cx.notify();
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "down" => self.step(true, self.active, cx),
            "up" => self.step(false, self.active, cx),
            "home" => self.step(true, None, cx),
            "end" => self.step(false, None, cx),
            "enter" | "space" => {
                if let Some(index) = self.active {
                    self.choose(index, window, cx);
                }
            }
            "tab" => self.close(true, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }
}

impl Render for PopupMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(window, cx);
        let rows = self.items.iter().enumerate().map(|(index, item)| {
            let enabled = item.disabled.is_none();
            let mark = match (item.checked, &item.icon) {
                (Some(true), _) => Some("✓".into()),
                (Some(false), _) => Some(SharedString::default()),
                (None, icon) => icon.clone(),
            };
            div()
                .id(index)
                .debug_selector(|| format!("menu-item-{}", item.label))
                .role(Role::MenuItem)
                .aria_label(match &item.disabled {
                    Some(reason) => format!("{}, {reason}", item.label).into(),
                    None => item.label.clone(),
                })
                .when_some(item.checked, |row, on| row.aria_toggled(on.into()))
                .report_disabled(!enabled)
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_sm()
                .when(item.separated, |row| {
                    row.border_t_1().border_color(theme.border)
                })
                .when(self.active == Some(index), |row| {
                    row.bg(theme.accent.opacity(ACTIVE_TINT))
                })
                .when_some(mark, |row, mark| {
                    row.child(div().w_4().flex_none().child(mark))
                })
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(item.label.clone()))
                        .when_some(item.disabled.clone(), |text, reason| {
                            text.child(div().text_xs().child(reason))
                        }),
                )
                .when_some(item.hint.clone(), |row, hint| {
                    row.child(div().flex_none().text_color(theme.muted).child(hint))
                })
                .map(|row| {
                    if enabled {
                        row.cursor_pointer()
                            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                                if this.active != Some(index) {
                                    this.active = Some(index);
                                    cx.notify();
                                }
                            }))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.choose(index, window, cx);
                            }))
                    } else {
                        row.text_color(theme.muted)
                    }
                })
        });
        let panel = div()
            .id("popup-menu")
            .debug_selector(|| "popup-menu".into())
            .role(Role::Menu)
            .aria_label(self.label.clone())
            .track_focus(&self.focus)
            .occlude()
            .on_key_down(cx.listener(Self::key))
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(false, window, cx)))
            .flex()
            .flex_col()
            .min_w(MIN_WIDTH)
            .max_w(MAX_WIDTH)
            .max_h(MAX_HEIGHT)
            .overflow_y_scroll()
            .p_1()
            .rounded_md()
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_color(theme.text)
            .text_sm()
            .shadow_lg()
            .children(rows);
        deferred(
            anchored()
                .position(self.place.position)
                .anchor(self.place.corner)
                .snap_to_window_with_margin(WINDOW_MARGIN)
                .child(panel),
        )
        .with_priority(MENU_PRIORITY)
    }
}
