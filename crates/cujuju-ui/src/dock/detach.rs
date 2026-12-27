//! Panels in windows of their own. The view moves between windows and is never rebuilt.
use super::view::{Dock, DockViewEvent};
use crate::hooks::{drag_click_guard, track_held_space};
use crate::theme::{follow_theme, theme};
use crate::tiling::{length, number};
use cujuju_workspace::dock::WindowGeometry;
use gpui::{
    AnyView, App, AppContext, Bounds, Context, DisplayId, FocusHandle, IntoElement, KeyDownEvent,
    Pixels, Render, Role, ScrollHandle, SharedString, Subscription, WeakEntity, Window,
    WindowBounds, WindowHandle, WindowOptions, div, point, prelude::*, size,
};

pub(super) struct Detached {
    /// Tells this opening from an earlier one of the same panel.
    opening: u64,
    /// `None` until the window opens.
    window: Option<WindowHandle<DetachedPanel>>,
}

fn geometry_of(bounds: Bounds<Pixels>) -> Option<WindowGeometry> {
    WindowGeometry::new(
        number(bounds.origin.x),
        number(bounds.origin.y),
        number(bounds.size.width),
        number(bounds.size.height),
    )
}

/// The root of a detached panel's window.
pub(super) struct DetachedPanel {
    dock: WeakEntity<Dock>,
    id: String,
    content: AnyView,
    scroll: ScrollHandle,
    pad: Pixels,
    focus: FocusHandle,
    _bounds: Subscription,
}

impl DetachedPanel {
    fn moved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let WindowBounds::Windowed(bounds) = window.window_bounds()
            && let Some(geometry) = geometry_of(bounds)
        {
            let display = window.display(cx).map(|display| display.id());
            self.dock
                .update(cx, |dock, cx| {
                    if let Some(display) = display {
                        dock.displays.insert(self.id.clone(), display);
                    }
                    dock.remember_window(&self.id, geometry, cx);
                })
                .ok();
        }
    }
}

impl Render for DetachedPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(window, cx);
        let selector = format!("detached-{}", self.id);
        let title = self
            .dock
            .read_with(cx, |dock, _| dock.title(&self.id))
            .unwrap_or_else(|_| self.id.clone().into());
        let root = div()
            .debug_selector(move || selector)
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.surface)
            .text_color(theme.text)
            .text_sm()
            // The dock's window handles Tab itself. This window has no host root to do it.
            .on_key_down(|event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "tab" && !window.default_prevented() {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                }
            })
            .child(
                div()
                    .id("detached-content")
                    .role(Role::Region)
                    .aria_label(title)
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .p(self.pad)
                    .overflow_scroll()
                    .track_scroll(&self.scroll)
                    .child(self.content.clone()),
            )
            .child(drag_click_guard());
        track_held_space(root)
    }
}

impl Dock {
    pub fn is_detached(&self, id: &str) -> bool {
        self.detached.contains_key(id)
    }

    pub fn detached_ids(&self) -> impl Iterator<Item = &str> {
        self.detached.keys().map(String::as_str)
    }

    /// Opens a panel in its own window, or brings that window forward.
    pub fn detach(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(detached) = self.detached.get(id) {
            if let Some(handle) = detached.window {
                handle
                    .update(cx, |_, window, _| window.activate_window())
                    .ok();
            }
            return;
        }
        let Some(entry) = self.panels.get_mut(id) else {
            return;
        };
        if let Some(build) = entry.needs_view() {
            let view = build(window, cx);
            if let Some(entry) = self.panels.get_mut(id) {
                entry.set_view(view);
            }
        }
        let Some(entry) = self.panels.get(id) else {
            return;
        };
        let Some(content) = entry.view() else { return };
        let scroll = entry.scroll.clone();
        let pad = if entry.look.nested {
            Pixels::ZERO
        } else {
            self.metrics().content_pad
        };
        let title = self.title(id);
        let (display_id, bounds) = self.window_place(id, window, cx);
        let options = WindowOptions {
            display_id,
            window_bounds: bounds.map(WindowBounds::Windowed),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some(title.clone()),
                ..Default::default()
            }),
            ..Default::default()
        };
        // Taken out of the dock now, so the view is never drawn in two windows.
        self.openings += 1;
        let serial = self.openings;
        let detached = Detached {
            opening: serial,
            window: None,
        };
        self.detached.insert(id.to_owned(), detached);
        let (dock, panel) = (cx.weak_entity(), id.to_owned());
        let opener = window.window_handle().window_id();
        let opening = crate::open_window(cx, options, move |window, cx| {
            follow_theme(window, opener, cx);
            window.set_window_title(&title);
            cx.new(|cx| {
                let focus = cx.focus_handle();
                window.focus(&focus, cx);
                DetachedPanel {
                    dock,
                    id: panel,
                    content,
                    scroll,
                    pad,
                    focus,
                    _bounds: cx.observe_window_bounds(window, Self::window_moved),
                }
            })
        });
        let id = id.to_owned();
        cx.spawn(async move |this, cx| {
            let result = opening.await.map_err(|error| error.to_string());
            let opened = result.as_ref().ok().copied();
            let kept = this.update(cx, |this, cx| this.window_opened(&id, serial, result, cx));
            // Redocked, opened again or dropped while this window was opening.
            if !kept.unwrap_or(false)
                && let Some(handle) = opened
            {
                handle
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            }
        })
        .detach();
        cx.notify();
    }

    fn window_moved(
        panel: &mut DetachedPanel,
        window: &mut Window,
        cx: &mut Context<DetachedPanel>,
    ) {
        panel.moved(window, cx);
    }

    /// Returns whether the dock still wants this window.
    fn window_opened(
        &mut self,
        id: &str,
        serial: u64,
        result: Result<WindowHandle<DetachedPanel>, String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let current = self.detached.get_mut(id);
        let Some(detached) = current.filter(|detached| detached.opening == serial) else {
            return false;
        };
        match result {
            Ok(handle) => {
                detached.window = Some(handle);
                cx.emit(DockViewEvent::Detached { id: id.to_owned() });
            }
            Err(reason) => {
                self.detached.remove(id);
                cx.emit(DockViewEvent::DetachFailed {
                    id: id.to_owned(),
                    reason,
                });
            }
        }
        cx.notify();
        true
    }

    /// The remembered place while a display still shows it, else centered on this window.
    fn window_place(
        &self,
        id: &str,
        window: &Window,
        cx: &App,
    ) -> (Option<DisplayId>, Option<Bounds<Pixels>>) {
        let displays = cx.displays();
        let areas: Vec<[f64; 4]> = displays
            .iter()
            .map(|display| {
                let bounds = display.visible_bounds();
                let (origin, size) = (bounds.origin, bounds.size);
                [origin.x, origin.y, size.width, size.height].map(number)
            })
            .collect();
        let index = |id: DisplayId| displays.iter().position(|display| display.id() == id);
        let home = window.display(cx).and_then(|display| index(display.id()));
        let last = self.displays.get(id).copied().and_then(index);
        let remembered = self.windows.get(id);
        let place = remembered
            .and_then(|place| place.resolve(&areas, last.or(home)))
            .or_else(|| {
                let owner = geometry_of(window.bounds())?;
                let at = home.unwrap_or_default();
                Some((
                    at,
                    WindowGeometry::centered_on(&owner).within(*areas.get(at)?),
                ))
            });
        let Some((at, place)) = place else {
            return (None, None);
        };
        let bounds = Bounds::new(
            point(length(place.left), length(place.top)),
            size(length(place.width), length(place.height)),
        );
        (Some(displays[at].id()), Some(bounds))
    }

    fn remember_window(&mut self, id: &str, geometry: WindowGeometry, cx: &mut Context<Self>) {
        if self.windows.get(id) != Some(&geometry) {
            self.windows.insert(id.to_owned(), geometry);
            cx.emit(DockViewEvent::WindowMoved {
                id: id.to_owned(),
                geometry,
            });
        }
    }

    /// Brings a detached panel back and closes its window.
    pub fn redock(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(detached) = self.detached.remove(id) else {
            return;
        };
        if let Some(handle) = detached.window {
            // Deferred, since the request may come from inside the window that closes.
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, _| window.remove_window())
                    .ok();
            });
        }
        cx.emit(DockViewEvent::Redocked { id: id.to_owned() });
        cx.notify();
    }

    pub fn redock_all(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.detached.keys().cloned().collect();
        for id in ids {
            self.redock(&id, cx);
        }
    }

    pub(super) fn title_window(&self, id: &str, cx: &mut App) {
        let title: SharedString = self.title(id);
        if let Some(handle) = self.detached.get(id).and_then(|detached| detached.window) {
            cx.defer(move |cx| {
                handle
                    .update(cx, |_, window, cx| {
                        window.set_window_title(&title);
                        cx.notify();
                    })
                    .ok();
            });
        }
    }

    /// Redocks a panel whose window the user closed. Closing the dock's window closes them all.
    pub(super) fn watch_windows(window: &Window, cx: &mut Context<Self>) -> Subscription {
        let this = cx.weak_entity();
        let home = window.window_handle().window_id();
        cx.on_window_closed(move |cx, closed| {
            this.update(cx, |this, cx| {
                if closed == home {
                    this.redock_all(cx);
                    return;
                }
                let id = this.detached.iter().find_map(|(id, detached)| {
                    (detached.window?.window_id() == closed).then(|| id.clone())
                });
                if let Some(id) = id {
                    this.redock(&id, cx);
                }
            })
            .ok();
        })
    }

    pub(super) fn close_windows(&mut self, cx: &mut App) {
        for (_, detached) in self.detached.drain() {
            if let Some(handle) = detached.window {
                cx.defer(move |cx| {
                    handle
                        .update(cx, |_, window, _| window.remove_window())
                        .ok();
                });
            }
        }
    }
}
