//! A modal confirmation for actions that destroy data or cannot be undone.

use crate::HostStyle;
use crate::{
    hooks::claim_space,
    layer::{
        Layer, LayerKind, Overlay, Page, current_press, floating, is_activation, is_bound,
        mark_page, marks_repeats, overlay_probe, watch_escape, watch_keys, watch_release,
        watch_touch, watch_window,
    },
    theme::theme,
};
use cujuju_core::overlay::KeyPress;
use gpui::{
    Animation, AnimationExt, AnyWindowHandle, App, ClickEvent, Context, Entity, FocusHandle,
    Focusable, FontWeight, KeyDownEvent, Keystroke, KeystrokeEvent, MouseButton, Point, Rgba, Role,
    ScrollHandle, SharedString, Subscription, Task, WeakEntity, Window, black, div, prelude::*, px,
    rems, rgb, white,
};
use std::{cell::Cell, rc::Rc, time::Duration};

const WIDTH: f32 = 420.;
const WINDOW_MARGIN: f32 = 16.;
const PADDING: f32 = 20.;
/// In rems.
const TITLE_LINE_HEIGHT: f32 = 1.625;
const BUTTON_PADDING_X: f32 = 14.;
const BUTTON_PADDING_Y: f32 = 7.;
const BACKDROP_OPACITY: f32 = 0.45;
const PENDING_OPACITY: f32 = 0.6;
const DANGER: u32 = 0xdc2626;
const SPINNER_SIZE: f32 = 12.;
const SPINNER_PERIOD: Duration = Duration::from_millis(800);

/// What a confirmation did.
pub enum Confirm {
    /// Closes the dialog.
    Done,
    /// Keeps the dialog open and busy. `Ok` closes it. `Err` leaves it open for another try.
    Pending(Task<Result<(), SharedString>>),
}

type OnConfirm = Rc<dyn Fn(&mut Window, &mut App) -> Confirm>;
type OnError = Rc<dyn Fn(SharedString, &mut Window, &mut App)>;
type OnClose = Rc<dyn Fn(&mut Window, &mut App)>;
type Settle = Box<dyn FnOnce(&mut Window, &mut App)>;

#[derive(Clone, Default)]
pub struct AlertDialogStyle {
    pub panel: gpui::StyleRefinement,
    pub backdrop: gpui::StyleRefinement,
    pub title: gpui::StyleRefinement,
    pub description: gpui::StyleRefinement,
    pub text: gpui::StyleRefinement,
    pub actions: gpui::StyleRefinement,
    pub confirm_hover: gpui::StyleRefinement,
    pub cancel_hover: gpui::StyleRefinement,
    /// Replace the default focus border with a keyboard-only focus treatment.
    pub focus_visible: Option<gpui::StyleRefinement>,
    pub confirm: gpui::StyleRefinement,
    pub cancel: gpui::StyleRefinement,
}

#[derive(Clone)]
pub struct AlertDialogOptions {
    style: Option<Rc<AlertDialogStyle>>,
    title: SharedString,
    description: Option<SharedString>,
    confirm_label: SharedString,
    cancel_label: SharedString,
    destructive: bool,
    dismiss_on_backdrop: bool,
    on_confirm: Option<OnConfirm>,
    on_confirm_error: Option<OnError>,
    on_close: Option<OnClose>,
}

impl AlertDialogOptions {
    #[must_use]
    pub fn with_style(mut self, style: AlertDialogStyle) -> Self {
        self.style = Some(Rc::new(style));
        self
    }

    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            style: None,
            description: None,
            confirm_label: "Confirm".into(),
            cancel_label: "Cancel".into(),
            destructive: false,
            dismiss_on_backdrop: false,
            on_confirm: None,
            on_confirm_error: None,
            on_close: None,
        }
    }

    /// Treat a left press outside the panel as Cancel, except while confirmation is pending.
    pub fn dismiss_on_backdrop(mut self, dismiss: bool) -> Self {
        self.dismiss_on_backdrop = dismiss;
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        let description = description.into();
        self.description = (!description.is_empty()).then_some(description);
        self
    }

    pub fn confirm_label(mut self, label: impl Into<SharedString>) -> Self {
        self.confirm_label = label.into();
        self
    }

    pub fn cancel_label(mut self, label: impl Into<SharedString>) -> Self {
        self.cancel_label = label.into();
        self
    }

    /// Paints the confirm button in the danger color.
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }

    /// Runs on every confirm press. Without it, confirming only closes the dialog.
    pub fn on_confirm(
        mut self,
        listener: impl Fn(&mut Window, &mut App) -> Confirm + 'static,
    ) -> Self {
        self.on_confirm = Some(Rc::new(listener));
        self
    }

    /// Receives a failed confirmation, even after the dialog closed. Without it, the dialog
    /// shows the message.
    pub fn on_confirm_error(
        mut self,
        listener: impl Fn(SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_confirm_error = Some(Rc::new(listener));
        self
    }

    /// Runs after the dialog closes for any reason.
    pub fn on_close(mut self, listener: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_close = Some(Rc::new(listener));
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Cancel,
    Confirm,
}

/// Shortcuts the system handles, such as Alt+F4. A dialog lets them through.
fn is_system_shortcut(keystroke: &Keystroke) -> bool {
    let (key, modifiers) = (keystroke.key.as_str(), keystroke.modifiers);
    if cfg!(target_os = "macos") {
        modifiers.platform && matches!(key, "q" | "h" | "m")
    } else {
        modifiers.alt && matches!(key, "f4" | "space")
    }
}

/// Render this entity as a child of the root view, in one window at a time. It draws only while
/// open.
///
/// Inside a hidden parent it stays open, but takes no keys and gives focus back to the page. It
/// starts on Cancel again when it is shown.
///
/// While it is in front, key bindings, `on_key_down`, `on_key_up` and pointer listeners of the
/// page do not run. GPUI has no way to hold back capture listeners, such as `capture_key_down`
/// on the root view or `Window::on_mouse_event`. Those must do nothing while `is_shown`, and key
/// listeners also after `Window::default_prevented`: GPUI still calls the outermost one for a key
/// that has already closed the dialog. They see other presses of Enter and Space before the buttons
/// do, so stopping those keys there keeps a button from acting.
pub struct AlertDialog {
    layer: Layer,
    options: AlertDialogOptions,
    scope: FocusHandle,
    cancel: FocusHandle,
    confirm: FocusHandle,
    /// Whether all of the confirm button was inside the window and the panel when last drawn.
    confirm_visible: Rc<Cell<bool>>,
    /// Scrolls the text above the buttons.
    scroll: ScrollHandle,
    pending: bool,
    /// The end of a confirmation whose window had closed. It runs in the next window.
    unsettled: Option<Settle>,
    error: Option<SharedString>,
    /// Changes on every close, so a late result cannot affect a dialog opened since.
    session: usize,
    /// The button that the pointer went down on, in this opening and while it could act.
    pressed: Option<Button>,
    /// The same for a touch. GPUI sends its press only once it ends.
    /// With the appearance of the dialog that it belongs to.
    touched: Option<(Button, usize)>,
    /// The button that the key being handled presses, unless its listener finds that it repeats.
    unsure: Option<Button>,
    /// Keeps focus inside, in the window that shows the dialog.
    _containment: Subscription,
    _subscriptions: Vec<Subscription>,
}

impl AlertDialog {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let scope = cx.focus_handle();
        watch_keys(cx);
        let mut subscriptions = Vec::from(watch_escape(cx));
        let this = cx.weak_entity();
        subscriptions.push(cx.intercept_keystrokes(move |event, window, cx| {
            if let Some(this) = this.upgrade() {
                Self::contain_key(&this, event, window, cx);
            }
        }));
        subscriptions.push(watch_release(cx));
        let cancel = cx.focus_handle().tab_stop(true);
        let confirm = cx.focus_handle().tab_stop(true);
        Self {
            layer: Layer::new(LayerKind::Modal, window, cx)
                .with_first_focus(&cancel)
                .with_scopes(&[&scope, &cancel, &confirm]),
            options: AlertDialogOptions::new(""),
            scope: scope.clone(),
            cancel,
            confirm,
            confirm_visible: Rc::default(),
            scroll: ScrollHandle::new(),
            pending: false,
            unsettled: None,
            error: None,
            session: 0,
            pressed: None,
            touched: None,
            unsure: None,
            _containment: Self::contain_focus(&scope, window, cx),
            _subscriptions: subscriptions,
        }
    }

    fn contain_focus(
        scope: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        watch_window(window, cx);
        cx.on_focus_out(scope, window, |this, event, window, cx| {
            // Focus may move to a surface opened later. Focus events also fire when the window
            // itself is deactivated.
            if this.is_in_front(window)
                && window.is_window_active()
                && let Some(previous) = event.blurred.upgrade()
            {
                window.focus(&previous, cx);
            }
        })
    }

    /// Focus events belong to one window, so follow the dialog into another.
    fn follow_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.layer.is_in(window) {
            self._containment = Self::contain_focus(&self.scope.clone(), window, cx);
        }
        if let Some(settle) = self.unsettled.take() {
            window.defer(cx, settle);
        }
    }

    /// Also true while a hidden parent keeps it off screen.
    pub fn is_open(&self) -> bool {
        self.layer.is_open()
    }

    /// False while closed and inside a hidden parent.
    pub fn is_shown(&self) -> bool {
        self.layer.is_present()
    }

    pub fn is_pending(&self) -> bool {
        self.pending
    }

    fn is_in_front(&self, window: &Window) -> bool {
        self.layer.is_in(window) && self.layer.owner().is_top()
    }

    /// Whether the user can see Confirm. Nobody can agree to what is out of view.
    fn is_readable(&self) -> bool {
        self.layer.is_drawn() && self.confirm_visible.get()
    }

    fn can_act(&self, button: Button) -> bool {
        !self.pending
            && match button {
                Button::Cancel => self.layer.is_drawn(),
                Button::Confirm => self.is_readable(),
            }
    }

    fn press(&mut self, button: Button, window: &Window) {
        let touched = self.touched.take();
        let began_here =
            !window.last_input_was_touch() || touched == Some((button, self.layer.appearance()));
        self.pressed = (began_here && self.can_act(button)).then_some(button);
    }

    fn forget_presses(&mut self) {
        self.pressed = None;
        self.touched = None;
    }

    /// GPUI keeps a press while the dialog closes, reopens or waits, and any button may end it.
    /// `contain_key` handles keys, so clicks that GPUI makes from them do not count.
    fn takes_click(&mut self, button: Button, click: &ClickEvent) -> bool {
        let began_here = self.pressed.take() == Some(button);
        began_here && click.standard_click() && !matches!(click, ClickEvent::Keyboard(_))
    }

    /// Opens with focus on Cancel. Does nothing while already open.
    pub fn open(
        &mut self,
        options: AlertDialogOptions,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_open() {
            return;
        }
        self.options = options;
        self.error = None;
        self.forget_presses();
        self.scroll.set_offset(Point::default());
        self.follow_window(window, cx);
        self.layer.open(window, cx);
        window.focus(&self.cancel, cx);
        cx.notify();
    }

    /// Closes at once, including while a confirmation is pending.
    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        self.session += 1;
        self.pending = false;
        self.layer.close(window, cx);
        self.layer.restore_focus(window, cx);
        // Host callbacks may own this dialog, so a closed one must not keep them.
        let options = std::mem::replace(&mut self.options, AlertDialogOptions::new(""));
        if let Some(on_close) = options.on_close {
            window.defer(cx, move |window, cx| on_close(window, cx));
        }
        cx.notify();
    }

    /// Cancel and Escape do nothing while a confirmation is pending.
    fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pending {
            self.close(window, cx);
        }
    }

    /// The host callback runs outside an entity update, so it may close the dialog itself.
    fn run_confirm(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let dialog = this.read(cx);
        if dialog.pending || !dialog.is_readable() {
            return;
        }
        let session = dialog.session;
        let on_error = dialog.options.on_confirm_error.clone();
        let result = match dialog.options.on_confirm.clone() {
            Some(on_confirm) => on_confirm(window, cx),
            None => Confirm::Done,
        };
        let current = this.read(cx).session == session;
        let task = match result {
            Confirm::Done => {
                if current {
                    this.update(cx, |dialog, cx| dialog.close(window, cx));
                }
                return;
            }
            Confirm::Pending(task) => task,
        };
        if current {
            this.update(cx, |dialog, cx| {
                dialog.pending = true;
                dialog.forget_presses();
                dialog.error = None;
                cx.notify();
            });
        }
        let this = this.downgrade();
        let source = window.window_handle();
        // The dialog may move while it waits, so this must not end with the window.
        cx.spawn(async move |cx| {
            let result = task.await;
            let dialog = this.clone();
            let settle: Settle = Box::new(move |window, cx| {
                let settled = result.clone();
                let shows_error = on_error.is_none();
                dialog
                    .update(cx, |dialog, cx| {
                        if dialog.session == session {
                            dialog.settle(settled, shows_error, window, cx);
                        }
                    })
                    .ok();
                if let (Err(error), Some(on_error)) = (result, on_error) {
                    on_error(error, window, cx);
                }
            });
            cx.update(|cx| Self::run_in_window(this, source, settle, cx));
        })
        .detach();
    }

    /// Runs in the window that shows the dialog, or `source` once the dialog is gone.
    fn run_in_window(this: WeakEntity<Self>, source: AnyWindowHandle, run: Settle, cx: &mut App) {
        let dialog = this.upgrade();
        let window = dialog
            .as_ref()
            .map_or(source, |dialog| dialog.read(cx).layer.window());
        let mut run = Some(run);
        window
            .update(cx, |_, window, cx| {
                if let Some(run) = run.take() {
                    run(window, cx);
                }
            })
            .ok();
        if let (Some(run), Some(dialog)) = (run, dialog) {
            dialog.update(cx, |dialog, _| dialog.unsettled = Some(run));
        }
    }

    fn settle(
        &mut self,
        result: Result<(), SharedString>,
        shows_error: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(()) => self.close(window, cx),
            Err(error) => {
                self.pending = false;
                self.error = shows_error.then_some(error);
                // The message is the last of the text.
                self.scroll.scroll_to_bottom();
                cx.notify();
            }
        }
    }

    fn focused_button(&self, window: &Window) -> Option<Button> {
        if self.cancel.is_focused(window) {
            Some(Button::Cancel)
        } else {
            self.confirm.is_focused(window).then_some(Button::Confirm)
        }
    }

    /// The button that this key would press.
    fn key_target(&self, keystroke: &Keystroke, window: &Window) -> Option<Button> {
        self.focused_button(window)
            .filter(|_| is_activation(&keystroke.key) && !keystroke.modifiers.modified())
            .filter(|button| self.can_act(*button))
    }

    fn act(this: &Entity<Self>, button: Button, window: &mut Window, cx: &mut App) {
        match button {
            Button::Cancel => this.update(cx, |dialog, cx| dialog.request_close(window, cx)),
            Button::Confirm => Self::run_confirm(this, window, cx),
        }
    }

    /// Settles a key that `contain_key` let through, because only this event says if it repeats.
    fn settle_key(this: &Entity<Self>, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
        let Some(button) = this.update(cx, |dialog, _| dialog.unsure.take()) else {
            return;
        };
        window.prevent_default();
        cx.stop_propagation();
        if !current_press(cx).is_repeat(Some(event.is_held)) {
            Self::act(this, button, window, cx);
        }
    }

    /// Handles every key itself while the dialog is in front. This runs before key bindings, so
    /// a shortcut of the page cannot act behind the dialog.
    fn contain_key(this: &Entity<Self>, event: &KeystrokeEvent, window: &mut Window, cx: &mut App) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        let handled = window.default_prevented();
        let (in_front, contains, target) = this.update(cx, |dialog, cx| {
            dialog.unsure = None;
            if !dialog.layer.is_in(window) || !dialog.is_shown() {
                return (false, false, None);
            }
            let target = dialog.key_target(keystroke, window);
            // Beneath a surface that did not take focus, keys still belong to the dialog.
            let contains = dialog.layer.holds_focus(window, cx);
            (dialog.is_in_front(window), contains, target)
        });
        if handled || is_system_shortcut(keystroke) || !(in_front || contains) {
            return;
        }
        if !in_front {
            // Escape is for the surface above.
            if keystroke.key != "escape" || modifiers.modified() {
                window.prevent_default();
                cx.stop_propagation();
            }
            return;
        }
        if keystroke.key == "space" {
            // The dialog may close before the page hears of the key.
            claim_space(window, cx);
        }
        let dialog = this.read(cx);
        match keystroke.key.as_str() {
            "escape" if !modifiers.modified() => {
                // A tooltip above the dialog may be the one to close.
                let owner = dialog.layer.owner().clone();
                owner.dismiss(window, cx, |window, cx| Self::escape(this, window, cx));
                return;
            }
            // Tab moves between the two buttons and never leaves the dialog.
            "tab" if !(modifiers.control || modifiers.alt || modifiers.platform) => {
                let next = if dialog.cancel.is_focused(window) {
                    dialog.confirm.clone()
                } else {
                    dialog.cancel.clone()
                };
                window.focus(&next, cx);
            }
            _ => {
                if let Some(button) = target {
                    let press = current_press(cx);
                    let asks = press != KeyPress::Repeat && marks_repeats(cx);
                    // A binding would run before the listener, so only what was seen counts.
                    if asks && !is_bound(event, window, cx) {
                        this.update(cx, |dialog, _| dialog.unsure = Some(button));
                        return;
                    }
                    if !press.is_repeat(None) {
                        Self::act(this, button, window, cx);
                    }
                }
            }
        }
        window.prevent_default();
        cx.stop_propagation();
    }
}

impl Focusable for AlertDialog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.scope.clone()
    }
}

impl Overlay for AlertDialog {
    fn layer(&self) -> &Layer {
        &self.layer
    }

    fn focus_scopes(&self) -> Vec<FocusHandle> {
        vec![
            self.scope.clone(),
            self.cancel.clone(),
            self.confirm.clone(),
        ]
    }

    fn escape(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        this.update(cx, |dialog, cx| dialog.request_close(window, cx));
    }

    fn close_surface(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
    }
}

fn spinner(cx: &App) -> impl IntoElement {
    let ring = div()
        .size(px(SPINNER_SIZE))
        .flex_none()
        .rounded_full()
        .border_2()
        .border_color(white().opacity(0.4));
    // A dot circling the ring shows progress. Reduced motion leaves it still.
    let dot = move |turn: f32| {
        let angle = turn * std::f32::consts::TAU;
        let radius = SPINNER_SIZE / 2.;
        let size = 4.;
        div()
            .absolute()
            .size(px(size))
            .rounded_full()
            .bg(white())
            .left(px(radius + radius * angle.sin() - size / 2. - 2.))
            .top(px(radius - radius * angle.cos() - size / 2. - 2.))
    };
    let dot = if cx.reduce_motion() {
        dot(0.).into_any_element()
    } else {
        div()
            .absolute()
            .with_animation(
                "spin",
                Animation::new(SPINNER_PERIOD).repeat(),
                move |holder, turn| holder.child(dot(turn)),
            )
            .into_any_element()
    };
    ring.relative().child(dot)
}

impl Render for AlertDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_window(window, cx);
        self.layer.place_in_tree(None, window, cx);
        if !self.is_open() {
            return overlay_probe(|_, window, cx| mark_page(Page::Dialog, window, cx))
                .into_any_element();
        }
        let palette = theme(window, cx);
        let options = &self.options;
        let pending = self.pending;
        let viewport = window.viewport_size();
        let fill: Rgba = if options.destructive {
            rgb(DANGER)
        } else {
            palette.accent
        };
        let button = |id: &'static str, label: &SharedString, focus: &FocusHandle| {
            div()
                .id(id)
                .debug_selector(move || format!("alert-dialog-{id}"))
                .track_focus(focus)
                .role(Role::Button)
                .aria_label(label.clone())
                .flex()
                .items_center()
                .gap_2()
                .px(px(BUTTON_PADDING_X))
                .py(px(BUTTON_PADDING_Y))
                .rounded_md()
                .border_1()
                .when(pending, |button| {
                    button
                        .opacity(PENDING_OPACITY)
                        .aria_description("Unavailable while the action is running")
                })
                .when(!pending, |button| button.cursor_pointer())
                .map(|button| {
                    match options
                        .style
                        .as_ref()
                        .and_then(|s| s.focus_visible.as_ref())
                    {
                        Some(visible) => {
                            let visible = visible.clone();
                            button.focus_visible(move |_| visible)
                        }
                        None => button.focus(move |style| style.border_color(palette.text)),
                    }
                })
        };
        let this = cx.entity();
        let settling = this.clone();
        let visible = self.confirm_visible.clone();
        let touch = |button| {
            let dialog = this.clone();
            watch_touch(move |inside, _, cx| {
                dialog.update(cx, |dialog, _| {
                    if !inside {
                        dialog.touched = None;
                    } else if dialog.can_act(button) {
                        dialog.touched = Some((button, dialog.layer.appearance()));
                    }
                });
            })
        };
        let probe = overlay_probe(move |bounds, window, _| {
            visible.set(bounds.is_contained_within(&window.content_mask().bounds));
        });
        let actions = div()
            .flex()
            .flex_none()
            .justify_end()
            .gap_2()
            .host_style(options.style.as_ref().map(|s| &s.actions))
            .child(
                button("cancel", &options.cancel_label, &self.cancel)
                    .border_color(palette.border)
                    .bg(palette.surface_2)
                    .host_style(options.style.as_ref().map(|s| &s.cancel))
                    .when_some(
                        options.style.clone().filter(|_| !pending),
                        |button, style| {
                            button.hover(move |hover| hover.host_style(Some(&style.cancel_hover)))
                        },
                    )
                    .relative()
                    .child(touch(Button::Cancel))
                    .child(options.cancel_label.clone())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|dialog, _, window, _| dialog.press(Button::Cancel, window)),
                    )
                    .on_click(cx.listener(|dialog, click, window, cx| {
                        if dialog.takes_click(Button::Cancel, click) {
                            dialog.request_close(window, cx);
                        }
                    })),
            )
            .child(
                button("confirm", &options.confirm_label, &self.confirm)
                    .border_color(fill)
                    .bg(fill)
                    .text_color(white())
                    .host_style(options.style.as_ref().map(|s| &s.confirm))
                    .when_some(
                        options.style.clone().filter(|_| !pending),
                        |button, style| {
                            button.hover(move |hover| hover.host_style(Some(&style.confirm_hover)))
                        },
                    )
                    .relative()
                    .child(probe)
                    .child(touch(Button::Confirm))
                    .when(pending, |button| button.child(spinner(cx)))
                    .child(options.confirm_label.clone())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|dialog, _, window, _| dialog.press(Button::Confirm, window)),
                    )
                    .on_click(move |click, window, cx| {
                        let takes = |dialog: &mut Self, _: &mut Context<Self>| {
                            dialog.takes_click(Button::Confirm, click)
                        };
                        if this.update(cx, takes) {
                            Self::run_confirm(&this, window, cx);
                        }
                    }),
            );

        // Only the text scrolls, so the buttons stay in view. In a window too low for both, the
        // text keeps one line and the buttons are clipped, which disables Confirm.
        let text = div()
            .id("text")
            .min_h(rems(TITLE_LINE_HEIGHT))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_3()
            .host_style(options.style.as_ref().map(|s| &s.text))
            .child(
                div()
                    .debug_selector(|| "alert-dialog-title".into())
                    .flex_none()
                    .text_base()
                    .line_height(rems(TITLE_LINE_HEIGHT))
                    .font_weight(FontWeight::SEMIBOLD)
                    .host_style(options.style.as_ref().map(|s| &s.title))
                    .child(options.title.clone()),
            )
            .children(options.description.clone().map(|text| {
                div()
                    .flex_none()
                    .text_color(palette.muted)
                    .host_style(options.style.as_ref().map(|s| &s.description))
                    .child(text)
            }))
            .children(self.error.clone().map(|error| {
                div()
                    .id("error")
                    .flex_none()
                    .role(Role::Alert)
                    .aria_label(error.clone())
                    .text_color(palette.red)
                    .child(error)
            }));

        let panel = div()
            .id("alert-dialog")
            .debug_selector(|| "alert-dialog".into())
            .track_focus(&self.scope)
            .when(options.dismiss_on_backdrop, |panel| {
                panel.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            })
            .capture_key_down(move |event, window, cx| {
                Self::settle_key(&settling, event, window, cx);
            })
            // Keys never reach the page beneath a modal.
            .on_key_down(|event, _, cx| {
                if !is_system_shortcut(&event.keystroke) {
                    cx.stop_propagation();
                }
            })
            .on_key_up(|_, _, cx| cx.stop_propagation())
            .role(Role::AlertDialog)
            .aria_label(options.title.clone())
            .when_some(options.description.clone(), |panel, text| {
                panel.aria_description(text)
            })
            .w(px(WIDTH).min(viewport.width - px(WINDOW_MARGIN * 2.)))
            .max_w((viewport.width - px(WINDOW_MARGIN * 2.)).max(px(0.)))
            .max_h(viewport.height - px(WINDOW_MARGIN * 2.))
            .overflow_hidden()
            .flex()
            .flex_col()
            .gap_3()
            .p(px(PADDING))
            .rounded_lg()
            .border_1()
            .border_color(palette.border)
            .bg(palette.surface)
            .shadow_xl()
            .text_sm()
            .text_color(palette.text)
            .host_style(options.style.as_ref().map(|s| &s.panel))
            .child(text)
            .child(actions);

        let backdrop = div()
            .debug_selector(|| "alert-dialog-backdrop".into())
            .occlude()
            .w(viewport.width)
            .h(viewport.height)
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(BACKDROP_OPACITY))
            .host_style(options.style.as_ref().map(|s| &s.backdrop))
            .when(options.dismiss_on_backdrop, |backdrop| {
                backdrop.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|dialog, _, window, cx| {
                        cx.stop_propagation();
                        if dialog.is_in_front(window) {
                            dialog.request_close(window, cx);
                        }
                    }),
                )
            })
            .child(panel);
        floating(&self.layer, backdrop, |_, _, _| Some(Point::default())).into_any_element()
    }
}
