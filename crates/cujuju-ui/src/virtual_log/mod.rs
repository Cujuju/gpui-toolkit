//! Mount one entity per log. Subscribe to PageRequest and RowMenu on that entity.
mod draw;
use crate::hooks::{AfterFrame, Hotkey};
pub use cujuju_core::virtual_log::*;
use gpui::{
    AnyElement, App, Context, EventEmitter, FocusHandle, Global, HitboxBehavior, KeyDownEvent,
    MouseButton, Role, ScrollEvent, ScrollSource, TouchPhase, Window, canvas, div, prelude::*,
};
use std::rc::{Rc, Weak};

pub struct RowMenu(pub String);
impl EventEmitter<RowMenu> for VirtualLog {}
impl EventEmitter<PageRequest> for VirtualLog {}

type Listener = dyn Fn(&Contact, &mut Window, &mut App);
type Renderer = dyn Fn(&str, &mut Window, &mut App) -> AnyElement;

enum Contact {
    /// The left button went down on the log.
    Mouse,
    Lift,
    /// The mouse moved with no button held.
    Idle,
    Pan(bool),
}

#[derive(Clone, Copy, Default)]
struct Contacts {
    mouse: bool,
    touch: bool,
}

impl Contacts {
    fn held(self) -> bool {
        self.mouse || self.touch
    }
}

/// Set while GPUI delivers a tap as a left press and release, which say nothing about the mouse.
/// Every log shares it, because a row can hide the press from the logs after its own.
struct Tapping(bool);
impl Global for Tapping {}

impl Tapping {
    fn start(cx: &mut App) {
        cx.set_global(Self(true));
        cx.defer(|cx| cx.set_global(Self(false)));
    }

    fn active(cx: &App) -> bool {
        cx.try_global::<Self>().is_some_and(|tapping| tapping.0)
    }
}

pub struct VirtualLog {
    pub log: Log,
    /// Suspend following while reading history and resume at the live edge.
    pub follow_at_end: bool,
    render_row: Box<Renderer>,
    focus: FocusHandle,
    current: Option<String>,
    frame: AfterFrame,
    contacts: Contacts,
    /// Held by the mouse listeners of the last frame that painted the log.
    listening: Option<Weak<Listener>>,
}

impl VirtualLog {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        render_row: impl Fn(&str, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        cx.observe_window_activation(window, |s, w, cx| {
            if !w.is_window_active() {
                s.release(w, cx)
            }
        })
        .detach();
        cx.observe_window_visibility(window, |s, _, w, cx| {
            if !w.is_visible() {
                s.release(w, cx)
            }
        })
        .detach();
        Self {
            log: Log::default(),
            follow_at_end: false,
            render_row: Box::new(render_row),
            focus: cx.focus_handle().tab_stop(true),
            current: None,
            frame: AfterFrame::default(),
            contacts: Contacts::default(),
            listening: None,
        }
    }

    pub fn active(&self) -> Option<&str> {
        self.current
            .as_deref()
            .filter(|key| {
                self.log
                    .rows()
                    .index(key)
                    .is_some_and(|i| self.log.drawn().contains(&i))
            })
            .or_else(|| self.log.in_view_key())
    }

    fn tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        if self.contacts.held() || !self.log.is_scrolling() {
            return;
        }
        let weak = cx.weak_entity();
        self.frame.schedule(w, move |w, cx| {
            weak.update(cx, |s, cx| {
                s.log.frame(cx.background_executor().now());
                s.tick(w, cx);
            })
            .ok();
        });
    }

    fn contact(&mut self, change: &Contact, w: &mut Window, cx: &mut Context<Self>) {
        let mut next = self.contacts;
        match change {
            Contact::Mouse | Contact::Lift if Tapping::active(cx) => {}
            Contact::Mouse => next.mouse = true,
            Contact::Lift => next.mouse = false,
            Contact::Idle => next.mouse = false,
            Contact::Pan(down) => next.touch = *down,
        }
        self.set_contacts(next, w, cx);
    }

    fn release(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.set_contacts(Contacts::default(), w, cx);
    }

    fn set_contacts(&mut self, next: Contacts, w: &mut Window, cx: &mut Context<Self>) {
        let (was, held) = (self.contacts.held(), next.held());
        self.contacts = next;
        if was != held {
            self.log.pointer(held, cx.background_executor().now());
            self.tick(w, cx);
        }
    }

    /// GPUI drops the old listeners after a frame without the log, so a release can go unseen.
    fn listen(&mut self, listener: &Rc<Listener>, w: &mut Window, cx: &mut Context<Self>) {
        let last = self.listening.replace(Rc::downgrade(listener));
        if self.contacts.held() && last.is_none_or(|last| last.strong_count() == 0) {
            cx.defer_in(w, |s, w, cx| s.release(w, cx));
        }
    }

    fn scroll(&mut self, delta: f64, w: &mut Window, cx: &mut Context<Self>) {
        self.log.scroll(delta, cx.background_executor().now());
        self.sync_following();
        self.tick(w, cx);
    }

    fn sync_following(&mut self) {
        if self.follow_at_end {
            self.log
                .set_following(self.log.at_end() && !self.log.options().has_newer);
        }
    }

    fn keys(&mut self, event: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(w) {
            return;
        }
        let stroke = &event.keystroke;
        if stroke.modifiers.alt || stroke.modifiers.control || stroke.modifiers.platform {
            return;
        }
        self.log.release();
        let Some(key) = self.active().map(str::to_owned) else {
            return;
        };
        let h = self.log.viewport_height();
        match stroke.key.as_str() {
            "contextmenu" | "menu" => cx.emit(RowMenu(key)),
            "f10" if Hotkey::new("shift+f10").matches(stroke, w) => cx.emit(RowMenu(key)),
            "up" | "down" => {
                let step = if stroke.key == "up" { -1 } else { 1 };
                let next = self
                    .log
                    .rows()
                    .index(&key)
                    .and_then(|i| i.checked_add_signed(step))
                    .and_then(|i| self.log.rows().key(i))
                    .map(str::to_owned);
                if let Some(next) = next {
                    self.log.scroll_to_key(&next, Align::Auto);
                    self.current = Some(next);
                    self.sync_following();
                }
            }
            "pageup" => self.scroll(h, w, cx),
            "space" if stroke.modifiers.shift => self.scroll(h, w, cx),
            "pagedown" | "space" => self.scroll(-h, w, cx),
            "home" => self.scroll(self.log.max_offset(), w, cx),
            "end" => self.scroll(-self.log.max_offset(), w, cx),
            _ => return,
        }
        cx.notify();
        cx.stop_propagation();
        w.prevent_default();
    }
}

impl Render for VirtualLog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.weak_entity();
        let view = weak.clone();
        let contact = cx.listener(Self::contact);
        div()
            .id("log")
            .role(Role::ListBox)
            .track_focus(&self.focus)
            .aria_label(self.active().unwrap_or("Log").to_string())
            .size_full()
            .overflow_hidden()
            .on_scroll(cx.listener(|s, e: &ScrollEvent, w, cx| {
                let dy = e.delta.pixel_delta(w.line_height()).y;
                if dy == gpui::px(0.) {
                    return;
                }
                s.scroll(f32::from(dy).into(), w, cx);
                cx.stop_propagation();
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| s.contact(&Contact::Mouse, w, cx)),
            )
            .on_key_down(cx.listener(Self::keys))
            .child(
                canvas(
                    move |bounds, w, cx| {
                        let hitbox = w.insert_hitbox(bounds, HitboxBehavior::Normal);
                        let rows = weak
                            .update(cx, |s, cx| s.draw(bounds, w, cx))
                            .unwrap_or_default();
                        (hitbox, rows)
                    },
                    move |_, (hitbox, rows), w, cx| {
                        let contact: Rc<Listener> = Rc::new(contact);
                        view.update(cx, |s, cx| s.listen(&contact, w, cx)).ok();
                        // Listen before the rows, so none of them can stop a release first.
                        w.on_mouse_event(|_: &gpui::MouseDownEvent, phase, w, cx| {
                            if phase.capture() && w.last_input_was_touch() {
                                Tapping::start(cx)
                            }
                        });
                        let lift = contact.clone();
                        w.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, w, cx| {
                            if phase.capture() && e.button == MouseButton::Left {
                                lift(&Contact::Lift, w, cx)
                            }
                        });
                        let idle = contact.clone();
                        w.on_mouse_event(move |e: &gpui::MouseMoveEvent, phase, w, cx| {
                            if phase.capture() && e.pressed_button.is_none() {
                                idle(&Contact::Idle, w, cx)
                            }
                        });
                        // GPUI reports no end for a touch cancelled before it pans, so contact starts
                        // with the pan. Capture sees its end even if a child consumes the scroll.
                        w.on_mouse_event(move |e: &ScrollEvent, phase, w, cx| {
                            if !phase.capture() || e.source != ScrollSource::Touch {
                                return;
                            }
                            match e.touch_phase {
                                TouchPhase::Started if hitbox.should_handle_scroll(w) => {
                                    contact(&Contact::Pan(true), w, cx)
                                }
                                TouchPhase::Ended | TouchPhase::Cancelled => {
                                    contact(&Contact::Pan(false), w, cx)
                                }
                                _ => {}
                            }
                        });
                        for mut row in rows {
                            row.paint(w, cx);
                        }
                    },
                )
                .size_full(),
            )
    }
}

impl gpui::Focusable for VirtualLog {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
