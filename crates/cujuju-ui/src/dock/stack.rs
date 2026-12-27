//! A vertical dock: headers that disclose their panels below them.
use super::activator::Click;
use super::label::{Glyph, glyph};
use super::metrics::{OPEN_DURATION, RADIUS, Surfaces};
use super::parts::{Bar, bar_group};
use super::pointer::Lane;
use super::view::{Dock, Spot};
use crate::controls::{TextDirection, row};
use crate::theme::theme;
use cujuju_workspace::dock::{DockMode, FlexBasis, MemberFlex};
use gpui::{
    AnyElement, Context, Div, Edges, Length, Role, SharedString, Stateful, StyleRefinement, Window,
    div, ease_in_out, prelude::*, px, relative,
};

const DRAGGED_OPACITY: f32 = 0.6;

/// Applies a member's flex along whichever axis its parent runs.
pub(super) fn flexed(style: &mut StyleRefinement, flex: MemberFlex, column: gpui::Pixels) {
    style.flex_grow = Some(if flex.grow { 1. } else { 0. });
    style.flex_shrink = Some(if flex.shrink { 1. } else { 0. });
    style.flex_basis = Some(match flex.basis {
        FlexBasis::Content => Length::Auto,
        FlexBasis::DefaultColumn => column.into(),
        FlexBasis::Px(px) => crate::tiling::length(px).into(),
    });
}

impl Dock {
    /// How far a panel has opened, from zero to one. `None` when it is at rest.
    pub(super) fn opened(&mut self, id: &str, window: &Window, cx: &Context<Self>) -> Option<f32> {
        let started = *self.opening.get(id)?;
        let elapsed = cx.background_executor().now().duration_since(started);
        if elapsed >= OPEN_DURATION {
            self.opening.remove(id);
            return None;
        }
        window.request_animation_frame();
        Some(ease_in_out(
            elapsed.as_secs_f32() / OPEN_DURATION.as_secs_f32(),
        ))
    }

    pub(super) fn dimmed<E: Styled>(&self, element: E, id: &str) -> E {
        if self.dragged_id() == Some(id) {
            element.opacity(DRAGGED_OPACITY)
        } else {
            element
        }
    }

    /// Panels in order, then open leaves with each chain kept together.
    pub(super) fn stack(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let partition = self.state.partition();
        let leaves = partition.sequence().filter(|id| self.state.is_leaf(id));
        let ids: Vec<String> = self
            .state
            .panel_ids()
            .chain(leaves)
            .map(str::to_owned)
            .collect();
        ids.iter()
            .enumerate()
            .map(|(index, id)| self.section(id, index, window, cx))
            .collect()
    }

    fn section(
        &mut self,
        id: &str,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = theme(window, cx);
        let leaf = self.state.is_leaf(id);
        let docked = self.state.is_open(id) && !self.state.is_flyout(id);
        let cards = self.cards();
        let fill = self.state.options.mode == DockMode::Fill;
        let separator = !cards && index > 0;
        let line = |shown: bool| if shown { px(1.) } else { px(0.) };
        let borders = Edges {
            top: line(cards || separator),
            ..Edges::all(line(cards))
        };
        let selector = format!("panel-{id}");
        let mut section = div()
            .debug_selector(move || selector)
            .relative()
            .flex()
            .flex_col()
            .min_h(self.metrics().header)
            .when(cards, |section| {
                section
                    .border_1()
                    .border_color(theme.border)
                    .rounded(RADIUS)
                    .bg(theme.surface)
            })
            .when(separator, |section| {
                section.border_t_1().border_color(theme.border)
            })
            .when(leaf, |section| section.bg(Surfaces::of(theme).leaf));
        if docked {
            let flex = self.state.member_flex(id);
            flexed(section.style(), flex, self.metrics().header);
            if let Some(max) = flex.max_px {
                section = section.max_h(crate::tiling::length(max));
            }
        } else {
            section = section.flex_none();
        }
        let header = if leaf {
            self.leaf_bar(id, window, cx).into_any_element()
        } else {
            self.header(id, window, cx).into_any_element()
        };
        let opened = self.opened(id, window, cx).filter(|_| !fill);
        let content = docked.then(|| {
            let content = self.content(id, window, cx);
            let Some(opened) = opened else {
                return content;
            };
            // The content keeps its full height behind a window that grows over it.
            let natural = self.spot(&Spot::Content(id.to_owned()));
            let height = natural.map_or(gpui::Pixels::ZERO, |spot| spot.size.height * opened);
            let inner = div()
                .relative()
                .flex_none()
                .flex()
                .flex_col()
                .child(content);
            let inner = inner.child(self.track(Spot::Content(id.to_owned()), cx));
            div()
                .flex_none()
                .h(height)
                .overflow_hidden()
                .child(inner)
                .into_any_element()
        });
        self.dimmed(section, id)
            .child(header)
            .children(content)
            .child(self.track_outer(Spot::Panel(id.to_owned()), borders, cx))
            .into_any_element()
    }

    fn header(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let (theme, metrics) = (theme(window, cx), self.metrics());
        let surfaces = Surfaces::of(theme);
        let open = self.state.is_open(id);
        let chevron = if open {
            Glyph::ChevronDown
        } else if TextDirection::is_rtl(cx) {
            Glyph::ChevronLeft
        } else {
            Glyph::ChevronRight
        };
        let selector = format!("activator-{id}");
        let activator = row(TextDirection::is_rtl(cx))
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::Button)
            .aria_expanded(open)
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .gap(metrics.gap)
            .border_1()
            .border_color(gpui::transparent_black())
            .rounded(RADIUS)
            .child(glyph(chevron, metrics.icon, theme.muted.into()))
            .children(self.heading(id, window, cx))
            .children(self.badge(id, window, cx));
        let activator =
            self.activate_with(activator, id, Click::Toggle, Lane::Activators, window, cx);
        let name = SharedString::from(format!("header-{id}"));
        let header = row(TextDirection::is_rtl(cx))
            .id(name.clone())
            .debug_selector(move || name.to_string())
            .relative()
            .group(bar_group(id))
            .flex_none()
            .items_center()
            .w_full()
            .h(metrics.header)
            .px(metrics.header_pad)
            .gap(metrics.small_gap)
            .when(self.cards(), |header| header.rounded(RADIUS))
            .bg(if open { surfaces.open } else { surfaces.header })
            .when(!open, |header| {
                header.hover(move |style| style.bg(surfaces.hover))
            })
            .child(activator)
            .child(self.tail(id, Bar::Header, window, cx))
            .child(self.track(Spot::Activator(id.to_owned()), cx));
        let header = self.hovering(header, id, cx);
        self.with_menu(header, id, cx)
    }

    /// A leaf has a title and a close button. Its host decides when it opens.
    pub(super) fn leaf_bar(&self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (theme, metrics) = (theme(window, cx), self.metrics());
        let selector = format!("bar-{id}");
        row(TextDirection::is_rtl(cx))
            .debug_selector(move || selector)
            .group(bar_group(id))
            .flex_none()
            .items_center()
            .w(relative(1.))
            .h(metrics.header)
            .px(metrics.header_pad)
            .gap(metrics.gap)
            .bg(Surfaces::of(theme).open)
            .border_b_1()
            .border_color(theme.border)
            .children(self.heading(id, window, cx))
            .child(self.tail(id, Bar::Leaf, window, cx))
    }
}
