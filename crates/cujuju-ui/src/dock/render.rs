use super::metrics::RADIUS;
use super::view::{Dock, Spot};
use crate::gestures::listen;
use crate::theme::theme;
use cujuju_workspace::dock::{DockMode, RailSide};
use gpui::{Context, IntoElement, Render, Role, Window, canvas, div, prelude::*};

impl Dock {
    /// Builds content for panels that just opened, and settles what the last frame changed.
    fn prepare(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<String> = self.state.open_ids().map(str::to_owned).collect();
        for id in ids {
            let build = self.panels.get(&id).and_then(|entry| entry.needs_view());
            if let Some(build) = build {
                let view = build(window, cx);
                if let Some(entry) = self.panels.get_mut(&id) {
                    entry.set_view(view);
                }
            }
        }
        self.sync_flyouts(window, cx);
        let focused = self
            .activators
            .iter()
            .find(|(_, focus)| focus.is_focused(window));
        if let Some((id, _)) = focused
            && !self.overflowed.contains(id)
        {
            self.roving = Some(id.clone());
        }
    }
}

impl Render for Dock {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare(window, cx);
        let theme = theme(window, cx);
        let horizontal = self.horizontal();
        let fill = self.state.options.mode == DockMode::Fill;
        let right = self.state.options.rail_side == RailSide::Right;
        let cards = self.cards();
        let members = if horizontal {
            self.columns(window, cx)
        } else {
            // Every header shows here, so nothing hides behind the rail's overflow button.
            self.overflowed.clear();
            self.drop_rail();
            self.stack(window, cx)
        };
        let gap = self.metrics().card_gap;
        let listener = cx.entity();
        let menu = self.menu.as_ref().map(|(menu, _)| menu.clone());
        div()
            .id("dock")
            .debug_selector(|| "dock".into())
            .role(Role::Group)
            .aria_label(self.look.label.clone())
            .relative()
            .flex()
            .text_color(theme.text)
            .map(|dock| match (horizontal, right) {
                (true, false) => dock.size_full(),
                (true, true) => dock.size_full().flex_row_reverse(),
                (false, _) if fill => dock.size_full().flex_col(),
                (false, _) => dock.w_full().flex_none().flex_col(),
            })
            .when(cards, |dock| dock.gap(gap))
            .when(!cards, |dock| {
                dock.overflow_hidden()
                    .rounded(RADIUS)
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.surface)
            })
            .child(self.track(Spot::Dock, cx))
            .children(members)
            .child(self.overlay(cx))
            .children(self.flyout_layer(cx))
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| listen(&listener, window),
                )
                .absolute()
                .size_0(),
            )
            .children(menu)
    }
}
