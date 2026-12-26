use super::*;
use crate::hooks::floating_bounds;
use gpui::{
    AnyWindowHandle, Div, Entity, Hitbox, HitboxBehavior, MouseExitEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Size, Subscription, WeakEntity, WindowId, canvas, div, px, size,
};

pub(super) const GAP: f32 = 8.;
pub(super) const INSET: f32 = 12.;
const TRAY: f32 = 320.;
const INITIAL_CARD_HEIGHT: f32 = 52.;
const CONSOLE: f32 = 400.;
pub(super) const LINE: f32 = 24.;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Panel {
    Card(u64),
    Fold,
    Console,
    Top,
    Stack,
    Warm,
}

/// A panel, its window and whether that window is a native popup.
pub(super) type Hover = (Panel, AnyWindowHandle, bool);

/// A window that paints the center.
pub(super) struct Mount {
    /// Held by the painted listeners, so GPUI releases it once a frame leaves the center out.
    painted: WeakEntity<()>,
    pointer: Pointer,
    _visible: Subscription,
}

/// Whether the pointer is in a window. GPUI keeps its last position after it leaves, so a later
/// frame would hover the panel again.
#[derive(Default)]
pub(super) struct Pointer {
    pub inside: bool,
    /// Windows and Linux report the window under the pointer. X11 also does so without a move.
    /// Trust its loss only after a report.
    reported: bool,
}

impl Pointer {
    pub fn enter(&mut self, hovered: bool) {
        self.inside = true;
        self.reported |= hovered;
    }

    pub fn over(&mut self, hovered: bool) -> bool {
        if hovered {
            self.enter(true);
        }
        self.inside && (hovered || !self.reported)
    }
}

/// On macOS GPUI reports window activation instead, which popups never have.
fn window_hovered(w: &Window) -> bool {
    !cfg!(target_os = "macos") && w.is_window_hovered()
}

impl NoticeCenter {
    pub(super) fn shows(&self, &(panel, handle, native): &Hover) -> bool {
        self.owns(handle, native) && self.panels(false).contains(&panel)
    }

    fn hover(&mut self, hover: Hover, over: bool, cx: &mut Context<Self>) {
        let changed = if over && self.shows(&hover) {
            self.hovered.insert(hover)
        } else {
            self.hovered.remove(&hover)
        };
        if changed {
            self.refresh(cx);
        }
    }

    fn leave(&mut self, window: WindowId, cx: &mut Context<Self>) {
        if let Some(m) = self.mounts.get_mut(&window) {
            m.pointer.inside = false;
        }
        let before = self.hovered.len();
        self.hovered.retain(|(_, w, _)| w.window_id() != window);
        if self.hovered.len() != before {
            self.refresh(cx);
        }
    }

    /// Forgets the window once its painted listeners go. An inline center then waits for a
    /// move or hover report. A new popup trusts the pointer position it starts with.
    fn mount(&mut self, native: bool, w: &mut Window, cx: &mut Context<Self>) -> Entity<()> {
        let id = w.window_handle().window_id();
        if let Some(painted) = self.mounts.get(&id).and_then(|m| m.painted.upgrade()) {
            return painted;
        }
        let painted = cx.new(|_| ());
        let entity = painted.entity_id();
        cx.observe_release(&painted, move |s, _, cx| {
            if s.mounts
                .get(&id)
                .is_some_and(|m| m.painted.entity_id() == entity)
            {
                s.mounts.remove(&id);
                s.leave(id, cx);
            }
        })
        .detach();
        // A popup can be painted before it is shown, so read the pointer again then.
        let visible = cx.observe_window_visibility(w, move |s, _, w, cx| {
            if w.is_visible() {
                cx.notify();
            } else {
                s.leave(id, cx);
            }
        });
        let mount = Mount {
            _visible: visible,
            painted: painted.downgrade(),
            pointer: Pointer {
                inside: native,
                ..Default::default()
            },
        };
        self.mounts.insert(id, mount);
        painted
    }

    fn pointer_over(&mut self, w: &Window, cx: &App) -> bool {
        if cx.has_active_drag() || !w.is_visible() {
            return false;
        }
        self.mounts
            .get_mut(&w.window_handle().window_id())
            .is_some_and(|m| m.pointer.over(window_hovered(w)))
    }

    /// Follows the pointer into and out of the window, even while no notice is shown. Goes before
    /// the panels, which read the result.
    pub(super) fn presence(
        &self,
        native: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, _, w, cx| {
                let id = w.window_handle().window_id();
                let Ok(painted) = weak.update(cx, |s, cx| s.mount(native, w, cx)) else {
                    return;
                };
                let center = weak.clone();
                let dropped = weak.clone();
                w.on_mouse_event(move |_: &MouseMoveEvent, phase, w, cx| {
                    let _painted = &painted;
                    if phase.capture() {
                        center
                            .update(cx, |s, cx| {
                                let Some(m) = s.mounts.get_mut(&id) else {
                                    return;
                                };
                                // GPUI does not say where a dragged file leaves the window.
                                if cx.has_active_drag() {
                                    m.pointer.inside = false;
                                } else {
                                    m.pointer.enter(window_hovered(w));
                                }
                            })
                            .ok();
                    }
                });
                // The drag ends after this event, and the next frame reads the hit test.
                w.on_mouse_event(move |_: &MouseUpEvent, phase, w, cx| {
                    if phase.capture() && cx.has_active_drag() {
                        dropped
                            .update(cx, |s, _| {
                                if let Some(m) = s.mounts.get_mut(&id) {
                                    m.pointer.enter(window_hovered(w));
                                }
                            })
                            .ok();
                    }
                });
                w.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase.capture() {
                        weak.update(cx, |s, cx| {
                            s.leave(id, cx);
                        })
                        .ok();
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    /// Reads the hit test instead of `on_hover`, which misses the pointer leaving the window.
    fn track_hover(
        &self,
        panel: Panel,
        hitbox: Hitbox,
        native: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = w.window_handle();
        let hover = (panel, handle, native);
        let weak = cx.weak_entity();
        let read = move |w: &mut Window, cx: &mut App| {
            weak.update(cx, |s, cx| {
                let over = s.pointer_over(w, cx) && hitbox.is_hovered_at(w.mouse_position(), w);
                s.hover(hover, over, cx);
            })
            .ok();
        };
        // The hit test covers this panel only once the frame is drawn.
        w.defer(cx, read.clone());
        w.on_mouse_event(move |_: &MouseMoveEvent, phase, w, cx| {
            if phase.capture() {
                read(w, cx);
            }
        });
    }

    pub(super) fn panels(&self, top: bool) -> Vec<Panel> {
        let config = self.queue.config();
        let items = self.queue.items();
        match config.style {
            Style::Top if self.morph.visible() => vec![Panel::Top],
            Style::Console if !items.is_empty() => vec![Panel::Console],
            Style::Tray => {
                let hidden = items.len().saturating_sub(config.tray_visible);
                let mut panels = Vec::new();
                if hidden > 0 {
                    panels.push(Panel::Fold);
                }
                panels.extend(items[hidden..].iter().map(|i| Panel::Card(i.notice.id)));
                if top {
                    panels.reverse();
                }
                panels
            }
            _ => vec![],
        }
    }
    pub(super) fn tail(&self) -> &[Item] {
        let items = self.queue.items();
        &items[items
            .len()
            .saturating_sub(self.queue.config().console_lines)..]
    }
    pub(super) fn dimensions(&self, panel: Panel) -> Size<Pixels> {
        let (width, height) = match panel {
            Panel::Console => (CONSOLE, LINE * (self.tail().len() + 1) as f32),
            Panel::Top => self.morph.frame(),
            Panel::Fold => (TRAY, LINE),
            Panel::Card(_) | Panel::Stack => (TRAY, INITIAL_CARD_HEIGHT),
            Panel::Warm => (1., 1.),
        };
        size(px(width), px(height))
    }

    pub(super) fn panel(
        &self,
        panel: Panel,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let t = self.appearance.palette.unwrap_or_else(|| theme(cx));
        let mut ids = Vec::new();
        let weak = cx.weak_entity();
        let handle = w.window_handle();
        let native = self.native.is_some();
        let child = match panel {
            Panel::Fold => self
                .clear_row(
                    format!(
                        "{} earlier",
                        self.queue
                            .items()
                            .len()
                            .saturating_sub(self.queue.config().tray_visible)
                    ),
                    "Clear all",
                    t,
                    cx,
                )
                .into_any_element(),
            Panel::Card(id) => {
                let item = self.queue.items().iter().find(|i| i.notice.id == id)?;
                if !item.delivered() {
                    ids.push(id);
                }
                match self.card(item, t, w, cx) {
                    Some(card) => card,
                    None => {
                        // Without a panel nothing reports that the pointer left it.
                        w.defer(cx, move |_, cx| {
                            weak.update(cx, |s, cx| {
                                let left = s.hovered.remove(&(panel, handle, native));
                                let resized = native
                                    && s.owns(handle, true)
                                    && s.native.as_mut().is_some_and(|w| w.measure_empty(panel));
                                if left {
                                    s.refresh(cx);
                                } else if resized {
                                    s.close_empty(panel, cx);
                                }
                            })
                            .ok();
                        });
                        return None;
                    }
                }
            }
            Panel::Console => {
                ids.extend(
                    self.tail()
                        .iter()
                        .filter(|i| !i.delivered())
                        .map(|i| i.notice.id),
                );
                self.console(t, cx).into_any_element()
            }
            Panel::Top => {
                if let Some(item) = self.queue.latest()
                    && !item.delivered()
                    && self.queue.drip() == Drip::Open
                {
                    ids.push(item.notice.id);
                }
                self.drip(w, cx)
            }
            _ => return None,
        };
        let root = div()
            .id(format!("panel-{panel:?}"))
            .flex_none()
            .w_full()
            .relative()
            .child(child)
            .child(
                canvas(
                    |bounds, w, _| w.insert_hitbox(bounds, HitboxBehavior::Normal),
                    move |bounds, hitbox, w, cx| {
                        weak.update(cx, |s, cx| {
                            s.track_hover(panel, hitbox, native, w, cx);
                            // Nothing else reports a preference change while a transition runs.
                            if s.reduce_motion != cx.reduce_motion() {
                                let weak = cx.weak_entity();
                                cx.defer(move |cx| {
                                    weak.update(cx, |s, cx| s.refresh(cx)).ok();
                                });
                            }
                        })
                        .ok();
                        if bounds.size.height <= px(0.)
                            || bounds.size.width <= px(0.)
                            || (!native && ids.is_empty())
                        {
                            return;
                        }
                        w.defer(cx, move |_, cx| {
                            weak.update(cx, |s, cx| {
                                if !s.owns(handle, native) {
                                    return;
                                }
                                if let Some(windows) = &mut s.native
                                    && windows.measure(panel, bounds.size.height)
                                {
                                    s.refresh(cx);
                                    return;
                                }
                                if !ids.is_empty() {
                                    for id in ids {
                                        s.queue_mut(cx).painted(id, now(cx));
                                    }
                                    s.refresh(cx);
                                }
                            })
                            .ok();
                        });
                    },
                )
                .absolute()
                .inset_0(),
            );
        Some(root.into_any_element())
    }

    pub(super) fn stack(
        &mut self,
        top: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let tail = self.queue.items().last().map(|i| (top, i.notice.id));
        if tail != self.last_tail {
            if top {
                self.scroll.set_offset(Default::default());
            } else {
                self.scroll.scroll_to_bottom();
            }
        }
        self.last_tail = tail;
        div()
            .id("notice-stack")
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap(px(GAP))
            .children(
                self.panels(top)
                    .into_iter()
                    .filter_map(|p| self.panel(p, w, cx)),
            )
    }
}

impl Render for NoticeCenter {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let config = self.queue.config();
        let p = config.placement(false, false);
        let Some(panel) = self
            .panels(p.top)
            .first()
            .copied()
            .filter(|_| self.native.is_none())
        else {
            return div().child(self.presence(false, cx)).into_any_element();
        };
        let bounds = floating_bounds(w, cx);
        let gap = if panel == Panel::Top {
            px(0.)
        } else {
            px(INSET)
        };
        let width = self
            .dimensions(panel)
            .width
            .min((bounds.size.width - gap * 2.).max(px(0.)));
        let left = match p.side {
            Side::Left => bounds.left() + gap,
            Side::Right => bounds.right() - gap - width,
            Side::Center => bounds.center().x - width / 2.,
        };
        let (anchor, y) = if p.top {
            (gpui::Anchor::TopLeft, bounds.top() + gap)
        } else {
            (gpui::Anchor::BottomLeft, bounds.bottom() - gap)
        };
        let stack = self
            .stack(p.top, w, cx)
            .w(width)
            .max_h((bounds.size.height - gap * 2.).max(px(0.)));
        let layer = gpui::anchored()
            .anchor(anchor)
            .position(gpui::point(left, y))
            .snap_to_window()
            .child(stack);
        div()
            .child(self.presence(false, cx))
            .child(gpui::deferred(layer).with_priority(1))
            .into_any_element()
    }
}
