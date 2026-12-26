//! A modal confirmation for actions that destroy data or cannot be undone.

use crate::{
    layer::{Layer, LayerKind, Overlay, floating, watch_escape},
    theme::theme,
};
use gpui::{
    Animation, AnimationExt, App, Context, Entity, FocusHandle, Focusable, FontWeight,
    KeystrokeEvent, Point, Rgba, Role, SharedString, Subscription, Task, Window, black, div,
    prelude::*, px, rgb, white,
};
use std::{rc::Rc, time::Duration};

const WIDTH: f32 = 420.;
const WINDOW_MARGIN: f32 = 16.;
const PADDING: f32 = 20.;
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

#[derive(Clone)]
pub struct AlertDialogOptions {
    title: SharedString,
    description: Option<SharedString>,
    confirm_label: SharedString,
    cancel_label: SharedString,
    destructive: bool,
    on_confirm: Option<OnConfirm>,
    on_confirm_error: Option<OnError>,
    on_close: Option<OnClose>,
}

impl AlertDialogOptions {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            confirm_label: "Confirm".into(),
            cancel_label: "Cancel".into(),
            destructive: false,
            on_confirm: None,
            on_confirm_error: None,
            on_close: None,
        }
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

/// Render this entity as a child of the root view. It draws only while open.
pub struct AlertDialog {
    layer: Layer,
    options: AlertDialogOptions,
    scope: FocusHandle,
    cancel: FocusHandle,
    confirm: FocusHandle,
    pending: bool,
    error: Option<SharedString>,
    /// Changes on every close, so a late result cannot affect a dialog opened since.
    session: usize,
    _subscriptions: Vec<Subscription>,
}

impl AlertDialog {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let scope = cx.focus_handle();
        let mut subscriptions = Vec::from(watch_escape(cx));
        let this = cx.weak_entity();
        subscriptions.push(cx.intercept_keystrokes(move |event, window, cx| {
            if let Some(this) = this.upgrade() {
                Self::contain_tab(&this, event, window, cx);
            }
        }));
        subscriptions.push(cx.on_focus_out(&scope, window, |this, event, window, cx| {
            // Focus events also fire when the window itself is deactivated.
            if this.is_open()
                && window.is_window_active()
                && let Some(previous) = event.blurred.upgrade()
            {
                window.focus(&previous, cx);
            }
        }));
        subscriptions.push(cx.on_release_in(window, |this, window, cx| {
            if this.is_open() {
                // The dialog has left the page, so it no longer counts as containing focus.
                if [&this.scope, &this.cancel, &this.confirm]
                    .iter()
                    .any(|focus| focus.is_focused(window))
                {
                    window.blur(cx);
                }
                this.layer.close();
                this.layer.restore_focus(&this.scope, window, cx);
            }
        }));
        Self {
            layer: Layer::new(LayerKind::Modal, window, cx),
            options: AlertDialogOptions::new(""),
            scope,
            cancel: cx.focus_handle().tab_stop(true),
            confirm: cx.focus_handle().tab_stop(true),
            pending: false,
            error: None,
            session: 0,
            _subscriptions: subscriptions,
        }
    }

    pub fn is_open(&self) -> bool {
        self.layer.is_open()
    }

    pub fn is_pending(&self) -> bool {
        self.pending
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
        self.layer.close();
        self.layer.restore_focus(&self.scope, window, cx);
        if let Some(on_close) = self.options.on_close.clone() {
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
        if dialog.pending || !dialog.is_open() {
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
                dialog.error = None;
                cx.notify();
            });
        }
        let this = this.downgrade();
        window
            .spawn(cx, async move |cx| {
                let result = task.await;
                cx.update(|window, cx| {
                    let settle = |dialog: &mut Self, cx: &mut Context<Self>| {
                        if dialog.session != session {
                            return;
                        }
                        match &result {
                            Ok(()) => dialog.close(window, cx),
                            Err(error) => {
                                dialog.pending = false;
                                dialog.error = on_error.is_none().then(|| error.clone());
                                cx.notify();
                            }
                        }
                    };
                    this.update(cx, settle).ok();
                    if let (Err(error), Some(on_error)) = (result, on_error) {
                        on_error(error, window, cx);
                    }
                })
                .ok();
            })
            .detach();
    }

    /// Tab moves between the two buttons and never leaves the dialog.
    fn contain_tab(this: &Entity<Self>, event: &KeystrokeEvent, window: &mut Window, cx: &mut App) {
        let dialog = this.read(cx);
        let modifiers = event.keystroke.modifiers;
        if event.keystroke.key != "tab"
            || modifiers.control
            || modifiers.alt
            || modifiers.platform
            || !dialog.is_open()
            || !dialog.layer.owner().is_top()
            || !dialog.layer.is_in(window)
        {
            return;
        }
        let next = if dialog.cancel.is_focused(window) {
            dialog.confirm.clone()
        } else {
            dialog.cancel.clone()
        };
        window.focus(&next, cx);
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
        vec![self.scope.clone()]
    }

    fn escape(this: &Entity<Self>, window: &mut Window, cx: &mut App) {
        this.update(cx, |dialog, cx| dialog.request_close(window, cx));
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
        if !self.is_open() {
            return div().absolute().into_any_element();
        }
        let palette = theme(cx);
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
                .focus(move |style| style.border_color(palette.text))
        };
        let this = cx.entity();
        let actions = div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                button("cancel", &options.cancel_label, &self.cancel)
                    .border_color(palette.border)
                    .bg(palette.surface_2)
                    .child(options.cancel_label.clone())
                    .on_click(cx.listener(|dialog, _, window, cx| {
                        dialog.request_close(window, cx);
                    })),
            )
            .child(
                button("confirm", &options.confirm_label, &self.confirm)
                    .border_color(fill)
                    .bg(fill)
                    .text_color(white())
                    .when(pending, |button| button.child(spinner(cx)))
                    .child(options.confirm_label.clone())
                    .on_click(move |_, window, cx| Self::run_confirm(&this, window, cx)),
            );

        let panel = div()
            .id("alert-dialog")
            .debug_selector(|| "alert-dialog".into())
            .track_focus(&self.scope)
            // Keys never reach the page beneath a modal.
            .on_key_down({
                let (this, owner) = (cx.entity(), self.layer.owner().clone());
                move |event, window, cx| {
                    cx.stop_propagation();
                    if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                        owner.dismiss(window, cx, |window, cx| Self::escape(&this, window, cx));
                    }
                }
            })
            .role(Role::AlertDialog)
            .aria_label(options.title.clone())
            .when_some(options.description.clone(), |panel, text| {
                panel.aria_description(text)
            })
            .w(px(WIDTH).min(viewport.width - px(WINDOW_MARGIN * 2.)))
            .max_h(viewport.height - px(WINDOW_MARGIN * 2.))
            .overflow_y_scroll()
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
            .child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(options.title.clone()),
            )
            .children(
                options
                    .description
                    .clone()
                    .map(|text| div().text_color(palette.muted).child(text)),
            )
            .children(self.error.clone().map(|error| {
                div()
                    .id("error")
                    .role(Role::Alert)
                    .aria_label(error.clone())
                    .text_color(palette.red)
                    .child(error)
            }))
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
            .child(panel);
        floating(&self.layer, backdrop, |_, _, _| Some(Point::default())).into_any_element()
    }
}
