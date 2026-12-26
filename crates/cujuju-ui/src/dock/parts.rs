//! Pieces shared by headers, column titles, rail buttons and floating panels.
use super::label::{Glyph, glyph};
use super::metrics::{BADGE_DOT, BUTTON_RADIUS, RADIUS, Surfaces};
use super::view::{Dock, Spot};
use crate::hooks::measure;
use crate::theme::theme;
use crate::tiling::no_drag;
use gpui::{
    AnyElement, AnyView, App, Context, Edges, FontWeight, IntoElement, Pixels, Render, Role,
    SharedString, Window, div, prelude::*, px,
};

pub(super) const PINNED_HINT: &str = "Pinned — stays open when another panel is opened";
pub(super) const PIN_HINT: &str = "Pin — keep open when another panel is opened";
pub(super) const PIN_FLYOUT_HINT: &str = "Pin — dock this panel as a column instead of a flyout";
pub(super) const DETACH_HINT: &str = "Open in a new window";
pub(super) const ATTACH_HINT: &str = "Dock this panel";
const CLOSE_HINT: &str = "Close";
const BUTTON_HOVER_TINT: f32 = 0.08;

/// The bare text shown on hover.
struct Hint(SharedString);

impl Render for Hint {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme(cx);
        div()
            .px_2()
            .py_1()
            .rounded(RADIUS)
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_color(theme.text)
            .text_xs()
            .shadow_md()
            .child(self.0.clone())
    }
}

pub(super) fn hint(text: SharedString) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |_, cx| cx.new(|_| Hint(text.clone())).into()
}

/// Which title bar a panel's controls sit in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Bar {
    Header,
    Column,
    Leaf,
    Flyout,
}

/// Names a title bar, so its controls react to a hover anywhere on it.
pub(super) fn bar_group(id: &str) -> SharedString {
    format!("bar-{id}").into()
}

impl Dock {
    /// Records where the parent is laid out. The parent must be positioned.
    pub(super) fn track(&self, spot: Spot, cx: &Context<Self>) -> impl IntoElement + use<> {
        let dock = cx.weak_entity();
        measure(move |measured, _, cx| {
            dock.update(cx, |this, _| this.spots.insert(spot, measured.bounds))
                .ok();
        })
    }

    /// Records the parent's outer box, since tracking sees the box inside its borders.
    pub(super) fn track_outer(
        &self,
        spot: Spot,
        borders: Edges<Pixels>,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let dock = cx.weak_entity();
        measure(move |measured, _, cx| {
            let outer = measured.bounds.extend(borders);
            dock.update(cx, |this, _| this.spots.insert(spot, outer))
                .ok();
        })
    }

    pub(super) fn icon(&self, id: &str, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let icon = self.panels.get(id)?.look.icon.clone()?;
        let content = icon(window, cx);
        Some(div().flex().flex_none().child(content).into_any_element())
    }

    pub(super) fn count(&self, id: &str, cx: &App) -> Option<AnyElement> {
        let count = self.panels.get(id)?.look.count.clone()?;
        let (theme, metrics) = (theme(cx), self.metrics());
        Some(
            div()
                .flex_none()
                .px(metrics.badge_pad)
                .rounded_full()
                .bg(Surfaces::of(theme).count)
                .text_color(theme.muted)
                .text_size(metrics.badge_text)
                .line_height(metrics.badge_line)
                .child(count)
                .into_any_element(),
        )
    }

    pub(super) fn badge(&self, id: &str, cx: &App) -> Option<AnyElement> {
        let badge = self.panels.get(id)?.look.badge?;
        let color = badge.color(theme(cx), self.accent(id, cx));
        let selector = format!("badge-{id}");
        Some(
            div()
                .debug_selector(move || selector)
                .flex_none()
                .size(BADGE_DOT)
                .rounded_full()
                .bg(color)
                .into_any_element(),
        )
    }

    pub(super) fn title(&self, id: &str) -> SharedString {
        let title = self.panels.get(id).map(|entry| entry.look.title.clone());
        title.unwrap_or_else(|| id.to_owned().into())
    }

    /// Icon, title and count, with the title giving way first.
    pub(super) fn heading(
        &self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let title = div()
            .min_w_0()
            .truncate()
            .text_size(self.metrics().title)
            .font_weight(FontWeight::SEMIBOLD)
            .child(self.title(id))
            .into_any_element();
        self.icon(id, window, cx)
            .into_iter()
            .chain([title])
            .chain(self.count(id, cx))
            .collect()
    }

    /// Host actions, then the dock's own controls.
    pub(super) fn tail(
        &self,
        id: &str,
        bar: Bar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let metrics = self.metrics();
        let entry = self.panels.get(id);
        let actions = entry
            .and_then(|entry| entry.look.actions.clone())
            .filter(|_| bar != Bar::Flyout)
            .map(|actions| {
                let content = actions(window, cx);
                no_drag(div()).flex().items_center().child(content)
            });
        let spec = self.state.spec(id);
        let pinnable = spec.is_some_and(|spec| spec.pinnable) && bar != Bar::Leaf;
        let pinned = self.state.is_pinned(id);
        let closable = match spec.and_then(|spec| spec.closable) {
            Some(closable) => closable,
            None => bar != Bar::Header,
        };
        let closes = match bar {
            Bar::Header => closable && self.state.is_open(id),
            Bar::Column | Bar::Leaf => closable,
            Bar::Flyout => true,
        };
        let detachable = bar == Bar::Column && entry.is_some_and(|entry| entry.look.detachable);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(metrics.tiny_gap)
            .ml_auto()
            .children(actions)
            .when(pinnable, |tail| {
                let (icon, hint) = match (pinned, bar) {
                    (true, _) => (Glyph::Pin, PINNED_HINT),
                    (false, Bar::Flyout) => (Glyph::Unpinned, PIN_FLYOUT_HINT),
                    (false, _) => (Glyph::Unpinned, PIN_HINT),
                };
                let pin = self.control("pin", id, icon, hint, pinned, cx);
                // Unpinned pins stay out of the way until the bar is hovered.
                let pin = pin.when(!pinned, |pin| {
                    pin.opacity(0.)
                        .group_hover(bar_group(id), |style| style.opacity(1.))
                        .focus_visible(|style| style.opacity(1.))
                });
                let id = id.to_owned();
                tail.child(pin.aria_toggled(pinned.into()).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.edit(|state| state.toggle_pin(&id), cx);
                    },
                )))
            })
            .when(detachable, |tail| {
                let detached = self.is_detached(id);
                let (icon, hint) = if detached {
                    (Glyph::Attach, ATTACH_HINT)
                } else {
                    (Glyph::Detach, DETACH_HINT)
                };
                let button = self.control("detach", id, icon, hint, detached, cx);
                let id = id.to_owned();
                tail.child(button.on_click(cx.listener(move |this, _, window, cx| {
                    if this.is_detached(&id) {
                        this.redock(&id, cx);
                    } else {
                        this.detach(&id, window, cx);
                    }
                })))
            })
            .when(closes, |tail| {
                let close = self.control("close", id, Glyph::Close, CLOSE_HINT, false, cx);
                let id = id.to_owned();
                tail.child(
                    close.on_click(cx.listener(move |this, _, window, cx| match bar {
                        Bar::Flyout => this.dismiss(&id, window, cx),
                        Bar::Column => {
                            this.edit(|state| state.close_and_unpin(&id), cx);
                        }
                        Bar::Header | Bar::Leaf => {
                            this.edit(|state| state.set_open(&id, false), cx);
                        }
                    })),
                )
            })
            .into_any_element()
    }

    fn control(
        &self,
        kind: &'static str,
        id: &str,
        icon: Glyph,
        label: &'static str,
        lit: bool,
        cx: &App,
    ) -> gpui::Stateful<gpui::Div> {
        let (theme, metrics) = (theme(cx), self.metrics());
        let accent = self.accent(id, cx);
        let name = SharedString::from(format!("{kind}-{id}"));
        let selector = name.clone();
        let size = if kind == "pin" {
            metrics.pin
        } else {
            metrics.icon
        };
        let color = if lit { accent } else { theme.muted };
        no_drag(div().id(name))
            .debug_selector(move || selector.to_string())
            .role(Role::Button)
            .aria_label(label)
            .tooltip(hint(label.into()))
            .focusable()
            .tab_stop(true)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(metrics.button)
            .rounded(BUTTON_RADIUS)
            .border(px(1.))
            .border_color(gpui::transparent_black())
            .cursor_pointer()
            .hover(move |style| style.bg(theme.text.opacity(BUTTON_HOVER_TINT)))
            .focus_visible(move |style| style.border_color(accent))
            .child(glyph(icon, size, color.into()))
    }

    /// A panel's content box, or a note while the content is in its own window.
    pub(super) fn content(&self, id: &str, cx: &mut Context<Self>) -> AnyElement {
        let (theme, metrics) = (theme(cx), self.metrics());
        let Some(entry) = self.panels.get(id) else {
            return div().into_any_element();
        };
        if self.is_detached(id) {
            let target = id.to_owned();
            return div()
                .flex_1()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .p(metrics.content_pad)
                .text_size(metrics.title)
                .text_color(theme.muted)
                .child("Open in its own window")
                .child(
                    div()
                        .id(SharedString::from(format!("attach-{id}")))
                        .role(Role::Button)
                        .focusable()
                        .tab_stop(true)
                        .cursor_pointer()
                        .text_color(theme.accent)
                        .hover(|style| style.underline())
                        .focus_visible(|style| style.underline())
                        .child(ATTACH_HINT)
                        .on_click(cx.listener(move |this, _, _, cx| this.redock(&target, cx))),
                )
                .into_any_element();
        }
        let selector = format!("content-{id}");
        let indents = entry.look.nested && !self.horizontal();
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(if self.horizontal() {
                Role::TabPanel
            } else {
                Role::Region
            })
            .aria_label(self.title(id))
            .track_scroll(&entry.scroll)
            .overflow_scroll()
            .flex_auto()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .when(!entry.look.nested, |content| content.p(metrics.content_pad))
            .when(indents, |content| content.pl(metrics.indent))
            .children(entry.view())
            .into_any_element()
    }
}
