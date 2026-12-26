use super::*;
use crate::hooks::floating_bounds;
use gpui::{Div, Pixels, Size, canvas, div, px, size};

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

impl NoticeCenter {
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
            .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
            .on_hover(cx.listener(move |s, over: &bool, _, cx| {
                if s.owns(handle, native) {
                    if *over {
                        s.hovered = Some((panel, handle, native));
                    } else if s.hovered == Some((panel, handle, native)) {
                        s.hovered = None;
                    } else {
                        return;
                    }
                    s.queue_mut(cx).pause(*over, now(cx));
                    s.refresh(cx);
                }
            }))
            .when(native || !ids.is_empty(), |root| {
                root.child(
                    canvas(
                        |_, _, _| (),
                        move |bounds, _, w, cx| {
                            if bounds.size.height <= px(0.) || bounds.size.width <= px(0.) {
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
                                        if let Some(windows) = &mut s.native
                                            && windows.measure(panel, bounds.size.height)
                                        {
                                            s.refresh(cx);
                                            return;
                                        }
                                        if !ids.is_empty() {
                                            for id in ids {
                                                s.queue.painted(id, now(cx));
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
                })
                .into_any_element(),
        )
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
            return div().into_any_element();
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
        gpui::deferred(layer).with_priority(1).into_any_element()
    }
}
