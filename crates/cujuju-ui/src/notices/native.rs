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
        matches!(panel, Panel::Card(_))
            && self.heights.insert(panel, height.ceil()) != Some(height.ceil())
    }
    fn matches(&self, panel: Panel, token: &Rc<()>) -> bool {
        self.slots
            .get(&panel)
            .is_some_and(|s| Rc::ptr_eq(&s.token, token))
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
                if panel == Panel::Stack {
                    let top = s.native.as_ref().unwrap().top;
                    return s.stack(top, w, cx).size_full().into_any_element();
                }
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .child(s.panel(panel, w, cx))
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
        self.queue.pause(false, now(cx));
        self.refresh(cx);
        true
    }
    pub fn warm(&mut self, cx: &mut Context<Self>) {
        if let Some(w) = &mut self.native {
            w.warm = true;
            w.lost = false;
            self.sync_windows(cx);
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
            self.queue.gone(now(cx));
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
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                display_id: Some(display.id()),
                kind: WindowKind::PopUp,
                titlebar: None,
                focus: false,
                show: panel != Panel::Warm,
                window_background: WindowBackgroundAppearance::Transparent,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                ..Default::default()
            };
            spawn_popup(panel, token, options, cx);
        }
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
                cx.observe(&center, |_, _, cx| cx.notify()).detach();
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
