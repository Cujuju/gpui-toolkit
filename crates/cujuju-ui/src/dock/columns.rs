//! A horizontal dock: open panels as columns beside the rail.
use super::activator::Click;
use super::metrics::{COLUMN_WIDTH, RADIUS, Surfaces};
use super::parts::{Bar, bar_group, reading_pad};
use super::pointer::Lane;
use super::stack::flexed;
use super::view::{Dock, Spot};
use crate::controls::{TextDirection, row};
use crate::theme::theme;
use cujuju_workspace::dock::{DockMode, FlexBasis, RailSide};
use gpui::{
    AnyElement, Context, Div, Edges, Role, SharedString, Stateful, Window, div, prelude::*, px,
};

impl Dock {
    /// Pinned columns, the rail, then the rest. A right rail runs the same order leftward.
    pub(super) fn columns(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let partition = self.state.partition();
        let mut parts = Vec::new();
        for id in &partition.before {
            parts.push(self.column(id, partition.is_edge(id), window, cx));
        }
        parts.push(self.rail(window, cx));
        for id in &partition.after {
            parts.push(self.column(id, partition.is_edge(id), window, cx));
        }
        parts
    }

    fn column(
        &mut self,
        id: &str,
        edge: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = theme(window, cx);
        let leaf = self.state.is_leaf(id);
        let cards = self.cards();
        let left_rail = self.state.options.rail_side == RailSide::Left;
        let separator = !cards && !edge;
        let line = |shown: bool| if shown { px(1.) } else { px(0.) };
        let borders = Edges {
            top: line(cards),
            bottom: line(cards),
            left: line(cards || (separator && left_rail)),
            right: line(cards || (separator && !left_rail)),
        };
        let selector = format!("panel-{id}");
        let mut column = div()
            .debug_selector(move || selector)
            .relative()
            .flex()
            .flex_col()
            .h_full()
            .overflow_hidden()
            .when(cards, |column| {
                column
                    .border_1()
                    .border_color(theme.border)
                    .rounded(RADIUS)
                    .bg(theme.surface)
            })
            .when(separator, |column| {
                let column = column.border_color(theme.border);
                if left_rail {
                    column.border_l_1()
                } else {
                    column.border_r_1()
                }
            })
            .when(leaf, |column| column.bg(Surfaces::of(theme).leaf));
        let mut flex = self.state.member_flex(id);
        let fill = self.state.options.mode == DockMode::Fill;
        let mut floor = if fill {
            crate::tiling::length(self.state.min_size(id))
        } else {
            px(0.)
        };
        let opened = self.opened(id, window, cx);
        if let Some(opened) = opened {
            floor *= opened;
            flex.basis = match flex.basis {
                FlexBasis::Px(basis) => FlexBasis::Px(basis * f64::from(opened)),
                basis => basis,
            };
        }
        let width = COLUMN_WIDTH * opened.unwrap_or(1.);
        flexed(column.style(), flex, width);
        if let (true, Some(opened)) = (flex.grow, opened) {
            column.style().flex_grow = Some(opened);
        }
        column = column.min_w(floor);
        if let Some(max) = flex.max_px {
            column = column.max_w(crate::tiling::length(max));
        }
        let bar = if leaf {
            self.leaf_bar(id, window, cx).into_any_element()
        } else {
            self.column_bar(id, window, cx).into_any_element()
        };
        self.dimmed(column, id)
            .child(bar)
            .child(self.content(id, window, cx))
            .child(self.track_outer(Spot::Panel(id.to_owned()), borders, cx))
            .into_any_element()
    }

    fn column_bar(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (theme, metrics) = (theme(window, cx), self.metrics());
        let selector = format!("title-{id}");
        let title = row(TextDirection::is_rtl(cx))
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector)
            .role(Role::Button)
            .aria_expanded(true)
            .aria_label(self.spoken_label(id))
            .flex_1()
            .min_w_0()
            .h_full()
            .items_center()
            .gap(metrics.gap)
            .border_1()
            .border_color(gpui::transparent_black())
            .cursor_pointer()
            .children(self.heading(id, window, cx));
        // A pinned column has no rail button, so its title takes over focus and anchoring.
        let stands_in = !self.state.shows_rail_button(id);
        let title = if stands_in {
            self.activate_with(title, id, Click::Collapse, Lane::Columns, window, cx)
        } else {
            let (pressed, clicked) = (id.to_owned(), id.to_owned());
            title
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, event, window, cx| {
                        this.press_activator(&pressed, Lane::Columns, event, window, cx);
                    }),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit(|state| state.set_open(&clicked, false), cx);
                }))
        };
        let name = SharedString::from(format!("bar-{id}"));
        let bar = row(TextDirection::is_rtl(cx));
        let bar = reading_pad(bar, metrics.header_pad, metrics.small_gap, cx)
            .id(name.clone())
            .debug_selector(move || name.to_string())
            .relative()
            .group(bar_group(id))
            .flex_none()
            .items_center()
            .w_full()
            .h(metrics.header)
            .gap(metrics.gap)
            .bg(Surfaces::of(theme).open)
            .border_b_1()
            .border_color(theme.border)
            .child(title)
            .child(self.tail(id, Bar::Column, window, cx))
            .when(stands_in, |bar| {
                bar.child(self.track(Spot::Activator(id.to_owned()), cx))
            });
        self.with_menu(bar, id, cx)
    }
}
