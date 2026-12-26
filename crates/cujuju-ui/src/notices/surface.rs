use super::*;
use crate::hooks::floating_bounds;
use gpui::{
    AnyWindowHandle, Div, Hitbox, HitboxBehavior, MouseExitEvent, MouseMoveEvent, Pixels, Size,
    WindowId, canvas, div, px, size,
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

/// Whether the pointer is still in a window. GPUI keeps its last position after it leaves, so a
/// later frame would hover the panel again.
#[derive(Default)]
pub(super) struct Pointer {
    exited: bool,
    /// Windows and Linux report the window under the pointer. Trust its loss only after a report.
    reported: bool,
}

impl Pointer {
    fn inside(&mut self, w: &Window) -> bool {
        // On macOS this reads window activation, which popups never have.
        if cfg!(target_os = "macos") {
            return !self.exited;
        }
        let hovered = w.is_window_hovered();
        self.reported |= hovered;
        !self.exited && (hovered || !self.reported)
    }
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

    pub(super) fn leave(&mut self, window: WindowId, cx: &mut Context<Self>) {
        let before = self.hovered.len();
        self.hovered.retain(|(_, w, _)| w.window_id() != window);
        if self.hovered.len() != before {
            self.refresh(cx);
        }
    }

    /// Notes when the pointer leaves and enters the window, even while no notice is shown. Goes
    /// before the panels, which read the result.
    pub(super) fn presence(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let weak = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                let id = w.window_handle().window_id();
                let center = weak.clone();
                w.on_mouse_event(move |_: &MouseMoveEvent, phase, _, cx| {
                    if phase.capture() {
                        center
                            .update(cx, |s, _| s.pointers.entry(id).or_default().exited = false)
                            .ok();
                    }
                });
                w.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                    if phase.capture() {
                        weak.update(cx, |s, cx| {
                            s.pointers.entry(id).or_default().exited = true;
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
        &mut self,
        panel: Panel,
        hitbox: Hitbox,
        native: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let handle = w.window_handle();
        let id = handle.window_id();
        let hover = (panel, handle, native);
        let over = self.pointers.entry(id).or_default().inside(w) && hitbox.should_handle_scroll(w);
        if over != self.hovered.contains(&hover) {
            let weak = cx.weak_entity();
            cx.defer(move |cx| {
                weak.update(cx, |s, cx| s.hover(hover, over, cx)).ok();
            });
        }
        let weak = cx.weak_entity();
        w.on_mouse_event(move |_: &MouseMoveEvent, phase, w, cx| {
            if phase.capture() {
                weak.update(cx, |s, cx| {
                    let pointer = s.pointers.entry(id).or_default();
                    let over = pointer.inside(w) && hitbox.should_handle_scroll(w);
                    s.hover(hover, over, cx);
                })
                .ok();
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
                        if native {
                            w.defer(cx, move |_, cx| {
                                weak.update(cx, |s, cx| {
                                    if s.owns(handle, true)
                                        && let Some(windows) = &mut s.native
                                        && windows.measure_empty(panel)
                                    {
                                        s.refresh(cx);
                                    }
                                })
                                .ok();
                            });
                        }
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
        let weak = cx.weak_entity();
        let handle = w.window_handle();
        let native = self.native.is_some();
        div()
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
            )
            .into_any_element()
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
            return div().child(self.presence(cx)).into_any_element();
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
            .child(self.presence(cx))
            .child(gpui::deferred(layer).with_priority(1))
            .into_any_element()
    }
}
