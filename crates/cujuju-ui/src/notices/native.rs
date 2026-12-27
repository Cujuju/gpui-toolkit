use super::{
    surface::{GAP, INSET, Panel},
    *,
};
use gpui::{
    AnyWindowHandle, Bounds, DisplayId, Pixels, WeakEntity, WindowBackgroundAppearance,
    WindowBounds, WindowId, WindowKind, WindowOptions, div, point, px,
};
use std::rc::Rc;

pub fn supports_overlay(cx: &App) -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
        || (cfg!(target_os = "linux") && cx.compositor_name().eq_ignore_ascii_case("x11"))
}

#[derive(Default)]
pub(super) struct Windows {
    slots: HashMap<Panel, Slot>,
    heights: HashMap<Panel, Pixels>,
    /// A hidden probe of the closed cards is scheduled.
    probing: bool,
    pub lost: bool,
    warm: bool,
    top: bool,
    display: Option<DisplayId>,
}

struct Slot {
    token: Rc<()>,
    bounds: Bounds<Pixels>,
    display: DisplayId,
    handle: Option<AnyWindowHandle>,
}

fn close(handle: AnyWindowHandle, cx: &mut App) {
    cx.defer(move |cx| {
        handle.update(cx, |_, w, _| w.remove_window()).ok();
    });
}

impl Windows {
    pub fn close(self, cx: &mut App) {
        for handle in self.slots.values().filter_map(|s| s.handle) {
            close(handle, cx);
        }
    }
    pub fn measure(&mut self, panel: Panel, height: Pixels) -> bool {
        let height = height.max(px(0.)).ceil();
        matches!(panel, Panel::Card(_)) && self.heights.insert(panel, height) != Some(height)
    }
    /// Notes whether a card rendered anything. Returns true if its space must close.
    pub fn rendered(&mut self, panel: Panel, empty: bool) -> bool {
        if empty {
            return self.measure(panel, px(0.));
        }
        if self.is_empty(panel) {
            self.heights.remove(&panel);
        }
        false
    }
    fn is_empty(&self, panel: Panel) -> bool {
        self.heights.get(&panel).is_some_and(|h| *h <= px(0.))
    }
    fn matches(&self, panel: Panel, token: &Rc<()>) -> bool {
        self.slots
            .get(&panel)
            .is_some_and(|s| Rc::ptr_eq(&s.token, token))
    }
    #[cfg(test)]
    pub fn slot_bounds(&self, panel: Panel) -> Option<Bounds<Pixels>> {
        self.slots.get(&panel).map(|s| s.bounds)
    }
}

/// Hidden render-pass probe at card popup dimensions so custom renderers run in a valid render context.
struct Probe {
    owner: WeakEntity<NoticeCenter>,
    panels: Vec<Panel>,
    ran: bool,
}
impl Render for Probe {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.ran {
            return div();
        }
        self.ran = true;
        close(w.window_handle(), cx);
        let panels = std::mem::take(&mut self.panels);
        let restored = self
            .owner
            .update(cx, |s, cx| {
                let active = s.panels(false);
                let Some(windows) = s.native.as_ref() else {
                    return Vec::new();
                };
                let t = s.appearance.palette.unwrap_or_else(|| theme(w, cx));
                panels
                    .into_iter()
                    .filter(|panel| {
                        let Panel::Card(id) = *panel else {
                            return false;
                        };
                        active.contains(panel)
                            && windows.is_empty(*panel)
                            && s.queue
                                .items()
                                .iter()
                                .find(|i| i.notice.id == id)
                                .is_some_and(|item| s.card(item, t, w, cx).is_some())
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !restored.is_empty() {
            let owner = self.owner.clone();
            cx.defer(move |cx| {
                owner
                    .update(cx, |s, cx| {
                        if let Some(windows) = &mut s.native {
                            for panel in restored {
                                windows.heights.remove(&panel);
                            }
                            s.update_own(cx);
                        }
                    })
                    .ok();
            });
        }
        div()
    }
}

/// A separate popup per painted rectangle leaves the desktop interactive in the gaps.
struct Popup {
    owner: WeakEntity<NoticeCenter>,
    panel: Panel,
}
impl Render for Popup {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let handle = w.window_handle();
        let panel = self.panel;
        self.owner
            .update(cx, |s, cx| {
                if !s.owns(handle, true) {
                    return div().into_any_element();
                }
                let content = if panel == Panel::Stack {
                    let top = s.native.as_ref().unwrap().top;
                    Some(s.stack(top, w, cx).size_full().into_any_element())
                } else {
                    s.panel(panel, w, cx)
                };
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(s.presence(true, cx))
                    .children(content)
                    .into_any_element()
            })
            .unwrap_or_else(|_| div().into_any_element())
    }
}

impl NoticeCenter {
    /// Returns false when the desktop cannot position popups. The host can select system delivery.
    pub fn set_native(
        &mut self,
        enabled: bool,
        display: Option<DisplayId>,
        cx: &mut Context<Self>,
    ) -> bool {
        if enabled && !supports_overlay(cx) {
            return false;
        }
        if enabled {
            self.native.get_or_insert_default().display = display;
        } else if let Some(w) = self.native.take() {
            w.close(cx);
        }
        self.refresh(cx);
        true
    }
    pub fn warm(&mut self, cx: &mut Context<Self>) {
        if let Some(w) = &mut self.native {
            w.warm = true;
            let recovered = std::mem::take(&mut w.lost);
            self.sync_windows(cx);
            if recovered {
                // Notifications while the windows were lost checked nothing.
                self.probe_empty(cx);
            }
        }
    }
    pub(super) fn owns(&self, handle: AnyWindowHandle, native: bool) -> bool {
        match &self.native {
            Some(w) => native && w.slots.values().any(|s| s.handle == Some(handle)),
            None => !native,
        }
    }
    pub(super) fn closed(&mut self, id: WindowId, cx: &mut Context<Self>) {
        if let Some(w) = &self.native
            && w.slots
                .values()
                .any(|s| s.handle.is_some_and(|h| h.window_id() == id))
        {
            self.lost(cx);
        }
    }
    fn lost(&mut self, cx: &mut Context<Self>) {
        if let Some(w) = &mut self.native {
            w.lost = true;
            self.queue_mut(cx).gone(now(cx));
            self.refresh(cx);
        }
    }

    pub(super) fn sync_windows(&mut self, cx: &mut Context<Self>) {
        let Some(windows) = self.native.as_ref() else {
            return;
        };
        let Some(display) = windows
            .display
            .and_then(|id| cx.find_display(id))
            .or_else(|| cx.primary_display())
        else {
            return;
        };
        let area = display.visible_bounds();
        let full = display.bounds();
        let position = self
            .queue
            .config()
            .placement(area.top() > full.top(), area.left() > full.left());
        let mut panels = self.panels(position.top);
        if !position.top {
            panels.reverse();
        }
        let mut desired = HashMap::new();
        let mut offset = px(0.);
        if !windows.lost && self.queue.config().delivery != Delivery::System {
            if panels.is_empty() && windows.warm {
                panels.push(Panel::Warm);
            }
            for panel in panels {
                let mut dim = self.dimensions(panel);
                if let Some(height) = windows.heights.get(&panel) {
                    if *height <= px(0.) {
                        continue;
                    }
                    dim.height = *height;
                }
                let gap = if panel == Panel::Top {
                    px(0.)
                } else {
                    px(INSET)
                };
                let room = area.inset(gap);
                if room.size.width <= px(0.) || room.size.height <= px(0.) {
                    break;
                }
                let overflow = offset + dim.height > room.size.height;
                if overflow {
                    desired.clear();
                    offset = px(0.);
                    dim.height = room.size.height;
                }
                dim.width = dim.width.min(room.size.width);
                let x = match position.side {
                    Side::Left => room.left(),
                    Side::Right => room.right() - dim.width,
                    Side::Center => room.center().x - dim.width / 2.,
                };
                let y = if position.top {
                    room.top() + offset
                } else {
                    room.bottom() - offset - dim.height
                };
                let bounds = Bounds::new(point(x.round(), y.round()), dim);
                if overflow {
                    desired.insert(Panel::Stack, bounds);
                    break;
                }
                desired.insert(panel, bounds);
                offset += dim.height + px(GAP);
            }
        }
        let windows = self.native.as_mut().unwrap();
        windows.top = position.top;
        if !self.queue.items().is_empty() {
            windows.warm = false;
        }
        windows.heights.retain(|panel, _| {
            self.queue
                .items()
                .iter()
                .any(|i| *panel == Panel::Card(i.notice.id))
        });
        windows.slots.retain(|panel, slot| {
            if desired.get(panel) == Some(&slot.bounds) && slot.display == display.id() {
                return true;
            }
            if let Some(handle) = slot.handle {
                close(handle, cx);
            }
            false
        });
        for (panel, bounds) in desired {
            if windows.slots.contains_key(&panel) {
                continue;
            }
            let token = Rc::new(());
            windows.slots.insert(
                panel,
                Slot {
                    bounds,
                    display: display.id(),
                    handle: None,
                    token: token.clone(),
                },
            );
            let options = popup_options(bounds, display.id(), panel != Panel::Warm);
            spawn_popup(panel, token, options, cx);
        }
    }

    /// Checks closed cards again after a notification. A stack that is about to close still counts
    /// as open here, so the deferred part looks for one.
    pub(super) fn probe_empty(&mut self, cx: &mut Context<Self>) {
        let card_dim = self.dimensions(Panel::Card(0));
        let Some(windows) = self.native.as_mut() else {
            return;
        };
        if windows.probing || !windows.heights.keys().any(|p| windows.is_empty(*p)) {
            return;
        }
        windows.probing = true;
        let weak = cx.weak_entity();
        let preferred_display = windows.display;
        cx.defer(move |cx| {
            let panels = weak
                .update(cx, |s, _| {
                    let active = s.panels(false);
                    let Some(windows) = &mut s.native else {
                        return Vec::new();
                    };
                    windows.probing = false;
                    if windows.lost
                        || windows.slots.contains_key(&Panel::Stack)
                        || s.queue.config().delivery == Delivery::System
                    {
                        return Vec::new();
                    }
                    active
                        .into_iter()
                        .filter(|p| windows.is_empty(*p))
                        .collect()
                })
                .unwrap_or_default();
            if panels.is_empty() {
                return;
            }
            let Some(display) = preferred_display
                .and_then(|id| cx.find_display(id))
                .or_else(|| cx.primary_display())
            else {
                return;
            };
            let room = display.visible_bounds().inset(px(INSET));
            if room.size.width <= px(0.) || room.size.height <= px(0.) {
                return;
            }
            let dim = gpui::size(
                card_dim.width.min(room.size.width),
                card_dim.height.min(room.size.height),
            );
            let options = popup_options(Bounds::new(room.origin, dim), display.id(), false);
            cx.open_window(options, move |_, cx| {
                cx.new(|_| Probe {
                    owner: weak,
                    panels,
                    ran: false,
                })
            })
            .detach();
        });
    }
}

fn popup_options(bounds: Bounds<Pixels>, display_id: DisplayId, show: bool) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id: Some(display_id),
        kind: WindowKind::PopUp,
        titlebar: None,
        focus: false,
        show,
        window_background: WindowBackgroundAppearance::Transparent,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    }
}

fn spawn_popup(
    panel: Panel,
    token: Rc<()>,
    options: WindowOptions,
    cx: &mut Context<NoticeCenter>,
) {
    let owner = cx.weak_entity();
    let current = token.clone();
    let open = cx.open_window(options, move |w, cx| {
        let handle = w.window_handle();
        let valid = owner
            .update(cx, |s, _| {
                let Some(w) = s.native.as_mut().filter(|w| w.matches(panel, &current)) else {
                    return false;
                };
                w.slots.get_mut(&panel).unwrap().handle = Some(handle);
                true
            })
            .unwrap_or(false);
        if !valid {
            close(handle, cx);
        }
        cx.new(|cx| {
            if let Some(center) = owner.upgrade() {
                let repaint = center.read(cx).repaint.clone();
                cx.observe(&center, |_, _, cx| cx.notify()).detach();
                cx.observe(&repaint, |_, _, cx| cx.notify()).detach();
            }
            Popup { owner, panel }
        })
    });
    cx.spawn(async move |weak, cx| {
        if let Err(error) = open.await {
            eprintln!("Notice window failed: {error}");
            weak.update(cx, |s, cx| {
                if s.native.as_ref().is_some_and(|w| w.matches(panel, &token)) {
                    s.lost(cx);
                }
            })
            .ok();
        }
    })
    .detach();
}
